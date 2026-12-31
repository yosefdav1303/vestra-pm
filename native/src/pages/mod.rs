//! One function per page. Each takes the page column and returns it filled.

mod ai;
mod archive;
#[cfg(test)]
mod audit_tests;
mod assistant;
mod assistant_queue;
mod chat_migration;
#[cfg(test)]
mod migration_gate_tests;
#[cfg(test)]
mod test_model;
pub(crate) mod bot_actions;
mod bot_calendar;
mod bot_do;
mod bot_fold;
mod bot_turn;
mod bot_learn;
mod bot_learn_view;
mod skill_review;
mod skill_active_retest;
#[cfg(test)]
mod skill_review_tests;
#[cfg(test)]
mod skill_files_tests;
mod bot_form;
mod bot_model;
mod bot_panel;
mod bot_prices;
mod bot_color;
mod bot_profile;
mod control_ui;
mod local_fixture_ui;
#[cfg(test)]
mod control_gate_tests;
#[cfg(test)]
mod bot_color_tests;
#[cfg(test)]
mod mascot_picker_tests;
mod bot_requests;
pub mod bot_remind;
mod bot_routine;
mod routine_model;
mod bot_hunt;
mod bot_hunt_view;
mod bot_routine_card;
mod bot_routine_view;
pub mod bot_view;
mod bot_group;
pub(crate) use bot_group::worker_main as group_worker_main;
mod bot_connectors;
mod bot_whatsapp;
mod bot_whatsapp_policy;
mod bot_whatsapp_approval;
mod bot_oauth;
mod bot_mcp;
mod bot_mcp_bridge;
mod bot_github;

mod bot_crm;
mod bot_voice;
pub mod switcher;
mod bot_web;
mod bot_work;
mod mascot;
pub(crate) mod bot_avatar;
mod assistant_act;
#[cfg(test)]
mod assistant_act_tests;
mod assistant_attach;
#[cfg(test)]
mod assistant_attach_tests;
mod assistant_ctx;
#[cfg(test)]
mod assistant_ctx_tests;
mod assistant_docs;
mod bot_documents;
pub mod bot_make;
mod bot_tasks;
#[cfg(test)]
mod m2_make_acceptance_tests;
mod bot_pptx;
#[cfg(test)]
mod bot_pptx_tests;
#[cfg(test)]
mod assistant_docs_tests;
mod assistant_excel;
mod calc_engine;
#[cfg(test)]
mod calc_engine_tests;
#[cfg(test)]
mod assistant_excel_tests;
mod assistant_flow;
mod assistant_plus;
mod flow_canvas;
mod assistant_make;
#[cfg(test)]
mod assistant_make_tests;
mod assistant_more;
#[cfg(test)]
mod assistant_more_tests;
#[cfg(test)]
mod chat_page_tests;
mod assistant_old;
mod assistant_side;
#[cfg(test)]
mod assistant_side_tests;
mod assistant_tables;
mod assistant_view;
pub(crate) mod assistant_web;
#[cfg(test)]
mod assistant_web_tests;
mod burndown;
mod calendar;
mod checklist;
mod meeting;
mod meeting_data;
mod weekly;
mod date_picker;
mod desk_widget_cards;
pub mod desk_widgets;
#[cfg(test)]
mod desk_widgets_tests;
mod estimate;
mod planning;
mod calendar_drag;
#[cfg(test)]
mod calendar_drag_tests;
mod canvas;
mod canvas_clipboard;
#[cfg(test)]
mod canvas_tests;
mod canvas_layout;
mod canvas_link;
#[cfg(test)]
mod canvas_link_tests;
mod canvas_tools;
mod canvas_workflow;
mod canvas_workflow_live;
mod canvas_workflow_export;
mod canvas_workflow_run;
pub(crate) mod canvas_workflow_triggers;
mod canvas_workflow_trigger_ui;
pub(crate) mod canvas_workflow_view;
#[cfg(test)]
mod canvas_tools_tests;
mod files;
mod files_actions;
pub(crate) mod pdf_tools;
mod focus;
mod home;
mod home_widgets;
#[cfg(test)]
mod home_widgets_tests;
mod island;
mod library;
mod menu;
mod mockup;
mod notch;
mod notch_alert;
mod morning_brief;
#[cfg(test)]
mod notch_alert_tests;
pub(crate) mod notch_bot;
pub(crate) mod notch_tray;
pub(crate) mod notch_ask;
mod notch_ask_chat;
mod notch_desk;
mod notch_style;

