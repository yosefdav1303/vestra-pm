//! The Excel menu on Tasks and the board, the preview of an import, and the line that says how
//! it went.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rune::{Color, El, Icon, Tx, col, el, icon, row, text};
use rune_kit::{Dialog, Kit, Placement, Popover};
use vestra_core::{Task, TaskImport};

use super::plan::{File, Item, Kind, Plan};
use super::{Field, WORKSPACE, book, cells, plan, with_world};
use crate::App;
use crate::i18n::t;
use crate::pages::parts::{Look, btn, dismiss_button, face, segment, segments};
use crate::ui::{self, Finish};

const MENU: &str = "excel-menu";

/// Where the menu stands, which decides what "this" is.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::pages) enum Place {
    List,
    Board,
    Project(i64),
}

/// How the last export or import went.
struct Said {
    words: String,
    file: Option<PathBuf>,
}

#[derive(Default)]
pub struct ExcelView {
    /// The name of the chosen workbook, while its preview is open.
    name: Option<String>,
    file: Option<File>,
    /// Why the workbook could not be read at all.
    problem: Option<String>,
    plan: Plan,
    /// Rows whose tick the user changed.
    flipped: HashSet<u32>,
    /// Make the projects and sprints that the file names and Vestra does not have.
    make_missing: bool,
    only: Option<Kind>,
    /// The workspace changed under the open preview, and the rows were read again.
    again: bool,
    said: Option<Said>,
    undo: Option<TaskImport>,
}

fn ticked(view: &ExcelView, item: &Item) -> bool {
    matches!(item.kind, Kind::New | Kind::Change) && item.on != view.flipped.contains(&item.line)
}

fn say(s: &mut App, words: String, file: Option<PathBuf>) {
    s.excel.said = Some(Said { words, file });
}

/// The number that marks this workspace, made the first time a file leaves it.
fn mark_workspace(s: &mut App) {
    if s.store.setting(WORKSPACE).is_none() {
        s.store.write(|connection| {
            let number: String = connection
                .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))
                .map_err(|error| error.to_string())?;
            vestra_core::write_setting(connection, WORKSPACE, &number)
        });
    }
}

/// The tasks a page shows, in its order.
fn here(s: &App, place: Place) -> Vec<&Task> {
    match place {
        Place::List if !s.tasks.picked.is_empty() => crate::pages::tasklist::shown(s)
            .into_iter()
            .filter(|task| s.tasks.picked.contains(&task.id))
            .collect(),
        Place::List => crate::pages::tasklist::shown(s),
        Place::Board => crate::pages::scrum::shown(s),
        Place::Project(id) => s.store.tasks.iter().filter(|task| task.project_id == Some(id)).collect(),
    }
}

/// Writes the file beside its place first, so a failed save never leaves half a workbook.
pub(super) fn save(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let mut path = path.to_owned();
    if !path.extension().is_some_and(|end| end.eq_ignore_ascii_case("xlsx")) {
        path.as_mut_os_string().push(".xlsx");
    }
    let folder = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut draft = tempfile::NamedTempFile::new_in(folder)?;
    draft.write_all(bytes)?;
    draft.as_file().sync_all()?;
    // The save dialog has already asked whether a file of that name may be replaced.
    draft.persist(&path).map_err(|error| error.error)?;
    Ok(path)
}

/// Exports the tasks of `place`, all tasks for `None`, or a template without any.
fn export(s: &mut App, place: Option<Place>, template: bool, tx: &mut Tx) {
    mark_workspace(s);
    let tasks: Vec<&Task> = match (template, place) {
        (true, _) => Vec::new(),
        (_, Some(place)) => here(s, place),
        (_, None) => s.store.tasks.iter().collect(),
    };
    let count = tasks.len();
    if count == 0 && !template {
        say(s, t("There are no tasks to export here.").to_owned(), None);
        return;
    }
    let bytes = match with_world(s, |world| book::write(&tasks, world, template)) {
        Ok(bytes) => bytes,
        Err(_) => {
            s.store.error = Some(t("The Excel file could not be made.").to_owned());
            return;
        }
    };
    let mut options = rune::FileDialogOptions::new().filter("Excel", &["xlsx"]);
    options.file_name = Some(if template {
        t("vestra-task-template.xlsx").to_owned()
    } else {
        format!("vestra-tasks-{}.xlsx", chrono::Local::now().format("%Y%m%d-%H%M"))
    });
    tx.save_file(options, move |s: &mut App, picked: rune::FileDialogResult, _: &mut Tx| {
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(error) => {
                s.store.error = Some(error.0);
                return;
            }
        };
        match save(&path, &bytes) {
            Ok(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let words = if template {
                    t("Template saved as {0}. Fill in the Tasks sheet, then import it here.").replace("{0}", &name)
                } else {
                    t("{0} tasks exported to {1}.").replace("{0}", &count.to_string()).replace("{1}", &name)
                };
                say(s, words, Some(path));
            }
            Err(_) => {
                s.store.error =
                    Some(t("The file could not be saved. Close it in Excel if it is open, or choose another folder.").to_owned());
            }
        }
    });
}

