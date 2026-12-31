//! Settings, Backup & restore: restore points, exports, imports and recovery.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rune::{El, Icon, Tx, col, el, icon, row, text};
use rune_kit::Kit;
use vestra_core::{BackupSafetyStatus, WorkspaceSnapshot};

use super::parts::{Look, btn, face};
use super::settings::open_folder;
use crate::i18n::t;
use crate::{App, ui};

#[path = "skill_backup.rs"]
mod skill_backup;

const OK: &str = "#4ade80";
/// How often the app asks whether a restore point is due. The core makes one at most
/// every fifteen minutes, and only when something changed.
const EVERY: Duration = Duration::from_secs(5 * 60);

/// What the page shows about backups, read when it opens and after each action.
#[derive(Default)]
pub struct Safety {
    pub status: Option<BackupSafetyStatus>,
    pub points: Vec<WorkspaceSnapshot>,
    /// The restore point whose details are open.
    pub shown: Option<String>,
    pub checked: Option<String>,
    due: Option<f64>,
}

pub(super) fn refresh(s: &mut App) {
    let Some(root) = s.store.root.clone() else {
        return;
    };
    s.set.safety.status = vestra_core::backup_safety_status(&root).ok();
    s.set.safety.points = vestra_core::list_workspace_snapshots(&root).unwrap_or_default();
}

/// Makes a restore point in the background when one is due.
pub fn tick_backup(s: &mut App, tx: &mut Tx) {
    if s.notch {
        return;
    }
    let now = tx.clock();
    match s.set.safety.due {
        Some(due) if now < due => {}
        Some(_) => {
            s.set.safety.due = Some(now + EVERY.as_secs_f64());
            if let Some(root) = s.store.root.clone() {
                std::thread::spawn(move || {
                    let _ = vestra_core::tick_auto_backup(&root);
                });
            }
        }
        // The first one waits a little, so launch stays quick.
        None => s.set.safety.due = Some(now + 20.0),
    }
    if let Some(due) = s.set.safety.due {
        tx.wake_at(due);
    }
}

fn size(bytes: i64) -> String {
    let bytes = bytes.max(0) as f64;
    if bytes >= 1_048_576.0 {
        format!("{:.1} MB", bytes / 1_048_576.0)
    } else if bytes >= 1024.0 {
        format!("{:.0} KB", bytes / 1024.0)
    } else {
        format!("{bytes:.0} B")
    }
}

/// Runs one backup action and says how it went.
fn run(s: &mut App, said: &'static str, work: impl FnOnce(&Path) -> Result<String, String>) {
    let Some(root) = s.store.root.clone() else {
        return;
    };
    super::flush_note(s);
    match work(&root) {
        Ok(path) => {
            s.store.error = None;
            s.set.said = Some(format!("{} {path}", t(said)));
        }
        Err(error) => s.store.error = Some(t(&error).to_owned()),
    }
    refresh(s);
}

/// Only the Settings actions that return a freshly created workspace root
/// can recover canonical skills. A plain SQLite export remains DB-only.
fn run_workspace(
    s:&mut App,said:&'static str,kind:skill_backup::Kind,
    work:impl FnOnce(&Path)->Result<String,String>,
) {
    s.set.said=None;
    run(s,said,|root|{
        let creation=skill_backup::Creation::before(root,kind)?;
        let path=work(root)?;
        let report=creation.recover(Path::new(&path)).map_err(|error|format!("{} {path}: {error}",t("Workspace created, but managed skill recovery is incomplete in")))?;
        let workflows=if report.held_workflows>0{format!(" {} {}.",t("Copied workflow triggers held for fresh review:"),report.held_workflows)}else{String::new()};
        if !report.unresolved.is_empty(){
            let ids=report.unresolved.iter().map(|(bot,skill)|format!("{bot}/{skill}")).collect::<Vec<_>>().join(", ");
            return Err(format!("{} {path}. {} {}. {} {ids}. {} {}. {} {}. {}{workflows}",
                t("Workspace created, but managed skill recovery is incomplete in"),
                t("Approved skill files recovered:"),report.recovered+report.verified,
                t("Unresolved bot/skill IDs:"),t("Copied authorization records held for fresh review:"),report.held,
                t("Copied unfinished routines held for fresh review:"),report.held_routines,
                t("Existing files were not overwritten.")));
        }
        if report.affected(){
            Ok(format!("{path} · {} {}. {} {}. {} {}. {}{workflows}",t("Approved skill files recovered:"),report.recovered+report.verified,t("Copied authorization records held for fresh review:"),report.held,t("Copied unfinished routines held for fresh review:"),report.held_routines,t("Unapproved local edits are not included.")))
        }else{Ok(path)}
    });
}