pub fn notch_prefs(s: &crate::App) -> island::Prefs {
    island::Prefs::read(|key| s.store.setting(key))
}
mod notes;
mod notes_code;
mod notes_files;
#[cfg(test)]
mod notes_files_tests;
mod notes_images;
#[cfg(test)]
mod notes_images_tests;
mod notes_inline;
mod notes_live;
mod notes_text;
mod notes_page;
mod notes_source;
mod notes_paste;
mod notes_table;
#[cfg(test)]
mod notes_table_tests;
mod notes_tools;
#[cfg(test)]
mod notes_tools_tests;
#[cfg(test)]
mod notes_delete_tests;
#[cfg(test)]
mod delete_paths_tests;
mod onboarding;
mod palette;
mod parts;
mod project_page;
#[cfg(test)]
mod project_page_tests;
mod project_tabs;
mod projects;
mod quick_sheet;
mod quickadd;
#[cfg(test)]
mod quickadd_tests;
mod scrum;
mod scrum_drag;
#[cfg(test)]
mod scrum_drag_tests;
mod phone_capture;
mod phone_capture_wire;
mod settings;
mod settings_ai;
mod settings_backup;
mod settings_card;
mod settings_models;
mod settings_sub;
mod settings_system;
mod settings_usage;
mod skills;
mod task_bulk;
mod task_detail;
mod task_views;
mod task_excel;
mod tasklist;
mod tasks;
mod templates;
mod templates_mine;
#[cfg(test)]
mod templates_mine_tests;
mod timeline;
#[cfg(test)]
mod timeline_tests;
mod today;
mod update_notice;

pub use assistant_flow::viewer as flow_viewer;
pub use archive::{LibraryView, archive};
pub use assistant::{Chat, load_chats, poll_chat};
pub use bot_view::assistant;
pub use calendar::{CalendarView, calendar};
pub use canvas_clipboard::paste as paste_canvas;
pub use canvas::{Board, PRESET_SETTING, canvas, commit_editing, show_canvas};
pub use desk_widget_cards::view as widget_view;
pub use desk_widgets::{Widget, WidgetView};
pub use files::{FilesView, files};
pub use focus::{Timer, focus, share_wakes, tick_focus, wake_windows};
pub use home::home;
pub use library::new_note;
pub use notch::{Island, NOTCH_REFRESH, NOTCH_SIZE, notch, tick_alerts, wanted_size as notch_size};
pub use notes::{ARCHIVE_FOLDER, NOTE_SAVE_DELAY, discard_untouched_note, flush_note, follow_saved, leave_note, open_note};
pub use notes_source::open as find_in_note;
pub use notes_page::{NotesView, Spots as NoteSpots, notes, notes_actions, paste_note};
pub use onboarding::{due as welcome_due, onboarding};
pub use palette::{PaletteView, open_palette, palette};
pub use project_page::close_project;
pub use projects::{ProjectsView, projects};
pub use quick_sheet::{Sheet, Tab as SheetTab, open as open_sheet, sheet};
pub use scrum::{ScrumView, reopen_dialog as scrum_reopen_dialog, scrum, scrum_crumbs};
pub use settings::{SettingsView, load_settings, save_name, section_name, select_settings, settings};
pub use settings_ai::load_ai;
pub use settings_backup::tick_backup;
pub use settings_models::tick_models;
pub use settings_sub::tick_ai;
pub use settings_system::tick_update;
pub use update_notice::update_card;
pub use notes_images::tick_zoom;
pub use settings_usage::tick_usage;
pub(crate) use bot_whatsapp::poll as tick_whatsapp;
pub use skills::{load_skills, tick_skills};
pub use parts::dismiss_button;
pub use task_detail::{Edits as TaskEdits, detail_dialog, save as save_detail, edits as task_edits};
pub use task_excel::{ExcelView, excel_dialog};
pub use tasklist::{TaskView, tasks, work_tabs};
pub use tasks::project_options;
pub use templates::templates;
pub use timeline::{TimelineView, timeline};
pub use today::{Day, today};

pub use island::{tick as tick_notch, tick_preview};
pub use notes_tools::{PendingDelete, ctx_menu, note_delete_dialog};
pub use island::{notch_restored, prefs_saved};

/// The text of a document, for the helper process that opens files of the user's own.
pub(crate) fn document_text(name: &str, bytes: Vec<u8>) -> Result<String, String> {
    assistant_docs::text(name, bytes)
}

#[cfg(test)]
mod assistant_tables_tests;


#[cfg(test)]
mod control_fixture_tests;

pub(crate) use phone_capture::poll as tick_phone_capture;
