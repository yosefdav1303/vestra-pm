//! What each desktop widget draws.

use chrono::Local;
use rune::{Color, El, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextArea, TextInput};

use super::desk_widgets::{Tint, Widget, color_override, styled_frame, tinted};
use super::parts::face;
use crate::i18n::t;
use crate::ui::{self, day_of};
use crate::{App, Page};

const GREEN: &str = "#4ade80";
const AMBER: &str = "#f5b041";
const RED: &str = "#fb7185";

fn ink(alpha: f32) -> Color {
    Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

fn button(words: &str, glyph: Option<&'static rune::Icon>, primary: bool) -> El {
    let fg = if primary {
        ui::rgb("#09090b")
    } else {
        ink(0.88)
    };
    let mut item = row()
        .grow(1.0)
        .w(0.0)
        .h(32.0)
        .gap(6.0)
        .center()
        .radius(9.0)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return();
    item = if primary {
        item.fill(ui::rgb("#fafafa"))
    } else {
        item.border(1.0, ink(0.12)).hover_fill(ink(0.06))
    };
    if let Some(glyph) = glyph {
        item = item.child(icon(glyph, 13.0).color(fg));
    }
    item.child(text(words.to_owned()).font(face(12.5, 600.0)).color(fg))
}

fn title(words: String) -> El {
    text(words)
        .font(ui::display(19.0, 700.0).lh(23.0))
        .color(ink(0.96))
}

fn dim(words: String) -> El {
    text(words)
        .font(face(12.5, 400.0).lh(17.0))
        .color(ink(0.62))
        .wrap()
}

/// The box a widget types into; Enter runs `submit`.
fn input(s: &App, hint: &str, key: &'static str, submit: fn(&mut App, &mut Tx), k: &Kit) -> El {
    row()
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(9.0)
        .center_y()
        .radius(11.0)
        .fill(ui::rgb("#18181b"))
        .border(1.0, ink(0.09))
        .child(icon(&ui::PLUS, 14.0).color(ink(0.42)))
        .child(
            row().grow(1.0).w(0.0).child(
                TextInput::new(&s.new_task)
                    .plain()
                    .placeholder(hint)
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.new_task)
                    .on_submit(submit)
                    .build(k)
                    .key(key),
            ),
        )
}

fn typed(s: &mut App) -> Option<String> {
    let words = s.new_task.text.trim().to_owned();
    if words.is_empty() {
        return None;
    }
    Some(words)
}

fn clear(s: &mut App, tx: &mut Tx) {
    s.new_task = rune::TextEdit::new("");
    s.new_task.focused = true;
    super::wake_windows();
    tx.request_poll();
}

fn save_task(s: &mut App, tx: &mut Tx) {
    let Some(words) = typed(s) else { return };
    let due = ui::noon(ui::today());
    let made = s.store.write(|db| {
        vestra_core::create_capture_task_in_project(
            db,
            words,
            "medium".into(),
            due,
            String::new(),
            None,
        )
    });
    if made.is_some() {
        s.wv.adding = false;
        clear(s, tx);
    }
}

/// Note colours, amber first: what a note without a saved colour wears.
pub(super) const TINTS: [Tint; 5] = [
    ("amber", "#e9c98a", "#f5b041", "#2a2110", "#0d0b07"),
    ("green", "#a7e3bb", "#4ade80", "#10261a", "#070c09"),
    ("blue", "#a9c9f5", "#60a5fa", "#101f33", "#07090d"),
    ("pink", "#f3b3cb", "#f472b6", "#2b1222", "#0d070a"),
    ("gray", "#d4d4d8", "#a1a1aa", "#202023", "#09090b"),
];

fn tint_at(name: Option<&str>) -> usize {
    name.and_then(|name| TINTS.iter().position(|tint| tint.0 == name))
        .unwrap_or(0)
}

pub(super) fn tint_name(at: usize) -> &'static str {
    match TINTS[at.min(TINTS.len() - 1)].0 {
        "green" => "Green",
        "blue" => "Blue",
        "pink" => "Pink",
        "gray" => "Gray",
        _ => "Amber",
    }
}

