//! Every delete asks first: task detail, Archive, own templates, note images, reminders,
//! planning sessions and saved views open the same confirm dialog as a note (#321).

use rune::Runtime;

fn frames(rt: &mut Runtime<crate::App>) {
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn app(dir: &tempfile::TempDir) -> crate::App {
    let mut app = crate::test_app(dir.path());
    app.store
        .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
        .unwrap();
    app
}

fn window(app: crate::App) -> Runtime<crate::App> {
    let mut rt = Runtime::new(app, crate::view, (1440.0, 900.0), rune::Env::new(true, 1.0));
    frames(&mut rt);
    rt
}

fn rect(rt: &Runtime<crate::App>, key: &str) -> Option<[f32; 4]> {
    rt.elements()
        .iter()
        .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
        .map(|el| el.rect)
}

fn label_rect(rt: &Runtime<crate::App>, label: &str) -> Option<[f32; 4]> {
    rt.elements()
        .iter()
        .find(|el| el.label.as_deref() == Some(label) && !el.exiting)
        .map(|el| el.rect)
}

fn click_at(rt: &mut Runtime<crate::App>, rect: Option<[f32; 4]>, what: &str) {
    let [x, y, w, h] = rect.unwrap_or_else(|| panic!("missing {what}"));
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt);
}

fn press(rt: &mut Runtime<crate::App>, key: &str) {
    click_at(rt, rect(rt, key), key);
}

fn press_label(rt: &mut Runtime<crate::App>, label: &str) {
    click_at(rt, label_rect(rt, label), label);
}

fn escape(rt: &mut Runtime<crate::App>) {
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    frames(rt);
}

fn dialog_open(rt: &Runtime<crate::App>) -> bool {
    rect(rt, "note-delete-dialog").is_some()
}

fn shows(rt: &Runtime<crate::App>, words: &str) -> bool {
    rt.elements().iter().any(|el| {
        !el.exiting && (el.text.as_deref() == Some(words) || el.label.as_deref() == Some(words))
    })
}

fn asks(rt: &Runtime<crate::App>, name: &str) -> bool {
    shows(rt, &crate::i18n::t("Delete {0}?").replace("{0}", name))
}

fn focused(rt: &Runtime<crate::App>, key: &str) -> bool {
    rt.elements()
        .iter()
        .any(|el| el.key.as_deref() == Some(key) && el.focused)
}

fn new_task(app: &mut crate::App, title: &str) -> i64 {
    app.store
        .write(|db| {
            vestra_core::create_task(db, title.into(), String::new(), "medium".into(), None, None)
        })
        .unwrap()
        .id
}

// 1. Task detail trash.

fn task_detail() -> (tempfile::TempDir, Runtime<crate::App>, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let id = new_task(&mut app, "Bayar listrik");
    app.page = crate::Page::Tasks;
    app.edit_task(id);
    (dir, window(app), id)
}

fn task_kept(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.store.task(id).is_some()
}

fn task_trashed(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.store.task(id).is_none() && rt.state.store.trash.iter().any(|item| !item.note && item.id == id)
}

#[test]
fn the_task_detail_trash_asks_before_the_task_goes() {
    let (_dir, mut rt, id) = task_detail();
    press(&mut rt, "detail-trash");
    assert!(task_kept(&rt, id), "the task stays until the delete is confirmed");
    assert!(dialog_open(&rt), "the task trash opens the confirm dialog");
    assert!(asks(&rt, "Bayar listrik"), "the dialog names the task");
}

#[test]
fn the_task_detail_dialog_cancels_or_deletes() {
    let (_dir, mut rt, id) = task_detail();
    press(&mut rt, "detail-trash");
    assert!(dialog_open(&rt));
    assert!(focused(&rt, "note-delete-cancel"), "Batal is the default button");
    press(&mut rt, "note-delete-cancel");
    assert!(!dialog_open(&rt));
    assert!(task_kept(&rt, id), "Batal keeps the task");
    press(&mut rt, "detail-trash");
    escape(&mut rt);
    assert!(!dialog_open(&rt), "Esc closes the dialog");
    assert!(task_kept(&rt, id), "Esc keeps the task");
    press(&mut rt, "detail-trash");
    press(&mut rt, "note-delete-confirm");
    assert!(!dialog_open(&rt));
    assert!(task_trashed(&rt, id), "Hapus moves the task to Trash");
}

// 2. Archive -> Delete.

