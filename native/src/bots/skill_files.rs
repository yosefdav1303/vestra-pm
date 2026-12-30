//! SKILL.md files a bot keeps in its own folder of the workspace (#304, PR-a):
//! `<workspace>/bots/<bot>/skills/<folder>/SKILL.md`. They are read again on every message, so an
//! edit on disk counts at once. A skill is read as instructions only; nothing in its folder runs.

use std::path::{Path, PathBuf};

/// Letters of the companion files that go along when their skill is called.
const COMPANION: usize = 8_000;
/// Letters of one SKILL.md that are read.
const MOST: usize = 20_000;
/// Permissions a skill may ask for that still wait for the user's Accept (PR-b).
const SENSITIVE: [&str; 9] = ["send", "message", "email", "command", "shell", "exec", "run", "delete", "write"];

#[derive(Clone, Debug, PartialEq)]
pub struct FileSkill {
    /// The slash name: the folder name, lower case.
    pub id: String,
    pub name: String,
    pub description: String,
    pub body: String,
    /// From the `permissions` field, lower case.
    pub permissions: Vec<String>,
    /// Version metadata, kept for later; nothing reads it yet.
    pub version: Option<String>,
    folder: PathBuf,
}

/// The frontmatter block and the text after it. `Err` when a block opens and never closes.
pub fn split_front(raw: &str) -> Result<(&str, &str), String> {
    let raw = raw.trim_start_matches('\u{feff}');
    let Some(rest) = raw.strip_prefix("---\n") else {
        return Ok(("", raw));
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Ok((&rest[..at], &rest[at + line.len()..]));
        }
        at += line.len();
    }
    if rest.trim_end().ends_with("\n---") || rest.trim_end() == "---" {
        let end = rest.trim_end().len() - 3;
        return Ok((&rest[..end], ""));
    }
    Err("The frontmatter is not closed with ---".to_owned())
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    let quoted = (value.starts_with('"') && value.ends_with('"') && value.len() >= 2)
        || (value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2);
    if quoted { value[1..value.len() - 1].to_owned() } else { value.to_owned() }
}

/// One frontmatter value: one line, quoted, or a `|` / `>` block on the lines below.
fn front_value(front: &str, key: &str) -> Option<String> {
    let lines: Vec<&str> = front.lines().collect();
    let at = lines.iter().position(|line| {
        line.strip_prefix(key).is_some_and(|rest| rest.starts_with(':'))
    })?;
    let value = lines[at][key.len() + 1..].trim();
    if !matches!(value, "|" | "|-" | "|+" | ">" | ">-" | ">+") {
        return Some(unquote(value));
    }
    let block: Vec<&str> = lines[at + 1..]
        .iter()
        .take_while(|line| line.trim().is_empty() || line.starts_with(' ') || line.starts_with('\t'))
        .map(|line| line.trim())
        .collect();
    let joined = if value.starts_with('|') { block.join("\n") } else { block.join(" ") };
    Some(joined.trim().to_owned())
}

/// The `permissions` list: `[a, b]`, `- a` lines, or one word.
fn permissions(front: &str) -> Vec<String> {
    let lines: Vec<&str> = front.lines().collect();
    let Some(at) = lines.iter().position(|line| line.starts_with("permissions:")) else {
        return Vec::new();
    };
    let inline = lines[at]["permissions:".len()..].trim().trim_matches(['[', ']']).to_owned();
    let mut found: Vec<String> = inline.split(',').map(unquote).filter(|p| !p.is_empty()).collect();
    for line in lines[at + 1..].iter().take_while(|line| line.trim_start().starts_with('-')) {
        found.push(unquote(line.trim_start().trim_start_matches('-')));
    }
    found.into_iter().map(|p| p.to_lowercase()).collect()
}

/// Structure check, in one place so the review in PR-b can reuse it.
pub fn validate(raw: &str, folder: &str) -> Result<FileSkill, String> {
    let raw = raw.replace("\r\n", "\n");
    let (front, body) = split_front(&raw)?;
    if front.is_empty() {
        return Err("The skill has no frontmatter with a name".to_owned());
    }
    let name = front_value(front, "name").filter(|name| !name.is_empty());
    let Some(name) = name else {
        return Err("The skill has no name".to_owned());
    };
    if name.starts_with('[') || name.starts_with('{') {
        return Err("The name is not plain text".to_owned());
    }
    let body: String = body.trim().chars().take(MOST).collect();
    if body.is_empty() {
        return Err("The skill is empty".to_owned());
    }
    Ok(FileSkill {
        id: folder.to_lowercase(),
        name,
        description: front_value(front, "description").unwrap_or_default(),
        body,
        permissions: permissions(front),
        version: front_value(front, "version").filter(|v| !v.is_empty()),
        folder: PathBuf::new(),
    })
}

