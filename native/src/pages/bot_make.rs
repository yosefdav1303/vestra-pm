//! M2 Make: a local index of actual committed host receipts. Never infer a
//! file from chat prose, never run an approval again, and never send preview
//! content or the ledger to a provider.
use super::parts::{Look, btn, face};
use super::{
    assistant, assistant_more,
    bot_do::{self, Deed, Kind, State as DeedState},
    bot_view,
};
use crate::{App, bots::orders::Order, i18n::t, ui};
use rune::{El, Tx, col, row, text};
use rune_kit::Kit;
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(super) const KEY: &str = "native.make.v1";
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_ITEMS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Format {
    Xlsx,
    Pptx,
    Docx,
    Markdown,
    Canvas,
}
impl Format {
    fn name(&self) -> &'static str {
        match self {
            Self::Xlsx => "XLSX",
            Self::Pptx => "PPTX",
            Self::Docx => "DOCX",
            Self::Markdown => "Markdown",
            Self::Canvas => "Canvas",
        }
    }
    fn ext(&self) -> Option<&'static str> {
        match self {
            Self::Xlsx => Some("xlsx"),
            Self::Pptx => Some("pptx"),
            Self::Docx => Some("docx"),
            Self::Markdown => Some("md"),
            Self::Canvas => None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Location {
    Managed(String),
    External(String),
    Canvas(i64),
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Origin {
    #[default]
    Chat,
    Workflow {
        canvas:i64,run:i64,revision:i64,node:u32,
        graph_sha256:String,input_sha256:String,request_sha256:String,body_sha256:String,
        output:super::canvas_workflow::Action,
    },
}
impl Origin{
    fn is_chat(&self)->bool{matches!(self,Self::Chat)}
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Record {
    pub id: i64,
    key: String,
    pub bot: i64,
    bot_name: String,
    pub chat: Option<i64>,
    pub turn: Option<usize>,
    #[serde(default,skip_serializing_if="Origin::is_chat")]
    origin: Origin,
    format: Format,
    name: String,
    source: String,
    source_sha256: String,
    review_sha256: String,
    output_sha256: String,
    changes: String,
    created_at: i64,
    root: String,
    scope: Option<i64>,
    destination: Option<i64>,
    location: Location,
    removed_at: Option<i64>,
}
#[derive(Default)]
pub(super) struct State {
    pub filter: Option<Format>,
    pub selected: Option<i64>,
    pub confirm: Option<(i64, String, [u8; 32])>,
    pub preview: Option<(i64, String)>,
    source_receipt: Option<(i64,String)>,
    preview_png: Option<(i64, Vec<u8>)>,
    pub error: Option<String>,
}
pub(super) struct Commit {
    pub ids: Vec<i64>,
    pub warning: Option<String>,
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(v: &str) -> bool {
    v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn linked(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
fn regular(path: &Path) -> Result<PathBuf, String> {
    let m = std::fs::symlink_metadata(path).map_err(err)?;
    if linked(&m) || !m.is_file() {
        return Err("Output is not a regular local file.".into());
    }
    let canonical = path.canonicalize().map_err(err)?;
    if canonical.file_name() != path.file_name() {
        return Err("Output identity changed.".into());
    }
    // A canonical location cannot contain a junction/symlink added after review.
    let mut parent = canonical.parent();
    while let Some(p) = parent {
        let m = std::fs::symlink_metadata(p).map_err(err)?;
        if linked(&m) || !m.is_dir() {
            return Err("Output folder is linked or unavailable.".into());
        }
        parent = p.parent();
    }
    Ok(canonical)
}
fn root_name(root: &Path) -> Result<String, String> {
    Ok(root
        .canonicalize()
        .map_err(err)?
        .to_string_lossy()
        .into_owned())
}
fn file_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let path = regular(path)?;
    let mut f = std::fs::File::open(path).map_err(err)?;
    if f.metadata().map_err(err)?.len() > MAX_FILE {
        return Err("Output exceeds the local preview/integrity size limit.".into());
    }
    let mut bytes = Vec::new();
    (&mut f)
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("Output exceeds the local preview/integrity size limit.".into());
    }
    Ok(bytes)
}
fn one_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\', ':', '\0'])
        && Path::new(name).file_name().and_then(|n| n.to_str()) == Some(name)
        && name != "."
        && name != ".."
}
fn managed(root: &Path, name: &str) -> Result<PathBuf, String> {
    if !one_name(name) {
        return Err("Invalid managed output name.".into());
    }
    let base = root.canonicalize().map_err(err)?;
    let folder = base.join("Exports");
    let meta = std::fs::symlink_metadata(&folder).map_err(err)?;
    if linked(&meta) || !meta.is_dir() || folder.canonicalize().map_err(err)? != folder {
        return Err("Managed output folder is linked or unavailable.".into());
    }
    let path = regular(&folder.join(name))?;
    if path.parent() != Some(folder.as_path()) {
        return Err("Output is outside the managed folder.".into());
    }
    Ok(path)
}
fn external(source: &str, output: &str) -> Result<PathBuf, String> {
    let src = Path::new(source);
    let out = regular(Path::new(output))?;
    let folder = src
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or("Source has no exact folder.")?
        .canonicalize()
        .map_err(err)?;
    if out.parent() != Some(folder.as_path()) {
        return Err("Edited copy is not beside the reviewed source.".into());
    }
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("No reviewed source name.")?;
    let wanted = format!("{stem}_fixed");
    let actual = out
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("No output name.")?;
    if out.extension().and_then(|s| s.to_str()) != Some("xlsx")
        || !(actual == wanted
            || actual
                .strip_prefix(&format!("{wanted}_"))
                .is_some_and(|n| n.parse::<u32>().is_ok_and(|v| v >= 2)))
        || src.file_name() == out.file_name()
    {
        return Err("Not the reviewed edited workbook copy.".into());
    }
    Ok(out)
}
fn records(db: &Connection) -> Result<Vec<Record>, String> {
    let Some(raw) = vestra_core::read_setting(db, KEY)? else {
        return Ok(Vec::new());
    };
    let rows: Vec<Record> = serde_json::from_str(&raw).map_err(err)?;
    let mut ids = std::collections::HashSet::new();
    let mut keys = std::collections::HashSet::new();
    if rows.len() > MAX_ITEMS
        || rows
            .iter()
            .any(|r| r.id <= 0 || !ids.insert(r.id) || !keys.insert(&r.key)
                || match &r.origin {
                    Origin::Chat=>r.chat.is_none()||r.turn.is_none(),
                    Origin::Workflow{canvas,run,revision,node,graph_sha256,input_sha256,request_sha256,body_sha256,..}=>
                        r.chat.is_some()||r.turn.is_some()||*canvas<=0||*run<=0||*revision<=0||*node==0||
                        ![graph_sha256,input_sha256,request_sha256,body_sha256,&r.review_sha256,&r.output_sha256].iter().all(|x|digest(x)),
                })
    {
        return Err("Make ledger is inconsistent; original records were preserved.".into());
    }
    Ok(rows)
}
fn save_records(db: &Connection, rows: &[Record]) -> Result<(), String> {
    vestra_core::write_setting(db, KEY, &serde_json::to_string(rows).map_err(err)?)
}
fn find_chat<'a>(saved: &'a Value, id: i64) -> Option<&'a Value> {
    saved["chats"]
        .as_array()?
        .iter()
        .find(|c| c["id"].as_i64() == Some(id))
}
fn deeds(chat: &Value) -> Vec<Deed> {
    serde_json::from_value(chat["deeds"].clone()).unwrap_or_default()
}
fn approved<'a>(
    done: &Deed,
    held: &'a [Deed],
    matches: impl Fn(&Order) -> bool,
) -> Option<(&'a Order, Option<i64>, Option<i64>)> {
    let mut found = held.iter().filter_map(|d| {
        if d.turn != done.turn || d.state != DeedState::Kept || d.title != done.title {
            return None;
        }
        let Kind::Proposed(order, _, scope, destination) = &d.kind else {
            return None;
        };
        matches(order).then_some((order.as_ref(), *scope, *destination))
    });
    let one = found.next()?;
    found.next().is_none().then_some(one)
}
fn make_key(
    bot: i64,
    chat: i64,
    turn: usize,
    format: &Format,
    loc: &Location,
    review: &str,
) -> String {
    sha(serde_json::to_vec(&(bot, chat, turn, format, loc, review))
        .unwrap_or_default()
        .as_slice())
}
struct New {
    format: Format,
    name: String,
    source: String,
    source_sha256: String,
    review_sha256: String,
    changes: String,
    scope: Option<i64>,
    destination: Option<i64>,
    location: Location,
    output_sha256: String,
    turn: usize,
}
fn from_deed(root: &Path, done: &Deed, all: &[Deed]) -> Result<Option<New>, String> {
    if done.state != DeedState::Done {
        return Ok(None);
    }
    let (format, path, source, source_sha256, review_sha256, changes, scope, destination, expected) =
        match &done.kind {
            Kind::ExcelCopy(path) => {
                let Some((
                    Order::EditExcel {
                        source,
                        source_sha256,
                        review_sha256,
                        summary,
                        ..
                    },
                    scope,
                    destination,
                )) = approved(
                    done,
                    all,
                    |o| matches!(o,Order::EditExcel{source,..} if external(source,path).is_ok()),
                )
                else {
                    return Err("Edited output lacks one exact consumed review receipt.".into());
                };
                let out = external(source, path)?;
                (
                    Format::Xlsx,
                    out,
                    source.clone(),
                    source_sha256.clone(),
                    review_sha256.clone(),
                    summary.clone(),
                    scope,
                    destination,
                    None,
                )
            }
            Kind::PresentationCopy(path) => {
                let Some((
                    Order::ExportPptx {
                        source,
                        source_sha256,
                        review_sha256,
                        ..
                    },
                    scope,
                    destination,
                )) = approved(done, all, |o| matches!(o, Order::ExportPptx { .. }))
                else {
                    return Err("Presentation lacks one exact consumed review receipt.".into());
                };
                (
                    Format::Pptx,
                    PathBuf::from(path),
                    source.clone().unwrap_or_default(),
                    source_sha256.clone(),
                    review_sha256.clone(),
                    "Approved presentation output".into(),
                    scope,
                    destination,
                    None,
                )
            }
            Kind::ChartDocumentCopy {
                path,
                source,
                source_sha256,
                review_sha256,
                output_sha256,
                ..
            } => {
                let Some((_, scope, destination)) = approved(
                    done,
                    all,
                    |o| matches!(o,Order::ExportDocxChart{source:s,source_sha256:h,review_sha256:r,..} if s==source&&h==source_sha256&&r==review_sha256),
                ) else {
                    return Err("Word chart lacks its exact consumed review receipt.".into());
                };
                (
                    Format::Docx,
                    PathBuf::from(path),
                    source.clone(),
                    source_sha256.clone(),
                    review_sha256.clone(),
                    "Approved Word chart document".into(),
                    scope,
                    destination,
                    Some(output_sha256.clone()),
                )
            }
            Kind::Canvas(id, _, _) => {
                return Ok(Some(New {
                    format: Format::Canvas,
                    name: done.title.clone(),
                    source: "Chat diagram".into(),
                    source_sha256: String::new(),
                    review_sha256: String::new(),
                    changes: "Created editable Canvas".into(),
                    scope: None,
                    destination: None,
                    location: Location::Canvas(*id),
                    output_sha256: String::new(),
                    turn: done.turn,
                }));
            }
            _ => return Ok(None),
        };
    if !digest(&review_sha256) || (!source.is_empty() && !digest(&source_sha256)) {
        return Err("Output has no exact reviewed fingerprint.".into());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid output name.")?
        .to_owned();
    if path.extension().and_then(|n| n.to_str()) != format.ext() {
        return Err("Output type differs from receipt.".into());
    }
    let (location, path) = if format == Format::Xlsx {
        (
            Location::External(path.to_string_lossy().into_owned()),
            path,
        )
    } else {
        let exact = managed(root, &name)?;
        if regular(&path)? != exact {
            return Err("Output is outside the exact workspace Exports folder.".into());
        }
        (Location::Managed(name.clone()), exact)
    };
    let output_sha256 = sha(&file_bytes(&path)?);
    if expected.as_ref().is_some_and(|want| want != &output_sha256) {
        return Err("Committed Word chart bytes changed.".into());
    }
    let source = Path::new(&source)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_owned();
    Ok(Some(New {
        format,
        name,
        source,
        source_sha256,
        review_sha256,
        changes,
        scope,
        destination,
        location,
        output_sha256,
        turn: done.turn,
    }))
}
fn doc_entry(
    db: &Connection,
    root: &Path,
    turn: usize,
    name: &str,
    chat: &Value,
) -> Result<New, String> {
    if !name.ends_with(".docx") {
        return Err("Invalid Word output receipt.".into());
    }
    let output = managed(root, name)?;
    let words = chat["turns"]
        .get(turn)
        .and_then(|v| v.get(1))
        .and_then(Value::as_str)
        .ok_or("Word output source turn unavailable.")?;
    if chat["turns"][turn][0].as_bool() != Some(false) {
        return Err("Word output is not linked to a saved assistant answer.".into());
    }
    let mut source = "Chat answer".to_owned();
    let mut body = words.trim().to_owned();
    let mut destination = None;
    if let Some(draft) = chat["deeds"].as_array().and_then(|ds| {
        ds.iter().find(|d| {
            d["turn"].as_u64() == Some(turn as u64) && d["kind"].get("DocumentDraft").is_some()
        })
    }) {
        let id = draft["kind"]["DocumentDraft"]["receipt"]
            .as_i64()
            .ok_or("Reviewed document note is not committed.")?;
        let note = vestra_core::get_note(db, id)?;
        let expected = &draft["kind"]["DocumentDraft"];
        if note.deleted_at.is_some()
            || expected["title"].as_str() != Some(note.title.as_str())
            || expected["body"].as_str() != Some(note.body.as_str())
            || expected["project"].as_i64() != note.project_id
        {
            return Err("Reviewed document source Note is unavailable or changed.".into());
        }
        source = format!("Note #{}: {}", id, note.title);
        body = format!("# {}\n\n{}", note.title, note.body);
        destination = note.project_id;
    }
    Ok(New {
        format: Format::Docx,
        name: name.into(),
        source,
        source_sha256: sha(body.as_bytes()),
        review_sha256: String::new(),
        changes: "Saved Word document".into(),
        scope: None,
        destination,
        location: Location::Managed(name.into()),
        output_sha256: sha(&file_bytes(&output)?),
        turn,
    })
}
fn append(
    rows: &mut Vec<Record>,
    root: &str,
    bot: i64,
    bot_name: &str,
    chat: i64,
    new: New,
) -> Result<Option<i64>, String> {
    let key = make_key(
        bot,
        chat,
        new.turn,
        &new.format,
        &new.location,
        &new.review_sha256,
    );
    if rows.iter().any(|r| r.key == key) {
        return Ok(None);
    }
    if rows.len() >= MAX_ITEMS {
        return Err("Make ledger is full; original records were preserved.".into());
    }
    let id = rows
        .iter()
        .map(|r| r.id)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("Make id exhausted.")?;
    rows.push(Record {
        id,
        key,
        bot,
        bot_name: bot_name.into(),
        chat: Some(chat),
        turn: Some(new.turn),
        origin:Origin::Chat,
        format: new.format,
        name: new.name,
        source: new.source,
        source_sha256: new.source_sha256,
        review_sha256: new.review_sha256,
        output_sha256: new.output_sha256,
        changes: new.changes,
        created_at: vestra_core::now_unix(),
        root: root.into(),
        scope: new.scope,
        destination: new.destination,
        location: new.location,
        removed_at: None,
    });
    Ok(Some(id))
}
fn workflow_key(root:&str,canvas:i64,run:i64,node:u32)->Result<String,String>{
    Ok(sha(&serde_json::to_vec(&("workflow-v1",root,canvas,run,node)).map_err(err)?))
}
/// Called only inside the actual workflow completion transaction after a
/// durable preclaim and pinned publication verification. No nested transaction,
/// no ordinary chat ID, never trust model text or a preexisting file alone.
pub(super) fn index_workflow(db:&Connection,token:&super::canvas_workflow_live::VerifiedClaimedExport<'_>)->Result<i64,String>{
    use super::canvas_workflow::Action;
    token.verify(db)?;
    let run=token.run();let p=token.preview();let claim=token.claim();
    let format=match p.output{Action::Word=>Format::Docx,Action::Markdown=>Format::Markdown,Action::Pptx=>Format::Pptx,Action::Excel=>Format::Xlsx,_=>return Err("Unsupported workflow Make output.".into())};
    let request_sha256=run.attempt.as_ref().and_then(|a|a.request_digest.clone()).ok_or("Workflow source request unavailable.")?;
    let origin=Origin::Workflow{canvas:run.canvas,run:run.id,revision:run.revision,node:p.node,graph_sha256:run.graph_digest.clone(),
        input_sha256:run.input_digest.clone(),request_sha256,body_sha256:claim.spec.source_sha256.clone(),output:p.output};
    let key=workflow_key(&run.root,run.canvas,run.id,p.node)?;
    let mut rows=records(db)?;
    let mut made=Record{id:0,key:key.clone(),bot:run.binding.bot,bot_name:run.binding.name.clone(),chat:None,turn:None,origin,
        format,name:claim.spec.name.clone(),source:format!("Canvas workflow #{} / run #{} / node #{}",run.canvas,run.id,p.node),
        source_sha256:claim.spec.source_sha256.clone(),review_sha256:p.digest.clone(),output_sha256:token.output_sha256().into(),
        changes:"Approved local workflow text export".into(),created_at:vestra_core::now_unix(),root:run.root.clone(),scope:run.binding.project,
        destination:None,location:Location::Managed(claim.spec.name.clone()),removed_at:None};
    if let Some(existing)=rows.iter().find(|x|x.key==key){
        if existing.removed_at.is_some(){return Err("Workflow output was removed; original receipt retained.".into());}
        made.id=existing.id;made.created_at=existing.created_at;
        if existing==&made{return Ok(existing.id);}
        return Err("Workflow Make receipt conflicts with the exact existing origin.".into());
    }
    if rows.len()>=MAX_ITEMS{return Err("Make ledger is full; original records preserved.".into());}
    made.id=rows.iter().map(|x|x.id).max().unwrap_or(0).checked_add(1).ok_or("Make id exhausted.")?;
    let id=made.id;rows.push(made);save_records(db,&rows)?;Ok(id)
}
/// The history and new Make rows commit in the same SQLite transaction. Compare
/// only previously committed vs newly completed typed receipts in the current
/// chat; never manufacture prior outputs by scanning the machine or old prose.
/// A damaged/unavailable ledger or missing file never discards chat history.
pub(super) fn commit_history(
    db: &mut Connection,
    key: &str,
    raw: &str,
    root: Option<&Path>,
    bot: i64,
    bot_name: &str,
    current: Option<i64>,
) -> Result<Commit, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let before = vestra_core::read_setting(&tx, key)?;
    let mut result = Commit {
        ids: Vec::new(),
        warning: None,
    };
    let attempt = (|| -> Result<(), String> {
        let (Some(root), Some(id)) = (root, current) else {
            return Ok(());
        };
        let root_label = root_name(root)?;
        let after: Value = serde_json::from_str(raw).map_err(err)?;
        let Some(chat) = find_chat(&after, id) else {
            return Ok(());
        };
        let prior: Value = before
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(err)?
            .unwrap_or_default();
        let old = find_chat(&prior, id);
        let all = deeds(chat);
        let previous = old.map(deeds).unwrap_or_default();
        let mut new = Vec::new();
        for done in &all {
            if done.state != DeedState::Done
                || !matches!(
                    &done.kind,
                    Kind::ExcelCopy(_)
                        | Kind::PresentationCopy(_)
                        | Kind::ChartDocumentCopy { .. }
                        | Kind::Canvas(..)
                )
                || previous.iter().any(|d| {
                    d.turn == done.turn && d.kind == done.kind && d.state == DeedState::Done
                })
            {
                continue;
            }
            match from_deed(root, done, &all) {
                Ok(Some(candidate)) => new.push(candidate),
                Ok(None) => {}
                Err(error) => {
                    result.warning = Some(format!(
                        "Output saved; Make could not verify its receipt: {error}"
                    ))
                }
            }
        }
        if let Some(documents) = chat["documents"].as_object() {
            for (turn, value) in documents {
                let Some(name) = value.as_str() else {
                    continue;
                };
                let Ok(turn_index) = turn.parse::<usize>() else {
                    continue;
                };
                if old
                    .and_then(|c| c["documents"].get(turn))
                    .and_then(Value::as_str)
                    == Some(name)
                {
                    continue;
                }
                match doc_entry(&tx, root, turn_index, name, chat) {
                    Ok(item) => new.push(item),
                    Err(e) => {
                        result.warning =
                            Some(format!("Word output saved; Make could not verify it: {e}"))
                    }
                }
            }
        }
        if new.is_empty() {
            return Ok(());
        }
        let mut rows = records(&tx)?;
        for candidate in new {
            if let Location::Canvas(id) = &candidate.location {
                if !vestra_core::list_canvases(&tx)?.iter().any(|c| c.id == *id) {
                    continue;
                }
            }
            if let Some(id) = append(&mut rows, &root_label, bot, bot_name, id, candidate)? {
                result.ids.push(id);
            }
        }
        if !result.ids.is_empty() {
            save_records(&tx, &rows)?;
        }
        Ok(())
    })();
    if let Err(error) = attempt {
        result.ids.clear();
        result.warning = Some(format!("Chat saved; Make unavailable: {error}"));
    }
    vestra_core::write_setting(&tx, key, raw)?;
    tx.commit().map_err(err)?;
    Ok(result)
}
pub(super) fn list(s: &App) -> Result<Vec<Record>, String> {
    s.store.read(records)
}
fn record(s: &App, id: i64) -> Result<Record, String> {
    list(s)?
        .into_iter()
        .find(|r| r.id == id && r.removed_at.is_none())
        .ok_or("Make item is unavailable.".into())
}
/// Re-resolve only the exact immutable historical workflow receipt. A live
/// canvas with the same title/current/latest run cannot substitute for it.
fn workflow_receipt(s:&App,r:&Record)->Result<super::canvas_workflow_live::Run,String>{
    use super::canvas_workflow_live::{self as live,Phase};
    use super::canvas_workflow::Action;
    let Origin::Workflow{canvas,run,revision,node,graph_sha256,input_sha256,request_sha256,body_sha256,output}=&r.origin else{return Err("Not a workflow receipt.".into());};
    let root=s.store.root.as_deref().ok_or("Workspace unavailable.")?;
    if root_name(root)?!=r.root||r.chat.is_some()||r.turn.is_some(){return Err("Workflow output belongs to a different workspace or has invalid provenance.".into());}
    let held=s.store.read(|db|live::get(db,*run))?.ok_or("Exact workflow source unavailable.")?;
    let receipt=held.receipt.as_ref().ok_or("Exact workflow receipt unavailable.")?;
    let file=receipt.file.as_ref().ok_or("Exact workflow file receipt unavailable.")?;
    let publication=held.publication.as_ref().ok_or("Exact workflow publication claim unavailable.")?;
    let request=held.attempt.as_ref().and_then(|a|a.request_digest.as_ref());
    let format=match output{Action::Word=>Format::Docx,Action::Markdown=>Format::Markdown,Action::Pptx=>Format::Pptx,Action::Excel=>Format::Xlsx,_=>return Err("Unsupported workflow receipt.".into())};
    if held.phase!=Phase::Done||held.root!=r.root||held.canvas!=*canvas||held.id!=*run||held.revision!=*revision||held.current!=*node||
       &held.graph_digest!=graph_sha256||&held.input_digest!=input_sha256||request!=Some(request_sha256)||
       held.binding.bot!=r.bot||held.binding.name!=r.bot_name||held.binding.project!=r.scope||r.destination.is_some()||
       receipt.id!=r.id||receipt.node!=*node||receipt.output!=*output||receipt.digest!=r.review_sha256||
       publication.node!=*node||publication.output!=*output||publication.review_digest!=r.review_sha256||publication.spec!=file.spec||
       file.claimed_at!=publication.claimed_at||file.committed_at<file.claimed_at||file.spec.output!=*output||
       file.spec.name!=r.name||r.location!=Location::Managed(file.spec.name.clone())||file.spec.source_sha256!=*body_sha256||
       file.spec.source_sha256!=r.source_sha256||file.input_sha256!=*input_sha256||file.request_sha256!=*request_sha256||
       file.spec.expected_sha256!=r.output_sha256||file.output_sha256!=r.output_sha256||r.format!=format||
       r.key!=workflow_key(&r.root,*canvas,*run,*node)?||held.pending.is_some(){return Err("Workflow receipt no longer matches the exact Make source.".into());}
    Ok(held)
}
fn show_workflow_source(s:&mut App,id:i64){
    let result=(||->Result<String,String>{
        let r=record(s,id)?;let held=workflow_receipt(s,&r)?;
        let receipt=held.receipt.as_ref().ok_or("Workflow source unavailable.")?;
        let file=receipt.file.as_ref().ok_or("Workflow source file unavailable.")?;
        let output_status=if verified_bytes(s,&r).is_ok(){"Verified current output bytes"}else{"Output unavailable or changed; original receipt retained"};
        Ok(format!("Exact historical workflow receipt • Canvas #{} / run #{} / node #{}
Bot {} (#{}), graph revision {}
Title: {}
Input SHA256: {}
Reviewed model request SHA256: {}
Exact output body SHA256: {}
Graph SHA256: {}
Review SHA256: {}
Output file: Exports/{}
Output SHA256: {}
{}",held.canvas,held.id,receipt.node,held.binding.name,held.binding.bot,held.revision,file.title,file.input_sha256,file.request_sha256,file.spec.source_sha256,held.graph_digest,receipt.digest,file.spec.name,file.output_sha256,output_status))
    })();
    match result{Ok(words)=>{s.bot_ui.make.selected=Some(id);s.bot_ui.make.source_receipt=Some((id,words));s.bot_ui.make.error=None;s.bot_ui.make.confirm=None;},
        Err(e)=>{s.bot_ui.make.source_receipt=None;show_error(s,e);}}
}
fn verified_bytes(s: &App, r: &Record) -> Result<(PathBuf, Vec<u8>), String> {
    let root = s.store.root.as_deref().ok_or("Workspace unavailable.")?;
    if !r.origin.is_chat(){
        let held=workflow_receipt(s,r)?;
        let file=held.receipt.as_ref().and_then(|r|r.file.as_ref()).ok_or("Workflow file source unavailable.")?;
        // workflow_receipt already verifies canonical current root against
        // the immutable Run and Make scope. Use that exact root, not a
        // syntactically different configured drive path or dot component.
        return super::canvas_workflow_export::read_verified(Path::new(&held.root),&file.spec);
    }
    let path = match &r.location {
        Location::Managed(name) => managed(root, name)?,
        Location::External(path) => {
            if root_name(root)? != r.root {
                return Err(
                    "External output belongs to a different workspace. Source was not opened."
                        .into(),
                );
            }
            let p = regular(Path::new(path))?;
            if p != PathBuf::from(path) {
                return Err("External output location changed.".into());
            }
            p
        }
        Location::Canvas(_) => return Err("This is an editable Canvas, not a file.".into()),
    };
    let bytes = file_bytes(&path)?;
    if sha(&bytes) != r.output_sha256 {
        return Err(
            "Output bytes changed since the committed receipt. The original review is retained."
                .into(),
        );
    }
    Ok((path, bytes))
}
fn checked(s: &App, r: &Record) -> Result<PathBuf, String> {
    verified_bytes(s, r).map(|(path, _)| path)
}
/// User-facing exact source link. No fuzzy chat selection and no silently
/// replacing an in-flight or unsent draft.
pub(super) fn open_chat(s: &mut App, bot: i64, chat: i64, turn: usize) {
    if !s.bot_ui.fleet.bots.iter().any(|b| b.id == bot) {
        s.bot_ui.error = Some("Source bot no longer exists.".into());
        return;
    }
    bot_view::open_chat(s, bot);
    if s.bot_ui.active != bot
        || s.chat.busy()
        || s.chat.history_locked
        || (s.chat.current != Some(chat)
            && (!s.chat.prompt.text.trim().is_empty() || !s.chat.docs.is_empty()))
    {
        s.bot_ui.error =
            Some("Source chat is busy or has an unsent draft; finish it first.".into());
        return;
    }
    if s.chat.current != Some(chat) && !assistant_more::reopen(s, chat) {
        s.bot_ui.error = Some("Source conversation is archived or unavailable.".into());
        return;
    }
    if s.chat.thread.get(turn).is_none() {
        s.bot_ui.error = Some("Exact source turn no longer exists.".into());
        return;
    }
    super::assistant_view::go_to(s, turn);
}
fn show_error(s: &mut App, e: String) {
    s.bot_ui.make.error = Some(e);
}
fn open(s: &mut App, id: i64, folder: bool) {
    let result = (|| {
        let r = record(s, id)?;
        if let Location::Canvas(canvas) = r.location {
            if folder {
                return Err("Canvas has no file folder.".into());
            }
            if !s.store.canvases.iter().any(|c| c.id == canvas) {
                return Err("Canvas is unavailable.".into());
            }
            super::flow_canvas::open(s, canvas);
            return Ok(());
        }
        let path = checked(s, &r)?;
        if folder {
            vestra_core::reveal_in_os(&path)
        } else {
            vestra_core::open_in_os(&path)
        }
    })();
    if let Err(e) = result {
        show_error(s, e);
    }
}
fn preview_text(s: &App, r: &Record) -> Result<String, String> {
    if let Location::Canvas(id) = &r.location {
        let canvas = s
            .store
            .canvases
            .iter()
            .find(|c| c.id == *id)
            .ok_or("Canvas was removed.")?;
        let labels = s
            .store
            .read(|db| vestra_core::list_canvas_items(db, *id))?
            .into_iter()
            .filter(|i| {
                !i.text.trim().is_empty()
                    && matches!(i.kind.as_str(), "shape" | "sticky" | "text" | "frame")
            })
            .take(12)
            .map(|i| i.text.chars().take(120).collect::<String>())
            .collect::<Vec<_>>()
            .join(" • ");
        return Ok(format!(
            "{} • {} editable items\n{}",
            canvas.name, canvas.items, labels
        ));
    }
    let (_, bytes) = verified_bytes(s, r)?;
    let words = match r.format {
        Format::Xlsx => super::assistant_docs::xlsx(bytes)?,
        Format::Docx => super::assistant_docs::docx(bytes)?,
        Format::Markdown => String::from_utf8(bytes).map_err(err)?,
        Format::Pptx => {
            // Actual package content; the slide XML is not executed. Bounded
            // slide count and bytes, preview labels only, no external fetching.
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(err)?;
            let names: Vec<_> = z
                .file_names()
                .filter(|n| {
                    n.starts_with("ppt/slides/slide")
                        && n.ends_with(".xml")
                        && !n.contains("/_rels/")
                })
                .map(str::to_owned)
                .collect();
            let mut lines = vec![format!(
                "{} slides • open the file for full slide rendering",
                names.len()
            )];
            for n in names.iter().take(3) {
                let f = z.by_name(n).map_err(err)?;
                let mut xml = String::new();
                f.take(128 * 1024).read_to_string(&mut xml).map_err(err)?;
                let labels = xml
                    .split("<a:t>")
                    .skip(1)
                    .filter_map(|v| v.split_once("</a:t>").map(|(x, _)| x))
                    .take(30)
                    .collect::<Vec<_>>()
                    .join(" • ");
                lines.push(format!("{n}: {labels}"));
            }
            lines.join("\n")
        }
        Format::Canvas => unreachable!(),
    };
    let mut short = words.chars().take(4000).collect::<String>();
    if words.chars().count() > 4000 {
        short.push_str("\n… Preview only; open the exact output for its full content.");
    }
    Ok(short)
}
fn preview_image(s: &App, r: &Record) -> Option<Vec<u8>> {
    if !matches!(r.format, Format::Pptx | Format::Docx) {
        return None;
    }
    let (_, bytes) = verified_bytes(s, r).ok()?;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let prefix = if r.format == Format::Docx {
        "word/media/"
    } else {
        "ppt/media/"
    };
    let names = z
        .file_names()
        .filter(|n| n.starts_with(prefix) && n.ends_with(".png"))
        .take(8)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    for name in names {
        let f = z.by_name(&name).ok()?;
        if f.size() > 2 * 1024 * 1024 {
            continue;
        }
        let mut png = Vec::new();
        f.take(2 * 1024 * 1024 + 1).read_to_end(&mut png).ok()?;
        if png.len() > 2 * 1024 * 1024 {
            continue;
        }
        let Ok(reader) = image::ImageReader::new(std::io::Cursor::new(&png)).with_guessed_format()
        else {
            continue;
        };
        if reader.format() != Some(image::ImageFormat::Png) {
            continue;
        }
        let Ok((w, h)) = reader.into_dimensions() else {
            continue;
        };
        if w > 0 && h > 0 && w <= 4096 && h <= 4096 {
            return Some(png);
        }
    }
    None
}
fn choose(s: &mut App, id: i64) {
    s.bot_ui.make.selected = Some(id);
    s.bot_ui.make.source_receipt = None;
    s.bot_ui.make.confirm = None;
    s.bot_ui.make.error = None;
    s.bot_ui.make.preview_png = record(s, id)
        .ok()
        .and_then(|r| preview_image(s, &r))
        .map(|png| (id, png));
    match record(s, id).and_then(|r| preview_text(s, &r)) {
        Ok(words) => s.bot_ui.make.preview = Some((id, words)),
        Err(e) => {
            s.bot_ui.make.preview = None;
            s.bot_ui.make.preview_png = None;
            show_error(s, e);
        }
    }
}
/// After an actual Notch completion only; exact durable id, never latest guess.
pub(super) fn root_fingerprint(s: &App) -> Option<[u8; 32]> {
    let root = root_name(s.store.root.as_deref()?).ok()?;
    Some(Sha256::digest(root.as_bytes()).into())
}
pub fn open_item(s: &mut App, id: i64, root: [u8; 32]) {
    if root_fingerprint(s) != Some(root) {
        return;
    }
    let Ok(item) = record(s, id) else {
        return;
    };
    bot_view::show_make(s);
    // Only a validated exact notification changes the gallery filter. A prior
    // incompatible filter must not hide the selected receipt or its preview.
    s.bot_ui.make.filter = Some(item.format);
    choose(s, id);
}
fn remove(s: &mut App, id: i64) {
    let Some((confirmed, key, root)) = s.bot_ui.make.confirm.clone() else {
        return;
    };
    if confirmed != id || root_fingerprint(s) != Some(root) {
        s.bot_ui.make.confirm = None;
        return;
    }
    if record(s, id).ok().is_none_or(|r| r.key != key) {
        s.bot_ui.make.confirm = None;
        return;
    }
    s.bot_ui.make.confirm = None;
    let result = (|| -> Result<(), String> {
        let item = record(s, id)?;
        // The explicit confirmation names the output only. Never delete an input
        // workbook or Canvas; Canvas removal keeps the actual editable object.
        if !matches!(item.location, Location::Canvas(_)) {
            let path = checked(s, &item)?;
            std::fs::remove_file(path).map_err(err)?;
        }
        s.store
            .write(|db| {
                let tx = db
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(err)?;
                let mut rows = records(&tx)?;
                let r = rows
                    .iter_mut()
                    .find(|r| r.id == id && r.removed_at.is_none() && r.key == item.key)
                    .ok_or("Make receipt changed.")?;
                r.removed_at = Some(vestra_core::now_unix());
                save_records(&tx, &rows)?;
                tx.commit().map_err(err)
            })
            .ok_or_else(|| {
                s.store
                    .error
                    .clone()
                    .unwrap_or_else(|| "Output removal not recorded.".into())
            })?;
        Ok(())
    })();
    if let Err(e) = result {
        show_error(s, e);
    } else {
        s.bot_ui.make.selected = None;
        s.bot_ui.make.preview = None;
        s.bot_ui.make.preview_png = None;
        s.bot_ui.make.source_receipt = None;
    }
}
fn export(s: &mut App, id: i64, tx: &mut Tx) {
    let Ok(r) = record(s, id) else {
        return;
    };
    let Ok(path) = checked(s, &r) else {
        show_error(s, "Output no longer matches the receipt.".into());
        return;
    };
    let name = r.name.clone();
    let ext = r.format.ext().unwrap_or("bin");
    let mut options = rune::FileDialogOptions::new()
        .add_to_recent(false)
        .filter("Output", &[ext]);
    options.file_name = Some(name);
    tx.save_file(options, move |s: &mut App, picked, _| {
        let target = match picked {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(e) => {
                show_error(s, e.to_string());
                return;
            }
        };
        let result = (|| -> Result<(), String> {
            let current = record(s, id)?;
            let (verified, bytes) = verified_bytes(s, &current)?;
            if current.key != r.key || verified != path {
                return Err("Output changed before export.".into());
            }
            let parent = target.parent().ok_or("Choose a file destination.")?;
            let mut file = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
            file.write_all(&bytes).map_err(err)?;
            file.as_file().sync_all().map_err(err)?;
            file.persist_noclobber(&target)
                .map_err(|e| e.error.to_string())?;
            Ok(())
        })();
        if let Err(e) = result {
            show_error(s, e);
        }
    });
}
/// Explicit local Markdown export from a committed answer. Unlike chat prose,
/// this host action writes a real file and a durable receipt. No provider call.
pub(super) fn markdown(s: &mut App, turn: usize) {
    let result = (|| -> Result<(i64, bool), String> {
        if s.chat.busy()
            || s.chat.history_locked
            || bot_do::proposal_waits(s, turn)
            || bot_do::document_waits(s, turn)
        {
            return Err("Finish the pending review before exporting.".into());
        }
        let chat = s
            .chat
            .current
            .ok_or("Save the source conversation first.")?;
        let bot = s.bot_ui.active;
        let key = assistant::bot_key(assistant::CHATS, bot);
        let raw = s
            .store
            .setting(&key)
            .ok_or("Source conversation was not saved.")?;
        let held: Value = serde_json::from_str(&raw).map_err(err)?;
        let actual = s
            .chat
            .thread
            .get(turn)
            .ok_or("Source turn is unavailable.")?;
        let saved = find_chat(&held, chat)
            .and_then(|v| v["turns"].get(turn))
            .ok_or("Source turn was not committed.")?;
        if actual.0
            || saved[0].as_bool() != Some(false)
            || saved[1].as_str() != Some(actual.1.as_str())
        {
            return Err("Source answer changed before export.".into());
        }
        let source =
            super::bot_documents::source(s, turn).ok_or("The exact answer is not available.")?;
        let digest = sha(source.as_bytes());
        if let Some(held) = list(s)?.into_iter().find(|r| {
            r.bot == bot
                && r.chat == Some(chat)
                && r.turn == Some(turn)
                && r.origin.is_chat()
                && r.format == Format::Markdown
                && r.source_sha256 == digest
        }) {
            if held.removed_at.is_some() {
                return Err(
                    "This Markdown export was removed; the original receipt remains.".into(),
                );
            }
            return Ok((held.id, false));
        }
        let root = s.store.root.clone().ok_or("Workspace unavailable.")?;
        let folder = root.canonicalize().map_err(err)?.join("Exports");
        let meta = std::fs::symlink_metadata(&folder).map_err(err)?;
        if linked(&meta) || !meta.is_dir() {
            return Err("Exports folder unavailable.".into());
        }
        let title = source
            .lines()
            .next()
            .unwrap_or("Report")
            .trim_start_matches('#')
            .trim();
        let stem = vestra_core::file_name(title);
        // A crash between publishing the explicit local file and committing its
        // gallery receipt must not create another copy on the same exact click.
        let suffix = sha(serde_json::to_vec(&(bot, chat, turn, &digest))
            .map_err(err)?
            .as_slice());
        let name = format!("{stem}--make-{}.md", &suffix[..16]);
        let path = folder.join(&name);
        if path.exists() {
            if sha(&file_bytes(&managed(&root, &name)?)?) != digest {
                return Err("The exact Markdown output name is occupied by changed bytes.".into());
            }
        } else {
            let mut file = tempfile::NamedTempFile::new_in(&folder).map_err(err)?;
            file.write_all(source.as_bytes()).map_err(err)?;
            file.as_file().sync_all().map_err(err)?;
            file.persist_noclobber(&path)
                .map_err(|e| e.error.to_string())?;
        }
        let root_label = root_name(&root)?;
        let bot_name = bot_view::name(s).to_owned();
        let new = New {
            format: Format::Markdown,
            name: name.clone(),
            source: "Chat answer".into(),
            source_sha256: digest.clone(),
            review_sha256: String::new(),
            changes: "Explicit Markdown export".into(),
            scope: bot_view::scope(s),
            destination: None,
            location: Location::Managed(name),
            output_sha256: digest,
            turn,
        };
        let id = s
            .store
            .write(|db| {
                let tx = db
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(err)?;
                let mut rows = records(&tx)?;
                let id = append(&mut rows, &root_label, bot, &bot_name, chat, new)?
                    .ok_or("Markdown output already recorded.")?;
                save_records(&tx, &rows)?;
                tx.commit().map_err(err)?;
                Ok(id)
            })
            .ok_or_else(|| {
                s.store
                    .error
                    .clone()
                    .unwrap_or("File saved, but Make receipt could not be committed.".into())
            })?;
        Ok((id, true))
    })();
    match result {
        Ok((id, new)) => {
            if new {
                super::notch_bot::made(s, id);
            }
            s.chat.said = Some(
                if new {
                    "Markdown saved in Make."
                } else {
                    "Markdown is already in Make."
                }
                .into(),
            );
        }
        Err(e) => s.chat.error = Some(e),
    }
}
pub(super) fn view(s: &App, k: &Kit) -> El {
    let mut body = col()
        .w_full()
        .max_w(900.)
        .gap(12.)
        .child(text("Make").font(face(24., 700.)).color(k.c.text_base))
        .child(
            text("Committed bot outputs • exact local copies and source receipts")
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap(),
        );
    let filter = s.bot_ui.make.filter.clone();
    let mut filters = row().gap(6.).flex_wrap();
    for f in [
        None,
        Some(Format::Pptx),
        Some(Format::Docx),
        Some(Format::Xlsx),
        Some(Format::Markdown),
        Some(Format::Canvas),
    ] {
        let label = f.as_ref().map_or("All", Format::name);
        let active = f == filter;
        filters = filters.child(
            btn(
                None,
                label,
                if active { Look::Outline } else { Look::Ghost },
                false,
                k,
            )
            .on_press(move |s: &mut App| {
                s.bot_ui.make.filter = f.clone();
                s.bot_ui.make.selected = None;
                s.bot_ui.make.preview = None;
                s.bot_ui.make.preview_png = None;
                s.bot_ui.make.source_receipt = None;
                s.bot_ui.make.confirm = None;
            }),
        );
    }
    body = body.child(filters);
    if let Some(e) = &s.bot_ui.make.error {
        body = body.child(text(e.clone()).color(k.c.danger.fg).wrap());
    }
    let rows = match list(s) {
        Ok(v) => v,
        Err(e) => return body.child(text(e).color(k.c.danger.fg).wrap()),
    };
    let mut shown: Vec<_> = rows
        .iter()
        .filter(|r| r.removed_at.is_none() && filter.as_ref().is_none_or(|f| f == &r.format))
        .collect();
    shown.sort_by_key(|r| std::cmp::Reverse((r.created_at, r.id)));
    if shown.is_empty() {
        body=body.child(text("No committed outputs yet. Approved workbook copies and saved documents appear here.").color(k.c.text_muted).wrap());
    }
    let workspace = root_fingerprint(s);
    for r in shown {
        let id = r.id;
        let selected = s.bot_ui.make.selected == Some(id);
        let label = format!(
            "{} • {} • {}",
            r.format.name(),
            r.bot_name,
            ui::day_of(r.created_at)
                .map(|d| d.to_string())
                .unwrap_or_default()
        );
        let mut card = col()
            .w_full()
            .gap(8.)
            .px(12.)
            .py(10.)
            .radius(8.)
            .border_sides([1., 1., 1., 1.], k.c.border_muted)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .child(
                        col()
                            .grow(1.)
                            .w(0.)
                            .gap(4.)
                            .child(
                                text(r.name.clone())
                                    .font(face(14., 650.))
                                    .color(k.c.text_base)
                                    .wrap(),
                            )
                            .child(text(label).font(face(12., 400.)).color(k.c.text_muted)),
                    )
                    .child(
                        btn(None, "Preview", Look::Outline, false, k)
                            .key(format!("make-preview-{id}"))
                            .on_press(move |s: &mut App| {
                                if root_fingerprint(s) == workspace {
                                    choose(s, id)
                                }
                            }),
                    ),
            )
            .child(
                text(format!(
                    "Origin: {} • {}",
                    if r.source.is_empty() {
                        "Chat"
                    } else {
                        &r.source
                    },
                    r.changes
                ))
                .font(face(12., 400.))
                .color(k.c.text_muted)
                .wrap(),
            );
        let (bot,chat,turn)=(r.bot,r.chat,r.turn);
        let workflow=!r.origin.is_chat();
        let mut actions=row().gap(6.).flex_wrap();
        actions=actions.child(btn(None,if workflow{"Source workflow"}else{"Source chat"},Look::Ghost,false,k)
            .key(format!("make-source-{id}")).on_press(move|s:&mut App|{
                if root_fingerprint(s)==workspace{
                    if workflow{show_workflow_source(s,id);}
                    else if let (Some(chat),Some(turn))=(chat,turn){open_chat(s,bot,chat,turn);}
                }
            })).child(
                btn(
                    None,
                    if r.format == Format::Pptx {
                        "Open in PowerPoint / default app"
                    } else {
                        "Open"
                    },
                    Look::Outline,
                    false,
                    k,
                )
                .key(format!("make-open-{id}"))
                .on_press(move |s: &mut App| {
                    if root_fingerprint(s) == workspace {
                        open(s, id, false)
                    }
                }),
            );
        if !matches!(&r.location, Location::Canvas(_)) {
            actions = actions
                .child(btn(None, "Open Folder", Look::Ghost, false, k).on_press(
                    move |s: &mut App| {
                        if root_fingerprint(s) == workspace {
                            open(s, id, true)
                        }
                    },
                ))
                .child(btn(None, "Export", Look::Ghost, false, k).on_press_tx(
                    move |s: &mut App, tx: &mut Tx| {
                        if root_fingerprint(s) == workspace {
                            export(s, id, tx)
                        }
                    },
                ));
        }
        let expected = r.key.clone();
        actions = actions.child(
            btn(
                None,
                if matches!(&r.location, Location::Canvas(_)) {
                    "Remove from Make"
                } else {
                    "Delete output"
                },
                Look::Ghost,
                false,
                k,
            )
            .key(format!("make-delete-{id}"))
            .on_press(move |s: &mut App| {
                if let Some(root) = workspace.filter(|v| root_fingerprint(s) == Some(*v)) {
                    if record(s, id).is_ok_and(|item| item.key == expected) {
                        s.bot_ui.make.confirm = Some((id, expected.clone(), root));
                    }
                }
            }),
        );
        card = card.child(actions);
        if s.bot_ui
            .make
            .confirm
            .as_ref()
            .is_some_and(|(held, key, root)| {
                *held == id && key == &r.key && Some(*root) == workspace
            })
        {
            card=card.child(text(if matches!(&r.location,Location::Canvas(_)){"Remove this gallery item? The actual Canvas stays."}else{if r.origin.is_chat(){"Delete this exact verified output file? The input source and chat receipt stay."}else{"Delete this exact verified output file? The workflow receipt stays."}}).color(k.c.danger.fg).wrap()).child(row().gap(6.).child(btn(None,"Confirm removal",Look::Danger,false,k).key(format!("make-confirm-{id}")).on_press(move|s:&mut App|remove(s,id))).child(btn(None,t("Cancel"),Look::Ghost,false,k).on_press(|s:&mut App|s.bot_ui.make.confirm=None)));
        }
        if selected {
            if let Some((held, png)) = &s.bot_ui.make.preview_png {
                if *held == id {
                    let image = super::notes_images::cache().load(png.clone());
                    card = card.child(
                        rune::el()
                            .key(format!("make-image-{id}"))
                            .role("image")
                            .w_full()
                            .max_w(640.)
                            .label("Image from verified output")
                            .pixels(image.pixels()),
                    );
                }
            }
            if let Some((held, words)) = &s.bot_ui.make.preview {
                if *held == id {
                    card = card.child(
                        text(words.clone())
                            .font(face(12., 400.))
                            .color(k.c.text_base)
                            .wrap(),
                    );
                }
            }
            let scope = r
                .scope
                .or(r.destination)
                .and_then(|id| s.store.project_name(Some(id)))
                .unwrap_or_else(|| "Workspace".into());
            let source=match &r.origin{Origin::Chat=>format!("bot #{} / chat #{} / turn {}",r.bot,r.chat.unwrap_or_default(),r.turn.unwrap_or_default()),
                Origin::Workflow{canvas,run,node,..}=>format!("bot #{} / Canvas #{} / workflow run #{} / node #{}",r.bot,canvas,run,node)};
            card=card.child(text(format!("Scope: {scope} • Source: {source}\nSource SHA256: {}\nReview SHA256: {}",if r.source_sha256.is_empty(){"n/a"}else{&r.source_sha256},if r.review_sha256.is_empty(){"direct local export"}else{&r.review_sha256})).font(face(11.,400.)).color(k.c.text_muted).wrap());
            if let Some((held,words))=&s.bot_ui.make.source_receipt{if *held==id{
                card=card.child(text(words.clone()).key(format!("make-workflow-source-detail-{id}")).font(face(12.,500.)).color(k.c.text_base).wrap());
            }}
            card = card.child(
                text(format!(
                    "Receipt #{} • {} • SHA256 {}",
                    r.id,
                    chrono::Local
                        .timestamp_opt(r.created_at, 0)
                        .single()
                        .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_default(),
                    r.output_sha256
                ))
                .font(face(11., 400.))
                .color(k.c.text_muted)
                .wrap(),
            );
        }
        body = body.child(card);
    }
    body
}
use chrono::TimeZone;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::assistant_attach;
    use crate::pages::migration_gate_tests::{ENV, fixture_workspace};
    use crate::pages::test_model::{open_with, receiver, settle, submit};
    #[test]
    fn approved_chart_outputs_cancel_scope_and_restart_are_real_make_records() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let root = fixture_workspace();
        let work = tempfile::tempdir().unwrap();
        let (base, inbox) = receiver();
        let mut s = open_with(&root, &base, "one");
        let source = work.path().join("sales.xlsx");
        let original = include_bytes!("fixtures/company_sales_30m_forecast.xlsx");
        std::fs::write(&source, original).unwrap();
        for (prompt, approve, expected) in [
            (
                "Buatkan presentasi PPTX forecast penjualan dari Excel ini",
                false,
                0,
            ),
            (
                "Buatkan presentasi PPTX forecast penjualan dari Excel ini",
                true,
                1,
            ),
            (
                "Buatkan laporan DOCX forecast penjualan dan grafik dari Excel ini",
                true,
                2,
            ),
        ] {
            s.chat.docs = vec![assistant_attach::read(&source).unwrap()];
            submit(&mut s, prompt);
            settle(&mut s, |a| !a.chat.busy());
            assert!(inbox.try_recv().is_err());
            let turn = s.chat.thread.len() - 1;
            assert!(bot_do::proposal_waits(&s, turn));
            let kind = s
                .chat
                .deeds
                .iter()
                .find(|d| d.turn == turn)
                .unwrap()
                .kind
                .clone();
            let (chat, bot) = (s.chat.current, s.bot_ui.active);
            bot_do::proposal_decision(&mut s, turn, 0, chat, bot, &kind, approve);
            let rows = list(&s).unwrap();
            assert_eq!(rows.len(), expected, "{:?}", s.bot_ui.make.error);
            if approve {
                let r = rows.last().unwrap();
                assert_eq!(r.source_sha256, sha(original));
                assert_eq!(r.turn, Some(turn));
                assert_eq!(r.chat, chat);
                assert_eq!(r.bot, bot);
                assert!(checked(&s, r).unwrap().is_file());
                assert!(digest(&r.output_sha256));
                assert!(digest(&r.review_sha256));
            }
            assistant::save_chats(&mut s);
            assistant::load_chats(&mut s);
            assert_eq!(list(&s).unwrap(), rows);
            assert_eq!(std::fs::read(&source).unwrap(), original);
        }
        let rows = list(&s).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.format).collect::<Vec<_>>(),
            [Format::Pptx, Format::Docx]
        );
        assert!(preview_text(&s, &rows[0]).unwrap().contains("slides"));
        assert!(preview_text(&s, &rows[1]).unwrap().len() > 20);
        // The real user may leave Make on XLSX before another bot finishes PPTX.
        // The exact notification must not hide that committed target under a stale filter.
        s.bot_ui.make.filter = Some(Format::Xlsx);
        let root = root_fingerprint(&s).unwrap();
        let chat = s.chat.current;
        let active = s.bot_ui.active;
        s.chat.prompt = rune::TextEdit::new("Unsent exact output draft");
        s.chat.docs = vec![assistant_attach::read(&source).unwrap()];
        let draft = s.chat.docs[0].text.clone();
        let mut wrong_root = root;
        wrong_root[0] ^= 1;
        open_item(&mut s, rows[0].id, wrong_root);
        assert_eq!(s.bot_ui.make.filter, Some(Format::Xlsx));
        assert!(
            s.bot_ui.make.selected.is_none(),
            "stale root does not select or change filter"
        );
        assert_eq!(s.chat.current,chat);
        assert!(bot_view::chatting(&s));
        // Inspect the retained exact preview independently of Notch routing.
        // Exercise tampering through Notch below; never launch an OS app in CI.
        s.bot_ui.make.filter = Some(Format::Pptx);
        choose(&mut s, rows[0].id);
        assert_eq!(s.bot_ui.make.selected, Some(rows[0].id));
        assert_eq!(
            s.bot_ui.make.filter,
            Some(Format::Pptx),
            "exact committed PPTX must be visible despite the previous XLSX filter"
        );
        assert!(
            s.bot_ui
                .make
                .preview
                .as_ref()
                .is_some_and(|(id, text)| *id == rows[0].id && text.contains("slides"))
        );
        assert_eq!(s.bot_ui.active,active);
        assert_eq!(s.chat.current,chat);
        assert_eq!(s.chat.prompt.text,"Unsent exact output draft");
        assert_eq!(s.chat.docs[0].text,draft);
        let exact_file = checked(&s, &rows[0]).unwrap();
        let original_bytes = std::fs::read(&exact_file).unwrap();
        std::fs::write(&exact_file, b"tampered old exact receipt").unwrap();
        s.bot_ui.make = Default::default();
        open_item(&mut s, rows[0].id, root);
        assert!(bot_view::chatting(&s), "tampered Notch file may not open a Make page");
        assert!(s.bot_ui.make.selected.is_none());
        assert!(checked(&s, &rows[0]).is_err());
        std::fs::write(&exact_file, original_bytes).unwrap();
        assert!(checked(&s, &rows[0]).is_ok());
        let mut rt=rune::Runtime::new(s,crate::view,(1000.,680.),rune::Env::new(true,1.0));
        for _ in 0..24 { rt.frame(1./60.); }
        assert!(rt.find("bot-context-close").is_none());
        assert!(rt.find("chat-input").is_some());
        assert_eq!(rt.state.bot_ui.active,active);
        assert_eq!(rt.state.chat.current,chat);
        assert_eq!(rt.state.chat.prompt.text,"Unsent exact output draft");
        assert_eq!(rt.state.chat.docs[0].text,draft);
    }

    #[test]
    fn actual_word_markdown_canvas_receipts_and_confirmed_removal_keep_history() {
        let root = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(root.path());
        bot_view::load(&mut s);
        s.chat.thread = vec![
            (true, "Write a report".into()),
            (
                false,
                "# Synthetic report\n\nOnly supplied local test evidence.".into(),
            ),
        ];
        assistant::save_chats(&mut s);
        assert!(super::super::bot_documents::deliver(&mut s, 1));
        assistant::save_chats(&mut s);
        markdown(&mut s, 1);
        markdown(&mut s, 1);
        let rows = list(&s).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.format).collect::<Vec<_>>(),
            [Format::Docx, Format::Markdown]
        );
        assert!(
            preview_text(&s, &rows[1])
                .unwrap()
                .contains("Synthetic report")
        );
        s.chat.thread.push((true, "Make a flow".into()));
        s.chat.thread.push((
            false,
            "# Flow\n\n```mermaid\nflowchart TD\n A[Start] --> B[End]\n```".into(),
        ));
        assistant::save_chats(&mut s);
        super::super::flow_canvas::press(&mut s, 3, 0);
        super::super::flow_canvas::press(&mut s, 3, 0);
        let rows = list(&s).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].format, Format::Canvas);
        assert!(
            preview_text(&s, &rows[2])
                .unwrap()
                .contains("editable items")
        );
        let item = rows[1].clone();
        let path = checked(&s, &item).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        remove(&mut s, item.id);
        assert!(path.is_file(), "no removal without a confirmation");
        std::fs::write(&path, b"changed outside app").unwrap();
        s.bot_ui.make.confirm = Some((item.id, item.key.clone(), root_fingerprint(&s).unwrap()));
        remove(&mut s, item.id);
        assert!(path.is_file(), "changed output must not be deleted");
        std::fs::write(&path, &bytes).unwrap();
        s.bot_ui.make.confirm = Some((item.id, item.key.clone(), root_fingerprint(&s).unwrap()));
        remove(&mut s, item.id);
        assert!(!path.exists());
        let tombstone = list(&s).unwrap();
        assert_eq!(tombstone.len(), 3);
        assert!(tombstone[1].removed_at.is_some());
        assistant::save_chats(&mut s);
        assistant::load_chats(&mut s);
        assert_eq!(list(&s).unwrap(), tombstone);
        assert!(s.chat.thread[1].1.contains("Synthetic report"));
        markdown(&mut s, 1);
        assert_eq!(
            list(&s).unwrap(),
            tombstone,
            "removed receipt cannot silently regenerate"
        );
    }

    #[test]
    fn exact_notch_canvas_opens_canvas_without_bot_make_mode() {
        let root = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(root.path());
        bot_view::load(&mut s);
        bot_view::enter(&mut s, true);
        s.chat.thread = vec![
            (true, "Make a synthetic flow".into()),
            (false, "# Flow\n\n```mermaid\nflowchart TD\n A[Start] --> B[End]\n```".into()),
        ];
        assistant::save_chats(&mut s);
        super::super::flow_canvas::press(&mut s, 1, 0);
        let rows = list(&s).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].format, Format::Canvas);
        bot_view::enter(&mut s, true);
        let prefix = s.chat.thread.clone();
        let root = root_fingerprint(&s).unwrap();
        let mut wrong_root = root;
        wrong_root[0] ^= 1;
        open_item(&mut s, rows[0].id, wrong_root);
        assert_eq!(s.page, crate::Page::Assistant);
        assert!(bot_view::chatting(&s));
        open_item(&mut s, rows[0].id, root);
        assert_eq!(s.page, crate::Page::Canvas, "exact explicit Notch Canvas click must open Canvas itself, never a Bot Make page");
        assert!(s.bot_ui.make.selected.is_none());
        assert_eq!(s.chat.thread, prefix);
        assert_eq!(list(&s).unwrap(), rows);
    }

    #[test]
    fn restored_external_item_is_history_only_and_no_source_is_reopened() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let root = fixture_workspace();
        let work = tempfile::tempdir().unwrap();
        let (base, inbox) = receiver();
        let mut s = open_with(&root, &base, "one");
        let source = work.path().join("journal.xlsx");
        let original = include_bytes!("fixtures/finance_jurnal_kas_error.xlsx");
        std::fs::write(&source, original).unwrap();
        s.chat.docs = vec![assistant_attach::read(&source).unwrap()];
        submit(&mut s, "benerin file excel ini");
        settle(&mut s, |a| !a.chat.busy());
        assert!(inbox.try_recv().is_err());
        let turn = s.chat.thread.len() - 1;
        let kind = s
            .chat
            .deeds
            .iter()
            .find(|d| d.turn == turn)
            .unwrap()
            .kind
            .clone();
        let (chat, bot) = (s.chat.current, s.bot_ui.active);
        bot_do::proposal_decision(&mut s, turn, 0, chat, bot, &kind, true);
        let rows = list(&s).unwrap();
        assert_eq!(rows.len(), 1);
        let output = checked(&s, &rows[0]).unwrap();
        let before = std::fs::read(&output).unwrap();
        let workspace = s.store.root.clone().unwrap();
        vestra_core::backup_workspace_now(&workspace).unwrap();
        // Exercise the actual Settings restore action, including the existing
        // managed-skill/authority fork recovery; merely calling core restore
        // correctly leaves the workspace fail-closed behind a pending marker.
        s.page = crate::Page::Settings;
        super::super::settings::load_settings(&mut s);
        super::super::settings::select_settings(&mut s, 5);
        super::super::settings_backup::refresh(&mut s);
        assert!(!s.set.safety.points.is_empty());
        s.set.advanced = true;
        let mut rt = rune::Runtime::new(s, crate::view, (1560., 2600.), rune::Env::new(true, 1.));
        for _ in 0..6 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("set-point-restore-0").is_some());
        rt.click("set-point-restore-0");
        for _ in 0..6 {
            rt.frame(1. / 60.);
        }
        let restored: Vec<_> = std::fs::read_dir(&workspace)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|v| v.to_str())
                        .is_some_and(|v| v.starts_with("Restored-"))
            })
            .collect();
        assert_eq!(restored.len(), 1, "{:?}", rt.state.store.error);
        let mut fork = crate::test_app(&restored[0]);
        bot_view::load(&mut fork);
        assert_eq!(list(&fork).unwrap(), rows);
        assert!(
            checked(&fork, &rows[0]).is_err(),
            "external path cannot be re-opened from a restored DB"
        );
        open_item(&mut fork, rows[0].id, root_fingerprint(&rt.state).unwrap());
        assert!(
            fork.bot_ui.make.selected.is_none(),
            "old Notch mark cannot open another root"
        );
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert_eq!(std::fs::read(&output).unwrap(), before);
    }
}