fn choose(s: &mut App, tx: &mut Tx) {
    s.open = None;
    crate::pages::settings_backup::pick(tx, "Excel", &["xlsx"], |s, paths| {
        if let Some(path) = paths.first() {
            read(s, path);
        }
    });
}

/// Opens the preview of a workbook.
pub(super) fn read(s: &mut App, path: &Path) {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    s.excel = ExcelView {
        name: Some(name),
        said: s.excel.said.take(),
        undo: s.excel.undo.take(),
        ..ExcelView::default()
    };
    // Its size is asked first, so a huge file is never read into memory.
    let bytes = match std::fs::metadata(path) {
        Ok(about) if about.len() > 12 * 1024 * 1024 => {
            Err(t("Documents larger than 12 MB are not supported.").to_owned())
        }
        _ => std::fs::read(path)
            .map_err(|_| t("The file could not be opened. Close it in Excel if it is open, then try again.").to_owned()),
    };
    match bytes.and_then(cells::read).and_then(plan::open) {
        Ok(file) => {
            s.excel.file = Some(file);
            replan(s);
        }
        Err(problem) => s.excel.problem = Some(problem),
    }
}

fn replan(s: &mut App) {
    let made = s
        .excel
        .file
        .as_ref()
        .map(|file| with_world(s, |world| plan::plan(file, world, s.excel.make_missing)));
    if let Some(made) = made {
        s.excel.plan = made;
    }
}

fn close(s: &mut App) {
    s.excel = ExcelView { said: s.excel.said.take(), undo: s.excel.undo.take(), ..ExcelView::default() };
}

fn number(words: &'static str, count: usize) -> String {
    t(words).replace("{0}", &count.to_string())
}

/// Saves the ticked rows, unless the workspace changed since the preview was drawn.
pub(super) fn import(s: &mut App) {
    s.store.refresh_on_focus();
    let old = std::mem::take(&mut s.excel.plan);
    replan(s);
    if s.excel.plan != old {
        s.excel.again = true;
        s.excel.flipped.clear();
        return;
    }
    let items: Vec<Item> = old.items.iter().filter(|item| ticked(&s.excel, item)).cloned().collect();
    if items.is_empty() {
        return;
    }
    let left = old.items.iter().filter(|item| item.kind != Kind::Same).count() - items.len();
    let Some(done) = s.store.write(|connection| plan::apply(connection, &items)) else {
        s.excel.problem = s.store.error.take().map(|error| t(&error).to_owned());
        return;
    };
    let mut parts = Vec::new();
    if !done.made.is_empty() {
        parts.push(number("{0} added", done.made.len()));
    }
    if !done.changed.is_empty() {
        parts.push(number("{0} changed", done.changed.len()));
    }
    if left > 0 {
        parts.push(number("{0} not imported", left));
    }
    let name = s.excel.name.take().unwrap_or_default();
    say(s, format!("{} {}.", t("From {0}:").replace("{0}", &name), parts.join(", ")), None);
    s.excel.undo = Some(done);
    close(s);
}

pub(super) fn undo(s: &mut App) {
    let Some(done) = s.excel.undo.take() else {
        return;
    };
    match s.store.write(|connection| vestra_core::undo_task_import(connection, &done)) {
        Some((back, left)) => {
            let mut words = t("Import undone for {0} tasks. New ones are in Trash.").replace("{0}", &back.to_string());
            if done.made.is_empty() {
                words = t("Import undone for {0} tasks.").replace("{0}", &back.to_string());
            }
            if left > 0 {
                words.push(' ');
                words.push_str(&number("{0} stayed, because they changed after the import.", left));
            }
            say(s, words, None);
        }
        None => s.excel.undo = Some(done),
    }
}

