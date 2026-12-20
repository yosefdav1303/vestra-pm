//! Home: the day at a glance, laid out as the desktop app's overview.

use chrono::{Local, Timelike};
use rune::{El, TextStyle, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::home_widgets as widgets;
use super::parts::{Look, btn, face, page_icon, square_chip};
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

fn short_ago(at: i64) -> String {
    let minutes = (Local::now().timestamp() - at).max(0) / 60;
    if (1440..2880).contains(&minutes) {
        t("yesterday").to_owned()
    } else {
        super::parts::ago(at)
    }
}

fn title(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(ui::display(15.0, 750.0).lh(20.0))
        .color(k.c.text_base)
}

fn panel(k: &Kit) -> El {
    if ui::theme().pink {
        return col().w_full().padding(8.0);
    }
    ui::card(k).w_full().radius(16.0).px(16.0).py(14.0)
}

fn words(message: &str, k: &Kit) -> El {
    text(message.to_owned())
        .font(face(12.5, 400.0).lh(18.0))
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

fn group(label: String, ink: rune::Color, top: f32) -> El {
    el().pt(top).pb(4.0).child(
        text(label.to_uppercase())
            .font(TextStyle {
                tracking: 1.2,
                ..face(10.0, 700.0)
            })
            .color(ink),
    )
}

fn capture(s: &mut App, _: &mut Tx) {
    let mut words = s.new_task.text.trim().to_owned();
    // A typed prefix picks the kind, as in the desktop app.
    for (prefix, kind) in [
        ("/task ", 0),
        ("/note ", 1),
        ("/remind ", 2),
        ("/ingat ", 2),
    ] {
        if let Some(rest) = words.strip_prefix(prefix) {
            (words, s.capture_kind) = (rest.trim().to_owned(), kind);
            break;
        }
    }
    if words.is_empty() {
        return;
    }
    if s.capture_kind == 2 {
        super::notch::add_reminder_at(s, words, None);
        clear_capture(s);
        return;
    }
    if s.capture_kind == 1 {
        super::new_note(s, &words, "Inbox", "", "");
        clear_capture(s);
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
        clear_capture(s);
    }
}

/// Empties the capture box but keeps its keyboard focus, so the next thought types straight
/// in — a fresh TextEdit is unfocused, which used to force a click after every capture.
fn clear_capture(s: &mut App) {
    s.new_task = rune::TextEdit::new("");
    s.new_task.focused = true;
}

fn task_line(task: &Task, dated: bool, focusing: bool, timing: &str, k: &Kit) -> El {
    let id = task.id;
    let done = task.status == "done";
    let mut line = row()
        .key(format!("home-task-{id}"))
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .hover_group()
        .hover_fill(k.c.hover)
        .child(
            el().size(14.0, 14.0)
                .radius(4.0)
                .border(
                    1.5,
                    if done {
                        k.c.success.fg
                    } else {
                        k.c.text_base.alpha(0.34)
                    },
                )
                .fill(if done {
                    k.c.success.fg.alpha(0.2)
                } else {
                    rune::Color::TRANSPARENT
                })
                .role("checkbox")
                .label(task.title.clone())
                .focusable(true)
                .key(format!("home-check-{id}"))
                .on_press(move |s: &mut App| s.toggle_done(id)),
        )
        .child({
            let title = text(task.title.clone())
                .font(face(12.5, 600.0))
                .color(if done { k.c.text_muted } else { k.c.text_base })
                .truncate()
                .grow(1.0)
                .w(0.0)
                .key(format!("home-open-{id}"));
            if done {
                title
                    .strike(0, task.title.len(), None)
                    .on_press(move |s: &mut App| s.edit_task(id))
            } else {
                title.on_press(move |s: &mut App| s.edit_task(id))
            }
        });
    // Today's rows already grow a little timer on hover; Home's do the same (SIT 14).
    if focusing {
        line = line.child(
            row()
                .h(20.0)
                .px(6.0)
                .gap(4.0)
                .center_y()
                .radius(6.0)
                .fill(ui::rgb("#fbbf24").alpha(0.15))
                .child(icon(&ui::TIMER, 11.0).color(ui::rgb("#fbbf24")))
                .child(
                    text(timing.to_owned())
                        .font(face(10.5, 650.0))
                        .color(ui::rgb("#fbbf24")),
                )
                .key(format!("home-timing-{id}")),
        );
    } else if !done {
        line = line.child(
            row()
                .size(22.0, 22.0)
                .center()
                .radius(6.0)
                .hover_fill(k.c.layer_02)
                .role("button")
                .label(format!("{}: {}", t("Start focus"), task.title))
                .focusable(true)
                .group_opacity(0.0, 1.0)
                .key(format!("home-focus-{id}"))
                .child(icon(&ui::TIMER, 13.0).color(k.c.text_muted))
                .press_on_return()
                .on_press(move |s: &mut App| super::planning::focus(s, id)),
        );
    }
    if dated {
        let due = task
            .due_date
            .and_then(day_of)
            .map_or(String::new(), |day| super::date_picker::short_day(day));
        line = line.child(text(due).font(face(12.5, 400.0)).color(k.c.text_muted));
    } else {
        if let Some(at) = task.due_date {
            let due = super::calendar::clock(at);
            let late = day_of(at).is_some_and(|day| day < ui::today());
            line = line.child(text(due).font(face(12.5, 500.)).color(if late && !done {
                k.c.danger.fg
            } else {
                k.c.text_muted
            }));
            if late && !done {
                line = line.child(
                    btn(None, t("Reschedule"), Look::Outline, true, k)
                        .key(format!("home-move-{id}"))
                        .on_press(move |s: &mut App| {
                            super::planning::reschedule(s, id, ui::today())
                        }),
                );
            }
        }
    }
    line
}

pub fn home(s: &App, k: &Kit, body: El) -> El {
    let c = &k.c;
    let pink = ui::theme().pink;
    let now = ui::today();
    let name = s.store.setting("native.name").unwrap_or_default();
    let hello = if name.trim().is_empty() {
        greeting().to_owned()
    } else {
        format!("{}, {}", greeting(), name.trim())
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            col()
                .gap(2.0)
                .child(ui::eyebrow(&super::calendar::long_label(now), k))
                .child(
                    text(hello)
                        .font(ui::display(26.0, 800.0).lh(31.0))
                        .color(c.text_base),
                ),
        )
        .child(spacer())
        .child(
            btn(
                Some(&ui::SLIDERS),
                t("Customize widgets"),
                Look::Outline,
                false,
                k,
            )
            .key("home-widgets")
            .on_press(|s: &mut App| {
                s.open = match s.open.as_deref() {
                    Some(widgets::MENU) => None,
                    _ => Some(widgets::MENU.to_owned()),
                };
            }),
        );
    let kinds = ["/task", "/note", "/remind"].iter().enumerate().fold(
        row().gap(8.0).center_y(),
        |line, (index, name)| {
            let on = usize::from(s.capture_kind) == index;
            let mut chip = el()
                .h(19.0)
                .px(7.0)
                .center()
                .radius(5.0)
                .role("button")
                .label((*name).to_owned())
                .focusable(true)
                .child(
                    text((*name).to_owned())
                        .font(face(10.5, 650.0))
                        .color(if on { c.text_base } else { c.text_muted }),
                );
            if on {
                chip = chip.fill(c.text_base.alpha(0.14));
            }
            line.child(
                chip.key(format!("home-kind-{index}"))
                    .on_press(move |s: &mut App| s.capture_kind = index as u8),
            )
        },
    );
    let bar = row().w_full().h(48.0).px(14.0).gap(8.0).center_y();
    let bar = if pink {
        bar.radius(8.0).fill(c.layer_01)
    } else {
        bar.radius(15.0).linear_gradient(
            std::f32::consts::PI,
            [(0.0, ui::rgb("#1c1f26")), (1.0, ui::rgb("#111112"))],
        )
    };
    let bar = bar
        .border(1.0, c.border_muted)
        .child(
            el().size(20.0, 20.0)
                .center()
                .radius(5.0)
                .hover_fill(c.hover)
                .role("button")
                .label(t("Add capture"))
                .focusable(true)
                .press_on_return()
                .child(icon(&ui::PLUS, 15.0).color(c.text_faint))
                .on_press_tx(capture),
        )
        .child(
            row().grow(1.0).w(0.0).child(
                TextInput::new(&s.new_task)
                    .plain()
                    .placeholder(t(
                        "Quick capture: type a task, note, or reminder, then Enter",
                    ))
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.new_task)
                    .on_submit(capture)
                    .build(k)
                    .key("home-capture"),
            ),
        )
        .child(kinds)
        .child(
            el().px(5.0)
                .py(3.0)
                .radius(5.0)
                .fill(c.text_base.alpha(0.04))
                .border(1.0, c.text_base.alpha(0.16))
                .role("button")
                .label(t("Add capture"))
                .focusable(true)
                .press_on_return()
                .hover_fill(c.hover)
                .child(
                    text("Enter")
                        .font(face(10.0, 600.0).lh(10.0))
                        .color(c.text_muted),
                )
                .on_press_tx(capture),
        );

    let open: Vec<&Task> = s.store.tasks.iter().filter(|task| is_open(task)).collect();
    let dated = |keep: &dyn Fn(chrono::NaiveDate) -> bool| -> Vec<&Task> {
        let mut found: Vec<&Task> = open
            .iter()
            .filter(|task| task.due_date.and_then(day_of).is_some_and(keep))
            .copied()
            .collect();
        found.sort_by_key(|task| task.due_date);
        found
    };
    let mut overdue = dated(&|day| day < now);
    // Tasks finished today stay on the list, struck through, as Today shows them: a row
    // that vanishes the moment it is checked feels like the click deleted it.
    let mut due = dated(&|day| day == now);
    let mut finished: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| {
            task.status == "done" && task.due_date.and_then(day_of).is_some_and(|day| day <= now)
        })
        .collect();
    finished.sort_by_key(|task| task.due_date);
    due.extend(finished);
    let later = dated(&|day| day > now);
    let undated = open.iter().filter(|task| task.due_date.is_none()).count();
    let planned = overdue.len() + due.iter().filter(|task| is_open(task)).count();
    let active = s.timer.running.is_some() || s.timer.paused.is_some();
    let next = s
        .timer
        .task
        .filter(|_| active)
        .and_then(|id| s.store.task(id))
        .or_else(|| {
            open.iter()
                .copied()
                .filter(|task| {
                    task.status == "in_progress"
                        || task.due_date.and_then(day_of).is_some_and(|d| d <= now)
                })
                .min_by_key(|task| {
                    (
                        task.status != "in_progress",
                        task.due_date.unwrap_or(i64::MAX),
                    )
                })
        });
    let mut today = col().w_full().gap(8.).child(
        row()
            .w_full()
            .gap(8.0)
            .pb(6.0)
            .center_y()
            .child(title(
                if next.is_some() {
                    t("Continue working")
                } else {
                    t("Today")
                },
                k,
            ))
            .child(
                el().h(19.0)
                    .px(7.0)
                    .center()
                    .radius(10.0)
                    .fill(c.layer_02)
                    .child(
                        text(format!(
                            "{planned} {}",
                            if planned == 1 { t("task") } else { t("tasks") }
                        ))
                        .font(face(10.5, 650.0))
                        .color(c.text_muted),
                    ),
            )
            .child(spacer())
            .child(
                btn(None, t("Open Today"), Look::Ghost, true, k)
                    .child(icon(&ui::ARROW_UP_RIGHT, 13.0).color(c.text_muted))
                    .key("home-open-today")
                    .on_press(|s: &mut App| s.page = Page::Today),
            ),
    );
    if let Some(task) = next {
        let id = task.id;
        let due_str = task
            .due_date
            .map(|at| {
                format!(
                    "{} · {} {}",
                    t("Due"),
                    super::date_picker::display(day_of(at).unwrap_or(now)),
                    super::calendar::clock(at)
                )
            })
            .unwrap_or_default();
        let caption = if active {
            t("Open Focus").to_owned()
        } else {
            format!("{} {} {}", t("Start focus"), s.timer.minutes, t("min"))
        };
        let mut hero = ui::card(k)
            .w_full()
            .radius(if pink { 8.0 } else { 16.0 })
            .padding(if pink { 19.0 } else { 22.0 })
            .gap(14.)
            .child(
                row()
                    .w_full()
                    .child(ui::muted(
                        s.store.project_name(task.project_id).unwrap_or(""),
                        k,
                    ))
                    .child(spacer())
                    .child(ui::muted(ui::status_label(&task.status), k)),
            )
            .child(
                text(task.title.clone())
                    .font(ui::display(23., 750.))
                    .color(c.text_base)
                    .w_full()
                    .truncate()
                    .role("button")
                    .label(task.title.clone())
                    .focusable(true)
                    .press_on_return()
                    .key("home-current")
                    .on_press(move |s: &mut App| s.edit_task(id)),
            );
        if let Some(line) = task.description.lines().next() {
            hero = hero.child(
                text(line.to_owned())
                    .font(face(14., 450.))
                    .color(c.text_muted)
                    .truncate(),
            );
        }
        today = today.child(
            hero.child(
                row()
                    .w_full()
                    .pt(14.)
                    .gap(8.)
                    .center_y()
                    .child(ui::muted(due_str, k).grow(1.).min_w(0.).truncate())
                    .child(
                        btn(Some(&ui::TIMER), &caption, Look::Primary, false, k)
                            .key("home-focus")
                            .on_press(move |s: &mut App| super::planning::focus(s, id)),
                    ),
            ),
        );
        overdue.retain(|v| v.id != id);
        due.retain(|v| v.id != id);
    } else {
        today = today.child(
            btn(
                Some(&ui::TIMER),
                if active {
                    t("Open Focus")
                } else {
                    t("Start focus")
                },
                Look::Outline,
                false,
                k,
            )
            .key("home-focus")
            .on_press(move |s: &mut App| {
                if !active {
                    s.timer.task = None;
                    s.timer.on_break = false;
                    s.timer.start();
                }
                s.page = Page::Focus;
            }),
        );
    }
    let focusing = s.timer.running.is_some();
    let focus_task = s.timer.task;
    let timing = super::focus::clock(s.timer.shown);
    if !overdue.is_empty() {
        today = today.child(group(
            format!("{} {}", t("Overdue ·"), overdue.len()),
            c.danger.fg,
            4.0,
        ));
        today = overdue.iter().take(3).fold(today, |list, task| {
            list.child(task_line(
                task,
                false,
                focusing && focus_task == Some(task.id),
                &timing,
                k,
            ))
        });
    }
    if !due.is_empty() {
        today = today.child(group(
            format!("{} {}", t("Due today ·"), due.len()),
            ui::rgb("#fbbf24"),
            10.0,
        ));
        today = due.iter().take(4).fold(today, |list, task| {
            list.child(task_line(
                task,
                false,
                focusing && focus_task == Some(task.id),
                &timing,
                k,
            ))
        });
    }
    if !later.is_empty() {
        today = today.child(group(
            format!("{} {}", t("Up next ·"), later.len().min(3)),
            c.text_faint,
            10.0,
        ));
        today = later.iter().take(3).fold(today, |list, task| {
            list.child(task_line(
                task,
                true,
                focusing && focus_task == Some(task.id),
                &timing,
                k,
            ))
        });
    }
    if next.is_none() && planned == 0 && later.is_empty() {
        today = today.child(el().w_full().py(8.0).child(words(
            t("No tasks with a due date yet. Set dates from Tasks or Calendar."),
            k,
        )));
    }
    today = today
        .child(spacer())
        .child(el().w_full().h(1.0).fill(c.border_muted))
        .child(
            row()
                .w_full()
                .pt(8.0)
                .gap(8.0)
                .center_y()
                .child(icon(&ui::INBOX, 15.0).color(c.text_muted))
                .child(
                    text(if undated > 0 {
                        format!("{undated} {}", t("open tasks have no due date"))
                    } else {
                        t("Every open task has a due date").to_owned()
                    })
                    .font(face(12.5, 400.0))
                    .color(c.text_base)
                    .truncate()
                    .grow(1.0)
                    .w(0.0),
                )
                .child(
                    btn(None, t("Open Tasks"), Look::Outline, true, k)
                        .key("home-open-tasks")
                        .on_press(|s: &mut App| s.page = Page::Tasks),
                ),
        );

    let sprint = match s
        .store
        .sprints
        .iter()
        .find(|sprint| sprint.status == "active")
        .or(s.store.sprints.first())
    {
        Some(sprint) => {
            let inside: Vec<&Task> = s
                .store
                .tasks
                .iter()
                .filter(|task| task.sprint_id == Some(sprint.id))
                .collect();
            let count = |status: &str| inside.iter().filter(|task| task.status == status).count();
            let done = count("done");
            let share = if inside.is_empty() {
                0
            } else {
                done * 100 / inside.len()
            };
            let legend = [
                ("Backlog", count("backlog"), "#8b95a5"),
                ("To do", count("todo"), "#60a5fa"),
                ("In progress", count("in_progress"), "#fbbf24"),
                ("Review", count("review"), "#a78bfa"),
                ("Done", done, "#4ade80"),
            ]
            .iter()
            .fold(
                row().w_full().gap(14.0).pt(12.0).flex_wrap(),
                |line, (name, total, tone)| {
                    line.child(
                        row()
                            .gap(6.0)
                            .center_y()
                            .child(el().size(7.0, 7.0).radius(4.0).fill(ui::rgb(tone)))
                            .child(
                                text(format!("{name} {total}"))
                                    .font(face(11.5, 400.0))
                                    .color(c.text_muted),
                            ),
                    )
                },
            );
            let active = sprint.status == "active";
            panel(k)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(title(&sprint.name, k))
                        .child(
                            el().h(19.0)
                                .px(7.0)
                                .center()
                                .radius(10.0)
                                .fill(if active {
                                    ui::rgb("#4ade80").alpha(0.14)
                                } else {
                                    c.layer_02
                                })
                                .child(
                                    text(if active {
                                        t("active").to_owned()
                                    } else {
                                        sprint.status.clone()
                                    })
                                    .font(face(10.5, 650.0))
                                    .color(if active {
                                        ui::rgb("#4ade80")
                                    } else {
                                        c.text_muted
                                    }),
                                ),
                        ),
                )
                .child(el().w_full().pt(4.0).pb(12.0).child(words(
                    &format!(
                        "Goal: {}",
                        if sprint.goal.is_empty() {
                            t("not set.")
                        } else {
                            &sprint.goal
                        }
                    ),
                    k,
                )))
                .child(
                    row()
                        .w_full()
                        .pb(6.0)
                        .child(
                            text(format!(
                                "{done} {} {} {}",
                                t("of"),
                                inside.len(),
                                if inside.len() == 1 {
                                    t("task")
                                } else {
                                    t("tasks")
                                }
                            ))
                            .font(face(12.5, 400.0))
                            .color(c.text_base),
                        )
                        .child(spacer())
                        .child(
                            text(format!("{share}%"))
                                .font(face(12.5, 700.0))
                                .color(c.text_base),
                        ),
                )
                .child(ui::bar(done, inside.len(), k))
                .child(legend)
        }
        None => panel(k)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .child(title("Sprint", k))
                    .child(spacer())
                    .child(
                        btn(None, t("Create sprint"), Look::Outline, true, k)
                            .key("home-create-sprint")
                            .on_press(|s: &mut App| {
                                s.page = Page::Scrum;
                                s.scrum.form = true;
                            }),
                    ),
            )
            .child(el().w_full().pt(4.0).child(words(
                t("No sprint yet. Create one in Scrum to see its progress here."),
                k,
            ))),
    };

    // Pages and files together, newest first.
    let mut opened: Vec<(i64, String, Option<i64>)> = s
        .store
        .notes
        .iter()
        .filter(|note| note.folder != super::ARCHIVE_FOLDER)
        .map(|note| (note.updated_at, note.title.clone(), Some(note.id)))
        .chain(
            s.store
                .files
                .iter()
                .map(|file| (file.updated_at, file.name.clone(), None)),
        )
        .collect();
    opened.sort_by_key(|(at, _, _)| std::cmp::Reverse(*at));
    let mut recent = panel(k).grow(1.0).gap(2.0).child(
        row()
            .w_full()
            .pb(6.0)
            .center_y()
            .child(title(t("Recently opened"), k))
            .child(spacer())
            .child(
                btn(None, t("All"), Look::Ghost, true, k)
                    .key("home-all-notes")
                    .on_press(|s: &mut App| s.page = Page::Notes),
            ),
    );
    if opened.is_empty() {
        recent = recent.child(words(t("No pages or files yet."), k));
    }
    for (index, (at, name, note)) in opened.into_iter().take(6).enumerate() {
        recent = recent.child(
            row()
                .key(format!("home-recent-{index}"))
                .w_full()
                .h(30.0)
                .px(8.0)
                .gap(10.0)
                .center_y()
                .radius(7.0)
                .hover_fill(c.hover)
                .role("button")
                .label(name.clone())
                .focusable(true)
                .child(if pink {
                    icon(&ui::NOTES, 15.0).color(c.text_faint)
                } else {
                    page_icon(&ui::NOTES, k)
                })
                .child(
                    text(name)
                        .font(face(12.5, 600.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    text(short_ago(at))
                        .font(face(12.5, 400.0))
                        .color(c.text_faint),
                )
                .on_press(move |s: &mut App| match note {
                    Some(id) => {
                        super::open_note(s, id);
                        s.page = Page::Notes;
                    }
                    None => s.page = Page::Files,
                }),
        );
    }

    let on_day = |day: chrono::NaiveDate| {
        s.store
            .focus
            .iter()
            .filter(move |session| day_of(session.started_at) == Some(day))
    };
    let logged: i64 = on_day(now).map(|session| session.seconds).sum();
    let sessions = on_day(now).count();
    let mut streak = 0;
    let mut day = now;
    while on_day(day).next().is_some() {
        streak += 1;
        match day.pred_opt() {
            Some(before) => day = before,
            None => break,
        }
    }
    let pips = (0..4).fold(row().w_full().gap(5.0).pt(10.0), |line, index| {
        line.child(el().grow(1.0).h(6.0).radius(3.0).fill(if index < sessions {
            if pink {
                c.bg_contrast
            } else {
                ui::rgb("#4ade80")
            }
        } else if pink {
            c.border_muted
        } else {
            c.layer_02
        }))
    });
    let focus = panel(k)
        .child(
            row()
                .w_full()
                .center_y()
                .child(title("Focus", k))
                .child(spacer())
                .child(
                    text(t("Target 4 sessions"))
                        .font(face(12.5, 400.0))
                        .color(c.text_muted),
                ),
        )
        .child(
            row()
                .gap(14.0)
                .pt(10.0)
                .center_y()
                .child(
                    text(if logged >= 3600 {
                        format!("{}h {}m", logged / 3600, logged % 3600 / 60)
                    } else {
                        format!("{}m", logged / 60)
                    })
                    .font(ui::display(28.0, 700.0).lh(40.0))
                    .color(c.text_base),
                )
                .child(
                    text(format!(
                        "{sessions} {}\n{streak} {}",
                        t("sessions done"),
                        if streak == 1 {
                            t("day in a row")
                        } else {
                            t("days in a row")
                        }
                    ))
                    .font(face(12.0, 400.0).lh(17.0))
                    .color(c.text_muted),
                ),
        )
        .child(pips);
    let mut agenda = panel(k).child(
        row()
            .w_full()
            .pb(8.0)
            .center_y()
            .child(title("Agenda", k))
            .child(spacer())
            .child(
                btn(None, "Calendar", Look::Ghost, true, k)
                    .key("home-calendar")
                    .on_press(|s: &mut App| s.page = Page::Calendar),
            ),
    );
    let mut events = super::notch::reminders(s)
        .into_iter()
        .filter(|r| r.2.and_then(day_of).is_none_or(|d| d >= now))
        .map(|(_, words, time)| (time, words, ui::rgb("#edbe5a")))
        .collect::<Vec<_>>();
    events.extend(
        open.iter()
            .filter(|task| task.due_date.and_then(day_of).is_some_and(|d| d >= now))
            .map(|task| (task.due_date, task.title.clone(), c.text_base)),
    );
    events.extend(
        s.store
            .planned
            .iter()
            .filter(|b| day_of(b.start) == Some(now))
            .map(|b| (Some(b.start), format!("Focus · {}", b.title), c.success.fg)),
    );
    events.sort_by_key(|event| event.0.unwrap_or(i64::MAX));
    if events.is_empty() {
        agenda = agenda.child(words(t("Nothing coming up."), k));
    }
    for (at, name, tone) in events.into_iter().take(5) {
        let when = at
            .map(|time| match day_of(time) {
                Some(day) if day != now => super::date_picker::short_day(day),
                _ => super::calendar::clock(time),
            })
            .unwrap_or_default();
        agenda = agenda.child(
            row()
                .w_full()
                .min_h(34.)
                .center_y()
                .gap(10.)
                .child(ui::muted(when, k).w(52.))
                .child(el().size(6., 6.).radius(3.).fill(tone))
                .child(
                    text(name)
                        .font(face(13., 550.))
                        .color(c.text_base)
                        .grow(1.)
                        .w(0.)
                        .truncate(),
                ),
        );
    }
    let prompts = [
        "Summarize the active sprint",
        "What needs review?",
        "Draft a retro",
    ];
    let chips = |names: &[&'static str]| {
        names.iter().fold(row().gap(6.0), |line, name| {
            let name = *name;
            line.child(
                square_chip(t(name).to_owned(), k)
                    .role("button")
                    .label(t(name).to_owned())
                    .focusable(true)
                    .key(format!("home-prompt-{name}"))
                    .on_press(move |s: &mut App| {
                        s.chat.prompt = rune::TextEdit::new(t(name));
                        s.page = Page::Assistant;
                        super::assistant::ask(s, false);
                    }),
            )
        })
    };
    let assistant = panel(k)
        .grow(1.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(title("Assistant", k))
                .child(spacer())
                .child(icon(&ui::WAND, 15.0).color(c.text_muted)),
        )
        .child(words(
            t("Answers from local notes, tasks, and files. Sources are always shown."),
            k,
        ))
        .child(
            col()
                .gap(6.0)
                .child(chips(&prompts[..1]))
                .child(chips(&prompts[1..])),
        )
        .child(spacer())
        .child(
            row()
                .w_full()
                .h(36.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(16.0)
                .fill(c.layer_01)
                .border(1.0, c.border_muted)
                .child(
                    row().grow(1.0).w(0.0).child(
                        TextInput::new(&s.chat.prompt)
                            .plain()
                            .placeholder(t("Ask about your workspace…"))
                            .width(None)
                            .on_edit(|s: &mut App| &mut s.chat.prompt)
                            .on_submit(|s: &mut App, _: &mut Tx| {
                                s.page = Page::Assistant;
                                if !s.chat.prompt.text.trim().is_empty() {
                                    super::assistant::ask(s, false);
                                }
                            })
                            .build(k)
                            .key("home-ask"),
                    ),
                )
                .child(
                    el().size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .hover_fill(c.hover)
                        .role("button")
                        .label(t("Ask Assistant"))
                        .focusable(true)
                        .press_on_return()
                        .child(icon(&ui::ARROW_UP, 15.0).color(c.text_muted))
                        .key("home-ask-send")
                        .on_press(|s: &mut App| {
                            s.page = Page::Assistant;
                            if !s.chat.prompt.text.trim().is_empty() {
                                super::assistant::ask(s, false);
                            }
                        }),
                ),
        );

    let off = widgets::hidden(s);
    let show = |id: &str| !off.iter().any(|item| item == id);
    let mut grid = row().w_full().grow(1.).min_h(0.).gap(28.);
    if show("today") {
        grid = grid.child(col().grow(1.8).w(0.).gap(16.).child(today));
    }
    let mut side = col().grow(1.).w(0.).gap(14.0);
    let mut has_widgets = false;
    for (id, widget) in [
        ("agenda", agenda),
        ("recent", recent),
        ("focus", focus),
        ("sprint", sprint),
        ("assistant", assistant),
    ] {
        if show(id) {
            if pink && has_widgets {
                side = side.child(el().h(1.0).w_full().fill(c.border_muted));
            }
            side = side.child(widget);
            has_widgets = true;
        }
    }
    if has_widgets {
        if pink && show("today") {
            grid = grid.child(el().w(1.0).h_full().fill(c.border_muted));
        }
        grid = grid.child(side);
    }
    body.child(head)
        .child(bar)
        .child(grid)
        .children(widgets::menu(s, k))
}