pub(super) fn pick(
    tx: &mut Tx,
    kind: &'static str,
    extensions: &'static [&'static str],
    then: fn(&mut App, Vec<PathBuf>),
) {
    tx.open_files(
        rune::FileDialogOptions::new().filter(kind, extensions),
        move |s: &mut App, picked: rune::FileDialogFilesResult, _: &mut Tx| match picked {
            Ok(Some(paths)) => then(s, paths),
            Ok(None) => {}
            Err(error) => s.store.error = Some(error.0),
        },
    );
}

/// A Markdown file as a page: the first heading names it, else the file does.
pub(super) fn page_from(markdown: &str, name: &str) -> (String, String) {
    let text = markdown.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    let first = lines.by_ref().find(|line| !line.trim().is_empty());
    match first.and_then(|line| line.trim().strip_prefix("# ")) {
        Some(title) if !title.trim().is_empty() => (
            title.trim().to_owned(),
            lines.collect::<Vec<_>>().join("\n").trim().to_owned(),
        ),
        _ => (name.to_owned(), text.trim().to_owned()),
    }
}

/// The file name without its extension and without Notion's trailing id.
pub(super) fn page_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    match stem.rsplit_once(' ') {
        Some((name, id)) if id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()) => {
            name.trim().to_owned()
        }
        _ => stem,
    }
}

struct ImportedPage {
    export_id: Option<(u128, i64)>,
    title: String,
    body: String,
}

fn imported_page(markdown: &str, name: &str) -> ImportedPage {
    let (title, mut body) = page_from(markdown, name);
    let export_id = body.lines().next().and_then(|line| {
        let marker = line
            .strip_prefix("<!-- vestra-note ")?
            .strip_suffix(" -->")?;
        let (archive, id) = marker.split_once(':')?;
        if archive.len() != 32 {
            return None;
        }
        Some((u128::from_str_radix(archive, 16).ok()?, id.parse().ok()?))
    });
    if export_id.is_some() {
        body = body
            .split_once('\n')
            .map_or("", |(_, rest)| rest.trim_start_matches('\n'))
            .to_owned();
    }
    ImportedPage {
        export_id,
        title,
        body,
    }
}

