//! Dragging a board card to another column, as the React board does: the column under the
//! pointer lights up, red when the status rule forbids the move, and the drop sets the status.

use rune::{Drag, El, Phase, Tx, col, text};
use rune_kit::Kit;

use super::scrum::face;
use crate::{App, ui};

/// A card in the hand: which task, where the pointer is, and how wide the card was.
#[derive(Default)]
pub enum Carry {
    #[default]
    Idle,
    Held {
        id: i64,
        at: [f32; 2],
        width: f32,
    },
}

/// Where the board and its columns sit in the window, as layout last reported them.
#[derive(Default)]
pub struct Lanes {
    pub board: [f32; 4],
    pub columns: [[f32; 4]; 5],
}

/// The column whose horizontal span holds the pointer, among the part of the board that shows:
/// a column scrolled out of the board takes no drop.
pub fn over(lanes: &Lanes, at: [f32; 2]) -> Option<usize> {
    let [left, _, width, _] = lanes.board;
    if width > 0.0 && (at[0] < left || at[0] >= left + width) {
        return None;
    }
    lanes
        .columns
        .iter()
        .position(|lane| lane[2] > 0.0 && at[0] >= lane[0] && at[0] < lane[0] + lane[2])
}

/// What a column shows while a card is held over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Elsewhere,
    Accepts,
    Denies,
}

pub fn verdict(s: &App, index: usize) -> Verdict {
    let Carry::Held { id, at, .. } = s.scrum.carry else {
        return Verdict::Elsewhere;
    };
    if over(&s.scrum.lanes, at) != Some(index) {
        return Verdict::Elsewhere;
    }
    let from = s.store.tasks.iter().find(|task| task.id == id);
    match from {
        Some(task) if task.status == ui::STATUSES[index] => Verdict::Elsewhere,
        Some(task) if vestra_core::transition_allowed(&task.status, ui::STATUSES[index]) => {
            Verdict::Accepts
        }
        _ => Verdict::Denies,
    }
}

pub fn drag_card(s: &mut App, id: i64, drag: &mut Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {}
        Phase::Move => {
            s.scrum.carry = Carry::Held {
                id,
                at: drag.window_point(),
                width: drag.w,
            };
            tx.instant();
        }
        Phase::Up => {
            let held = std::mem::take(&mut s.scrum.carry);
            let Carry::Held { at, .. } = held else {
                return;
            };
            if drag.cancelled() {
                return;
            }
            let Some(index) = over(&s.scrum.lanes, at) else {
                return;
            };
            let next = ui::STATUSES[index];
            let Some(task) = s.store.tasks.iter().find(|task| task.id == id) else {
                return;
            };
            if !vestra_core::transition_allowed(&task.status, next) {
                return;
            }
            if task.status == "done" && next != "done" {
                s.scrum.reopen = Some((id, next));
                return;
            }
            s.store
                .write(|connection| vestra_core::set_task_status(connection, id, next.into()));
        }
    }
}

/// The held card's title, following the pointer above the board.
pub fn ghost(s: &App, k: &Kit) -> Option<El> {
    let Carry::Held { id, at, width } = s.scrum.carry else {
        return None;
    };
    let task = s.store.tasks.iter().find(|task| task.id == id)?;
    let [left, top, ..] = s.scrum.lanes.board;
    Some(
        col()
            .key("card-ghost")
            .absolute(at[0] - left - width / 2.0, at[1] - top - 16.0)
            .w(width)
            .px(11.0)
            .py(10.0)
            .radius(12.0)
            .fill(k.c.layer_02)
            .border(1.0, k.c.border_strong)
            .opacity(0.92)
            .child(
                text(task.title.clone())
                    .font(face(13.0, 500.0).lh(17.5))
                    .color(k.c.text_base)
                    .wrap(),
            ),
    )
}