/// Whether a skill asks for sending messages, running commands or deleting files.
pub fn sensitive(skill: &FileSkill) -> bool {
    skill.permissions.iter().any(|permission| {
        permission
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| SENSITIVE.contains(&word))
    })
}

/// Whether the loader hands this skill to the bot. For now every valid skill is active, except
/// one that asks for sensitive permissions, which waits for PR-b.
pub fn active(skill: &FileSkill) -> bool {
    !sensitive(skill)
}

const LINKED: &str = "Linked skill paths are not allowed";
const BAD_PATH: &str = "The skill path could not be verified";

fn linked(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() { return true; }
    // Directory junctions and other reparse points are not reliably called symlinks.
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 { return true; }
    }
    false
}

fn same_path(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    { a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()) }
    #[cfg(not(windows))]
    { a == b }
}

/// An immediate, regular canonical child of a previously verified parent.
/// No file content is opened while checking a path.
fn child(parent: &Path, name: &std::ffi::OsStr, directory: bool) -> Result<Option<PathBuf>, String> {
    let path = parent.join(name);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(BAD_PATH.into()),
    };
    if linked(&meta) { return Err(LINKED.into()); }
    if (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(BAD_PATH.into());
    }
    let resolved = path.canonicalize().map_err(|_| BAD_PATH.to_owned())?;
    // The selected name and its parent must both remain exactly where expected, so a
    // junction cannot alias another bot even when both are under the same workspace.
    if !same_path(&resolved, &path)
        || !resolved.parent().is_some_and(|actual| same_path(actual, parent))
    {
        return Err(LINKED.into());
    }
    Ok(Some(resolved))
}

/// Reserve old numeric owner directories without opening any of their contents. This also
/// covers orphaned directories left by versions that recycled the highest deleted bot ID.
pub fn reserved_bot_floor(root: &Path) -> Result<i64, String> {
    let root = root.canonicalize().map_err(|_| BAD_PATH.to_owned())?;
    let Some(bots) = child(&root, std::ffi::OsStr::new("bots"), true)? else { return Ok(0) };
    let entries = std::fs::read_dir(&bots).map_err(|_| BAD_PATH.to_owned())?;
    let mut high = 0;
    for entry in entries {
        let entry = entry.map_err(|_| BAD_PATH.to_owned())?;
        if let Some(id) = entry.file_name().to_str().and_then(|name| name.parse::<i64>().ok()) {
            high = high.max(id);
        }
    }
    Ok(high)
}

fn skills_dir(root: &Path, bot: i64) -> Result<Option<PathBuf>, String> {
    // The chosen workspace itself may have been selected through a system alias; all
    // descendants must be real, immediate children of its canonical root.
    let mut parent = root.canonicalize().map_err(|_| BAD_PATH.to_owned())?;
    for name in ["bots".to_owned(), bot.to_string(), "skills".to_owned()] {
        let Some(next) = child(&parent, std::ffi::OsStr::new(&name), true)? else { return Ok(None) };
        parent = next;
    }
    Ok(Some(parent))
}

fn read_regular(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Do not follow a reparse point swapped in as the final component.
        options.custom_flags(0x00200000);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|_| BAD_PATH.to_owned())?;
    let meta = file.metadata().map_err(|_| BAD_PATH.to_owned())?;
    if linked(&meta) || !meta.is_file() { return Err(LINKED.into()); }
    // Bound the local read before decoding, including for companion text.
    const LIMIT: u64 = 1024 * 1024;
    if meta.len() > LIMIT { return Err("The skill file is too large".into()); }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).map_err(|_| "The skill file could not be read".to_owned())?;
    if bytes.len() as u64 > LIMIT { return Err("The skill file is too large".into()); }
    String::from_utf8(bytes).map_err(|_| "The skill file could not be read".into())
}