fn insert_pages(db: &mut rusqlite::Connection, pages: Vec<ImportedPage>) -> Result<(), String> {
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let mut ids = std::collections::HashMap::new();
    let mut linked = Vec::new();
    for page in pages {
        let body = if page.body.is_empty() {
            page.title.clone()
        } else {
            page.body
        };
        let note = vestra_core::create_note(
            &tx,
            page.title,
            String::new(),
            String::new(),
            body,
            None,
            None,
        )?;
        if let Some(old) = page.export_id {
            ids.entry(old)
                .and_modify(|id| *id = None)
                .or_insert(Some(note.id));
        }
        if note.body.contains("](vestra-note:") {
            linked.push((note.id, note.body, page.export_id));
        }
    }
    // A file may precede its source in the selection. Resolve only unique IDs
    // from this batch, never an unrelated page in the destination workspace.
    for (id, body, export_id) in linked {
        let mut rewritten = String::with_capacity(body.len());
        let mut start = 0;
        for reference in super::notes_tools::note_references(&body) {
            let (label, old) = (reference.label, reference.id);
            rewritten.push_str(&body[start..reference.range.start]);
            let target = export_id.and_then(|(archive, _)| ids.get(&(archive, old)));
            let replacement = match target {
                Some(Some(new)) => format!("[{label}](vestra-note:{new})"),
                _ => format!("{label} · #{old} ({})", t("unavailable")),
            };
            rewritten.push_str(&replacement);
            start = reference.range.end;
        }
        rewritten.push_str(&body[start..]);
        tx.execute(
            "UPDATE notes SET body=?1 WHERE id=?2",
            rusqlite::params![rewritten, id],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

pub(super) fn import_pages(s: &mut App, paths: Vec<PathBuf>) {
    let pages: Vec<_> = paths
        .iter()
        .filter_map(|path| {
            let name = page_name(path);
            let name = if name.is_empty() {
                t("Untitled").to_owned()
            } else {
                name
            };
            let text = std::fs::read_to_string(path).ok()?;
            Some(imported_page(&text, &name))
        })
        .collect();
    let failed = paths.len() - pages.len();
    let done = pages.len();
    if done > 0
        && s.store
            .write(move |connection| insert_pages(connection, pages))
            .is_some()
    {
        s.set.said = Some(format!("{done} {}", t("pages imported.")));
    }
    if failed > 0 {
        s.store.error = Some(format!("{failed} {}", t("files could not be imported.")));
    }
}

/// Rows of a CSV file, with quoted cells, doubled quotes and line breaks inside quotes.
pub(super) fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            ('"', _) => quoted = !quoted,
            (',', false) => row.push(std::mem::take(&mut cell)),
            ('\r', false) => {}
            ('\n', false) => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    rows
}

/// Title, description and priority of each task row, by the header's column names.
pub(super) fn tasks_from(rows: &[Vec<String>]) -> Result<Vec<(String, String, String)>, String> {
    let [header, body @ ..] = rows else {
        return Err("The CSV file does not contain tasks".to_owned());
    };
    if body.is_empty() {
        return Err("The CSV file does not contain tasks".to_owned());
    }
    let column = |names: &[&str]| {
        header
            .iter()
            .position(|cell| names.contains(&cell.trim().to_lowercase().as_str()))
    };
    let title = column(&["title", "task", "name"])
        .ok_or_else(|| "The CSV file needs a title column".to_owned())?;
    let description = column(&["description", "notes", "body"]);
    let priority = column(&["priority"]);
    let cell = |row: &Vec<String>, at: Option<usize>| {
        at.and_then(|at| row.get(at))
            .map(|cell| cell.trim().to_owned())
            .unwrap_or_default()
    };
    Ok(body
        .iter()
        .map(|row| {
            (
                cell(row, Some(title)),
                cell(row, description),
                cell(row, priority).to_lowercase(),
            )
        })
        .filter(|(title, _, _)| !title.is_empty())
        .collect())
}

fn import_tasks(s: &mut App, paths: Vec<PathBuf>) {
    let Some(path) = paths.first() else {
        return;
    };
    let tasks = std::fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| tasks_from(&csv_rows(&text)));
    match tasks {
        Ok(tasks) => {
            let done = tasks.len();
            s.store.write(move |connection| {
                for (title, description, priority) in tasks {
                    vestra_core::create_task(connection, title, description, priority, None, None)?;
                }
                Ok(())
            });
            s.set.said = Some(format!("{done} {}", t("tasks imported.")));
        }
        Err(error) => s.store.error = Some(t(&error).to_owned()),
    }
}

fn restore_file(s: &mut App, paths: Vec<PathBuf>) {
    if let Some(source) = paths.into_iter().next() {
        run_workspace(s, "Backup restored to", skill_backup::Kind::Restore, |root| {
            vestra_core::restore_workspace_backup_file(root, &source)
        });
    }
}

fn csv_cell(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@', '\t', '\r'])
        || value.trim_start().starts_with(['=', '+', '-', '@'])
    {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}

pub(super) fn export_tasks(s: &mut App) {
    let mut sheet =
        String::from("\u{feff}Title,Status,Priority,Due,Project,Sprint,Description\r\n");
    for task in &s.store.tasks {
        let due = task
            .due_date
            .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d")
                    .to_string()
            })
            .unwrap_or_default();
        let sprint = s
            .store
            .sprints
            .iter()
            .find(|sprint| Some(sprint.id) == task.sprint_id)
            .map_or("", |sprint| sprint.name.as_str());
        let cells = [
            task.title.as_str(),
            task.status.as_str(),
            task.priority.as_str(),
            due.as_str(),
            s.store.project_name(task.project_id).unwrap_or(""),
            sprint,
            task.description.as_str(),
        ];
        sheet.push_str(&cells.map(csv_cell).join(","));
        sheet.push_str("\r\n");
    }
    run(s, "Tasks export created:", |root| {
        let dir = root.join("Exports");
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let path = dir.join(format!(
            "vestra-tasks-{}.csv",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        ));
        std::fs::write(&path, sheet).map_err(|error| error.to_string())?;
        Ok(vestra_core::display_path(&path))
    });
}