fn save_note(s: &mut App, tx: &mut Tx) {
    let Some(words) = typed(s) else { return };
    // Amber is the note without a colour, so older versions and the Notch read it unchanged.
    let color = (s.wv.color != 0).then(|| TINTS[s.wv.color.min(TINTS.len() - 1)].0);
    // A note removed elsewhere while it was being rewritten is saved as a new one.
    let editing =
        s.wv.editing
            .filter(|id| notes(s).iter().any(|note| note.id == *id));
    let saved = match editing {
        Some(id) => super::notch::update_note(s, id, words, color),
        None => {
            let at = super::notch::note_moment(&words);
            let made = super::notch::add_note(s, words, at, color);
            if made {
                s.wv.note = 0;
            }
            made
        }
    };
    if saved {
        s.wv.adding = false;
        s.wv.editing = None;
        clear(s, tx);
    }
}

fn swatches(s: &App) -> El {
    let mut dots = row().gap(8.0).center_y();
    for (at, tint) in TINTS.iter().enumerate() {
        let picked = s.wv.color == at;
        dots = dots.child(
            el().size(22.0, 22.0)
                .center()
                .radius(11.0)
                .border(1.5, if picked { ink(0.9) } else { ink(0.0) })
                .role("button")
                .label(t(tint_name(at)).to_owned())
                .focusable(true)
                .press_on_return()
                .child(el().size(14.0, 14.0).radius(7.0).fill(ui::rgb(tint.2)))
                .key(format!("widget-note-color-{}", tint.0))
                .on_press(move |s: &mut App| {
                    s.wv.color = at;
                    super::wake_windows();
                }),
        );
    }
    dots
}

fn when(at: i64) -> String {
    let clock = super::calendar::clock(at);
    match day_of(at) {
        Some(day) if day == ui::today() => format!("{} {clock}", t("Remind today")),
        Some(day) if day == ui::today() + chrono::Duration::days(1) => {
            format!("{} {clock}", t("Remind tomorrow"))
        }
        Some(day) => format!("{} {clock}", super::date_picker::short_day(day)),
        None => clock,
    }
}

/// Fast notes, newest first.
pub(super) fn notes(s: &App) -> Vec<super::notch::FastNote> {
    let mut items = super::notch::fast_notes(s);
    items.reverse();
    items
}

/// The colour the Fast note card wears: the one being picked, or the shown note's own.
pub(super) fn note_tint(s: &App) -> Tint {
    if s.wv.adding {
        return TINTS[s.wv.color.min(TINTS.len() - 1)];
    }
    let items = notes(s);
    let at = s.wv.note.min(items.len().saturating_sub(1));
    TINTS[tint_at(items.get(at).and_then(|note| note.color.as_deref()))]
}

