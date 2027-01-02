//! Owner-side Tasks tab. Core Tasks and routine receipts remain authoritative;
//! no duplicate task store, no automatic model dispatch, no Morning Brief dependency.
use super::parts::{Look, btn, face};
use super::{
    assistant,
    bot_do::{Kind, State as DeedState},
    bot_make, bot_remind,
};
use crate::{App, Page, i18n::t, ui};
use chrono::{Local, NaiveDate, TimeZone};
use rune::{El, TextEdit, col, row, spacer, text};
use rune_kit::{Kit, TextInput};
use rusqlite::{TransactionBehavior, params};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct State {
    title: TextEdit,
    due: TextEdit,
    owner: Option<i64>,
    assign: Option<i64>,
    filter: Option<&'static str>,
    error: Option<String>,
}
fn key(id: i64) -> String {
    format!("native.m2.task_owner.{id}")
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn due(text: &str) -> Result<Option<i64>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let day = NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .map_err(|_| "Use a real deadline YYYY-MM-DD.")?;
    let stamp = day
        .and_hms_opt(12, 0, 0)
        .and_then(|v| Local.from_local_datetime(&v).single())
        .ok_or("Invalid local deadline.")?;
    Ok(Some(stamp.timestamp()))
}
fn owner(s: &App, id: Option<i64>) -> Result<(String, Option<i64>), String> {
    let Some(id) = id else {
        return Ok(("User".into(), None));
    };
    let bot = s
        .bot_ui
        .fleet
        .bots
        .iter()
        .find(|b| b.id == id)
        .ok_or("Choose an existing bot.")?;
    if bot.project.is_some_and(|p| {
        !s.store
            .projects
            .iter()
            .any(|x| x.id == p && x.status != "archived")
    }) {
        return Err("Assigned bot's project is unavailable.".into());
    }
    Ok((bot.name.clone(), bot.project))
}
/// One atomic core row + stable owner id. This is assignment/ownership, not a
/// claim the bot has started work or an instruction to call a model.
pub(super) fn create(
    s: &mut App,
    title: &str,
    deadline: &str,
    bot: Option<i64>,
) -> Result<i64, String> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 240 {
        return Err("Enter a task title (1–240 characters).".into());
    }
    let due = due(deadline)?;
    let (name, project) = owner(s, bot)?;
    let assignment = bot
        .map(|id| id.to_string())
        .unwrap_or_else(|| "user".into());
    s.store.write(|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let now=vestra_core::now_unix();
        tx.execute("INSERT INTO tasks(title,description,status,priority,owner,project_id,due_date,needs_triage,created_at,updated_at) VALUES (?1,'','todo','medium',?2,?3,?4,0,?5,?5)",params![title,name,project,due,now]).map_err(err)?;
        let id=tx.last_insert_rowid();vestra_core::add_task_activity(&tx,id,"Task created from Vestra Bot Tasks")?;
        vestra_core::write_setting(&tx,&key(id),&assignment)?;tx.commit().map_err(err)?;Ok(id)
    }).ok_or_else(||s.store.error.clone().unwrap_or_else(||"Task was not saved.".into()))
}
fn assign(s: &mut App, id: i64, bot: Option<i64>) -> Result<(), String> {
    let (name, project) = owner(s, bot)?;
    let value = bot
        .map(|id| id.to_string())
        .unwrap_or_else(|| "user".into());
    s.store
        .write(|db| {
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(err)?;
            let task = vestra_core::get_task(&tx, id)?;
            if task.deleted_at.is_some() || task.status == "cancelled" {
                return Err("Task is no longer active.".into());
            }
            if project.is_some_and(|p| task.project_id != Some(p)) {
                return Err(
                    "The task is outside this bot's project. Move it explicitly before assigning."
                        .into(),
                );
            }
            tx.execute(
                "UPDATE tasks SET owner=?2,updated_at=?3 WHERE id=?1",
                params![id, name, vestra_core::now_unix()],
            )
            .map_err(err)?;
            vestra_core::add_task_activity(&tx, id, "Task owner changed from Vestra Bot Tasks")?;
            vestra_core::write_setting(&tx, &key(id), &value)?;
            tx.commit().map_err(err)
        })
        .ok_or_else(|| {
            s.store
                .error
                .clone()
                .unwrap_or_else(|| "Assignment was not saved.".into())
        })
}
fn status(s: &mut App, id: i64, next: &'static str) {
    let result = s.store.write(|db| {
        let task = vestra_core::get_task(db, id)?;
        if task.deleted_at.is_some() || task.status == "cancelled" {
            return Err("Task no longer active.".into());
        }
        vestra_core::set_task_status(db, id, next.into()).map(|_| ())
    });
    s.bot_ui.m2_tasks.error = result.is_none().then(|| {
        s.store
            .error
            .clone()
            .unwrap_or("Task status not saved.".into())
    });
}
/// Opens the assigned bot with a visible draft. Sending it is a separate
/// user action; no automatic model request or false "working" state.
fn draft_work(s: &mut App, id: i64) {
    let result = (|| -> Result<(), String> {
        let task = s.store.task(id).ok_or("Task not found.")?;
        if task.deleted_at.is_some() || matches!(task.status.as_str(), "done" | "cancelled") {
            return Err("This task is closed.".into());
        }
        let assigned = s
            .store
            .setting(&key(id))
            .and_then(|v| v.parse::<i64>().ok())
            .ok_or("Assign an exact bot first.")?;
        let (_, project) = owner(s, Some(assigned))?;
        if project.is_some_and(|p| task.project_id != Some(p)) {
            return Err("Task is outside the assigned bot's project.".into());
        }
        let title = task.title.clone();
        super::bot_view::open_chat(s, assigned);
        if s.bot_ui.active != assigned
            || s.chat.busy()
            || s.chat.history_locked
            || !s.chat.prompt.text.trim().is_empty()
            || !s.chat.docs.is_empty()
        {
            return Err("Assigned bot has work or an unsent draft. Finish that first.".into());
        }
        s.chat.prompt = TextEdit::new(format!(
            "Work on task #{}: {}. Give me your proposed result and next steps; do not change or send anything without my approval.",
            id, title
        ));
        s.chat.prompt.focused = true;
        Ok(())
    })();
    if let Err(e) = result {
        s.bot_ui.error = Some(e);
    }
}
fn owner_name(s: &App, task: &vestra_core::Task) -> String {
    match s.store.setting(&key(task.id)).as_deref() {
        Some("user") => "User".into(),
        Some(value) => value
            .parse::<i64>()
            .ok()
            .and_then(|id| s.bot_ui.fleet.bots.iter().find(|b| b.id == id))
            .map(|b| b.name.clone())
            .unwrap_or_else(|| format!("{} (bot unavailable)", task.owner)),
        None => {
            if task.owner.trim().is_empty() {
                "User".into()
            } else {
                task.owner.clone()
            }
        }
    }
}
#[derive(Clone)]
enum Source {
    Note(i64),
    Chat(i64, i64, usize),
    Group(super::bot_group::TaskOrigin),
}
fn origins(s: &App) -> HashMap<i64, Source> {
    let mut map = HashMap::new();
    // Read only exact saved host task receipts, not model prose or guesses.
    for bot in &s.bot_ui.fleet.bots {
        let Some(raw) = s
            .store
            .setting(&assistant::bot_key(assistant::CHATS, bot.id))
        else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        for chat in assistant::read_chats(&value) {
            for deed in chat.deeds {
                if deed.state != DeedState::Done {
                    continue;
                }
                if let Kind::Task(ids) = deed.kind {
                    for id in ids {
                        map.entry(id)
                            .or_insert(Source::Chat(bot.id, chat.id, deed.turn));
                    }
                }
            }
        }
    }
    // Notes conversion already keeps an exact source_note_id in the core DB.
    if let Ok(notes) = s.store.read(|db| {
        let mut q = db
            .prepare("SELECT id,source_note_id FROM tasks WHERE source_note_id IS NOT NULL")
            .map_err(err)?;
        let rows = q
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }) {
        for (id, note) in notes {
            map.insert(id, Source::Note(note));
        }
    }
    for origin in super::bot_group::task_source_links(s){
        map.insert(origin.item,Source::Group(origin));
    }
    map
}
fn open_source(s: &mut App, source: Source, tx:&mut rune::Tx) {
    match source {
        Source::Note(id) => {
            if s.store.note(id).is_some_and(|n| n.deleted_at.is_none()) {
                s.page = Page::Notes;
                super::open_note(s, id);
            } else {
                s.bot_ui.m2_tasks.error = Some("Source Note is unavailable.".into());
            }
        }
        Source::Chat(bot, chat, turn) => bot_make::open_chat(s, bot, chat, turn),
        Source::Group(origin) => {
            if let Err(error)=super::bot_group::open_task_source(s,&origin,tx){s.bot_ui.m2_tasks.error=Some(error);}
        }
    }
}
fn group(status: &str) -> &'static str {
    match status {
        "in_progress" => "In progress",
        "review" => "Needs review",
        "done" => "Done",
        _ => "Not started",
    }
}
fn choices(s: &App, k: &Kit, task: Option<i64>) -> El {
    let selected = s.bot_ui.m2_tasks.owner;
    let mut line = row().gap(5.).flex_wrap();
    for (id, name) in std::iter::once((None, "User".to_owned())).chain(
        s.bot_ui
            .fleet
            .bots
            .iter()
            .map(|b| (Some(b.id), b.name.clone())),
    ) {
        line = line.child(
            btn(
                None,
                &name,
                if task.is_none() && selected == id {
                    Look::Outline
                } else {
                    Look::Ghost
                },
                false,
                k,
            )
            .on_press(move |s: &mut App| {
                if let Some(task) = task {
                    match assign(s, task, id) {
                        Ok(()) => {
                            s.bot_ui.m2_tasks.assign = None;
                            s.bot_ui.m2_tasks.error = None;
                        }
                        Err(e) => s.bot_ui.m2_tasks.error = Some(e),
                    }
                } else {
                    s.bot_ui.m2_tasks.owner = id;
                }
            }),
        );
    }
    line
}
pub(super) fn view(s: &App, k: &Kit) -> El {
    let state = &s.bot_ui.m2_tasks;
    let mut body = col()
        .w_full()
        .max_w(900.)
        .gap(12.)
        .child(text("Tasks").font(face(24., 700.)).color(k.c.text_base))
        .child(
            text("Your Tasks across bots and Notes. Assigning a task does not start a model.")
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap(),
        )
        .child(
            TextInput::new(&state.title)
                .width(None)
                .placeholder("Task title")
                .on_edit(|s: &mut App| &mut s.bot_ui.m2_tasks.title)
                .build(k)
                .key("m2-task-title"),
        )
        .child(
            TextInput::new(&state.due)
                .width(None)
                .placeholder("Deadline YYYY-MM-DD (optional)")
                .on_edit(|s: &mut App| &mut s.bot_ui.m2_tasks.due)
                .build(k)
                .key("m2-task-due"),
        )
        .child(
            text("Assign to")
                .font(face(12., 500.))
                .color(k.c.text_muted),
        )
        .child(choices(s, k, None))
        .child(
            btn(Some(&ui::PLUS), "Create task", Look::Primary, false, k)
                .key("m2-task-create")
                .on_press(|s: &mut App| {
                    let (title, due, bot) = (
                        s.bot_ui.m2_tasks.title.text.clone(),
                        s.bot_ui.m2_tasks.due.text.clone(),
                        s.bot_ui.m2_tasks.owner,
                    );
                    match create(s, &title, &due, bot) {
                        Ok(_) => {
                            s.bot_ui.m2_tasks.title = TextEdit::new("");
                            s.bot_ui.m2_tasks.due = TextEdit::new("");
                            s.bot_ui.m2_tasks.error = None;
                        }
                        Err(e) => s.bot_ui.m2_tasks.error = Some(e),
                    }
                }),
        );
    let mut filters = row().gap(6.).flex_wrap();
    for f in [
        None,
        Some("Not started"),
        Some("In progress"),
        Some("Needs review"),
        Some("Done"),
    ] {
        filters = filters.child(
            btn(
                None,
                f.unwrap_or("All"),
                if state.filter == f {
                    Look::Outline
                } else {
                    Look::Ghost
                },
                false,
                k,
            )
            .on_press(move |s: &mut App| s.bot_ui.m2_tasks.filter = f),
        );
    }
    body = body.child(filters);
    if let Some(error) = &state.error {
        body = body.child(text(error.clone()).color(k.c.danger.fg).wrap());
    }
    let sources = origins(s);
    let mut any = false;
    for task in &s.store.tasks {
        if task.deleted_at.is_some()
            || task.status == "cancelled"
            || state.filter.is_some_and(|f| f != group(&task.status))
        {
            continue;
        }
        any = true;
        let id = task.id;
        let mut line = col()
            .w_full()
            .gap(7.)
            .px(12.)
            .py(10.)
            .radius(8.)
            .border_sides([1., 1., 1., 1.], k.c.border_muted);
        let deadline = task
            .due_date
            .and_then(ui::day_of)
            .map(|d| d.to_string())
            .unwrap_or_else(|| "No deadline".into());
        line = line.child(
            row()
                .w_full()
                .center_y()
                .child(
                    col()
                        .grow(1.)
                        .w(0.)
                        .gap(4.)
                        .child(
                            text(task.title.clone())
                                .font(face(14., 650.))
                                .color(k.c.text_base)
                                .wrap(),
                        )
                        .child(
                            text(format!(
                                "{} • {} • {}",
                                group(&task.status),
                                owner_name(s, task),
                                deadline
                            ))
                            .font(face(12., 400.))
                            .color(k.c.text_muted)
                            .wrap(),
                        ),
                )
                .child(spacer())
                .child(
                    btn(None, "Open task", Look::Ghost, false, k)
                        .on_press(move |s: &mut App| s.edit_task(id)),
                ),
        );
        let mut actions = row().gap(5.).flex_wrap().child(
            btn(None, "Assign", Look::Ghost, false, k)
                .key(format!("m2-task-assign-{id}"))
                .on_press(move |s: &mut App| s.bot_ui.m2_tasks.assign = Some(id)),
        );
        if s.store
            .setting(&key(id))
            .and_then(|v| v.parse::<i64>().ok())
            .is_some()
            && ui::is_open(task)
        {
            actions = actions.child(
                btn(None, "Draft bot request", Look::Ghost, false, k)
                    .key(format!("m2-task-draft-{id}"))
                    .on_press(move |s: &mut App| draft_work(s, id)),
            );
        }
        if let Some(source) = sources.get(&id).cloned() {
            let is_group=matches!(&source,Source::Group(_));
            let mut button=btn(None,match &source {
                Source::Note(_) => "Source Note",
                Source::Chat(..) => "Source chat",
                Source::Group(_) => crate::i18n::t("Source group"),
            },Look::Ghost,false,k);
            if is_group{button=button.key(format!("m2-task-source-group-{id}"));}
            actions=actions.child(button.on_press_tx(move |s:&mut App,tx:&mut rune::Tx|open_source(s,source.clone(),tx)));
        }
        for (next, label) in [
            ("todo", "Not started"),
            ("in_progress", "In progress"),
            ("review", "Needs review"),
            ("done", "Done"),
        ] {
            if task.status != next && vestra_core::transition_allowed(&task.status, next) {
                actions = actions.child(
                    btn(None, label, Look::Outline, false, k)
                        .key(format!("m2-task-{id}-{next}"))
                        .on_press(move |s: &mut App| status(s, id, next)),
                );
            }
        }
        line = line.child(actions);
        if state.assign == Some(id) {
            line = line.child(choices(s, k, Some(id))).child(
                btn(None, t("Cancel"), Look::Ghost, false, k)
                    .on_press(|s: &mut App| s.bot_ui.m2_tasks.assign = None),
            );
        }
        body = body.child(line);
    }
    // A routine report already has a durable pending/saved/dismissed receipt.
    // Present this as a review item; never create a second task or alter the
    // report's status without the existing exact report review interaction.
    for run in s.bot_ui.fleet.runs.iter().filter(|r| {
        r.job.is_some()
            && !bot_remind::is_reminder(r)
            && matches!(r.status.as_str(), "pending" | "saved")
    }) {
        let g = if run.status == "pending" {
            "Needs review"
        } else {
            "Done"
        };
        if state.filter.is_some_and(|f| f != g) {
            continue;
        }
        any = true;
        let id = run.id;
        let name = s
            .bot_ui
            .fleet
            .bots
            .iter()
            .find(|b| b.id == run.bot)
            .map_or("Bot unavailable", |b| b.name.as_str());
        // bot_runs.at is milliseconds in both host report writers; core task
        // deadlines are seconds, so don't feed this receipt to ui::day_of.
        let stamp = Local
            .timestamp_millis_opt(run.at)
            .single()
            .map(|moment| moment.date_naive().to_string())
            .unwrap_or_default();
        let mut card = col()
            .w_full()
            .gap(6.)
            .px(12.)
            .py(10.)
            .radius(8.)
            .border_sides([1., 1., 1., 1.], k.c.border_muted)
            .child(
                text(run.title.clone())
                    .font(face(14., 650.))
                    .color(k.c.text_base)
                    .wrap(),
            )
            .child(
                text(format!("Routine • {g} • {name} • {stamp}"))
                    .font(face(12., 400.))
                    .color(k.c.text_muted)
                    .wrap(),
            )
            .child(
                btn(
                    None,
                    if run.status == "pending" {
                        "Review routine output"
                    } else {
                        "Source report"
                    },
                    Look::Outline,
                    false,
                    k,
                )
                .key(format!("m2-routine-{id}"))
                .on_press(move |s: &mut App| bot_remind::open_report(s, id)),
            );
        if let Some(note) = run.note {
            card = card.child(
                btn(None, "Saved Note", Look::Ghost, false, k)
                    .on_press_tx(move |s: &mut App,tx:&mut rune::Tx| open_source(s, Source::Note(note),tx)),
            );
        }
        body = body.child(card);
    }
    if !any {
        body = body.child(text("No tasks in this view.").color(k.c.text_muted));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::bot_view;
    use rune::{Env, Runtime};
    #[test]
    fn actual_tasks_tab_creates_assigns_and_completes_without_morning_brief_change() {
        let root = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(root.path());
        bot_view::load(&mut s);
        let bot = bot_view::change(&mut s, |f, db| {
            f.add(db, "Treasury QA".into(), "Synthetic".into())
        })
        .unwrap();
        s.store
            .write(|db| {
                vestra_core::write_setting(db, "native.onboarded", "1")?;
                Ok(())
            })
            .unwrap();
        bot_view::enter(&mut s, true);
        let mut rt = Runtime::new(s, crate::view, (1100., 700.), Env::new(true, 1.0));
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("bot-m2-tasks").is_none());
        // Exercise retained maintenance/business helpers directly, not the
        // owner-facing chat-only route (which must never open this form).
        bot_view::show_tasks(&mut rt.state);
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("m2-task-create").is_some());
        rt.state.bot_ui.m2_tasks.title = TextEdit::new("Synthetic owned task");
        rt.state.bot_ui.m2_tasks.due = TextEdit::new("2027-01-15");
        rt.state.bot_ui.m2_tasks.owner = Some(bot);
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        rt.click("m2-task-create");
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        let task = rt
            .state
            .store
            .tasks
            .iter()
            .find(|x| x.title == "Synthetic owned task")
            .unwrap();
        let id = task.id;
        assert_eq!(task.owner, "Treasury QA");
        assert_eq!(owner_name(&rt.state, task), "Treasury QA");
        assert_eq!(
            ui::day_of(task.due_date.unwrap()).unwrap().to_string(),
            "2027-01-15"
        );
        assert_eq!(
            rt.state.store.setting(&key(id)).as_deref(),
            Some(bot.to_string().as_str())
        );
        let brief = rt.state.store.setting("native.morning-brief.state");
        let done = format!("m2-task-{id}-done");
        assert!(rt.find(&done).is_some());
        rt.click(&done);
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert_eq!(rt.state.store.task(id).unwrap().status, "done");
        assert_eq!(rt.state.store.setting("native.morning-brief.state"), brief);
        drop(rt);
        let mut reopened = crate::test_app(root.path());
        bot_view::load(&mut reopened);
        assert_eq!(reopened.store.task(id).unwrap().status, "done");
        assert_eq!(
            owner_name(&reopened, reopened.store.task(id).unwrap()),
            "Treasury QA"
        );
    }

    #[test]
    fn note_source_and_scoped_assignment_use_existing_tasks_without_guessing() {
        let root = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(root.path());
        bot_view::load(&mut s);
        let note = s
            .store
            .write(|db| {
                vestra_core::create_note(
                    db,
                    "Fixture note".into(),
                    "Inbox".into(),
                    String::new(),
                    "Synthetic".into(),
                    None,
                    None,
                )
            })
            .unwrap();
        let task = s
            .store
            .write(|db| vestra_core::convert_note_to_task(db, note.id))
            .unwrap();
        assert!(matches!(origins(&s).get(&task.id),Some(Source::Note(id)) if *id==note.id));
        let bot = bot_view::change(&mut s, |f, db| {
            f.add(db, "Finance QA".into(), "Synthetic".into())
        })
        .unwrap();
        assign(&mut s, task.id, Some(bot)).unwrap();
        assert_eq!(owner_name(&s, s.store.task(task.id).unwrap()), "Finance QA");
        assign(&mut s, task.id, None).unwrap();
        assert_eq!(owner_name(&s, s.store.task(task.id).unwrap()), "User");
        assert!(create(&mut s, "No missing bot", "", Some(99999)).is_err());
        assert!(create(&mut s, "Bad date", "2027-02-30", None).is_err());
        assert_eq!(s.store.tasks.len(), 1);
    }

    #[test]
    fn actual_local_routine_report_enters_tasks_for_review_without_duplicate_task() {
        let root = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(root.path());
        bot_view::load(&mut s);
        create(&mut s, "Overdue synthetic invoice", "2025-01-01", None).unwrap();
        s.store
            .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
            .unwrap();
        let job = crate::bots::parse_at(
            "Setiap hari pukul 08:00 cek tugas",
            0,
            &s.store.projects,
            &s.store.tasks,
            None,
            Local::now(),
        )
        .unwrap()
        .unwrap();
        let id = bot_view::change(&mut s, |f, db| f.save_job(db, &job)).unwrap();
        let job = s
            .bot_ui
            .fleet
            .jobs
            .iter()
            .find(|j| j.id == id)
            .unwrap()
            .clone();
        let run = bot_view::change(&mut s, |f, db| f.run_job(db, &job)).unwrap();
        // Known local date, using the actual bot_runs.at schema (milliseconds).
        // Keep the real scheduled report/receipt and only pin its test timestamp.
        let known_at = Local
            .with_ymd_and_hms(2026, 12, 30, 20, 30, 26)
            .single()
            .unwrap()
            .timestamp_millis();
        s.store
            .write(|db| {
                db.execute(
                    "UPDATE bot_runs SET at=?1 WHERE id=?2",
                    params![known_at, run],
                )
                .map(|_| ())
                .map_err(err)
            })
            .unwrap();
        bot_view::load(&mut s);
        assert!(
            s.bot_ui
                .fleet
                .runs
                .iter()
                .any(|r| r.id == run && r.job == Some(id) && r.status == "pending")
        );
        assert_eq!(s.store.tasks.len(), 1);
        bot_view::enter(&mut s, true);
        let mut rt = Runtime::new(s, crate::view, (1440., 900.), Env::new(true, 1.0));
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        // Exercise retained maintenance/business helpers directly, not the
        // owner-facing chat-only route (which must never open this form).
        bot_view::show_tasks(&mut rt.state);
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(
            rt.find(&format!("m2-routine-{run}")).is_some(),
            "pending actual report must appear in Tasks"
        );
        let status = rt
            .elements()
            .into_iter()
            .filter_map(|el| el.text)
            .find(|words| words.starts_with("Routine • Needs review •"));
        assert_eq!(
            status.as_deref(),
            Some("Routine • Needs review • Vestra • 2026-12-30"),
            "actual installed card must format Run.at milliseconds as a local date, not seconds"
        );
        rt.click(&format!("m2-routine-{run}"));
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(
            rt.state
                .bot_ui
                .fleet
                .runs
                .iter()
                .any(|r| r.id == run && r.status == "pending"),
            "opening review is not approval"
        );
        bot_view::change(&mut rt.state, |f, db| f.resolve(db, run, true)).unwrap();
        assert!(
            rt.state
                .bot_ui
                .fleet
                .runs
                .iter()
                .any(|r| r.id == run && r.status == "saved" && r.note.is_some())
        );
        assert_eq!(
            rt.state.store.tasks.len(),
            1,
            "routine review does not duplicate core tasks"
        );
        drop(rt);
        let mut reopened = crate::test_app(root.path());
        bot_view::load(&mut reopened);
        assert!(
            reopened.bot_ui.fleet.runs.iter().any(|r| r.id == run
                && r.status == "saved"
                && r.note.is_some()
                && r.at == known_at)
        );
        assert_eq!(reopened.store.tasks.len(), 1);
        bot_view::enter(&mut reopened, true);
        let mut rt = Runtime::new(reopened, crate::view, (1440., 900.), Env::new(true, 1.0));
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        // Exercise retained maintenance/business helpers directly, not the
        // owner-facing chat-only route (which must never open this form).
        bot_view::show_tasks(&mut rt.state);
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        let status = rt
            .elements()
            .into_iter()
            .filter_map(|el| el.text)
            .find(|words| words.starts_with("Routine • Done •"));
        assert_eq!(
            status.as_deref(),
            Some("Routine • Done • Vestra • 2026-12-30"),
            "saved receipt retains the exact local date after restart"
        );
    }
}
