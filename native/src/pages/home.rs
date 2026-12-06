//! Home: the day at a glance, laid out as the desktop app's overview.

use chrono::{Local, Timelike};
use rune::{El, TextStyle, Tx, col, row, spacer, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Kit, TextInput};
use vestra_core::Task;

use crate::i18n::t;
use crate::ui::{self, day_of, is_open};
use crate::{App, Page};

fn greeting() -> &'static str {
    match Local::now().hour() {
        0..=10 => t("Good morning"),
        11..=18 => t("Good afternoon"),
        _ => t("Good evening"),
    }
}

fn title(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(ui::display(14.0, 800.0))
        .color(k.c.text_base)
}

fn link(words: &'static str, page: Page, k: &Kit) -> El {
    text(t(words))
        .font(TextStyle::new(11.0, 650.0))
        .color(k.c.text_muted)
        .key(words)
        .on_press(move |s: &mut App| s.page = page)
}

fn panel(k: &Kit) -> El {
    ui::card(k).w_full().padding(14.0).gap(10.0)
}

fn capture(s: &mut App, _: &mut Tx) {
    let words = s.new_task.text.trim().to_owned();
    if words.is_empty() {
        return;
    }
    let made = s.store.write(|connection| {
        vestra_core::create_task(
            connection,
            words,
            String::new(),
            "medium".into(),
            None,
            None,
        )
    });
    if made.is_some() {
        s.new_task = rune::TextEdit::new("");
    }
}

fn task_line(task: &Task, k: &Kit) -> El {
    let id = task.id;
    let due = task
        .due_date
        .and_then(day_of)
        .map_or(String::new(), |day| day.format("%-d %b").to_string());
    row()
        .key(format!("home-task-{id}"))
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .child(
            Checkbox::new(false)
                .label(task.title.clone())
                .hide_label()
                .on_toggle(move |s: &mut App| s.toggle_done(id))
                .build(k),
        )
        .child(
            text(task.title.clone())
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .grow(1.0)
                .on_press(move |s: &mut App| s.edit_task(id)),
        )
        .child(text(due).font(k.ty.ui).color(k.c.text_muted))
}