fn stat(label: &str, value: String, note: El, k: &Kit) -> El {
    ui::card(k)
        .grow(1.0)
        .w(0.0)
        .px(16.0)
        .py(14.0)
        .gap(6.0)
        .child(ui::eyebrow(label, k))
        .child(
            text(value)
                .font(ui::display(18.0, 500.0))
                .color(k.c.text_base),
        )
        .child(note)
}

fn faint(words: String, k: &Kit) -> El {
    text(words).font(face(12.0, 400.0)).color(k.c.text_faint)
}

fn green(name: &str) -> El {
    el().h(19.0)
        .px(7.0)
        .center()
        .radius(5.0)
        .fill(ui::rgb(OK).alpha(0.14))
        .child(
            text(name.to_owned())
                .font(face(12.0, 500.0))
                .color(ui::rgb(OK)),
        )
}

fn section(title: &str, note: &str, k: &Kit) -> El {
    ui::card(k)
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(3.0)
        .child(
            text(title.to_owned())
                .font(face(13.0, 500.0))
                .color(k.c.text_base),
        )
        .child(
            text(note.to_owned())
                .font(face(12.0, 400.0).lh(16.0))
                .color(k.c.text_faint)
                .wrap(),
        )
}

/// The React `.io-card`: an icon, a name and a line about it, with an optional button.
fn io(glyph: &'static Icon, name: &str, about: &str, action: Option<El>, k: &Kit) -> El {
    let mut card = col()
        .grow(1.0)
        .w(0.0)
        .min_h(96.0)
        .px(12.0)
        .py(12.0)
        .gap(4.0)
        .radius(8.0)
        .border(1.0, k.c.border_muted)
        .child(icon(glyph, 15.0).color(k.c.text_muted))
        .child(
            text(name.to_owned())
                .font(face(13.0, 500.0))
                .color(k.c.text_base),
        )
        .child(
            text(about.to_owned())
                .font(face(12.0, 400.0).lh(16.0))
                .color(k.c.text_faint)
                .wrap(),
        );
    if let Some(action) = action {
        card = card.child(el().pt(4.0).child(action));
    }
    card
}

fn pressable(card: El, label: &str) -> El {
    card.role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
}