fn archive() -> (tempfile::TempDir, Runtime<crate::App>, i64, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    crate::pages::new_note(&mut app, "Catatan lama", "", "", "isi");
    let note = app.note.expect("the new note is open");
    crate::pages::notes::close_note(&mut app);
    let task = new_task(&mut app, "Tugas lama");
    app.store
        .write(|db| {
            vestra_core::archive_note(db, note)?;
            vestra_core::archive_task(db, task)
        })
        .unwrap();
    app.page = crate::Page::Archive;
    (dir, window(app), note, task)
}

fn in_archive_note(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.store.note(id).is_some_and(|note| note.folder == "Archive")
}

fn note_trashed(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.store.note(id).is_none() && rt.state.store.trash.iter().any(|item| item.note && item.id == id)
}

#[test]
fn the_archive_delete_asks_before_the_item_goes_to_trash() {
    let (_dir, mut rt, note, task) = archive();
    press(&mut rt, "remove");
    assert!(
        in_archive_note(&rt, note) && rt.state.store.task(task).is_some(),
        "nothing leaves Archive until the delete is confirmed"
    );
    assert!(dialog_open(&rt), "Archive's Delete opens the confirm dialog");
    escape(&mut rt);
    assert!(in_archive_note(&rt, note) && rt.state.store.task(task).is_some(), "Esc keeps both");
}

#[test]
fn the_archive_dialog_cancels_or_moves_to_trash() {
    let (_dir, mut rt, note, _task) = archive();
    // The note is the newest archived item? Either row: pick the row by its entry.
    let row_delete = |rt: &Runtime<crate::App>, key: &str| {
        let [_, y, _, h] = rect(rt, key).unwrap_or_else(|| panic!("missing {key}"));
        rt.elements()
            .iter()
            .find(|el| el.key.as_deref() == Some("remove") && !el.exiting && el.rect[1] >= y - 1.0 && el.rect[1] <= y + h)
            .map(|el| el.rect)
    };
    let target = row_delete(&rt, &format!("entry-note-{note}"));
    click_at(&mut rt, target, "archive note delete");
    assert!(dialog_open(&rt));
    assert!(asks(&rt, "Catatan lama"), "the dialog names the archived note");
    press(&mut rt, "note-delete-cancel");
    assert!(in_archive_note(&rt, note), "Batal keeps the archived note");
    let target = row_delete(&rt, &format!("entry-note-{note}"));
    click_at(&mut rt, target, "archive note delete");
    press(&mut rt, "note-delete-confirm");
    assert!(note_trashed(&rt, note), "Hapus moves the archived note to Trash");
}

#[test]
fn the_archive_bulk_move_to_trash_asks_first() {
    let (_dir, mut rt, note, task) = archive();
    press(&mut rt, &format!("pick-note-{note}"));
    press(&mut rt, &format!("pick-task-{task}"));
    press(&mut rt, "bulk-trash");
    assert!(
        in_archive_note(&rt, note) && rt.state.store.task(task).is_some(),
        "the selection stays in Archive until confirmed"
    );
    assert!(dialog_open(&rt), "bulk Move to trash opens the confirm dialog");
    escape(&mut rt);
    assert!(in_archive_note(&rt, note) && rt.state.store.task(task).is_some(), "Esc keeps the selection");
    press(&mut rt, "bulk-trash");
    press(&mut rt, "note-delete-confirm");
    assert!(note_trashed(&rt, note) && task_trashed(&rt, task), "Hapus moves the selection to Trash");
}

// 3. Delete own template.

fn templates() -> (tempfile::TempDir, Runtime<crate::App>) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let mine = serde_json::json!([{
        "id": "custom-7", "name": "Rapat mingguan", "about": "Dari catatan",
        "folder": "Work", "tags": "", "body": "## Agenda"
    }]);
    app.store
        .write(|db| vestra_core::write_setting(db, "custom_templates", &mine.to_string()))
        .unwrap();
    app.page = crate::Page::Templates;
    app.lib.tpl_tab = 2;
    (dir, window(app))
}

fn template_kept(rt: &Runtime<crate::App>) -> bool {
    rt.state
        .store
        .setting("custom_templates")
        .is_some_and(|raw| raw.contains("custom-7"))
}

#[test]
fn deleting_an_own_template_asks_first() {
    let (_dir, mut rt) = templates();
    press(&mut rt, "tpl-custom-7");
    press(&mut rt, "preview-delete");
    assert!(template_kept(&rt), "the template stays until the delete is confirmed");
    assert!(dialog_open(&rt), "Delete template opens the confirm dialog");
    assert!(asks(&rt, "Rapat mingguan"), "the dialog names the template");
    assert!(focused(&rt, "note-delete-cancel"), "Batal is the default button");
    press(&mut rt, "note-delete-cancel");
    assert!(template_kept(&rt), "Batal keeps the template");
    press(&mut rt, "preview-delete");
    escape(&mut rt);
    assert!(template_kept(&rt), "Esc keeps the template");
    press(&mut rt, "preview-delete");
    press(&mut rt, "note-delete-confirm");
    assert!(!dialog_open(&rt));
    assert!(!template_kept(&rt), "Hapus deletes the template");
}

