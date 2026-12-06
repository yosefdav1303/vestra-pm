//! One function per page. Each takes the page column and returns it filled.

mod board;
mod plan;
mod tasks;

pub use board::{projects, scrum};
pub use plan::{calendar, focus, log_focus, settings};
pub use tasks::{detail_dialog, tasks, today_page as today};