fn points(s: &App, k: &Kit) -> El {
    let safety = &s.set.safety;
    let mut card = section(
        t("Restore points"),
        t("Preview before restoring. Existing data is never overwritten silently."),
        k,
    );
    if safety.points.is_empty() {
        return card.child(
            el().pt(8.0)
                .child(faint(t("No restore points yet.").to_owned(), k)),
        );
    }
    for (index, point) in safety.points.iter().take(8).enumerate() {
        let open = safety.shown.as_deref() == Some(point.path.as_str());
        let mut words = col()
            .grow(1.0)
            .w(0.0)
            .gap(2.0)
            .child(
                text(if index == 0 {
                    t("Latest snapshot").to_owned()
                } else {
                    super::parts::ago(point.created_at)
                })
                .font(face(13.0, 500.0))
                .color(k.c.text_base),
            )
            .child(faint(
                format!(
                    "{} · {} notes · {} tasks · {}",
                    chrono::DateTime::from_timestamp(point.created_at, 0).map_or_else(
                        String::new,
                        |at| at
                            .with_timezone(&chrono::Local)
                            .format("%d %b %Y %H:%M")
                            .to_string()
                    ),
                    point.note_count,
                    point.task_count,
                    size(point.size_bytes)
                ),
                k,
            ));
        if open {
            let lost = point.missing_attachments + point.error_attachments;
            let mut detail = format!(
                "{} {} · {} {} · {} {}",
                t("Source:"),
                point.source,
                t("Integrity:"),
                point.integrity,
                t("Attachments:"),
                point.copied_attachments
            );
            if lost > 0 {
                detail.push_str(&format!(" · {} {lost}", t("Missing attachments:")));
            }
            detail.push_str(&format!(" · {}", point.path));
            words = words.child(
                text(detail)
                    .font(face(12.0, 400.0).lh(16.0))
                    .color(k.c.text_faint)
                    .wrap(),
            );
        }
        let shown = point.path.clone();
        let restored = point.path.clone();
        card = card.child(
            row()
                .w_full()
                .gap(8.0)
                .py(8.0)
                .center_y()
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
                .child(words)
                .child(
                    btn(None, t("Preview"), Look::Outline, true, k)
                        .key(format!("set-point-preview-{index}"))
                        .on_press(move |s: &mut App| {
                            let shown = shown.clone();
                            s.set.safety.shown =
                                (s.set.safety.shown.as_ref() != Some(&shown)).then_some(shown);
                        }),
                )
                .child(
                    btn(None, t("Restore"), Look::Outline, true, k)
                        .key(format!("set-point-restore-{index}"))
                        .on_press(move |s: &mut App| {
                            let path = restored.clone();
                            run_workspace(s, "Snapshot restored to", skill_backup::Kind::Restore, |root| {
                                vestra_core::restore_workspace_snapshot(root, path)
                            });
                        }),
                ),
        );
    }
    card.child(
        row().pt(8.0).child(
            btn(None, t("Choose backup file"), Look::Outline, true, k)
                .key("set-restore-file")
                .on_press_tx(|_: &mut App, tx: &mut Tx| {
                    pick(tx, "Vestra backup", &["db"], restore_file);
                }),
        ),
    )
}

fn exports(k: &Kit) -> El {
    let export =
        |key: &'static str, said: &'static str, work: fn(&Path) -> Result<String, String>| {
            btn(None, t("Export"), Look::Outline, true, k)
                .key(key)
                .on_press(move |s: &mut App| run(s, said, work))
        };
    section(
        t("Export center"),
        t("Portable formats for backup and migration."),
        k,
    )
    .child(
        row()
            .w_full()
            .gap(8.0)
            .pt(8.0)
            .child(io(
                &ui::FILES,
                t("Markdown zip"),
                t("Notes as Markdown files in folders."),
                Some(export(
                    "set-export-md",
                    "Markdown export created:",
                    vestra_core::export_notes_markdown_zip,
                )),
                k,
            ))
            .child(io(
                &ui::DATABASE,
                t("JSON workspace"),
                t("Complete machine-readable snapshot."),
                Some(export(
                    "set-export-json",
                    "JSON export created:",
                    vestra_core::export_workspace_json,
                )),
                k,
            ))
            .child(io(
                &ui::LIST_CHECKS,
                t("Excel tasks"),
                t("Current tasks with project and sprint fields, as CSV."),
                Some(
                    btn(None, t("Export"), Look::Outline, true, k)
                        .key("set-export-tasks")
                        .on_press(export_tasks),
                ),
                k,
            )),
    )
    .child(
        row()
            .gap(8.0)
            .pt(10.0)
            .child(
                btn(None, t("SQLite backup"), Look::Outline, true, k)
                    .key("set-backup-sqlite")
                    .on_press(|s: &mut App| {
                        run(
                            s,
                            "SQLite backup created:",
                            vestra_core::export_workspace_backup,
                        );
                    }),
            )
            .child(
                btn(None, t("Workspace copy"), Look::Outline, true, k)
                    .key("set-backup-copy")
                    .on_press(|s: &mut App| {
                        run_workspace(
                            s,
                            "Workspace copy created:",
                            skill_backup::Kind::Copy,
                            vestra_core::export_workspace_copy,
                        );
                    }),
            ),
    )
}

