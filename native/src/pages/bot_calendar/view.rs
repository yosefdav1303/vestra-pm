use super::*;
use crate::{
    Page,
    pages::parts::{Look, btn, face, tool},
};
use chrono::TimeZone;
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

fn paragraph(value: impl Into<String>, k: &Kit) -> El {
    text(value.into())
        .font(face(13., 500.))
        .color(k.c.text_base)
        .w_full()
        .wrap()
}

enum Action {
    Schedule,
    Undo,
    Cancel,
    Refresh,
    Toggle(usize),
    Duration(i64),
    Edit,
}

fn apply(s: &mut App, at: usize, action: Action) {
    if s.chat.busy() {
        return;
    }
    if matches!(action, Action::Schedule) && !bot_view::allows(s, Builtin::Calendar) {
        s.chat.error = Some(bot_requests::off_words(Builtin::Calendar));
        return;
    }
    let Some(mut plan) = s.chat.slots.get(at).cloned() else {
        return;
    };
    let now = Local::now().timestamp();
    let scope = bot_view::scope(s);
    let result = match action {
        Action::Schedule | Action::Undo => s
            .store
            .write(|db| {
                if matches!(action, Action::Schedule) {
                    plan.create(db, scope, now)
                } else {
                    plan.undo(db, scope, now)
                }
            })
            .ok_or_else(|| s.store.error.clone().unwrap_or_else(changed)),
        Action::Cancel if matches!(plan.state, State::Review) => {
            plan.state = State::Cancelled;
            plan.edit = None;
            Ok(())
        }
        _ => {
            match action {
                Action::Duration(minutes) => plan.set_duration(minutes),
                Action::Edit => {
                    let Some((index, edit)) = plan.edit.take() else {
                        return;
                    };
                    let Some(minutes) = estimate::minutes(&edit.text) else {
                        s.chat.error = Some(t("Enter a duration in minutes or hours.").into());
                        return;
                    };
                    plan.items[index].minutes = Some(minutes);
                    plan.items[index].selected = true;
                }
                Action::Toggle(i) => plan.items[i].selected = !plan.items[i].selected,
                _ => {}
            }
            s.store
                .reader()
                .ok_or_else(changed)
                .and_then(|db| plan.refresh(db, scope, now))
        }
    };
    match result {
        Err(e) => s.chat.error = Some(e),
        Ok(()) => {
            s.chat.thread[plan.turn].1 = plan.message();
            s.chat.slots[at] = plan;
            s.chat.error = None;
            assistant::save_chats(s);
        }
    }
}

fn visible(s: &App, item: &Item) -> bool {
    s.store.task(item.task.id).is_some_and(|task| {
        task.deleted_at.is_none()
            && task.project_id == item.task.project
            && bot_view::scope(s).is_none_or(|scope| Some(scope) == task.project_id)
    })
}

fn open(s: &mut App, id: i64, task: i64, start: i64, end: i64) {
    let allowed = s
        .store
        .task(task)
        .is_some_and(|t| bot_view::scope(s).is_none_or(|scope| t.project_id == Some(scope)));
    if !allowed
        || !s
            .store
            .planned
            .iter()
            .any(|b| b.id == id && b.task == task && b.start == start && b.end == end)
    {
        s.chat.error = Some(t("This source is no longer available.").into());
        return;
    }
    if let Some(day) = ui::day_of(start) {
        s.month = day;
        s.cal.selected = day;
        s.cal.span = calendar::Span::Day;
        s.cal.hand.days.clear();
        s.cal.plan = None;
        s.page = Page::Calendar;
    }
}

