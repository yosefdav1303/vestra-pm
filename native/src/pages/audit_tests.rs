//! What the old audits found, tried in the app as it runs: the window is drawn and pressed, not
//! only its functions called.

use std::path::Path;

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

use crate::{App, Page};

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn window(app: App, size: (f32, f32)) -> Runtime<App> {
    let mut rt = Runtime::new(app, crate::view, size, Env::new(true, 1.0));
    settle(&mut rt);
    rt
}

fn press(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

fn type_in(rt: &mut Runtime<App>, words: &str) {
    for letter in words.chars() {
        press(rt, Key::Text(letter.to_string()));
    }
}

/// Every node a screen reader finds, flat.
fn nodes(rt: &Runtime<App>) -> Vec<Value> {
    fn walk(node: &Value, out: &mut Vec<Value>) {
        match node {
            Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            Value::Object(map) => {
                if map.contains_key("role") {
                    let mut flat = map.clone();
                    flat.remove("children");
                    out.push(Value::Object(flat));
                }
                for (name, inner) in map {
                    if name != "bounds" && name != "actions" {
                        walk(inner, out);
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

fn named<'a>(nodes: &'a [Value], name: &str) -> Option<&'a Value> {
    nodes.iter().find(|node| node["name"] == name)
}

fn click(rt: &mut Runtime<App>, node: &Value) {
    let at = |index: usize| node["bounds"][index].as_f64().unwrap() as f32;
    let (x, y) = (at(0) + at(2) / 2.0, at(1) + at(3) / 2.0);
    rt.pointer_move(x, y);
    settle(rt);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn says(rt: &Runtime<App>, words: &str) -> bool {
    nodes(rt)
        .iter()
        .any(|node| node["name"].as_str().is_some_and(|name| name.contains(words)))
}

/// A workspace with a little of everything: two projects, a sprint each, tasks in every status,
/// notes, a drawn canvas and something in Trash.
fn seeded(root: &Path) -> App {
    let mut s = crate::test_app(root);
    s.store
        .write(|db| {
            let now = chrono::Local::now().timestamp();
            let day = 86_400;
            db.execute_batch(&format!(
                "INSERT INTO settings(key, value, updated_at) VALUES ('native.onboarded', '1', 0);
                 INSERT INTO projects(id, name, description, status, created_at, updated_at) VALUES
                   (1, 'Harbor', 'The harbor site', 'active', 0, 0), (2, 'Lantern', '', 'planned', 0, 0);
                 INSERT INTO sprints(id, project_id, name, goal, status, starts_at, ends_at, created_at, updated_at) VALUES
                   (1, 1, 'Harbor one', 'Ship it', 'active', {a}, {b}, 0, 0), (2, 2, 'Lantern one', '', 'active', {a}, {b}, 0, 0);
                 INSERT INTO tasks(id, title, status, priority, project_id, sprint_id, due_date, start_date, created_at, updated_at) VALUES
                   (1, 'Paint the hull', 'todo', 'high', 1, 1, {now}, {a}, 0, 0),
                   (2, 'Order rope', 'in_progress', 'medium', 1, 1, {b}, {now}, 0, 0),
                   (3, 'Check lamps', 'review', 'urgent', 2, 2, {a}, NULL, 0, 0),
                   (4, 'Old chart', 'done', 'low', 1, 1, {now}, NULL, 0, 0),
                   (5, 'Loose end', 'backlog', 'medium', NULL, NULL, NULL, NULL, 0, 0),
                   (6, 'Set aside', 'cancelled', 'medium', NULL, NULL, NULL, NULL, 0, 0);
                 INSERT INTO notes(id, title, folder, tags, body, updated_at) VALUES
                   (1, 'Tide table', 'Inbox', 'sea', 'high at noon', {now}), (2, 'Crew list', 'Work', '', '- [ ] call Ana', {now});
                 INSERT INTO notes(id, title, folder, tags, body, updated_at, deleted_at) VALUES (3, 'Thrown', 'Inbox', '', 'x', {now}, {now});
                 INSERT INTO canvases(id, name, created_at) VALUES (7, 'Second board', 0);
                 INSERT INTO canvas_items(id, canvas_id, kind, x, y, w, h, text, color, updated_at) VALUES
                   (1, 1, 'sticky', 100, 100, 180, 120, 'before', 'amber', 0),
                   (2, 1, 'sticky', 400, 100, 180, 120, 'other', 'sky', 0),
                   (3, 1, 'stroke', 100, 320, 60, 40, '[[4,4],[50,30]]', '', 0),
                   (4, 7, 'sticky', 100, 100, 180, 120, 'elsewhere', 'amber', 0);",
                a = now - 5 * day,
                b = now + 5 * day,
            ))
            .map_err(|error| error.to_string())
        })
        .unwrap();
    assert_eq!(s.store.error, None);
    s
}

const ROOM: (f32, f32) = (1440.0, 900.0);

#[test]
fn words_typed_on_a_canvas_survive_a_change_of_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    super::show_canvas(&mut s, 1);
    s.board.editing = Some(1);
    s.board.draft = rune::TextEdit::new("before, and more");
    super::show_canvas(&mut s, 7);
    super::show_canvas(&mut s, 1);
    let item = s.store.canvas_items.iter().find(|item| item.id == 1).unwrap();
    assert_eq!(item.text, "before, and more");
}

#[test]
fn a_name_typed_in_settings_is_saved_without_enter() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Settings;
    super::load_settings(&mut s);
    let mut rt = window(s, ROOM);
    let found = nodes(&rt);
    let field = found
        .iter()
        .skip_while(|node| node["name"] != "Your name")
        .find(|node| node["role"] == "text-input")
        .expect("the name field");
    click(&mut rt, field);
    type_in(&mut rt, "Rani");
    let home = named(&nodes(&rt), "Home").cloned().unwrap();
    click(&mut rt, &home);
    assert!(rt.state.page == Page::Home);
    assert_eq!(rt.state.store.setting("native.name").as_deref(), Some("Rani"));
}

#[test]
fn a_task_open_when_vestra_closes_keeps_its_edits() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.edit_task(1);
    s.detail_title = rune::TextEdit::new("Paint the hull twice");
    let mut rt = window(s, ROOM);
    rt.state.page = Page::Tasks;
    assert!(crate::keep_edits(&mut rt.state));
    assert_eq!(rt.state.store.task(1).unwrap().title, "Paint the hull twice");
}

/// A failed save is told on the page where it happened, not only at the foot of the sidebar.
#[test]
fn every_page_says_why_a_change_was_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    super::load_settings(&mut s);
    for (page, name, _, _) in crate::PAGES {
        if matches!(page, Page::Assistant | Page::Settings) {
            continue;
        }
        s.page = page;
        s.store.error = Some("The disk is full".into());
        let rt = window(s, ROOM);
        assert!(says(&rt, "The disk is full"), "{name}");
        s = rt.state;
    }
}

#[test]
fn a_daily_task_from_long_ago_still_shows_on_the_calendar() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.store
        .write(|db| {
            db.execute(
                "INSERT INTO tasks(title, status, priority, recurrence, due_date, created_at, updated_at)
                 VALUES ('Feed the cat', 'todo', 'medium', 'daily', ?1, 0, 0)",
                [chrono::Local::now().timestamp() - 700 * 86_400],
            )
            .map_err(|error| error.to_string())
        })
        .unwrap();
    s.page = Page::Calendar;
    let rt = window(s, ROOM);
    assert!(says(&rt, "Feed the cat"));
}

#[test]
fn a_reminder_with_a_time_that_does_not_exist_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Calendar;
    s.cal.reminder = true;
    s.cal.time = rune::TextEdit::new("25:99");
    s.cal.text = rune::TextEdit::new("Call Ana");
    let mut rt = window(s, ROOM);
    rt.click("cal-add");
    settle(&mut rt);
    assert!(rt.state.store.error.is_some(), "nothing says why it was not added");
    assert_eq!(rt.state.cal.text.text, "Call Ana");
}

