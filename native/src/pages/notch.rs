//! Notch: a small always-on-top window with the next task, quick capture and the focus timer.
//! It is the same program started with `notch`, over the same workspace.

use std::time::Instant;

use chrono::Local;
use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};
use vestra_core::Task;

use super::plan::clock;
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};

pub const NOTCH_SIZE: (f32, f32) = (380.0, 148.0);
/// How often the Notch rereads what the main window may have changed.
pub const NOTCH_REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

/// The open task to do next: in progress first, then the earliest due date.
pub fn next_task(tasks: &[Task]) -> Option<&Task> {
    tasks
        .iter()
        .filter(|task| is_open(task))
        .min_by_key(|task| {
            (
                task.status != "in_progress",
                task.due_date.unwrap_or(i64::MAX),
                task.id,
            )
        })
}

fn capture(s: &mut App, _: &mut Tx) {
    let title = s.new_task.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    if s.store
        .write(|connection| {
            vestra_core::create_task(
                connection,
                title,
                String::new(),
                "medium".into(),
                None,
                None,
            )
        })
        .is_some()
    {
        s.new_task = rune::TextEdit::new("");
    }
}

/// Opens the Notch as a second window of this program.
pub fn open_notch(s: &mut App) {
    let started = std::env::current_exe()
        .and_then(|program| std::process::Command::new(program).arg("notch").spawn());
    if let Err(error) = started {
        s.store.error = Some(error.to_string());
    }
}

pub fn notch(s: &App, k: &Kit) -> El {
    let small = |name: &'static str| {
        Button::new(t(name))
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Small)
    };
    let next = next_task(&s.store.tasks);
    let mut head = row().w_full().gap(8.0).center_y();
    head = match next {
        Some(task) => {
            let id = task.id;
            let due = task
                .due_date
                .and_then(day_of)
                .map(|day| day.format("%d %b").to_string());
            head.child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(
                        text(task.title.clone())
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base),
                    )
                    .child(ui::label(
                        due.unwrap_or_else(|| ui::status_label(&task.status).to_owned()),
                        k,
                    )),
            )
            .child(
                small("Done")
                    .on_press(move |s: &mut App| s.toggle_done(id))
                    .build(k)
                    .key("done"),
            )
        }
        None => head.child(el().grow(1.0).child(ui::muted(t("Nothing open"), k))),
    };
    let timer = if s.timer.running.is_some() {
        small("Stop and log").on_press(|s: &mut App| {
            if let Some((started, started_at)) = s.timer.running {
                super::log_focus(s, started_at, started.elapsed().as_secs() as i64);
            }
        })
    } else {
        let task = next.map(|task| task.id);
        small("Focus").on_press_tx(move |s: &mut App, tx| {
            s.timer.task = task;
            s.timer.running = Some((Instant::now(), Local::now().timestamp()));
            tx.request_poll();
        })
    };
    let focus = row()
        .gap(8.0)
        .center_y()
        .child(
            text(clock(s.timer.shown))
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(timer.build(k).key("timer"));
    let capture = TextInput::new(&s.new_task)
        .placeholder(t("Capture a task"))
        .width(None)
        .on_edit(|s: &mut App| &mut s.new_task)
        .on_submit(capture)
        .build(k);
    let mut body = col()
        .w_full()
        .h_full()
        .padding(14.0)
        .gap(10.0)
        .fill(k.c.bg_base)
        .child(head);
    if let Some(error) = &s.store.error {
        body = body.child(text(error.clone()).font(k.ty.ui).color(k.c.danger.fg));
    }
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(row().grow(1.0).child(capture))
            .child(focus),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: i64, status: &str, due: Option<i64>) -> Task {
        Task {
            id,
            status: status.into(),
            due_date: due,
            ..Task::default()
        }
    }

    #[test]
    fn next_task_prefers_work_in_progress_then_the_earliest_due_date() {
        let tasks = [
            task(1, "todo", None),
            task(2, "todo", Some(50)),
            task(3, "done", Some(1)),
            task(4, "todo", Some(20)),
        ];
        assert_eq!(next_task(&tasks).map(|task| task.id), Some(4));
        let tasks = [
            task(1, "todo", Some(5)),
            task(2, "in_progress", None),
            task(3, "cancelled", Some(1)),
        ];
        assert_eq!(next_task(&tasks).map(|task| task.id), Some(2));
        assert!(next_task(&[task(1, "done", None)]).is_none());
    }
}
