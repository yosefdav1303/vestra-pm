//! One function per page. Each takes the page column and returns it filled.

mod archive;
mod assistant;
mod assistant_view;
mod calendar;
mod canvas;
mod files;
mod focus;
mod home;
mod island;
mod library;
mod mockup;
mod notch;
mod notch_desk;
mod notes;
mod notes_page;
mod palette;
mod parts;
mod projects;
mod scrum;
mod settings;
mod tasklist;
mod tasks;
mod templates;
mod today;

pub use archive::{LibraryView, archive};
pub use assistant::{Chat, load_chats, poll_chat};
pub use assistant_view::{assistant, chat_name};
pub use calendar::{CalendarView, calendar};
pub use canvas::{Board, PRESET_SETTING, canvas, show_canvas};
pub use files::{FilesView, files};
pub use focus::{Timer, focus, log_focus, share_wakes, tick_focus};
pub use home::home;
pub use library::new_note;
pub use notch::{Island, NOTCH_REFRESH, NOTCH_SIZE, notch, wanted_size as notch_size};
pub use notes::{ARCHIVE_FOLDER, NOTE_SAVE_DELAY, flush_note, open_note};
pub use notes_page::{NotesView, notes, notes_actions};
pub use palette::{PaletteView, open_palette, palette};
pub use projects::{ProjectsView, projects};
pub use scrum::{ScrumView, scrum, scrum_crumbs};
pub use settings::{SettingsView, load_settings, section_name, settings};
pub use tasklist::{TaskView, tasks, work_tabs};
pub use tasks::detail_dialog;
pub use templates::templates;
pub use today::{Day, today};

pub use island::{hang as hang_notch, tick as tick_notch};