/// The Excel button with its menu.
pub(in crate::pages) fn button(s: &App, k: &Kit, layer: &mut Vec<El>, place: Place) -> El {
    let trigger = btn(Some(&ui::SHEET), "Excel", Look::Outline, true, k)
        .key("excel")
        .child(icon(&ui::CHEVRON_DOWN, 14.0).color(k.c.text_muted))
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            if s.open.as_deref() == Some(MENU) {
                s.open = None;
            } else {
                s.open = Some(MENU.to_owned());
                tx.focus("excel-here", false);
            }
        });
    let menu = Popover::new(MENU)
        .trigger(trigger)
        .open(s.open.as_deref() == Some(MENU))
        .padding(4.0)
        .placement(Placement::BottomStart)
        .on_close(|s: &mut App| s.open = None)
        .label("Excel")
        .width(296.0);
    if s.open.as_deref() != Some(MENU) {
        return menu.build(k, layer);
    }
    let line = |key: &'static str, glyph: &'static Icon, words: String, about: &str| {
        row()
            .key(key)
            .w_full()
            .px(8.0)
            .py(6.0)
            .gap(9.0)
            .items_start()
            .radius(7.0)
            .hover_fill(k.c.hover)
            .focusable(true)
            .press_on_return()
            .role("menuitem")
            .label(words.clone())
            .description(about.to_owned())
            .child(el().h(18.0).center().child(icon(glyph, 14.0).color(k.c.text_muted)))
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .gap(1.0)
                    .child(text(words).font(face(13.0, 500.0).lh(18.0)).color(k.c.text_base).wrap())
                    .child(text(about.to_owned()).font(face(12.0, 400.0).lh(16.0)).color(k.c.text_faint).wrap()),
            )
    };
    let count = here(s, place).len();
    let (words, about) = match place {
        Place::List if !s.tasks.picked.is_empty() => {
            ("Export {0} ticked tasks", "Only the rows you ticked and that the list shows.")
        }
        Place::List => ("Export this list · {0}", "Follows the filter and the order of this page."),
        Place::Board if s.scrum.tab == 1 => ("Export this backlog · {0}", "Follows the project and owner chosen here."),
        Place::Board => ("Export this board · {0}", "Follows the sprint, project and owner chosen here."),
        Place::Project(_) => ("Export this project · {0}", "Every task of the project, archived ones too."),
    };
    let rule = || el().w_full().h(1.0).my(4.0).fill(k.c.border_muted);
    let list = col()
        .w_full()
        .role("menu")
        .label("Excel")
        .focus_group()
        .child(line("excel-here", &ui::DOWNLOAD, number(words, count), t(about)).on_press_tx(
            move |s: &mut App, tx: &mut Tx| {
                s.open = None;
                export(s, Some(place), false, tx);
            },
        ))
        .child(
            line(
                "excel-all",
                &ui::DATABASE,
                number("Export all tasks · {0}", s.store.tasks.len()),
                t("Every project, with done and archived tasks."),
            )
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                s.open = None;
                export(s, None, false, tx);
            }),
        )
        .child(rule())
        .child(
            line(
                "excel-import",
                &ui::UPLOAD_CLOUD,
                t("Import from Excel…").to_owned(),
                t("You see every change before it is saved."),
            )
            .on_press_tx(choose),
        )
        .child(
            line(
                "excel-template",
                &ui::SHEET,
                t("Download template").to_owned(),
                t("An empty workbook with lists and a guide."),
            )
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                s.open = None;
                export(s, None, true, tx);
            }),
        );
    menu.child(list).build(k, layer)
}

/// How the last export or import went, with the way back.
pub(in crate::pages) fn notice(s: &App, k: &Kit) -> Option<El> {
    let said = s.excel.said.as_ref()?;
    let mut line = row()
        .key("excel-said")
        .w_full()
        .min_h(38.0)
        .pl(12.0)
        .pr(6.0)
        .py(5.0)
        .gap(8.0)
        .center_y()
        .radius(10.0)
        .surface(k)
        .role("status")
        .label(said.words.clone())
        .child(icon(&ui::SHEET, 15.0).color(k.c.text_muted))
        .child(
            text(said.words.clone())
                .font(face(13.0, 400.0).lh(18.0))
                .color(k.c.text_base)
                .wrap()
                .grow(1.0)
                .w(0.0),
        );
    if let Some(file) = &said.file {
        let (open, show) = (file.clone(), file.clone());
        line = line
            .child(btn(None, t("Open file"), Look::Outline, true, k).key("excel-open").on_press(move |s: &mut App| {
                if vestra_core::open_in_os(&open).is_err() {
                    s.store.error = Some(t("The file could not be opened.").to_owned());
                }
            }))
            .child(btn(None, t("Show in folder"), Look::Ghost, true, k).key("excel-show").on_press(move |s: &mut App| {
                if vestra_core::reveal_in_os(&show).is_err() {
                    s.store.error = Some(t("The file could not be opened.").to_owned());
                }
            }));
    }
    if s.excel.undo.is_some() {
        line = line.child(btn(Some(&ui::UNDO), t("Undo import"), Look::Outline, true, k).key("excel-undo").on_press(undo));
    }
    Some(line.child(dismiss_button(k).key("excel-dismiss").on_press(|s: &mut App| {
        s.excel.said = None;
        s.excel.undo = None;
    })))
}