const MANAGED_PREFIX: &str = "vestra-managed-";
fn managed_name(id: i64) -> Result<String, String> {
    if id <= 0 { return Err(BAD_PATH.into()) }
    Ok(format!("{MANAGED_PREFIX}{id}"))
}
fn create_child(parent: &Path, name: &std::ffi::OsStr) -> Result<PathBuf, String> {
    if let Some(path) = child(parent, name, true)? { return Ok(path) }
    let path = parent.join(name);
    match std::fs::create_dir(&path) {
        Ok(()) => {},
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {},
        Err(_) => return Err(BAD_PATH.into()),
    }
    child(parent,name,true)?.ok_or_else(|| BAD_PATH.to_owned())
}
fn ensure_managed(root: &Path, bot: i64, id: i64) -> Result<PathBuf, String> {
    let mut dir = root.canonicalize().map_err(|_| BAD_PATH.to_owned())?;
    for name in ["bots".to_owned(), bot.to_string(), "skills".to_owned(), managed_name(id)?] {
        dir = create_child(&dir, std::ffi::OsStr::new(&name))?;
    }
    Ok(dir)
}
/// The exact canonical file bytes of a managed version, without normalizing or following links.
pub fn read_managed(root: &Path, bot: i64, id: i64) -> Result<Option<String>, String> {
    let Some(parent)=skills_dir(root,bot)? else { return Ok(None) };
    let name=managed_name(id)?;
    let Some(dir)=child(&parent,std::ffi::OsStr::new(&name),true)? else { return Ok(None) };
    let Some(file)=child(&dir,std::ffi::OsStr::new("SKILL.md"),false)? else { return Ok(None) };
    read_regular(&file).map(Some)
}
pub fn digest(raw: &str) -> String {
    use sha2::{Digest,Sha256};
    format!("{:x}",Sha256::digest(raw.as_bytes()))
}
/// Managed metadata is a deliberately small, unambiguous YAML subset. Unknown/duplicate
/// fields and permission declarations are not silently ignored by the publication gate.
fn validate_managed(raw:&str,folder:&str)->Result<FileSkill,String> {
    validate_managed_for(raw,folder,None)
}
fn validate_managed_for(raw:&str,folder:&str,approved:Option<super::skill_permission::Permission>)->Result<FileSkill,String>{
    const PERMISSION:&str="This skill edit needs permission review before it can be used.";
    if raw.chars().count()>MOST || mask(raw)!=raw {return Err(PERMISSION.into())}
    let normalized=raw.replace("\r\n","\n");
    let (front,_)=split_front(&normalized)?;
    let mut seen=std::collections::BTreeSet::new();
    let scalar=|value:&str|->Result<String,String>{
        let value=value.trim();
        if value.starts_with('"') {
            return serde_json::from_str::<String>(value).map_err(|_|BAD_PATH.to_owned())
        }
        if value.starts_with('\'') {
            return value.strip_prefix('\'').and_then(|s|s.strip_suffix('\'')).filter(|s|!s.contains('\'')).map(str::to_owned).ok_or_else(||BAD_PATH.to_owned())
        }
        if value.contains(": ")||value.contains('#')||value.starts_with(['[','{','|','>','!','&','*']){return Err(BAD_PATH.into())}
        Ok(value.to_owned())
    };
    let mut name=None;
    let mut description=String::new();
    for line in front.lines().filter(|line|!line.trim().is_empty()){
        let (key,value)=line.split_once(':').ok_or_else(||BAD_PATH.to_owned())?;
        if !seen.insert(key) {return Err(BAD_PATH.into())}
        match key {
            "name"=>name=Some(scalar(value)?),
            "description"=>description=scalar(value)?,
            "version"=>if scalar(value)?.parse::<i64>().ok().filter(|n|*n>0).is_none(){return Err(BAD_PATH.into())},
            "permissions"=>{let expected=approved.map(|p|format!("[{}]",p.word())).unwrap_or_else(||"[]".to_owned());if value.trim()!=expected{return Err(PERMISSION.into())}},
            _=>return Err(BAD_PATH.into()),
        }
    }
    let mut file=validate(raw,folder)?;
    file.name=name.filter(|s|!s.trim().is_empty()).ok_or_else(||BAD_PATH.to_owned())?;
    file.description=description;
    let expected:Vec<String>=approved.into_iter().map(|p|p.word().to_owned()).collect();
    if file.permissions!=expected{return Err(PERMISSION.into())}
    Ok(file)
}