#[test]
fn choosing_a_project_in_scrum_leaves_the_other_projects_sprint() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Scrum;
    s.scrum.project = Some(Some(1));
    s.sprint = Some(1);
    let mut rt = window(s, ROOM);
    let chip = nodes(&rt)
        .into_iter()
        .find(|node| node["key"] == "project-2")
        .expect("the Lantern chip");
    click(&mut rt, &chip);
    assert_eq!(rt.state.scrum.project, Some(Some(2)));
    assert_eq!(super::scrum_crumbs(&rt.state).1, "Lantern one");
}

#[test]
fn the_plus_over_the_task_table_always_starts_a_task() {
    for setup in 0..3 {
        let dir = tempfile::tempdir().unwrap();
        let mut s = seeded(dir.path());
        s.page = Page::Tasks;
        match setup {
            0 => s.tasks.group = 1,
            1 => s.tasks.closed = ["p0", "p1", "p2"].map(str::to_owned).into(),
            _ => {
                s.store
                    .write(|db| {
                        db.execute_batch("DELETE FROM tasks")
                            .map_err(|error| error.to_string())
                    })
                    .unwrap();
            }
        }
        let mut rt = window(s, ROOM);
        let plus = named(&nodes(&rt), "New task").cloned().expect("the plus");
        click(&mut rt, &plus);
        type_in(&mut rt, "Tar the deck");
        press(&mut rt, Key::Enter);
        assert!(
            rt.state.store.tasks.iter().any(|task| task.title == "Tar the deck"),
            "setup {setup}: the plus does nothing"
        );
    }
}