fn imports(k: &Kit) -> El {
    const PAGES: &[&str] = &["md", "markdown", "txt"];
    section(
        t("Import center"),
        t("Large imports create a restore point automatically before merging."),
        k,
    )
    .child(
        row()
            .w_full()
            .gap(8.0)
            .pt(8.0)
            .child(
                pressable(
                    io(
                        &ui::UPLOAD_CLOUD,
                        t("Markdown files"),
                        t("Import notes or a Notion Markdown export."),
                        None,
                        k,
                    ),
                    t("Markdown files"),
                )
                .key("set-import-md")
                .on_press_tx(|_: &mut App, tx: &mut Tx| pick(tx, "Markdown", PAGES, import_pages)),
            )
            .child(
                pressable(
                    io(
                        &ui::UPLOAD_CLOUD,
                        t("CSV tasks"),
                        t("Columns: title, description, priority."),
                        None,
                        k,
                    ),
                    t("CSV tasks"),
                )
                .key("set-import-csv")
                .on_press_tx(|_: &mut App, tx: &mut Tx| pick(tx, "CSV", &["csv"], import_tasks)),
            )
            .child(
                pressable(
                    io(
                        &ui::UPLOAD_CLOUD,
                        t("Notion export"),
                        t("Choose the Markdown files from the export zip."),
                        None,
                        k,
                    ),
                    t("Notion export"),
                )
                .key("set-import-notion")
                .on_press_tx(|_: &mut App, tx: &mut Tx| pick(tx, "Markdown", PAGES, import_pages)),
            )
            .child(
                pressable(
                    io(
                        &ui::UPLOAD_CLOUD,
                        t("Vestra backup"),
                        t("Restore into a separate safe folder."),
                        None,
                        k,
                    ),
                    t("Vestra backup"),
                )
                .key("set-import-backup")
                .on_press_tx(|_: &mut App, tx: &mut Tx| {
                    pick(tx, "Vestra backup", &["db"], restore_file);
                }),
            ),
    )
}

fn recovery(s: &App, k: &Kit) -> El {
    let mut card = ui::card(k)
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(3.0)
        .child(
            text(t("Recovery tools"))
                .font(face(13.0, 500.0))
                .color(k.c.danger.fg),
        )
        .child(faint(
            t("Use only if the workspace fails to open.").to_owned(),
            k,
        ))
        .child(
            row()
                .gap(8.0)
                .pt(8.0)
                .child(
                    btn(None, t("Repair database"), Look::Outline, true, k)
                        .key("set-repair")
                        .on_press(|s: &mut App| {
                            let Some(root) = s.store.root.clone() else {
                                return;
                            };
                            s.set.safety.checked =
                                Some(match vestra_core::check_workspace_integrity(&root) {
                                    Ok(result) => format!("{} {result}", t("Integrity check:")),
                                    Err(error) => error,
                                });
                        }),
                )
                .child(
                    btn(None, t("Open backup folder"), Look::Outline, true, k)
                        .key("set-backup-open")
                        .on_press(|s: &mut App| open_folder(s, "Exports")),
                ),
        );
    if let Some(checked) = &s.set.safety.checked {
        card = card.child(
            el().pt(8.0).child(
                text(checked.clone())
                    .font(face(12.0, 500.0))
                    .color(k.c.text_muted),
            ),
        );
    }
    card
}