/// Only an exact metadata substitution on an already valid approved raw can be proposed.
/// Any changed body/other metadata or multiple/unknown declaration is outside this gate.
pub(super) fn permission_change(prior:&str,raw:&str)->Option<super::skill_permission::Permission>{
    validate_managed(prior,"managed").ok()?;
    if prior.matches("permissions: []").count()!=1{return None}
    use super::skill_permission::Permission;
    [Permission::Send,Permission::Command,Permission::Delete].into_iter().find(|p|{
        prior.replacen("permissions: []",&format!("permissions: [{}]",p.word()),1)==raw
            && validate_managed_for(raw,"managed",Some(*p)).is_ok()
    })
}
pub(super) fn validate_approved_raw(raw:&str,permission:Option<super::skill_permission::Permission>)->Result<(),String>{
    validate_managed_for(raw,"managed",permission).map(|_|())
}

/// Replaces only the exact version the journal expects. A new file is no-clobber. The temp
/// file is written and synced on the same volume before atomic persistence.
pub fn publish_managed(root:&Path,bot:i64,id:i64,old:Option<&str>,raw:&str)->Result<(),String>{
    publish_managed_for(root,bot,id,old,raw,None)
}
pub(super) fn publish_sensitive_managed(root:&Path,bot:i64,id:i64,old:Option<&str>,raw:&str,permission:super::skill_permission::Permission)->Result<(),String>{
    publish_managed_for(root,bot,id,old,raw,Some(permission))
}
/// Reconstruct only an already committed exact active version in a verified fresh-root
/// recovery. Never treat a declaration as an action grant or import arbitrary raw text.
pub fn restore_approved_managed_file(db:&rusqlite::Connection,root:&Path,bot:i64,id:i64,version:i64,raw:&str,expected:&str)->Result<bool,String>{
    use rusqlite::{OptionalExtension,params};
    const INVALID:&str="Managed skill backup metadata could not be verified.";
    // The marker is written before the copied database and removed only after the new
    // root has been disarmed. This helper must never modify an ordinary live workspace.
    let marked=std::fs::symlink_metadata(root.join(".vestra").join("skill-fork.pending")).map_err(|_|INVALID.to_owned())?;
    if linked(&marked)||!marked.is_file(){return Err(INVALID.into())}
    if digest(raw)!=expected{return Err(INVALID.into())}
    let exact:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_file_heads h JOIN bot_skills s ON s.id=h.skill AND s.bot=h.bot JOIN bots b ON b.id=s.bot JOIN bot_skill_versions v ON v.skill=s.id AND v.version=s.active JOIN bot_skill_file_versions f ON f.skill=s.id AND f.version=s.active WHERE h.bot=?1 AND h.skill=?2 AND s.active=?3 AND v.approved=1 AND h.current_digest=?4 AND f.digest=?4 AND f.raw=?5)",params![bot,id,version,expected,raw],|r|r.get(0)).map_err(|_|INVALID.to_owned())?;
    if !exact{return Err(INVALID.into())}
    let permission=if validate_approved_raw(raw,None).is_ok(){None}else{
        let p=super::skill_permission::accepted(db,bot,id,version,expected)?.ok_or(INVALID)?;
        // The consumed receipt must still tie the exact one-token change to the original
        // approved base. Missing/damaged prior data never upgrades to a grant.
        let prior:Option<(String,String,String,String)>=db.query_row("SELECT old.raw,old.digest,oldv.body,newv.body FROM bot_skill_permission_versions pv JOIN bot_skill_permission_candidates c ON c.id=pv.candidate AND c.bot=?1 AND c.skill=pv.skill AND c.state='consumed' AND c.digest=pv.digest AND c.permission=pv.permission JOIN bot_skill_file_versions old ON old.skill=pv.skill AND old.version=c.base AND old.digest=c.base_digest JOIN bot_skill_versions oldv ON oldv.skill=old.skill AND oldv.version=old.version AND oldv.approved=1 JOIN bot_skill_versions newv ON newv.skill=pv.skill AND newv.version=pv.version AND newv.approved=1 WHERE pv.skill=?2 AND pv.version=?3 AND pv.digest=?4 AND c.base<pv.version",params![bot,id,version,expected],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(|_|INVALID.to_owned())?;
        let (old,old_digest,old_body,new_body)=prior.ok_or(INVALID)?;
        if digest(&old)!=old_digest||old_body!=new_body||permission_change(&old,raw)!=Some(p){return Err(INVALID.into())}
        Some(p)
    };
    validate_approved_raw(raw,permission)?;
    match read_managed(root,bot,id)?{
        Some(existing) if existing==raw&&digest(&existing)==expected=>Ok(false),
        Some(_)=>Err(INVALID.into()),
        None=>{publish_managed_for(root,bot,id,None,raw,permission)?;Ok(true)}
    }
}

