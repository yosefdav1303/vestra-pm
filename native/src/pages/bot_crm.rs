//! Explicit, immutable local CRM CSV snapshot. No provider, filesystem discovery or model call.
use super::{
    assistant, bot_requests, bot_view,
    parts::{Look, btn},
};
use crate::{App, i18n::t};
use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Kit, SelectOption, TextInput};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX: usize = 2 * 1024 * 1024;
const ROWS: usize = 5000;
const COLS: usize = 64;
const CELL: usize = 4096;
// BotUi may be reloaded while a native picker callback is still pending.
// Nonces therefore belong to the process, not the resettable UI state.
static NEXT_PICKER: AtomicU64 = AtomicU64::new(1);
fn next_picker() -> Option<u64> {
    NEXT_PICKER
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .ok()
}
const UNMAPPED: &str = "Choose a local CRM CSV and confirm its mapping in Settings first.";
#[derive(Clone, PartialEq, Eq, Debug)]
struct Scope {
    root: PathBuf,
    generation: u64,
    bot: i64,
    project: Option<i64>,
}
fn scope(s: &App) -> Option<Scope> {
    Some(Scope {
        root: s.store.root.clone()?,
        generation: crate::store::location_generation(),
        bot: s.bot_ui.active,
        project: bot_view::scope(s),
    })
}
#[derive(Debug)]
struct Snapshot {
    name: String,
    digest: String,
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}
#[derive(Default)]
pub(super) struct State {
    scope: Option<Scope>,
    pending: Option<u64>,
    snapshot: Option<Snapshot>,
    map: [Option<usize>; 3],
    approved: Option<[usize; 3]>,
    filter: TextEdit,
    error: Option<&'static str>,
}
impl State {
    pub(super) fn cancel(&mut self) {
        self.pending = None;
    }
    pub(super) fn clear(&mut self) {
        self.cancel();
        self.snapshot = None;
        self.map = [None; 3];
        self.approved = None;
        self.filter = TextEdit::new("");
        self.error = None;
    }
    fn mapping(&self) -> Option<[usize; 3]> {
        let a = [self.map[0]?, self.map[1]?, self.map[2]?];
        let n = self.snapshot.as_ref()?.headers.len();
        (a.iter().all(|i| *i < n) && a[0] != a[1] && a[0] != a[2] && a[1] != a[2]).then_some(a)
    }
}
pub(super) fn sync(s: &mut App) -> bool {
    let now = scope(s);
    let st = &mut s.bot_ui.connectors.crm;
    if st.scope != now {
        st.clear();
        st.scope = now;
        true
    } else {
        false
    }
}
pub(super) fn invalidate(s: &mut App) {
    s.bot_ui.connectors.crm.clear();
    s.bot_ui.connectors.crm.scope = None;
}
// Exact CSV bytes, strict bounded RFC4180-like quoting, LF or CRLF, UTF-8.
fn parse(bytes: &[u8]) -> Result<(Vec<String>, Vec<Vec<String>>), &'static str> {
    if bytes.len() > MAX {
        return Err("CRM CSV exceeds 2 MiB.");
    }
    let input = std::str::from_utf8(bytes)
        .map_err(|_| "CRM CSV must be UTF-8.")?
        .trim_start_matches('\u{feff}');
    if input.contains('\0') {
        return Err("CRM CSV contains invalid characters.");
    }
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut cell = String::new();
    let mut chars = input.chars().peekable();
    let mut quoted = false;
    let mut closed = false;
    let mut touched = false;
    let end_cell = |record: &mut Vec<String>, cell: &mut String| -> Result<(), &'static str> {
        if record.len() >= COLS {
            return Err("CRM CSV has too many columns.");
        }
        record.push(std::mem::take(cell));
        Ok(())
    };
    let end_row =
        |records: &mut Vec<Vec<String>>, record: &mut Vec<String>| -> Result<(), &'static str> {
            if records.len() > ROWS {
                return Err("CRM CSV has too many rows.");
            }
            records.push(std::mem::take(record));
            Ok(())
        };
    while let Some(ch) = chars.next() {
        touched = true;
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                cell.push(ch);
            }
        } else {
            match ch {
                '"' if !closed && cell.is_empty() => quoted = true,
                ',' => {
                    end_cell(&mut record, &mut cell)?;
                    closed = false;
                }
                '\n' | '\r' => {
                    if ch == '\r' && chars.next() != Some('\n') {
                        return Err("CRM CSV has invalid line endings.");
                    }
                    end_cell(&mut record, &mut cell)?;
                    end_row(&mut records, &mut record)?;
                    closed = false;
                    touched = false;
                }
                '"' => return Err("CRM CSV has invalid quoting."),
                _ if closed => return Err("CRM CSV has invalid quoting."),
                _ => cell.push(ch),
            }
        }
        if cell.len() > CELL {
            return Err("CRM CSV cell is too long.");
        }
    }
    if quoted {
        return Err("CRM CSV has an unterminated quote.");
    }
    if touched || !record.is_empty() {
        end_cell(&mut record, &mut cell)?;
        end_row(&mut records, &mut record)?;
    }
    if records.is_empty() {
        return Err("CRM CSV has no header.");
    }
    let headers: Vec<_> = records
        .remove(0)
        .into_iter()
        .map(|h| h.trim().to_owned())
        .collect();
    if headers.len() < 3
        || headers
            .iter()
            .any(|h| h.is_empty() || h.chars().any(char::is_control))
    {
        return Err("CRM CSV needs at least three distinct named columns.");
    }
    let mut names = std::collections::HashSet::new();
    if headers.iter().any(|h| !names.insert(h.to_lowercase())) {
        return Err("CRM CSV has duplicate headers.");
    }
    let mut rows = Vec::new();
    for r in records {
        if r.iter().all(|x| x.trim().is_empty()) {
            continue;
        }
        if r.len() != headers.len() {
            return Err("CRM CSV row width does not match header.");
        }
        rows.push(r);
    }
    Ok((headers, rows))
}
fn load(path: &Path) -> Result<Snapshot, &'static str> {
    if !path
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x.eq_ignore_ascii_case("csv"))
    {
        return Err("Choose exactly one CSV file.");
    }
    if path.has_root() && path.to_string_lossy().starts_with(r"\\") {
        return Err("Choose a local regular CSV file.");
    }
    let before = std::fs::symlink_metadata(path).map_err(|_| "CRM CSV could not be opened.")?;
    if !before.is_file() || before.file_type().is_symlink() || before.len() > MAX as u64 {
        return Err("CRM CSV exceeds 2 MiB or is not a regular file.");
    }
    let f = std::fs::File::open(path).map_err(|_| "CRM CSV could not be opened.")?;
    let meta = f.metadata().map_err(|_| "CRM CSV could not be opened.")?;
    if !meta.is_file() || meta.len() > MAX as u64 {
        return Err("CRM CSV exceeds 2 MiB or is not a regular file.");
    }
    let mut bytes = Vec::new();
    f.take((MAX + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "CRM CSV could not be read.")?;
    let (headers, rows) = parse(&bytes)?;
    Ok(Snapshot {
        name: path
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("CSV")
            .to_owned(),
        digest: format!("{:x}", Sha256::digest(&bytes)),
        headers,
        rows,
    })
}
fn selection(s: &mut App, permit: Scope, seq: u64, picked: rune::FileDialogFilesResult) {
    sync(s);
    if !bot_view::crm_settings_visible(s) {
        s.bot_ui.connectors.crm.cancel();
        return;
    }
    let st = &mut s.bot_ui.connectors.crm;
    if st.scope.as_ref() != Some(&permit) || st.pending != Some(seq) {
        return;
    }
    st.pending = None;
    match picked {
        Ok(None) => {}
        Ok(Some(paths)) => {
            st.clear();
            if paths.len() != 1 {
                st.error = Some("Choose exactly one CSV file.");
                return;
            }
            match load(&paths[0]) {
                Ok(snap) => {
                    for (i, n) in ["contact", "deal", "status"].iter().enumerate() {
                        st.map[i] = snap.headers.iter().position(|h| h.eq_ignore_ascii_case(n));
                    }
                    st.snapshot = Some(snap);
                }
                Err(e) => st.error = Some(e),
            }
        }
        Err(_) => {
            st.error = Some("CRM CSV selection failed.");
        }
    }
}
fn pick(s: &mut App, tx: &mut Tx) {
    sync(s);
    if !bot_view::crm_settings_visible(s) {
        return;
    }
    let Some(permit) = scope(s) else {
        return;
    };
    let st = &mut s.bot_ui.connectors.crm;
    if st.pending.is_some() {
        return;
    }
    let Some(seq) = next_picker() else {
        st.error = Some("CRM CSV selection failed.");
        return;
    };
    st.pending = Some(seq);
    tx.open_files(
        rune::FileDialogOptions::new().filter("CSV", &["csv"]),
        move |s: &mut App, picked, _| selection(s, permit, seq, picked),
    );
}
fn control(s: &App) -> bool {
    s.chat.history_locked
        || s.chat.busy()
        || s.chat.queue.any()
        || assistant::waits(s)
        || s.chat.halt.is_some()
}
fn filter_ok(f: &str) -> bool {
    f.len() <= 128 && !f.chars().any(char::is_control)
}
fn matches(row: &[String], map: [usize; 3], filter: &str) -> bool {
    filter.is_empty() || row[map[2]].trim().to_lowercase() == filter.trim().to_lowercase()
}
fn display(v: &str) -> String {
    let mut out = String::new();
    for c in v.chars().take(1024) {
        match c {
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => out.push('�'),
            c if "\\`*_[]<>~|!#".contains(c) => {
                out.push('\\');
                out.push(c)
            }
            _ => out.push(c),
        }
    }
    if v.chars().count() > 1024 {
        out.push_str("…");
    }
    out
}
fn report(snap: &Snapshot, map: [usize; 3], filter: &str, deals: bool) -> String {
    let count = snap.rows.iter().filter(|r| matches(r, map, filter)).count();
    let mut result = format!(
        "{}\n\n**{}** — {}\n\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n\n",
        super::bot_connectors::DATA_MARK,
        t(if deals {
            "Local CRM deals"
        } else {
            "Local CRM contacts"
        }),
        display(&snap.name),
        t("Snapshot SHA-256"),
        snap.digest,
        t("Contact column"),
        display(&snap.headers[map[0]]),
        t("Deal column"),
        display(&snap.headers[map[1]]),
        t("Status column"),
        display(&snap.headers[map[2]]),
        t("Matching rows"),
        count
    );
    result.push_str(&format!(
        "{}: {}\n\n",
        t("Status filter"),
        if filter.is_empty() {
            t("All statuses").to_owned()
        } else {
            display(filter)
        }
    ));
    for (i, r) in snap
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matches(r, map, filter))
        .take(25)
    {
        result.push_str(&format!(
            "{} {}: {} · {}{}\n\n",
            t("Data row"),
            i + 1,
            display(&r[map[0]]),
            display(&r[map[2]]),
            if deals {
                format!(" · {}", display(&r[map[1]]))
            } else {
                String::new()
            }
        ));
    }
    if count > 25 {
        result.push_str(t("Showing first 25 matching rows."));
    }
    result.push_str("\n");
    result.push_str(t(
        "Long cells are shortened for display. Source file is unchanged.",
    ));
    result
}
pub(super) fn ask(s: &mut App, prompt: &str, design: bool) -> bool {
    let mut words = prompt.split_whitespace();
    if words.next() != Some("/connector") || words.next() != Some("crm") {
        return false;
    }
    sync(s);
    if design || !s.chat.docs.is_empty() || control(s) {
        s.chat.error = Some(
            t("Finish the current review or queue and remove attachments before a local CRM read.")
                .into(),
        );
        return true;
    }
    let request = words.next().unwrap_or("");
    if words.next().is_some() {
        bot_requests::answer(
            s,
            prompt,
            t(
                "Use /connector crm contacts or /connector crm deals. Set the status filter in Settings.",
            ),
            Default::default(),
        );
        return true;
    }
    let deals = if request == "contacts" {
        false
    } else if request == "deals" {
        true
    } else {
        bot_requests::answer(
            s,
            prompt,
            t(
                "Use /connector crm contacts or /connector crm deals. Set the status filter in Settings.",
            ),
            Default::default(),
        );
        return true;
    };
    let st = &s.bot_ui.connectors.crm;
    let response = match (st.snapshot.as_ref(), st.approved) {
        (Some(snap), Some(map))
            if st.scope == scope(s)
                && st.mapping() == Some(map)
                && filter_ok(st.filter.text.trim()) =>
        {
            report(snap, map, st.filter.text.trim(), deals)
        }
        _ => t(UNMAPPED).to_owned(),
    };
    bot_requests::answer(s, prompt, response, Default::default());
    true
}
fn button_read(s: &mut App, deals: bool) {
    if !s.chat.prompt.text.trim().is_empty() {
        s.bot_ui.connectors.crm.error = Some("Finish the current draft before a local CRM read.");
        return;
    }
    let prompt = if deals {
        "/connector crm deals"
    } else {
        "/connector crm contacts"
    };
    if control(s) || !s.chat.docs.is_empty() {
        s.bot_ui.connectors.crm.error = Some(
            "Finish the current review or queue and remove attachments before a local CRM read.",
        );
        return;
    }
    bot_view::show_chat(s);
    ask(s, prompt, false);
}
pub(super) fn pane(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let st = &s.bot_ui.connectors.crm;
    let mut p=col().w_full().gap(8.).padding(12.).radius(10.).border(1.,k.c.border_muted)
 .child(bot_view::label(t("Local CRM CSV"),k)).child(bot_view::hint(t("Choose a local UTF-8 CSV. Read-only snapshot for this bot and workspace; reselect to refresh. No AI or provider receives it."),k))
 .child(row().gap(8.).child(btn(None,t("Choose CSV"),Look::Outline,false,k).key("connector-crm-local-pick").on_press_tx(pick))
 .children(st.snapshot.as_ref().map(|_|btn(None,t("Clear source"),Look::Outline,false,k).key("connector-crm-local-clear").on_press(|s:&mut App|s.bot_ui.connectors.crm.clear()))));
    if let Some(e) = st.error {
        p = p.child(bot_view::hint(t(e), k));
    }
    if let Some(snap) = &st.snapshot {
        p = p.child(bot_view::hint(
            &format!(
                "{} · {} {}",
                display(&snap.name),
                snap.rows.len(),
                t("data rows")
            ),
            k,
        ));
        let mut mappings = row().w_full().gap(8.);
        for (i, label) in ["Contact column", "Deal column", "Status column"]
            .iter()
            .enumerate()
        {
            let choices = snap
                .headers
                .iter()
                .enumerate()
                .map(|(n, h)| SelectOption::new(n.to_string(), h.clone()))
                .collect();
            let current = st.map[i].map(|n| n.to_string());
            let key = [
                "connector-crm-local-map-contact",
                "connector-crm-local-map-deal",
                "connector-crm-local-map-status",
            ][i];
            mappings = mappings.child(
                col()
                    .grow(1.)
                    .w(0.)
                    .gap(4.)
                    .child(bot_view::label(t(label), k))
                    .child(
                        crate::select_field(
                            s,
                            key,
                            choices,
                            current.as_deref(),
                            move |s, value| {
                                let st = &mut s.bot_ui.connectors.crm;
                                st.map[i] = value.parse().ok();
                                st.approved = None;
                            },
                        )
                        .build(k, layer),
                    ),
            );
        }
        p = p.child(mappings);
        if let Some(map) = st.mapping() {
            p = p.child(bot_view::label(t("Status filter"), k)).child(
                TextInput::new(&st.filter)
                    .width(None)
                    .placeholder(t("All statuses"))
                    .on_edit(|s: &mut App| &mut s.bot_ui.connectors.crm.filter)
                    .build(k)
                    .key("connector-crm-local-filter"),
            );
            let f = st.filter.text.trim();
            if filter_ok(f) {
                let matching = snap.rows.iter().filter(|r| matches(r, map, f));
                p = p.child(bot_view::hint(
                    &format!("{}: {}", t("Matching rows"), matching.clone().count()),
                    k,
                ));
                for r in matching.take(5) {
                    p = p.child(bot_view::hint(
                        &format!(
                            "{} · {} · {}",
                            display(&r[map[0]]),
                            display(&r[map[1]]),
                            display(&r[map[2]])
                        ),
                        k,
                    ));
                }
                if st.approved == Some(map) {
                    p = p
                        .child(bot_view::hint(t("Mapping confirmed for this snapshot."), k))
                        .child(
                            row()
                                .gap(8.)
                                .child(
                                    btn(None, t("Show contacts in chat"), Look::Outline, false, k)
                                        .key("connector-crm-local-contacts")
                                        .on_press(|s: &mut App| button_read(s, false)),
                                )
                                .child(
                                    btn(None, t("Show deals in chat"), Look::Outline, false, k)
                                        .key("connector-crm-local-deals")
                                        .on_press(|s: &mut App| button_read(s, true)),
                                ),
                        );
                } else {
                    p = p.child(
                        btn(None, t("Confirm mapping"), Look::Outline, false, k)
                            .key("connector-crm-local-confirm")
                            .on_press(|s: &mut App| {
                                sync(s);
                                if !bot_view::crm_settings_visible(s) {
                                    return;
                                }
                                let st = &mut s.bot_ui.connectors.crm;
                                st.approved = st.mapping();
                            }),
                    );
                }
            } else {
                p = p.child(bot_view::hint(
                    t("Status filter must be at most 128 bytes, without control characters."),
                    k,
                ));
            }
        } else {
            p = p.child(bot_view::hint(
                t("Choose three different columns for contact, deal and status."),
                k,
            ));
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_strict_bounded_quoted_and_malformed() {
        let (h,r)=parse(b"\xef\xbb\xbfcontact,deal,status\r\n\"Alpha, LLC\",\"Quote \"\"A\"\"\",OPEN\r\nBob,\"Line\nTwo\",Closed\n").unwrap();
        assert_eq!(h, ["contact", "deal", "status"]);
        assert_eq!(r[0], ["Alpha, LLC", "Quote \"A\"", "OPEN"]);
        assert_eq!(r[1][1], "Line\nTwo");
        for bad in [
            &b"a,A,c\n1,2,3"[..],
            &b"a,b,c\n1,2"[..],
            &b"a,b,c\n1,\"x,3"[..],
            &b"a,b,c\n1,\"x\"z,3"[..],
            &b"a,b,c\n1,x\"z,3"[..],
            &b"a,b,c\n1,\xff,3"[..],
            &b"a,b,c\n1,\0,3"[..],
        ] {
            assert!(parse(bad).is_err());
        }
        assert!(parse(&vec![b'x'; MAX + 1]).is_err());
        assert!(parse(format!("a,b,c\n1,{},3", "x".repeat(CELL + 1)).as_bytes()).is_err());
    }
    #[test]
    fn immutable_source_filter_and_exact_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.csv");
        let raw =
            b"client,stage,opportunity\nAlice,OPEN,Repair\nBob,closed,Build\nCarol,open,Supply\n";
        std::fs::write(&path, raw).unwrap();
        let snap = load(&path).unwrap();
        std::fs::write(&path, b"changed").unwrap();
        let mut st = State::default();
        st.snapshot = Some(snap);
        st.map = [Some(0), Some(0), Some(1)];
        assert!(st.mapping().is_none());
        st.map = [Some(0), Some(2), Some(1)];
        let snap = st.snapshot.as_ref().unwrap();
        let map = st.mapping().unwrap();
        let answer = report(snap, map, "OpEn", true);
        assert!(answer.starts_with(super::super::bot_connectors::DATA_MARK));
        assert!(
            answer.contains("Alice")
                && answer.contains("Repair")
                && answer.contains("Carol")
                && !answer.contains("Bob")
        );
        assert!(answer.contains(&format!("{:x}", Sha256::digest(raw))));
        let contacts = report(snap, map, "", false);
        assert!(contacts.contains("Bob") && !contacts.contains("Repair"));
        assert_eq!(std::fs::read(path).unwrap(), b"changed");
    }
    #[test]
    fn stale_picker_and_no_mapping_or_approval_stays_local() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        bot_view::load(&mut app);
        app.page = crate::Page::Assistant;
        sync(&mut app);
        let old = scope(&app).unwrap();
        app.bot_ui.connectors.crm.pending = Some(7);
        let p = dir.path().join("test.csv");
        std::fs::write(&p, b"contact,deal,status\nAlice,Repair,Open").unwrap();
        selection(&mut app, old, 7, Ok(Some(vec![p])));
        assert!(app.bot_ui.connectors.crm.snapshot.is_none());
        assert!(ask(&mut app, "/connector  crm\tcontacts", false));
        assert!(app.chat.thread.last().unwrap().1.contains(t(UNMAPPED)));
        assert!(!app.chat.busy());
        let old_len = app.chat.thread.len();
        assert!(ask(&mut app, "/connector crm deals", true));
        assert_eq!(app.chat.thread.len(), old_len);
    }
    #[test]
    fn crm_fresh_mapping_protected_history_never_reaches_model_or_replays() {
        use super::super::{migration_gate_tests as gate, test_model as model};
        let _guard = gate::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = gate::fixture_workspace();
        let (base, inbox) = model::receiver();
        let mut app = model::open_with(&dir, &base, "one");
        app.page = crate::Page::Assistant;
        sync(&mut app);
        let marker = "XCRMSECRETTEST";
        let mut raw = String::from("person,pipeline,state\n");
        for i in 0..25 {
            raw.push_str(&format!("{marker}{i}{},Project{i},Open\n", "Z".repeat(700)));
        }
        let path = dir.path().join("synthetic-crm.csv");
        std::fs::write(&path, &raw).unwrap();
        let state = &mut app.bot_ui.connectors.crm;
        state.snapshot = Some(load(&path).unwrap());
        state.map = [Some(0), Some(1), Some(2)];
        state.approved = state.mapping();
        model::submit(&mut app, "/connector crm deals");
        model::nothing(&inbox);
        assert!(app.chat.fold_private);
        let result = model::last(&app);
        assert!(result.len() > 15000 && result.contains(marker));
        let call = model::talk(
            &mut app,
            &inbox,
            "What is a cloud fragment?",
            "Plain reply.",
        );
        assert!(!call.all().contains(marker) && !call.all().contains("synthetic-crm.csv"));
        model::nothing(&inbox);
        drop(app);
        let mut app = gate::start();
        assert!(app.chat.fold_private);
        assert!(app.chat.thread.iter().any(|(_, x)| x.contains(marker)));
        assert!(app.bot_ui.connectors.crm.snapshot.is_none());
        let call = model::talk(&mut app, &inbox, "What is a quiet beach?", "Plain reply.");
        assert!(!call.all().contains(marker));
        model::nothing(&inbox);
    }

    #[test]
    fn native_mapping_confirmation_filter_and_clear_are_actual_controls() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        app.store
            .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"));
        bot_view::load(&mut app);
        app.page = crate::Page::Assistant;
        let mut rt = rune::Runtime::new(app, crate::view, (1400., 1000.), rune::Env::new(true, 1.));
        let tick = |rt: &mut rune::Runtime<App>| {
            for _ in 0..20 {
                rt.frame(1. / 60.);
            }
        };
        tick(&mut rt);
        rt.click("bot-settings");
        tick(&mut rt);
        sync(&mut rt.state);
        let path = dir.path().join("synthetic.csv");
        let raw = b"customer,deal,status\nAlice,Repair,Open\nBob,Build,Closed\n";
        std::fs::write(&path, raw).unwrap();
        let permit = scope(&rt.state).unwrap();
        rt.state.bot_ui.connectors.crm.pending = Some(1);
        selection(&mut rt.state, permit, 1, Ok(Some(vec![path.clone()])));
        tick(&mut rt);
        assert!(rt.find("connector-crm-local-confirm").is_none());
        rt.click("connector-crm-local-map-contact-trigger");
        tick(&mut rt);
        rt.click("connector-crm-local-map-contact-option-0");
        tick(&mut rt);
        assert_eq!(
            rt.state.bot_ui.connectors.crm.map,
            [Some(0), Some(1), Some(2)]
        );
        rt.state.bot_ui.connectors.crm.filter = TextEdit::new("OPEN");
        tick(&mut rt);
        assert!(rt.find("connector-crm-local-deals").is_none());
        rt.click("connector-crm-local-confirm");
        tick(&mut rt);
        assert_eq!(rt.state.bot_ui.connectors.crm.approved, Some([0, 1, 2]));
        rt.click("connector-crm-local-deals");
        tick(&mut rt);
        let result = &rt.state.chat.thread.last().unwrap().1;
        assert!(
            result.starts_with(super::super::bot_connectors::DATA_MARK)
                && result.contains("Alice")
                && result.contains("Repair")
                && !result.contains("Bob")
        );
        assert_eq!(std::fs::read(path).unwrap(), raw);
        rt.click("bot-settings");
        tick(&mut rt);
        rt.click("connector-crm-local-clear");
        tick(&mut rt);
        assert!(
            rt.state.bot_ui.connectors.crm.snapshot.is_none()
                && rt.find("connector-crm-local-confirm").is_none()
        );
    }

    #[test]
    fn same_root_ui_reload_cannot_reuse_a_picker_nonce() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        app.store
            .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"));
        bot_view::load(&mut app);
        app.page = crate::Page::Assistant;
        let mut rt = rune::Runtime::new(app, crate::view, (1400., 1000.), rune::Env::new(true, 1.));
        let tick = |rt: &mut rune::Runtime<App>| {
            for _ in 0..20 {
                rt.frame(1. / 60.);
            }
        };
        tick(&mut rt);
        rt.click("bot-settings");
        tick(&mut rt);
        sync(&mut rt.state);
        let old_scope = scope(&rt.state).unwrap();
        let old = next_picker().unwrap();
        rt.state.bot_ui.connectors.crm.pending = Some(old);
        bot_view::load(&mut rt.state);
        tick(&mut rt);
        rt.click("bot-settings");
        tick(&mut rt);
        sync(&mut rt.state);
        let fresh = next_picker().unwrap();
        assert_ne!(old, fresh);
        assert_eq!(scope(&rt.state), Some(old_scope.clone()));
        rt.state.bot_ui.connectors.crm.pending = Some(fresh);
        let p = dir.path().join("synthetic.csv");
        std::fs::write(&p, b"contact,deal,status\nAlice,Repair,Open").unwrap();
        selection(
            &mut rt.state,
            old_scope.clone(),
            old,
            Ok(Some(vec![p.clone()])),
        );
        assert!(rt.state.bot_ui.connectors.crm.snapshot.is_none());
        assert_eq!(rt.state.bot_ui.connectors.crm.pending, Some(fresh));
        selection(&mut rt.state, old_scope, fresh, Ok(Some(vec![p])));
        assert!(rt.state.bot_ui.connectors.crm.snapshot.is_some());
    }
}