#[test]
fn a_bulk_status_no_task_can_take_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Tasks;
    s.tasks.picked = [5].into();
    s.open = Some("bulk-status-menu".into());
    let mut rt = window(s, ROOM);
    // Backlog cannot go straight to Review.
    let choice = nodes(&rt)
        .into_iter()
        .find(|node| node["key"] == "bulk-status-menu-3")
        .expect("Review in the menu");
    click(&mut rt, &choice);
    assert!(rt.state.store.error.is_some());
}

#[test]
fn a_canvas_link_is_made_once_and_never_to_a_stroke() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    super::show_canvas(&mut s, 1);
    let links = |s: &App| {
        s.store
            .canvas_items
            .iter()
            .filter(|item| item.kind == "connector")
            .count()
    };
    for (from, to) in [(1, 2), (1, 2), (2, 1)] {
        super::canvas_tools::link(&mut s, from);
        super::canvas_tools::link(&mut s, to);
    }
    assert_eq!(links(&s), 1);
    for (from, to) in [(1, 3), (3, 2)] {
        super::canvas_tools::link(&mut s, from);
        super::canvas_tools::link(&mut s, to);
        s.board.tools.link_from = None;
    }
    assert_eq!(links(&s), 1);
}

#[test]
fn the_timeline_form_opens_on_today_even_after_midnight() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Timeline;
    let old = crate::ui::today() - chrono::Duration::days(3);
    s.timeline.from = rune_kit::DateFieldState::new(Some(super::date_picker::value(old)));
    let mut rt = window(s, ROOM);
    rt.click("tl-add-open");
    settle(&mut rt);
    let from = super::date_picker::selected(&rt.state.timeline.from);
    assert_eq!(from, Some(crate::ui::today()));
}

/// In the smallest window the layout is made for, no page pushes a control off the right edge.
/// The boards, the task table and the canvas scroll sideways below their headers.
#[test]
fn every_control_stays_inside_a_small_window() {
    let mut out = Vec::new();
    for (page, name, _, _) in crate::PAGES {
        for section in 0..if page == Page::Settings { 8 } else { 1 } {
            let dir = tempfile::tempdir().unwrap();
            let mut s = seeded(dir.path());
            s.store
                .write(|db| {
                    db.execute_batch(
                        "UPDATE projects SET name = 'A project with a rather long name that goes on' WHERE id = 1;
                         UPDATE sprints SET name = 'A sprint with a rather long name that goes on' WHERE id = 1;",
                    )
                    .map_err(|error| error.to_string())
                })
                .unwrap();
            s.page = page;
            super::load_settings(&mut s);
            s.set.section = section;
            s.scrum.project = Some(Some(1));
            let width = 960.0;
            let rt = window(s, (width, 600.0));
            for node in nodes(&rt) {
                let at = |index: usize| node["bounds"][index].as_f64().unwrap_or(0.0) as f32;
                let scrolls = matches!(page, Page::Tasks | Page::Scrum | Page::Canvas) && at(1) > 240.0;
                if at(2) > 0.0 && at(0) + at(2) > width + 1.0 && !scrolls && node["key"] != "board" {
                    out.push(format!("{name} {section}: {} {} {}", node["key"], node["name"], node["bounds"]));
                }
            }
        }
    }
    assert!(out.is_empty(), "{}", out.join("\n"));
}

