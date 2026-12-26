//! Ways of working a bot learned in an earlier version. A fitting one still goes along with the
//! request; new wishes are kept as plain facts.

use crate::App;
use crate::bots::Skill;
use crate::bots::learn::{self, Match};

/// The saved ways of working of the open bot that are in force.
pub(super) fn kept(s: &App) -> Vec<Skill> {
    let bot = s.bot_ui.active;
    let all = s.store.read(|db| s.bot_ui.fleet.skills(db, bot)).unwrap_or_default();
    all.into_iter().filter(|skill| skill.in_force().is_some()).collect()
}

/// What the model is told when one of them fits this message.
pub(super) fn rule(s: &App, asked: &str) -> Option<String> {
    let (bot, project) = (s.bot_ui.active, super::assistant_side::project(s));
    let skills = s.store.read(|db| s.bot_ui.fleet.usable_skills(db, bot, project)).ok()?;
    let skill = match learn::matching(&skills, asked) {
        Match::One(skill) => skill,
        Match::Several(skills) => *skills.first()?,
        Match::Unsure(_) | Match::None => return None,
    };
    Some(learn::instructions(&skill.in_force()?.body))
}

pub(super) fn forget(s: &mut App, skill: i64) {
    let bot = s.bot_ui.active;
    super::bot_view::change(s, |fleet, db| fleet.delete_skill(db, bot, skill));
}

#[cfg(test)]
#[path = "bot_learn_tests.rs"]
mod tests;