pub fn home(s: &App, k: &Kit, body: El) -> El {
    let c = &k.c;
    let now = ui::today();
    let head = row()
        .w_full()
        .center_y()
        .child(
            col()
                .gap(4.0)
                .child(ui::eyebrow(&now.format("%A, %-d %B").to_string(), k))
                .child(
                    text(greeting())
                        .font(ui::display(22.0, 800.0))
                        .color(c.text_base),
                ),
        )
        .child(spacer())
        .child(
            Button::new(t("Start 25m focus"))
                .variant(ButtonVariant::Outline)
                .on_press_tx(|s: &mut App, tx| {
                    s.page = Page::Focus;
                    if s.timer.running.is_none() {
                        (s.timer.minutes, s.timer.shown) = (25, 25 * 60);
                        s.timer.running =
                            Some((std::time::Instant::now(), Local::now().timestamp()));
                        tx.request_poll();
                    }
                })
                .build(k),
        );
    let bar = row()
        .w_full()
        .h(40.0)
        .px(6.0)
        .center_y()
        .radius(12.0)
        .fill(ui::rgb("#171a21"))
        .border(1.0, c.border_muted)
        .child(
            TextInput::new(&s.new_task)
                .placeholder(t("Quick capture: type a task, then Enter"))
                .width(None)
                .on_edit(|s: &mut App| &mut s.new_task)
                .on_submit(capture)
                .build(k),
        );

    let mut next: Vec<&Task> = s.store.tasks.iter().filter(|task| is_open(task)).collect();
    // Due today first, then what is overdue, then later and undated work.
    next.sort_by_key(|task| {
        let rank = match task.due_date.and_then(day_of) {
            Some(day) if day == now => 0,
            Some(day) if day < now => 1,
            _ => 2,
        };
        (rank, task.due_date.unwrap_or(i64::MAX))
    });
    let undated = next.iter().filter(|task| task.due_date.is_none()).count();
    let mut today = panel(k).grow(1.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(ui::heading(t("Today"), next.len(), k))
            .child(spacer())
            .child(link("Open Today", Page::Today, k)),
    );
    if next.is_empty() {
        today = today.child(ui::muted(t("Nothing due today"), k));
    } else {
        today = today.child(ui::eyebrow(t("Up next"), k));
        today = next
            .iter()
            .take(8)
            .fold(today, |list, task| list.child(task_line(task, k)));
    }
    if undated > 0 {
        today = today.child(spacer()).child(
            row()
                .w_full()
                .pt(10.0)
                .center_y()
                .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
                .child(ui::muted(
                    format!(
                        "{undated} {}",
                        if undated == 1 {
                            t("open task has no due date")
                        } else {
                            t("open tasks have no due date")
                        }
                    ),
                    k,
                ))
                .child(spacer())
                .child(
                    Button::new(t("Open Tasks"))
                        .variant(ButtonVariant::Outline)
                        .on_press(|s: &mut App| s.page = Page::Tasks)
                        .build(k),
                ),
        );
    }

    let sprint = match s
        .store
        .sprints
        .iter()
        .find(|sprint| sprint.status == "active")
        .or(s.store.sprints.first())
    {
        Some(sprint) => {
            let shown = sprint.id;
            let inside: Vec<&Task> = s
                .store
                .tasks
                .iter()
                .filter(|task| task.sprint_id == Some(sprint.id))
                .collect();
            let done = inside.iter().filter(|task| task.status == "done").count();
            panel(k)
                .child(
                    row()
                        .w_full()
                        .child(title(&sprint.name, k))
                        .child(spacer())
                        .child(
                            link("Open Scrum", Page::Scrum, k).on_press(move |s: &mut App| {
                                s.sprint = Some(shown);
                                s.page = Page::Scrum;
                            }),
                        ),
                )
                .child(ui::muted(
                    format!("{done} / {} {}", inside.len(), t("done")),
                    k,
                ))
                .child(ui::bar(done, inside.len(), k))
        }
        None => panel(k)
            .child(
                row()
                    .w_full()
                    .child(title("Sprint", k))
                    .child(spacer())
                    .child(link("Open Scrum", Page::Scrum, k)),
            )
            .child(
                ui::muted(
                    t("No sprint yet. Create one in Scrum to see its progress here."),
                    k,
                )
                .wrap(),
            ),
    };
    let mut recent = panel(k).grow(1.0).child(
        row()
            .w_full()
            .child(title(t("Recently opened"), k))
            .child(spacer())
            .child(link("All", Page::Notes, k)),
    );
    for note in s
        .store
        .notes
        .iter()
        .filter(|note| note.folder != super::ARCHIVE_FOLDER)
        .take(6)
    {
        let id = note.id;
        recent = recent.child(
            row()
                .key(format!("home-note-{id}"))
                .w_full()
                .h(30.0)
                .px(8.0)
                .gap(10.0)
                .center_y()
                .radius(7.0)
                .hover_fill(c.hover)
                .child(rune::icon(&ui::NOTES, 14.0).color(c.text_muted))
                .child(
                    text(note.title.clone())
                        .font(k.ty.ui_medium)
                        .color(c.text_base)
                        .grow(1.0),
                )
                .on_press(move |s: &mut App| {
                    super::open_note(s, id);
                    s.page = Page::Notes;
                }),
        );
    }

    let logged: i64 = s
        .store
        .focus
        .iter()
        .filter(|session| day_of(session.started_at) == Some(now))
        .map(|session| session.seconds)
        .sum();
    let sessions = s
        .store
        .focus
        .iter()
        .filter(|session| day_of(session.started_at) == Some(now))
        .count();
    let focus = panel(k)
        .child(
            row()
                .w_full()
                .child(title("Focus", k))
                .child(spacer())
                .child(link("Open Focus", Page::Focus, k)),
        )
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    text(format!("{}m", logged / 60))
                        .font(ui::display(28.0, 800.0))
                        .color(c.text_base),
                )
                .child(ui::muted(format!("{sessions} {}", t("sessions done")), k)),
        )
        .child(ui::bar(sessions.min(4), 4, k));
    let coming: Vec<&Task> = next
        .iter()
        .filter(|task| task.due_date.and_then(day_of).is_some_and(|day| day >= now))
        .take(4)
        .copied()
        .collect();
    let mut agenda = panel(k).child(
        row()
            .w_full()
            .child(title(t("Agenda"), k))
            .child(spacer())
            .child(link("Calendar", Page::Calendar, k)),
    );
    if coming.is_empty() {
        agenda = agenda.child(ui::muted(t("Nothing coming up."), k));
    }
    agenda = coming
        .iter()
        .fold(agenda, |list, task| list.child(task_line(task, k)));
    let assistant = panel(k)
        .grow(1.0)
        .child(
            row()
                .w_full()
                .child(title("Assistant", k))
                .child(spacer())
                .child(link("Open", Page::Assistant, k)),
        )
        .child(
            ui::muted(
                t("Answers from local notes, tasks, and files. Sources are always shown."),
                k,
            )
            .wrap(),
        );

    let column = |basis: f32| col().grow(basis).w(0.0).min_w(0.0).gap(12.0);
    let grid = row()
        .w_full()
        .gap(12.0)
        .min_h(440.0)
        .child(column(1.25).child(today))
        .child(column(1.0).child(sprint).child(recent))
        .child(column(1.0).child(focus).child(agenda).child(assistant));
    body.child(head).child(bar).child(grid)
}