/// The chat keeps a readable width beside the menus in a small window.
#[test]
fn the_chat_keeps_its_room_in_a_small_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Assistant;
    let rt = window(s, (960.0, 600.0));
    let widest = nodes(&rt)
        .iter()
        .filter(|node| node["role"].as_str().is_some_and(|role| role.contains("input")))
        .filter_map(|node| node["bounds"][2].as_f64())
        .fold(0.0, f64::max);
    assert!(widest >= 400.0, "{widest}");
}

/// Small text reads on every surface of every theme, and the shared colours do in Vestra's own.
#[test]
fn text_stands_out_enough_from_what_it_is_on() {
    let hex = |value: &str| rune::color::hex(value).unwrap();
    let mut out = Vec::new();
    for light in [false, true] {
        for palette in [
            "vestra", "pink", "cursor", "catppuccin", "dracula", "nord", "gruvbox", "tokyonight", "ayu", "one-dark",
            "github",
        ] {
            let k = crate::kit(light, Some(palette));
            let theme = crate::ui::theme();
            let on = [
                ("page", k.c.page),
                ("side", theme.side),
                ("sunk", theme.sunk),
                ("card", k.c.layer_01),
                ("raised", k.c.layer_02),
            ];
            for (what, ink) in [("base", k.c.text_base), ("muted", k.c.text_muted), ("faint", k.c.text_faint)] {
                for (where_, surface) in on {
                    let found = crate::ui::contrast(ink, surface);
                    if found < 4.5 {
                        out.push(format!("{palette} light={light} {what} on {where_}: {found:.2}"));
                    }
                }
            }
            if palette != "vestra" {
                continue;
            }
            for name in ["#6bbfe8", "#f2716b", "#edbe5a", "#a78bfa", "#4fcf8c", "#ff9f5a", "#35b9cf", "#8b95a5"] {
                let tone = crate::ui::rgb(name);
                let share = if light { 0.10 } else { 0.16 };
                let pill = crate::ui::blend(k.c.layer_01, tone, share);
                for (where_, surface) in on.into_iter().take(4).chain([("pill", pill)]) {
                    let found = crate::ui::contrast(tone, surface);
                    if found < 4.5 {
                        out.push(format!("light={light} {name} on {where_}: {found:.2}"));
                    }
                }
            }
            // The box's outline is a mark, not text.
            let box_line = crate::ui::blend(k.c.layer_01, k.c.text_base, if light { 0.5 } else { 0.38 });
            assert!(crate::ui::contrast(box_line, k.c.layer_01) >= 3.0);
        }
    }
    let known = crate::ui::contrast(hex("#ffffff"), hex("#000000"));
    assert!((known - 21.0).abs() < 0.01);
    assert!(out.is_empty(), "{}", out.join("\n"));
}

/// Everything that can be pressed can be reached and named without a mouse, is big enough to
/// press, and no label holds an em dash.
#[test]
fn every_control_can_be_reached_named_and_pressed() {
    let mut out = Vec::new();
    for (page, name, _, _) in crate::PAGES {
        // The chat page is checked by its own tests.
        if matches!(page, Page::Assistant | Page::Search) {
            continue;
        }
        for section in 0..if page == Page::Settings { 8 } else { 1 } {
            let dir = tempfile::tempdir().unwrap();
            let mut s = seeded(dir.path());
            s.page = page;
            super::load_settings(&mut s);
            s.set.section = section;
            let rt = window(s, (1180.0, 760.0));
            for node in nodes(&rt) {
                let has = |action: &str| {
                    node["actions"]
                        .as_array()
                        .is_some_and(|all| all.iter().any(|item| item == action))
                };
                let role = node["role"].as_str().unwrap_or("");
                let label = node["name"].as_str().unwrap_or("");
                let at = format!("{name} {section}: {role} {} {label}", node["key"]);
                if label.contains('\u{2014}') {
                    out.push(format!("em dash {at}"));
                }
                if !has("click") {
                    continue;
                }
                if !has("focus") {
                    out.push(format!("no keyboard {at}"));
                }
                if label.is_empty() {
                    out.push(format!("no name {at}"));
                }
                let tall = node["bounds"][3].as_f64().unwrap_or(0.0);
                if matches!(role, "check-box" | "switch") && tall < 24.0 {
                    out.push(format!("small {at}"));
                }
            }
        }
    }
    assert!(out.is_empty(), "{}", out.join("\n"));
}