// 4. Delete image in a note.

fn note_image() -> (tempfile::TempDir, Runtime<crate::App>, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(40, 30)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let root = app.store.root.clone().unwrap();
    let file = app
        .store
        .write(|db| vestra_core::import_file_bytes(&root, db, "shot.png", "image/png", &png.into_inner(), "Notes"))
        .unwrap();
    let body = format!("sebelum
{}
sesudah", vestra_core::image_line("shot.png", file.id));
    crate::pages::new_note(&mut app, "Catatan gambar", "", "", &body);
    app.page = crate::Page::Notes;
    (dir, window(app), file.id)
}

fn image_kept(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.note_body.text.contains(&format!("vestra-file:{id})"))
}

#[test]
fn deleting_a_note_image_asks_first() {
    let (_dir, mut rt, id) = note_image();
    press(&mut rt, &format!("note-picture-{id}"));
    press_label(&mut rt, crate::i18n::t("Delete image"));
    assert!(image_kept(&rt, id), "the image stays until the delete is confirmed");
    assert!(dialog_open(&rt), "Delete image opens the confirm dialog");
    assert!(asks(&rt, "shot.png"), "the dialog names the image");
    press(&mut rt, "note-delete-cancel");
    assert!(!dialog_open(&rt));
    assert!(image_kept(&rt, id), "Batal keeps the image");
    press_label(&mut rt, crate::i18n::t("Delete image"));
    escape(&mut rt);
    assert!(image_kept(&rt, id), "Esc keeps the image");
    press_label(&mut rt, crate::i18n::t("Delete image"));
    press(&mut rt, "note-delete-confirm");
    assert!(!image_kept(&rt, id), "Hapus removes the image from the note");
}

// 5. Delete reminder in Today and in Calendar.

fn reminder(page: crate::Page, due: chrono::DateTime<chrono::Local>) -> (tempfile::TempDir, Runtime<crate::App>, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    assert!(crate::pages::notch::add_reminder_at(&mut app, "Telepon ibu".into(), Some(due.timestamp())));
    let id = crate::pages::notch::reminders(&app)[0].0;
    app.page = page;
    // The fixture may cross midnight or a month boundary. Open the actual due date,
    // not today, while retaining all deletion confirmation assertions unchanged.
    if page == crate::Page::Calendar {
        app.cal.selected = due.date_naive();
        app.month = app.cal.selected;
    }
    (dir, window(app), id)
}

fn reminder_kept(rt: &Runtime<crate::App>, id: i64) -> bool {
    crate::pages::notch::reminders(&rt.state).iter().any(|item| item.0 == id)
}

fn reminder_asks_at(page: crate::Page, key: &str, due: chrono::DateTime<chrono::Local>) {
    let (_dir, mut rt, id) = reminder(page, due);
    let key = key.replace("{id}", &id.to_string());
    press(&mut rt, &key);
    assert!(reminder_kept(&rt, id), "the reminder stays until the delete is confirmed");
    assert!(dialog_open(&rt), "the reminder trash opens the confirm dialog");
    assert!(asks(&rt, "Telepon ibu"), "the dialog names the reminder");
    press(&mut rt, "note-delete-cancel");
    assert!(reminder_kept(&rt, id), "Batal keeps the reminder");
    press(&mut rt, &key);
    escape(&mut rt);
    assert!(reminder_kept(&rt, id), "Esc keeps the reminder");
    press(&mut rt, &key);
    press(&mut rt, "note-delete-confirm");
    assert!(!reminder_kept(&rt, id), "Hapus deletes the reminder");
}

fn reminder_asks(page: crate::Page, key: &str) {
    reminder_asks_at(page, key, chrono::Local::now() + chrono::Duration::hours(1));
}

#[test]
fn deleting_a_reminder_in_today_asks_first() {
    reminder_asks(crate::Page::Today, "today-reminder-delete-{id}");
}

#[test]
fn deleting_a_reminder_in_calendar_asks_first() {
    reminder_asks(crate::Page::Calendar, "cal-reminder-delete-{id}");
}

#[test]
fn deleting_tomorrow_reminder_in_calendar_asks_first() {
    use chrono::TimeZone;
    let tomorrow = chrono::Local::now().date_naive().succ_opt().unwrap();
    let due = chrono::Local.from_local_datetime(&tomorrow.and_hms_opt(12, 0, 0).unwrap()).earliest().unwrap();
    reminder_asks_at(crate::Page::Calendar, "cal-reminder-delete-{id}", due);
}

// 6. Delete planning session.

fn session(page: crate::Page, day: chrono::NaiveDate) -> (tempfile::TempDir, Runtime<crate::App>, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let task = new_task(&mut app, "Sesi fokus");
    // The removal control belongs to the displayed local date, even near midnight.
    let start = crate::ui::noon(day).expect("fixture local noon");
    app.store
        .write(|db| {
            db.execute(
                "INSERT INTO work_blocks(task_id,starts_at,ends_at,remind) VALUES(?1,?2,?3,0)",
                rusqlite::params![task, start, start + 1800],
            )
            .map_err(|e| e.to_string())
        })
        .unwrap();
    let id = app.store.planned[0].id;
    app.page = page;
    app.cal.span = crate::pages::calendar::Span::Day;
    if page == crate::Page::Calendar {
        app.cal.selected = day;
        app.month = day;
    }
    (dir, window(app), id)
}

fn session_kept(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.store.planned.iter().any(|block| block.id == id)
}

fn session_asks_at(page: crate::Page, day: chrono::NaiveDate) {
    let (_dir, mut rt, id) = session(page, day);
    let key = format!("remove-block-{id}");
    press(&mut rt, &key);
    assert!(session_kept(&rt, id), "the session stays until the delete is confirmed");
    assert!(dialog_open(&rt), "Remove session opens the confirm dialog");
    assert!(asks(&rt, "Sesi fokus"), "the dialog names the session");
    press(&mut rt, "note-delete-cancel");
    assert!(session_kept(&rt, id), "Batal keeps the session");
    press(&mut rt, &key);
    escape(&mut rt);
    assert!(session_kept(&rt, id), "Esc keeps the session");
    press(&mut rt, &key);
    press(&mut rt, "note-delete-confirm");
    assert!(!session_kept(&rt, id), "Hapus removes the session");
}

#[test]
fn deleting_a_planning_session_in_today_asks_first() {
    session_asks_at(crate::Page::Today, crate::ui::today());
}

#[test]
fn deleting_a_planning_session_in_calendar_asks_first() {
    session_asks_at(crate::Page::Calendar, crate::ui::today());
}

#[test]
fn deleting_tomorrow_planning_session_in_calendar_asks_first() {
    let tomorrow = crate::ui::today().succ_opt().unwrap();
    session_asks_at(crate::Page::Calendar, tomorrow);
}

// 7. Delete saved view.

fn saved_views() -> (tempfile::TempDir, Runtime<crate::App>) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let views = serde_json::json!([
        {"name": "Kerjaan saya", "filter": 0, "sort": 0, "group": 0, "compact": false}
    ]);
    app.store
        .write(|db| vestra_core::write_setting(db, "tasks.saved_views", &views.to_string()))
        .unwrap();
    app.page = crate::Page::Tasks;
    let mut rt = window(app);
    press(&mut rt, "views");
    (dir, rt)
}