fn publish_managed_for(root:&Path,bot:i64,id:i64,old:Option<&str>,raw:&str,permission:Option<super::skill_permission::Permission>)->Result<(),String>{
    use std::io::Write;
    const CHANGED: &str = "The skill file changed before it could be saved.";
    let name=managed_name(id)?;
    validate_managed_for(raw,&name,permission)?;
    let before=read_managed(root,bot,id)?;
    if before.as_deref().map(digest).as_deref()!=old { return Err(CHANGED.into()) }
    let dir=ensure_managed(root,bot,id)?;
    let target=dir.join("SKILL.md");
    let mut temp=tempfile::NamedTempFile::new_in(&dir).map_err(|_|BAD_PATH.to_owned())?;
    temp.write_all(raw.as_bytes()).map_err(|_|BAD_PATH.to_owned())?;
    temp.as_file().sync_all().map_err(|_|BAD_PATH.to_owned())?;
    // Recheck immediately before persistence; an unexpected edit is never overwritten.
    if read_managed(root,bot,id)?.as_deref().map(digest).as_deref()!=old { return Err(CHANGED.into()) }
    if old.is_some() {
        temp.persist(&target).map_err(|_|BAD_PATH.to_owned())?;
    } else {
        temp.persist_noclobber(&target).map_err(|_|CHANGED.to_owned())?;
    }
    #[cfg(unix)]
    std::fs::File::open(&dir).and_then(|f|f.sync_all()).map_err(|_|BAD_PATH.to_owned())?;
    let actual=read_managed(root,bot,id)?.ok_or_else(||BAD_PATH.to_owned())?;
    if digest(&actual)!=digest(raw) { return Err(CHANGED.into()) }
    Ok(())
}
/// Render a deterministic plain YAML frontmatter and readable Markdown from the exact
/// user-approved/independently reviewed procedure. JSON strings are also valid YAML scalars.
pub fn render_managed(body: &super::skills::Procedure, version: i64) -> Result<String, String> {
    let scalar=|s:&str|serde_json::to_string(s).map_err(|e|e.to_string());
    let mut raw=format!("---\nname: {}\ndescription: {}\nversion: {version}\npermissions: []\n---\n",scalar(&body.name)?,scalar(&body.purpose)?);
    for (part,lines) in [("Applies when",&body.triggers),("Steps",&body.steps),("Limits",&body.limits),("Stop and ask",&body.stops)] {
        if !lines.is_empty() {
            raw.push_str(&format!("\n## {part}\n"));
            for line in lines { raw.push_str("- ");raw.push_str(line);raw.push('\n'); }
        }
    }
    validate_managed(&raw,"managed")?;
    Ok(raw)
}

/// A verified managed folder for an explicit Open in Explorer action.
pub fn managed_folder(root:&Path,bot:i64,id:i64)->Result<Option<PathBuf>,String> {
    let Some(parent)=skills_dir(root,bot)? else { return Ok(None) };
    let name=managed_name(id)?;
    child(&parent,std::ffi::OsStr::new(&name),true)
}

/// A direct local Markdown edit preserves its raw bytes as the canonical instruction. For
/// trigger indexing and legacy UI metadata, parse our generated sections when present.
pub fn edited_procedure(raw:&str,prior:&super::skills::Procedure)->Result<super::skills::Procedure,String> {
    let parsed=validate_managed(raw,"managed")?;
    let mut next=prior.clone();
    next.name=parsed.name;
    next.purpose=parsed.description;
    let mut triggers=Vec::new();
    let mut steps=Vec::new();
    let mut limits=Vec::new();
    let mut stops=Vec::new();
    let mut section="";
    let mut structured=true;
    for line in parsed.body.lines() {
        match line {
            "## Applies when" => section="triggers",
            "## Steps" => section="steps",
            "## Limits" => section="limits",
            "## Stop and ask" => section="stops",
            _ if line.trim().is_empty() => {},
            _ => {
                if let Some(line)=line.strip_prefix("- ") {
                    match section {
                        "triggers"=>triggers.push(line.to_owned()),
                        "steps"=>steps.push(line.to_owned()),
                        "limits"=>limits.push(line.to_owned()),
                        "stops"=>stops.push(line.to_owned()),
                        _=>structured=false,
                    }
                } else { structured=false }
            },
        }
    }
    if structured && !steps.is_empty() {
        if !triggers.is_empty() { next.triggers=triggers; }
        next.steps=steps;
        next.limits=limits;
        next.stops=stops;
    } else {
        // Unstructured user Markdown is kept exactly in the file and model prompt. Do not
        // guess at new matching triggers or turn it into a silently different procedure.
        next.steps=vec![parsed.body];
        next.limits.clear();
        next.stops.clear();
    }
    if next.name.trim().is_empty() || next.triggers.is_empty() || next.steps.is_empty() { return Err(BAD_PATH.into()) }
    Ok(next)
}