fn note(s: &App, k: &Kit) -> El {
    let items = notes(s);
    if s.wv.adding {
        return col()
            .w_full()
            .grow(1.0)
            .gap(10.0)
            .child(
                el().w_full()
                    .grow(1.0)
                    .h(0.0)
                    .px(12.0)
                    .py(9.0)
                    .radius(11.0)
                    .fill(ink(0.06))
                    .border(1.0, ink(0.09))
                    .scroll(rune::ScrollSpec::default())
                    .child(
                        TextArea::new(&s.new_task)
                            .plain()
                            .placeholder(t("Write a note"))
                            .width(None)
                            .auto_grow(6, 200)
                            .return_inserts_newline(true)
                            .on_edit(|s: &mut App| &mut s.new_task)
                            .on_submit(save_note)
                            .build(k)
                            .key("widget-note-input"),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .center_y()
                    .child(swatches(s))
                    .child(
                        dim(t("A time like 14:30 sets a reminder.").to_owned())
                            .grow(1.0)
                            .w(0.0),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(
                        button(t("Save note"), None, true)
                            .key("widget-note-save")
                            .on_press_tx(save_note),
                    )
                    .child(
                        button(t("Cancel"), None, false)
                            .key("widget-note-cancel")
                            .on_press(|s: &mut App| {
                                s.wv.adding = false;
                                s.wv.editing = None;
                                super::wake_windows();
                            }),
                    ),
            );
    }
    let at = s.wv.note.min(items.len().saturating_sub(1));
    let mut body = col().w_full().grow(1.0).gap(10.0);
    match items.get(at) {
        Some(note) => {
            body = body.child(
                el().w_full()
                    .grow(1.0)
                    .h(0.0)
                    .scroll(rune::ScrollSpec::default())
                    .child(
                        text(note.shown.clone())
                            .font(ui::display(18.0, 600.0).lh(25.0))
                            .color(ink(0.96))
                            .wrap(),
                    ),
            );
            let mut foot = row().w_full().gap(8.0).center_y();
            if let Some(remind) = note.at {
                let late = remind <= Local::now().timestamp();
                let tone = ui::rgb(if late { RED } else { AMBER });
                foot = foot.child(
                    row()
                        .h(26.0)
                        .px(10.0)
                        .gap(6.0)
                        .center_y()
                        .radius(13.0)
                        .fill(tone.alpha(0.12))
                        .child(icon(&ui::BELL, 12.0).color(tone))
                        .child(text(when(remind)).font(face(12.0, 600.0)).color(tone)),
                );
            }
            foot = foot.child(spacer());
            if items.len() > 1 {
                let next = (at + 1) % items.len();
                foot = foot.child(
                    row()
                        .h(26.0)
                        .px(9.0)
                        .gap(5.0)
                        .center_y()
                        .radius(13.0)
                        .hover_fill(ink(0.08))
                        .role("button")
                        .label(t("Next note"))
                        .focusable(true)
                        .press_on_return()
                        .child(
                            text(format!("{}/{}", at + 1, items.len()))
                                .font(face(12.0, 500.0))
                                .color(ink(0.62)),
                        )
                        .child(icon(&ui::CHEVRON_RIGHT, 12.0).color(ink(0.62)))
                        .key("widget-note-next")
                        .on_press(move |s: &mut App| {
                            s.wv.note = next;
                            super::wake_windows();
                        }),
                );
            }
            body = body.child(foot);
        }
        None => {
            body = body
                .child(title(t("No notes yet").to_owned()))
                .child(dim(
                    t("Jot something down and add a time to be reminded.").to_owned()
                ))
                .child(spacer());
        }
    }
    let mut buttons = row().w_full().gap(8.0).child(
        button(t("New note"), Some(&ui::PLUS), true)
            .key("widget-note-new")
            .on_press(|s: &mut App| {
                s.wv.adding = true;
                s.wv.editing = None;
                s.wv.color = 0;
                s.new_task = rune::TextEdit::new("");
                s.new_task.focused = true;
                super::wake_windows();
            }),
    );
    if let Some(note) = items.get(at) {
        let id = note.id;
        let words = note.text.clone();
        let color = tint_at(note.color.as_deref());
        buttons = buttons
            .child(
                button(t("Edit"), Some(&ui::PENCIL), false)
                    .key("widget-note-edit")
                    .on_press(move |s: &mut App| {
                        s.wv.adding = true;
                        s.wv.editing = Some(id);
                        s.wv.color = color;
                        s.new_task = rune::TextEdit::new(&words);
                        s.new_task.focused = true;
                        super::wake_windows();
                    }),
            )
            .child(
                button(t("Done"), None, false)
                    .key("widget-note-done")
                    .on_press(move |s: &mut App| {
                        super::notch::remove_reminder(s, id);
                        s.wv.note = 0;
                        super::wake_windows();
                    }),
            );
    }
    body.child(buttons)
}

fn today(s: &App, k: &Kit) -> El {
    let found = super::notch::buckets(&s.store.tasks);
    let left = found.overdue.len() + found.today.len();
    let head = if left == 0 {
        t("All caught up for today").to_owned()
    } else if left == 1 {
        t("1 task left").to_owned()
    } else {
        format!("{left} {}", t("tasks left"))
    };
    let mut list = col().w_full().grow(1.0).h(0.0).clip_rounded(0.0);
    let room = if s.wv.adding { 4 } else { 5 };
    let rows = found
        .overdue
        .iter()
        .map(|task| (*task, true))
        .chain(found.today.iter().map(|task| (*task, false)))
        .take(room);
    for (task, late) in rows {
        let id = task.id;
        let tag = if late {
            t("Overdue").to_owned()
        } else {
            match task.due_date {
                Some(at) if ui::noon(ui::today()) != Some(at) => super::calendar::clock(at),
                _ => t("Today").to_owned(),
            }
        };
        list = list.child(
            row()
                .w_full()
                .h(33.0)
                .gap(10.0)
                .center_y()
                .child(
                    el().size(16.0, 16.0)
                        .radius(5.0)
                        .border(1.5, ink(0.42))
                        .hover_fill(ui::rgb(GREEN).alpha(0.2))
                        .role("checkbox")
                        .label(format!("{}: {}", t("Mark done"), task.title))
                        .focusable(true)
                        .press_on_return()
                        .key(format!("widget-task-{id}"))
                        .on_press(move |s: &mut App| {
                            s.toggle_done(id);
                            super::wake_windows();
                        }),
                )
                .child(
                    el().grow(1.0).w(0.0).child(
                        text(task.title.clone())
                            .font(face(13.5, 500.0))
                            .color(ink(0.92))
                            .truncate(),
                    ),
                )
                .child(text(tag).font(face(12.0, 400.0)).color(if late {
                    ui::rgb(RED)
                } else {
                    ink(0.62)
                })),
        );
    }
    if left > room {
        list = list.child(el().pt(4.0).child(dim(format!(
            "+{} {}",
            left - room,
            t("more in Today")
        ))));
    }
    if left == 0 {
        list = list.child(dim(format!("{} {}", found.done_today, t("done today"))));
    }
    let foot = if s.wv.adding {
        col().w_full().child(input(
            s,
            t("Task for today, then Enter"),
            "widget-today-input",
            save_task,
            k,
        ))
    } else {
        col().w_full().child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    button(t("Add task"), Some(&ui::PLUS), true)
                        .key("widget-today-add")
                        .on_press(|s: &mut App| {
                            s.wv.adding = true;
                            s.new_task = rune::TextEdit::new("");
                            s.new_task.focused = true;
                        }),
                )
                .child(
                    button(t("Open Today"), None, false)
                        .key("widget-today-open")
                        .on_press_tx(|_: &mut App, tx: &mut Tx| {
                            crate::open_in_main(crate::NotchJump::Page(Page::Today), tx)
                        }),
                ),
        )
    };
    col()
        .w_full()
        .grow(1.0)
        .gap(8.0)
        .child(title(head))
        .child(list)
        .child(foot)
}