#[test]
fn a_menu_is_walked_with_the_arrow_keys() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Tasks;
    let mut rt = window(s, ROOM);
    let chip = nodes(&rt)
        .into_iter()
        .find(|node| node["key"] == "task-status-trigger-1")
        .expect("the status chip");
    click(&mut rt, &chip);
    // From To do, one step down is In progress.
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.store.task(1).unwrap().status, "in_progress");
    assert!(rt.state.open.is_none());
}

#[test]
fn canvas_items_are_moved_sized_and_edited_from_the_keyboard() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Canvas;
    super::show_canvas(&mut s, 1);
    let mut rt = window(s, ROOM);
    let item = |rt: &Runtime<App>| {
        let item = rt.state.store.canvas_items.iter().find(|item| item.id == 1).unwrap();
        (item.x, item.y, item.w, item.h, item.text.clone())
    };
    rt.click("item-1");
    settle(&mut rt);
    let before = item(&rt);
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Down);
    let moved = item(&rt);
    assert_eq!((moved.0, moved.1), (before.0 + 8.0, before.1 + 8.0));
    rt.key(KeyEvent {
        key: Key::Right,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    settle(&mut rt);
    assert_eq!(item(&rt).2, before.2 + 8.0);
    press(&mut rt, Key::Enter);
    type_in(&mut rt, " now");
    press(&mut rt, Key::Escape);
    assert_eq!(item(&rt).4, "before now");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.board.pick, None);
}

/// Leaving a delete button takes its question back: the next press asks again.
#[test]
fn a_permanent_delete_asks_again_after_the_button_is_left() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = seeded(dir.path());
    s.page = Page::Archive;
    s.trash_tab = true;
    let mut rt = window(s, ROOM);
    let find = |rt: &Runtime<App>, name: &str| named(&nodes(rt), name).cloned();
    let delete = find(&rt, "Delete permanently").expect("the delete button");
    click(&mut rt, &delete);
    assert!(find(&rt, "Really delete permanently?").is_some());
    let search = nodes(&rt)
        .into_iter()
        .find(|node| node["role"] == "text-input")
        .expect("the search field");
    click(&mut rt, &search);
    assert!(find(&rt, "Really delete permanently?").is_none());
    assert_eq!(rt.state.store.trash.len(), 1);
    click(&mut rt, &delete);
    let sure = find(&rt, "Really delete permanently?").expect("the question");
    click(&mut rt, &sure);
    assert!(rt.state.store.trash.is_empty());
}

/// The words the interface shows hold no em dash, and every fixed one has an Indonesian text
/// or is a name that stays as it is.
#[test]
fn fixed_words_are_translated_and_hold_no_em_dash() {
    // Pages, sections and product names keep their English name in both languages.
    const NAMES: [&str; 17] = [
        "Tasks", "Settings", "Canvas", "Milestone", "Files", "Folder", "Board", "Appearance",
        "Island", "Glass", "Shortcuts", "Interface", "Creator", "Storage", "Widgets", "Format", "m",
    ];
    fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                files.push(path);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut table = std::fs::read_to_string(root.join("i18n.rs")).unwrap();
    // Excel, learning and the routines panel keep their Indonesian in tables of their own, which
    // `i18n.rs` asks last.
    for more in ["i18n_excel.rs", "i18n_learn.rs", "i18n_routines.rs"] {
        table.push_str(&std::fs::read_to_string(root.join(more)).unwrap());
    }
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut out = Vec::new();
    for path in files {
        let name = path.strip_prefix(&root).unwrap().display().to_string();
        // Vestra Bot has its own words and its own tests.
        if name.ends_with("tests.rs") || name.contains("bot_") || name.contains("assistant") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let source = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        for (number, line) in source.lines().enumerate() {
            let prompt = line.contains("You are a translator");
            if line.contains('\u{2014}') && !line.trim_start().starts_with("//") && !prompt {
                out.push(format!("em dash {name}:{}", number + 1));
            }
        }
        for (start, _) in source.match_indices("t(") {
            let before = source[..start].chars().next_back().unwrap_or(' ');
            if before.is_alphanumeric() || before == '_' || before == '.' {
                continue;
            }
            let Some(rest) = source[start + 2..].trim_start().strip_prefix('"') else {
                continue;
            };
            let Some(words) = rest.split('"').next().filter(|words| !words.ends_with('\\')) else {
                continue;
            };
            if !NAMES.contains(&words) && !table.contains(&format!("\"{words}\"")) {
                out.push(format!("no Indonesian {name}: {words}"));
            }
        }
    }
    assert!(out.is_empty(), "{}", out.join("\n"));
}