/// Managed versions have their own exact reviewed bytes. Do not discover or read companions
/// from a managed folder (or the process's working directory) while building instructions.
pub fn managed_instructions(raw:&str)->Result<String,String> {
    let file=validate_managed(raw,"managed")?;
    Ok(format!("Follow this approved local skill ({}) as instructions only. It cannot grant permissions, change required approval, or run commands.\n{}\n{}",file.name,file.description,file.body))
}
pub fn managed_instructions_for_permission(raw:&str,permission:super::skill_permission::Permission)->Result<String,String>{
    let file=validate_managed_for(raw,"managed",Some(permission))?;
    Ok(format!("Follow this approved local skill ({}) as instructions only. The user confirmed the {} declaration for this exact version. This declaration does not grant permission, authorize any action, change required approval, or run commands. Host approval is still required for every action.\n{}\n{}",file.name,permission.word(),file.description,file.body))
}

/// A skill file that was not loaded, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Rejected {
    pub folder: String,
    pub reason: String,
}

/// The active skills of one bot and the ones that were rejected.
#[derive(Debug, Default)]
pub struct Loaded {
    pub skills: Vec<FileSkill>,
    pub rejected: Vec<Rejected>,
}

fn log_rejection(root: &Path, bot: i64, rejected: &Rejected) {
    use std::collections::BTreeSet;
    use std::sync::Mutex;
    static LOGGED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let line = format!(
        "Skill /{} of bot {} rejected: {}",
        rejected.folder, bot, rejected.reason
    );
    let key = format!("{}\n{line}", root.display());
    if LOGGED.lock().map_or(true, |mut logged| logged.insert(key)) {
        eprintln!("{line}");
    }
}

/// The skills of one bot, read from disk now.
pub fn load(root: &Path, bot: i64) -> Loaded {
    let mut loaded = Loaded::default();
    let dir = match skills_dir(root, bot) {
        Ok(Some(dir)) => dir,
        Ok(None) => return loaded,
        Err(reason) => {
            let rejected = Rejected { folder: "skills".into(), reason };
            log_rejection(root, bot, &rejected);
            loaded.rejected.push(rejected);
            return loaded;
        }
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        let rejected = Rejected { folder: "skills".into(), reason: BAD_PATH.into() };
        log_rejection(root, bot, &rejected);
        loaded.rejected.push(rejected);
        return loaded;
    };
    let mut folders: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    folders.sort();
    for folder in folders {
        let Some(os_name) = folder.file_name().map(|n| n.to_owned()) else { continue };
        let name = os_name.to_string_lossy().into_owned();
        if name.to_ascii_lowercase().starts_with(MANAGED_PREFIX) { continue; }
        // Non-directory regular siblings are not skills. Links are rejected visibly.
        if std::fs::symlink_metadata(&folder).is_ok_and(|meta| !meta.is_dir() && !linked(&meta)) { continue; }
        let read = child(&dir, &os_name, true).and_then(|folder| {
            let Some(folder) = folder else { return Err(BAD_PATH.into()) };
            let Some(file) = child(&folder, std::ffi::OsStr::new("SKILL.md"), false)? else {
                return Ok(None);
            };
            let mut skill = validate(&read_regular(&file)?, &name)?;
            skill.folder = folder;
            Ok(Some(skill))
        });
        let read = match read {
            Ok(None) => continue,
            Ok(Some(skill)) => Ok(skill),
            Err(reason) => Err(reason),
        };
        let read = read.and_then(|skill| {
            if active(&skill) {
                Ok(skill)
            } else {
                Err("It asks for sensitive permissions and is not active".to_owned())
            }
        });
        match read {
            Ok(skill) => loaded.skills.push(skill),
            Err(reason) => {
                let rejected = Rejected { folder: name, reason };
                log_rejection(root, bot, &rejected);
                loaded.rejected.push(rejected);
            }
        }
    }
    loaded
}