fn tone(kind: Kind, k: &Kit) -> (&'static str, Option<Color>) {
    match kind {
        Kind::New => (t("New"), Some(k.c.success.fg)),
        Kind::Change => (t("Changes"), Some(k.c.info.fg)),
        Kind::Same => (t("No change"), None),
        Kind::Error => (t("Needs fixing"), Some(k.c.danger.fg)),
    }
}

/// The start of a long text on one line.
fn short(words: &str) -> String {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 80 { line.chars().take(79).chain(['…']).collect() } else { line }
}

fn facts(item: &Item) -> String {
    let empty = |words: &str| if words.is_empty() { t("empty").to_owned() } else { short(words) };
    let part = |(field, before, after): &(Field, String, String)| {
        if item.kind == Kind::New {
            format!("{}: {}", field.name(), short(after))
        } else {
            format!("{}: {} → {}", field.name(), empty(before), empty(after))
        }
    };
    item.facts.iter().map(part).collect::<Vec<_>>().join(" · ")
}

fn item_row(view: &ExcelView, item: &Item, k: &Kit) -> El {
    let c = &k.c;
    let on = ticked(view, item);
    let line = item.line;
    let can = matches!(item.kind, Kind::New | Kind::Change);
    let mut tick = el().size(16.0, 16.0).radius(4.0).center();
    if on {
        tick = tick.fill(c.bg_contrast).child(icon(&ui::CHECK, 11.0).color(c.text_contrast));
    } else if can {
        tick = tick.border(1.5, c.text_base.alpha(if ui::theme().light { 0.5 } else { 0.38 }));
    }
    let tick = if can {
        ui::press_box(tick, on, 16.0)
            .key(format!("excel-tick-{line}"))
            .label(format!("{} {}", t("Import"), item.title))
            .on_press(move |s: &mut App| {
                if !s.excel.flipped.remove(&line) {
                    s.excel.flipped.insert(line);
                }
            })
    } else {
        tick
    };
    let (word, ink) = tone(item.kind, k);
    let mut words = col().grow(1.0).w(0.0).gap(2.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                text(short(&item.title))
                    .font(face(13.0, 500.0).lh(18.0))
                    .color(if can { c.text_base } else { c.text_muted })
                    .truncate()
                    .grow(1.0)
                    .w(0.0),
            )
            .child(ui::pill(word, ink, k)),
    );
    let note = |words: String, ink: Color| text(words).font(face(12.0, 400.0).lh(17.0)).color(ink).wrap().w_full();
    for why in &item.why {
        words = words.child(note(why.clone(), if can { c.warning.fg } else { c.danger.fg }));
    }
    if can {
        words = words.child(note(facts(item), c.text_muted));
    }
    row()
        .key(format!("excel-row-{line}"))
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .items_start()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(tick)
        .child(
            text(format!("{} {line}", t("Row")))
                .font(face(12.0, 400.0).lh(18.0))
                .color(c.text_faint)
                .w(64.0),
        )
        .child(words)
}

fn aside(words: String, k: &Kit) -> El {
    text(words).font(face(12.0, 400.0).lh(17.0)).color(k.c.text_muted).wrap().w_full()
}

/// The file could not be read: what is wrong, and what to do about it.
fn refused(problem: &str, k: &Kit) -> El {
    col()
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .child(
            text(problem.to_owned())
                .font(face(13.0, 500.0).lh(19.0))
                .color(k.c.danger.fg)
                .wrap()
                .w_full(),
        )
        .child(aside(t("Nothing was saved. Start from the template if you are not sure what the file should look like.").to_owned(), k))
}