fn capture(s: &App, k: &Kit) -> El {
    col()
        .w_full()
        .grow(1.0)
        .gap(10.0)
        .child(input(
            s,
            t("Type a task or note"),
            "widget-capture-input",
            save_task,
            k,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    button(t("Save task"), None, true)
                        .key("widget-capture-task")
                        .on_press_tx(save_task),
                )
                .child(
                    button(t("Save note"), None, false)
                        .key("widget-capture-note")
                        .on_press_tx(save_note),
                ),
        )
}

pub(super) fn clock(seconds: i64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn focus(s: &App, preview: bool) -> El {
    let running = s.timer.running.is_some();
    let task = s
        .timer
        .task
        .and_then(|id| s.store.task(id))
        .map(|task| task.title.clone());
    let about = match (s.timer.on_break, task) {
        (true, _) => t("Break").to_owned(),
        (false, Some(task)) => task,
        (false, None) => t("Focus session").to_owned(),
    };
    let total = s.timer.total().max(1);
    let share = ((total - s.timer.shown).max(0) as f32 / total as f32).clamp(0.0, 1.0);
    let small = |glyph: &'static rune::Icon, name: &str| {
        el().size(30.0, 30.0)
            .center()
            .radius(9.0)
            .border(1.0, ink(0.12))
            .hover_fill(ink(0.06))
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 13.0).color(ink(0.88)))
    };
    let prefs = s.island.shell.prefs;
    let mut heading = row().w_full().gap(8.0).center_y()
        .child(text(clock(s.timer.shown)).font(ui::display(40.0, 700.0).lh(44.0)).color(ink(0.98)))
        .child(spacer());
    if !preview { heading = heading
        .child(super::notch_style::pet(prefs.pet, s.island.frame).size(45.0, 33.0))
        .child(if running {
            small(&ui::PAUSE, t("Pause")).key("widget-focus-pause")
                .on_press_tx(|s: &mut App, tx: &mut Tx| { s.timer.pause(); tx.request_poll(); })
        } else {
            small(&ui::PLAY, t("Start")).key("widget-focus-start")
                .on_press_tx(|s: &mut App, tx: &mut Tx| { s.timer.start(); tx.request_poll(); })
        })
        .child(small(&ui::SKIP, t("Skip")).key("widget-focus-skip").on_press_tx(super::focus::skip));
    }
    col()
        .w_full()
        .grow(1.0)
        .child(heading)
        .child(
            el().pt(2.0).child(
                text(about)
                    .font(face(12.5, 400.0))
                    .color(ink(0.62))
                    .truncate(),
            ),
        )
        .child(spacer())
        .child(
            row()
                .w_full()
                .h(5.0)
                .radius(3.0)
                .fill(ink(0.1))
                .child(
                    el().h_full()
                        .grow(share.max(0.001))
                        .w(0.0)
                        .radius(3.0)
                        .fill(ui::rgb(if s.timer.on_break { AMBER } else { GREEN })),
                )
                .child(el().grow((1.0 - share).max(0.001)).w(0.0)),
        )
}