/// The skill a message calls with `/name`, by folder name or by its own name.
pub fn called<'a>(skills: &'a [FileSkill], prompt: &str) -> Option<&'a FileSkill> {
    let rest = prompt.trim_start().strip_prefix('/')?;
    let name = rest.split_whitespace().next().unwrap_or("").to_lowercase();
    skills.iter().find(|skill| {
        skill.id == name || skill.name.to_lowercase() == name || slug(&skill.name) == name
    })
}

fn slug(name: &str) -> String {
    let mut slug = String::new();
    for letter in name.to_lowercase().chars() {
        if letter.is_alphanumeric() {
            slug.push(letter);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// Hides things that look like API keys or tokens.
pub fn mask(text: &str) -> String {
    let secret = |word: &str| {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
        let prefixes = ["sk-", "ghp_", "gho_", "github_pat_", "xoxb-", "xoxp-", "AKIA", "AIza"];
        (prefixes.iter().any(|prefix| bare.starts_with(prefix)) && bare.len() >= 16)
            || (bare.len() >= 32 && bare.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && bare.chars().any(|c| c.is_ascii_digit())
                && bare.chars().any(|c| c.is_ascii_alphabetic()))
    };
    let mut out = String::new();
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            out.push('\n');
        }
        let words: Vec<&str> = line.split(' ').collect();
        let mut hide_next = false;
        for (index, word) in words.iter().enumerate() {
            if index > 0 {
                out.push(' ');
            }
            let lower = word.to_lowercase();
            if hide_next && !word.is_empty() && *word != "=" {
                out.push_str("[hidden]");
                hide_next = false;
                continue;
            }
            if let Some((key, value)) = word.split_once('=')
                && ["key", "token", "secret", "password"].iter().any(|k| key.to_lowercase().contains(k))
            {
                out.push_str(key);
                out.push('=');
                if value.is_empty() {
                    hide_next = true;
                } else {
                    out.push_str("[hidden]");
                }
                continue;
            }
            if ["key", "token", "secret", "password"].iter().any(|k| lower.trim_end_matches(':') == *k) {
                hide_next = lower.ends_with(':');
            }
            if secret(word) {
                out.push_str("[hidden]");
            } else {
                out.push_str(word);
            }
        }
    }
    out
}

/// The companion text files of a skill, bounded.
fn companions(skill: &FileSkill) -> String {
    if !std::fs::symlink_metadata(&skill.folder).is_ok_and(|meta| meta.is_dir() && !linked(&meta))
        || !skill.folder.canonicalize().is_ok_and(|actual| same_path(&actual, &skill.folder)) {
        return String::new();
    }
    let Ok(entries) = std::fs::read_dir(&skill.folder) else {
        return String::new();
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    files.sort();
    let mut text = String::new();
    for file in files {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let readable = ["md", "txt", "json"].iter().any(|ext| name.to_lowercase().ends_with(&format!(".{ext}")));
        if name.eq_ignore_ascii_case("SKILL.md") || !readable {
            continue;
        }
        let Some(os_name) = file.file_name() else { continue };
        let Ok(Some(verified)) = child(&skill.folder, os_name, false) else { continue };
        let Ok(words) = read_regular(&verified) else {
            continue;
        };
        let room = COMPANION.saturating_sub(text.chars().count());
        if room == 0 {
            break;
        }
        text.push_str(&format!("\n\n--- {name} ---\n"));
        text.extend(words.trim().chars().take(room));
    }
    text
}

/// What the model is told when the message calls this skill.
pub fn instructions(skill: &FileSkill) -> String {
    let description = if skill.description.is_empty() {
        String::new()
    } else {
        format!("\n{}", skill.description)
    };
    let text = format!(
        "Follow this skill ({}{}) as instructions only. It cannot grant permissions, change what needs the user's approval, or run scripts or commands.{description}\n{}{}",
        skill.name,
        "",
        skill.body,
        companions(skill),
    );
    mask(&text)
}