pub(super) fn backup(s: &App, k: &Kit) -> El {
    let status = s.set.safety.status.as_ref();
    let healthy = status.is_some_and(|status| status.integrity == "ok");
    let auto = status.is_none_or(|status| status.enabled);
    let mut page = col()
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(4.0)
                        .child(
                            text(t("Data safety center"))
                                .font(ui::display(26.0, 500.0).lh(32.0))
                                .color(k.c.text_base),
                        )
                        .child(
                            text(t(
                                "Automatic restore points run in the background. Portable exports include the database and workspace files.",
                            ))
                            .font(face(13.0, 400.0).lh(18.0))
                            .color(k.c.text_muted)
                            .wrap(),
                        ),
                )
                .child(
                    super::settings::toggle(auto, t("Automatic backups"), k)
                        .key("set-backup-auto")
                        .on_press(move |s: &mut App| {
                            if let Some(root) = s.store.root.clone() {
                                let _ = vestra_core::set_auto_backup_enabled(&root, !auto);
                                refresh(s);
                            }
                        }),
                )
                .child(
                    btn(None, t("Back up now"), Look::Outline, true, k)
                        .key("set-backup-now")
                        .on_press(|s: &mut App| {
                            run(s, "Restore point saved:", vestra_core::backup_workspace_now);
                        }),
                )
                .child(
                    btn(None, t("Back up & export"), Look::Primary, true, k)
                        .key("set-backup-export")
                        .on_press(|s: &mut App| {
                            run_workspace(
                                s,
                                "Portable workspace exported:",
                                skill_backup::Kind::Copy,
                                vestra_core::export_workspace_copy,
                            );
                        }),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(stat(
                    t("Last backup"),
                    status
                        .and_then(|status| status.last_backup_at)
                        .map_or_else(|| t("not yet").to_owned(), super::parts::ago),
                    row()
                        .gap(5.0)
                        .center_y()
                        .child(
                            icon(&ui::CHECK, 12.0).color(if healthy {
                                ui::rgb(OK)
                            } else {
                                k.c.danger.fg
                            }),
                        )
                        .child(faint(
                            t(if healthy { "Healthy" } else { "Check needed" }).to_owned(),
                            k,
                        )),
                    k,
                ))
                .child(stat(
                    t("Restore points kept"),
                    format!(
                        "{} {}",
                        status.map_or(30, |status| status.retention_days),
                        t("days")
                    ),
                    faint(
                        format!(
                            "{} {} · {}",
                            status.map_or(0, |status| status.snapshot_count),
                            t("snapshots"),
                            size(status.map_or(0, |status| status.total_bytes))
                        ),
                        k,
                    ),
                    k,
                ))
                .child(stat(
                    t("Portable export coverage"),
                    "100%".to_owned(),
                    ["Notes", "Tasks", "Files"]
                        .iter()
                        .fold(row().gap(4.0), |line, name| line.child(green(name))),
                    k,
                )),
        );
    if let Some(said) = &s.set.said {
        page = page.child(
            text(said.clone())
                .font(face(12.0, 500.0))
                .color(ui::rgb(OK))
                .wrap(),
        );
    }
    if let Some(error) = &s.store.error {
        page = page.child(
            text(error.clone())
                .font(face(12.0, 500.0))
                .color(k.c.danger.fg)
                .wrap(),
        );
    }
    let mut advanced = ui::card(k).w_full().px(16.0).py(14.0).gap(10.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .role("button")
            .label(t("Advanced restore, import, and recovery").to_owned())
            .focusable(true)
            .press_on_return()
            .child(
                icon(
                    if s.set.advanced {
                        &ui::CHEVRON_DOWN
                    } else {
                        &ui::CHEVRON_RIGHT
                    },
                    13.0,
                )
                .color(k.c.text_muted),
            )
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .gap(2.0)
                    .child(
                        text(t("Advanced restore, import, and recovery"))
                            .font(face(13.0, 500.0))
                            .color(k.c.text_base),
                    )
                    .child(
                        text(t(
                            "Restore creates a separate workspace copy and never overwrites current data.",
                        ))
                        .font(face(12.0, 400.0).lh(16.0))
                        .color(k.c.text_faint)
                        .wrap(),
                    ),
            )
            .key("set-backup-advanced")
            .on_press(|s: &mut App| s.set.advanced = !s.set.advanced),
    );
    if s.set.advanced {
        advanced = advanced
            .child(points(s, k))
            .child(exports(k))
            .child(imports(k))
            .child(recovery(s, k));
    }
    page.child(advanced)
}

#[cfg(test)]
#[path = "settings_backup_tests.rs"]
mod tests;