/// Today's planned work blocks still to come or running, then timed tasks due today.
pub(super) fn agenda(s: &App, now: i64) -> Vec<(i64, String)> {
    let today = ui::today();
    let mut items: Vec<(i64, String)> = s
        .store
        .planned
        .iter()
        .filter(|block| day_of(block.start) == Some(today) && block.end > now)
        .map(|block| (block.start, block.title.clone()))
        .collect();
    let noon = ui::noon(today);
    items.extend(
        s.store
            .tasks
            .iter()
            .filter(|task| ui::is_open(task))
            .filter_map(|task| Some((task.due_date?, task.title.clone())))
            .filter(|(at, _)| day_of(*at) == Some(today) && Some(*at) != noon && *at > now),
    );
    items.sort();
    items
}

fn calendar(s: &App) -> El {
    let items = agenda(s, Local::now().timestamp());
    let mut list = col().w_full().grow(1.0);
    if items.is_empty() {
        return list
            .child(title(t("Nothing planned").to_owned()))
            .child(el().pt(4.0).child(dim(
                t("Plan a task on the Calendar and it shows here.").to_owned(),
            )));
    }
    for (at, words) in items.iter().take(3) {
        list = list.child(
            row()
                .w_full()
                .h(29.0)
                .gap(14.0)
                .center_y()
                .child(
                    el().w(40.0).child(
                        text(super::calendar::clock(*at))
                            .font(face(13.0, 400.0))
                            .color(ink(0.62)),
                    ),
                )
                .child(
                    el().grow(1.0).w(0.0).child(
                        text(words.clone())
                            .font(face(13.5, 500.0))
                            .color(ink(0.92))
                            .truncate(),
                    ),
                ),
        );
    }
    list
}