/// The preview of a chosen workbook.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>, window: (f32, f32)) {
    let view = &s.excel;
    let Some(name) = &view.name else {
        return;
    };
    let cancel = btn(None, t("Cancel"), Look::Outline, false, k).key("excel-cancel").on_press(close);
    let width = (window.0 - 32.0).clamp(320.0, 820.0);
    let base = || {
        Dialog::new("excel-import", t("Import from Excel"))
            .description(name.clone())
            .width(width)
            .open(true)
            .click_outside(false)
            .close_label(t("Close"))
            .on_close(close)
    };
    if let Some(problem) = &view.problem {
        base()
            .fit()
            .child(refused(problem, k))
            .footer(
                row()
                    .gap(8.0)
                    .flex_wrap()
                    .child(cancel)
                    .child(btn(Some(&ui::SHEET), t("Download template"), Look::Outline, false, k).key("excel-problem-template").on_press_tx(
                        |s: &mut App, tx: &mut Tx| {
                            close(s);
                            export(s, None, true, tx);
                        },
                    ))
                    .child(btn(None, t("Choose another file"), Look::Primary, false, k).key("excel-again").on_press_tx(choose)),
            )
            .build(k, layer);
        return;
    }
    let plan = &view.plan;
    let chosen = plan.items.iter().filter(|item| ticked(view, item)).count();
    let mut tabs = segments(k).role("tablist").child(
        segment(&format!("{} · {}", t("All"), plan.items.len()), view.only.is_none(), k)
            .key("excel-tab-all")
            .on_press(|s: &mut App| s.excel.only = None),
    );
    for (key, kind) in [
        ("excel-tab-new", Kind::New),
        ("excel-tab-change", Kind::Change),
        ("excel-tab-error", Kind::Error),
        ("excel-tab-same", Kind::Same),
    ] {
        let count = plan.count(kind);
        if count > 0 {
            tabs = tabs.child(
                segment(&format!("{} · {count}", tone(kind, k).0), view.only == Some(kind), k)
                    .key(key)
                    .on_press(move |s: &mut App| s.excel.only = Some(kind)),
            );
        }
    }
    let mut top = col().w_full().px(16.0).pt(12.0).pb(10.0).gap(8.0).child(row().w_full().scroll_x().child(tabs));
    if view.again {
        top = top.child(
            aside(t("Something changed in Vestra while this was open. Check the rows again.").to_owned(), k)
                .color(k.c.warning.fg),
        );
    }
    if plan.foreign {
        top = top.child(aside(t("This file came from another workspace, so all its tasks are read as new.").to_owned(), k));
    }
    if let Some(File { ignored, .. }) = &view.file
        && !ignored.is_empty()
    {
        top = top.child(aside(t("Columns Vestra does not read: {0}.").replace("{0}", &short(&ignored.join(", "))), k));
    }
    if !plan.missing.is_empty() {
        let on = view.make_missing;
        let mut tick = el().size(16.0, 16.0).radius(4.0).center().border(1.5, k.c.text_base.alpha(0.45));
        if on {
            tick = tick.fill(k.c.bg_contrast).child(icon(&ui::CHECK, 11.0).color(k.c.text_contrast));
        }
        let words = t("Make the projects and sprints that are not in Vestra yet: {0}")
            .replace("{0}", &short(&plan.missing.join(", ")));
        top = top.child(
            row()
                .key("excel-missing")
                .w_full()
                .gap(9.0)
                .items_start()
                .role("checkbox")
                .checked(on)
                .label(words.clone())
                .focusable(true)
                .press_on_return()
                .child(tick)
                .child(text(words).font(face(13.0, 400.0).lh(18.0)).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .on_press(|s: &mut App| {
                    s.excel.make_missing = !s.excel.make_missing;
                    replan(s);
                }),
        );
    }
    let rows: Rc<[usize]> = plan
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| view.only.is_none_or(|kind| item.kind == kind))
        .map(|(at, _)| at)
        .collect();
    let (count, kit, keys) = (rows.len(), k.clone(), rows.clone());
    let line = move |s: &App, at: usize| {
        rows.get(at).and_then(|at| s.excel.plan.items.get(*at)).map_or_else(el, |item| item_row(&s.excel, item, &kit))
    };
    let list = col()
        .key("excel-rows")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
        .scroll(rune::ScrollSpec::default())
        .child(col().w_full().key("excel-visible").growth(rune::GrowthSpec::default()).virtual_rows(
            count,
            56.0,
            move |s: &App, at| {
                let line = keys.get(at).and_then(|at| s.excel.plan.items.get(*at)).map_or(0, |item| item.line);
                format!("excel-item-{line}").into()
            },
            line,
        ));
    let go = btn(None, &number("Import {0} tasks", chosen), Look::Primary, false, k).key("excel-go");
    let go = if chosen == 0 { go.opacity(0.45).focusable(false) } else { go.on_press(import) };
    base()
        .height((window.1 - 48.0).clamp(320.0, 680.0))
        .child(top)
        .child(list)
        .footer(row().gap(8.0).child(cancel).child(go))
        .build(k, layer);
}
