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