fn sprint(s: &App, preview: bool) -> (Option<String>, El) {
    let Some(sprint) = s
        .store
        .sprints
        .iter()
        .find(|sprint| sprint.status == "active")
    else {
        return (
            None,
            col()
                .w_full()
                .grow(1.0)
                .child(title(t("No active sprint").to_owned()))
                .child(el().pt(4.0).child(dim(
                    t("Start a sprint in Scrum and its progress shows here.").to_owned(),
                ))),
        );
    };
    let inside: Vec<_> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.sprint_id == Some(sprint.id) && task.status != "cancelled")
        .collect();
    let count = |statuses: &[&str]| {
        inside
            .iter()
            .filter(|task| statuses.contains(&task.status.as_str()))
            .count()
    };
    let (done, doing) = (count(&["done"]), count(&["in_progress", "review"]));
    let todo = inside.len() - done - doing;
    let left = sprint.ends_at.and_then(day_of).map(|end| {
        let days = (end - ui::today()).num_days();
        match days {
            ..0 => t("Ended").to_owned(),
            0 => t("Ends today").to_owned(),
            1 => t("1 day left").to_owned(),
            _ => format!("{days} {}", t("days left")),
        }
    });
    let stat = |total: usize, name: &str| {
        col()
            .child(
                text(total.to_string())
                    .font(ui::display(22.0, 700.0).lh(25.0))
                    .color(ink(0.96)),
            )
            .child(
                text(name.to_owned())
                    .font(face(12.0, 400.0))
                    .color(ink(0.62)),
            )
    };
    let part = |total: usize, tone: Color| {
        el().h_full()
            .grow(total.max(1) as f32)
            .radius(3.0)
            .fill(tone)
    };
    let mut bar = row().w_full().h(5.0).gap(4.0);
    if inside.is_empty() {
        bar = bar.child(part(1, ink(0.1)));
    } else {
        for (total, tone) in [
            (done, ui::rgb(GREEN)),
            (doing, ui::rgb(AMBER)),
            (todo, ink(0.14)),
        ] {
            if total > 0 {
                bar = bar.child(part(total, tone));
            }
        }
    }
    let body = col()
        .w_full()
        .grow(1.0)
        .child(
            text(sprint.name.clone())
                .font(ui::display(17.0, 700.0).lh(21.0))
                .color(ink(0.96))
                .truncate(),
        )
        .child(
            row()
                .w_full()
                .pt(6.0)
                .gap(if preview { 8.0 } else { 22.0 })
                .child(stat(done, t("Done")))
                .child(stat(doing, t("In progress")))
                .child(stat(todo, t("To do"))),
        )
        .child(spacer())
        .child(bar);
    (left, body)
}

pub fn view(s: &App, widget: Widget, k: &Kit) -> El {
    let (note_text, body) = match widget {
        Widget::Note => return tinted(widget, None, note(s, k), color_override(s, widget).or_else(|| Some(note_tint(s)))),
        Widget::Today => (
            Some(super::date_picker::short_day(ui::today())),
            today(s, k),
        ),
        Widget::Capture => (None, capture(s, k)),
        Widget::Focus => {
            let round = (s.timer.rounds % 4) + 1;
            (
                Some(format!("{} {round} {}", t("Session"), t("of 4"))),
                focus(s, false),
            )
        }
        Widget::Calendar => (
            Some(super::date_picker::short_day(ui::today())),
            calendar(s),
        ),
        Widget::Sprint => sprint(s, false),
    };
    tinted(widget, note_text, body, color_override(s, widget))
}

/// A read-only sample of the actual compact cards, using live state and the same frame.
pub(super) fn preview(s: &App) -> El {
    let mut strip = row().w_full().gap(10.0).flex_wrap();
    for (widget, body) in [
        (Widget::Focus, focus(s, true)),
        (Widget::Calendar, calendar(s)),
        (Widget::Sprint, sprint(s, true).1),
    ] {
        strip = strip.child(el().w(222.0).h(156.0).shrink()
            .child(styled_frame(widget, None, body, color_override(s, widget), true)));
    }
    strip
}
