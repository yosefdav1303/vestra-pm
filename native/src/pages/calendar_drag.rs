//! Dragging a task onto a calendar day, as the React calendar does: the day under the pointer
//! lights up and the drop moves the task's due date to noon of that day.

use std::collections::HashMap;

use chrono::NaiveDate;
use rune::{Drag, El, Phase, Tx, row, text};
use rune_kit::Kit;

use crate::{App, ui};

/// A task in the hand and where the pointer is.
#[derive(Default)]
pub enum Carry {
    #[default]
    Idle,
    Held {
        id: i64,
        at: [f32; 2],
    },
}

/// Where the page and each day cell sit in the window, as layout last reported them.
#[derive(Default)]
pub struct Hand {
    pub carry: Carry,
    pub page: [f32; 4],
    pub days: HashMap<NaiveDate, [f32; 4]>,
}

/// The day whose cell holds the pointer.
pub fn over(days: &HashMap<NaiveDate, [f32; 4]>, at: [f32; 2]) -> Option<NaiveDate> {
    days.iter()
        .find(|(_, cell)| {
            cell[2] > 0.0
                && at[0] >= cell[0]
                && at[0] < cell[0] + cell[2]
                && at[1] >= cell[1]
                && at[1] < cell[1] + cell[3]
        })
        .map(|(day, _)| *day)
}

/// The day a held task would land on.
pub fn target(s: &App) -> Option<NaiveDate> {
    match s.cal.hand.carry {
        Carry::Held { at, .. } => over(&s.cal.hand.days, at),
        Carry::Idle => None,
    }
}

pub fn held(s: &App, id: i64) -> bool {
    matches!(s.cal.hand.carry, Carry::Held { id: held, .. } if held == id)
}

pub fn drag_task(s: &mut App, id: i64, drag: &mut Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {}
        Phase::Move => {
            s.cal.hand.carry = Carry::Held {
                id,
                at: drag.window_point(),
            };
            tx.instant();
        }
        Phase::Up => {
            let Carry::Held { at, .. } = std::mem::take(&mut s.cal.hand.carry) else {
                return;
            };
            if drag.cancelled() {
                return;
            }
            let Some(day) = over(&s.cal.hand.days, at) else {
                return;
            };
            let same = s
                .store
                .task(id)
                .and_then(|task| task.due_date)
                .and_then(ui::day_of)
                == Some(day);
            if !same {
                super::calendar::set_due(s, id, ui::noon(day));
                s.cal.selected = day;
            }
        }
    }
}

/// The held task's title, following the pointer above the page.
pub fn ghost(s: &App, k: &Kit) -> Option<El> {
    let Carry::Held { id, at } = s.cal.hand.carry else {
        return None;
    };
    let task = s.store.task(id)?;
    let [left, top, ..] = s.cal.hand.page;
    Some(
        row()
            .key("cal-ghost")
            .absolute(at[0] - left - 12.0, at[1] - top - 12.0)
            .max_w(190.0)
            .px(8.0)
            .py(4.0)
            .radius(6.0)
            .fill(k.c.layer_02)
            .border(1.0, k.c.border_strong)
            .opacity(0.92)
            .child(
                text(task.title.clone())
                    .font(super::calendar::face(11.5, 600.0).lh(16.0))
                    .color(k.c.text_base)
                    .truncate(),
            ),
    )
}