fn line(s: &App, at: usize, index: usize, k: &Kit) -> El {
    let plan = &s.chat.slots[at];
    let item = &plan.items[index];
    let task = item.task.id;
    let title = format!("TSK-{task:03} · {}", item.task.title);
    let mut label = title.clone();
    if let Some(slot) = item.slot {
        if let Some(time) = Local.timestamp_opt(slot.start, 0).single() {
            label.push_str(&format!(
                "\n{} / {} · UTC{}",
                time.format("%Y-%m-%d %H:%M"),
                calendar::clock(slot.end),
                time.format("%:z")
            ));
        }
        if let Some(id) = slot.id {
            if !s
                .store
                .planned
                .iter()
                .any(|b| b.id == id && b.task == task && b.start == slot.start && b.end == slot.end)
            {
                return paragraph(format!("{title} · {}", t("Source unavailable")), k);
            }
            return col().w_full().gap(4.).child(paragraph(label, k)).child(
                btn(None, t("Open Calendar"), Look::Outline, true, k)
                    .key(format!("bot-session-{id}"))
                    .on_press(move |s: &mut App| open(s, id, task, slot.start, slot.end)),
            );
        }
        if item.task.due.is_some_and(|due| slot.end > due) {
            label.push_str(&format!("\n{}", t("This session ends after the deadline.")));
        }
    } else if item.selected && item.minutes.is_some() {
        label.push_str(&format!(" · {}", t("No free time")));
    }
    if let Some(minutes) = item.minutes {
        label.push_str(&format!(" · {}", estimate::format_minutes(minutes)));
    }
    if let Some((_, edit)) = plan.edit.as_ref().filter(|(i, _)| *i == index) {
        return col().w_full().gap(5.).child(paragraph(title, k)).child(
            row()
                .w_full()
                .center_y()
                .gap(6.)
                .child(
                    TextInput::new(edit)
                        .width(None)
                        .autofocus()
                        .placeholder(t("Duration (minutes)"))
                        .on_edit(move |s: &mut App| &mut s.chat.slots[at].edit.as_mut().unwrap().1)
                        .on_submit(move |s: &mut App, _: &mut Tx| apply(s, at, Action::Edit))
                        .build(k)
                        .w(0.)
                        .grow(1.),
                )
                .child(
                    btn(None, t("Done"), Look::Outline, true, k)
                        .on_press(move |s: &mut App| apply(s, at, Action::Edit)),
                )
                .child(btn(None, t("Cancel"), Look::Ghost, true, k).on_press(
                    move |s: &mut App| {
                        s.chat.slots[at].edit = None;
                        s.chat.error = None;
                    },
                )),
        );
    }
    let mut mark = el()
        .size(17., 17.)
        .radius(4.)
        .center()
        .border(1., k.c.text_muted);
    if item.selected {
        mark = mark.child(icon(&ui::CHECK, 13.).color(k.c.text_base));
    }
    let mut line = row().w_full().gap(8.).center_y().child(
        row()
            .w(0.)
            .grow(1.)
            .py(7.)
            .gap(10.)
            .center_y()
            .key(format!("bot-slot-{}-{index}", plan.turn))
            .role("checkbox")
            .checked(item.selected)
            .label(label.clone())
            .focusable(true)
            .press_on_return()
            .hover_fill(k.c.hover)
            .child(mark)
            .child(paragraph(label, k).w(0.).grow(1.))
            .on_press(move |s: &mut App| apply(s, at, Action::Toggle(index))),
    );
    if plan.edit.is_none() {
        let value = item.minutes.map(|m| m.to_string()).unwrap_or_default();
        line = line.child(
            tool(&ui::PENCIL, t("Duration (minutes)"), false, k)
                .key(format!("bot-duration-edit-{}-{index}", plan.turn))
                .on_press(move |s: &mut App| {
                    s.chat.slots[at].edit = Some((index, TextEdit::new(value.clone())));
                }),
        );
    }
    line
}

pub(in crate::pages) fn card(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let at = s.chat.slots.iter().position(|p| p.turn == turn)?;
    let plan = &s.chat.slots[at];
    if plan.items.is_empty() || matches!(plan.state, State::Cancelled | State::Undone) {
        return None;
    }
    if plan.scope != bot_view::scope(s) || !plan.items.iter().all(|item| visible(s, item)) {
        return Some(ui::muted(t("Source unavailable"), k));
    }
    let mut body = col().w_full().gap(7.).key(format!("bot-calendar-{turn}"));
    if matches!(plan.state, State::Review)
        && let Some(day) = plan.before.and_then(ui::day_of)
    {
        body = body.child(paragraph(
            t("Before {0} · 09:00 to 17:00 local time").replace("{0}", &day.to_string()),
            k,
        ));
    }
    for (index, item) in plan.items.iter().enumerate() {
        if plan.before.is_some()
            && (matches!(plan.state, State::Review)
                || item.slot.is_some_and(|slot| slot.id.is_some()))
        {
            body = body.child(line(s, at, index, k));
        }
    }
    if matches!(plan.state, State::Created) {
        return Some(
            body.child(
                btn(
                    None,
                    t("Undo and remove new sessions"),
                    Look::Outline,
                    true,
                    k,
                )
                .key(format!("bot-unschedule-{turn}"))
                .on_press(move |s: &mut App| apply(s, at, Action::Undo)),
            ),
        );
    }
    if plan.before.is_some() && plan.edit.is_none() && plan.needs_duration() {
        let mut choices = row().gap(6.);
        for m in [30, 45, 60] {
            choices = choices.child(
                btn(None, &estimate::format_minutes(m), Look::Outline, false, k)
                    .key(format!("bot-duration-{turn}-{m}"))
                    .on_press(move |s: &mut App| apply(s, at, Action::Duration(m))),
            );
        }
        body = body.child(choices);
    }
    let mut actions = row().gap(6.);
    if plan.ready() {
        let label = t("Add to Calendar · {0}").replace("{0}", &plan.count().to_string());
        actions = actions.child(
            btn(None, &label, Look::Primary, false, k)
                .key(format!("bot-schedule-{turn}"))
                .on_press(move |s: &mut App| apply(s, at, Action::Schedule)),
        );
    }
    if plan.before.is_some() && plan.edit.is_none() {
        body = body.child(
            btn(None, t("Check again"), Look::Ghost, true, k)
                .key(format!("bot-calendar-refresh-{turn}"))
                .on_press(move |s: &mut App| apply(s, at, Action::Refresh)),
        );
    }
    Some(
        body.child(
            actions.child(
                btn(None, t("Cancel"), Look::Ghost, false, k)
                    .key(format!("bot-calendar-cancel-{turn}"))
                    .on_press(move |s: &mut App| apply(s, at, Action::Cancel)),
            ),
        ),
    )
}