fn view_kept(rt: &Runtime<crate::App>) -> bool {
    rt.state
        .store
        .setting("tasks.saved_views")
        .is_some_and(|raw| raw.contains("Kerjaan saya"))
}

#[test]
fn deleting_a_saved_view_asks_first() {
    let (_dir, mut rt) = saved_views();
    press(&mut rt, "remove");
    assert!(view_kept(&rt), "the saved view stays until the delete is confirmed");
    assert!(dialog_open(&rt), "the saved view's delete opens the confirm dialog");
    assert!(asks(&rt, "Kerjaan saya"), "the dialog names the saved view");
    press(&mut rt, "note-delete-cancel");
    assert!(view_kept(&rt), "Batal keeps the saved view");
}

#[test]
fn the_saved_view_dialog_escape_keeps_and_hapus_deletes() {
    let (_dir, mut rt) = saved_views();
    press(&mut rt, "remove");
    escape(&mut rt);
    assert!(view_kept(&rt), "Esc keeps the saved view");
    if rect(&rt, "remove").is_none() {
        press(&mut rt, "views");
    }
    press(&mut rt, "remove");
    assert!(dialog_open(&rt));
    press(&mut rt, "note-delete-confirm");
    assert!(!view_kept(&rt), "Hapus deletes the saved view");
}
