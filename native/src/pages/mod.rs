//! One function per page. Each takes the page column and returns it filled.

mod archive;
mod board;
mod notes;
mod plan;
mod tasks;

pub use archive::{archive, files};
pub use board::{projects, scrum};
pub use notes::{ARCHIVE_FOLDER, NOTE_SAVE_DELAY, flush_note, notes};
pub use plan::{calendar, focus, log_focus, settings};
pub use tasks::{detail_dialog, tasks, today_page as today};
