use super::parts::{Look, btn, face, square_chip};
use crate::bots::{Bot, Fleet};
use crate::i18n::t;
use crate::{App, Page, ui};
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextArea, TextInput};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Default, PartialEq, Clone, Copy)]
enum Mode {
    #[default]
    Chat,
    Work,
    Add,
    Profile,
    Archive,
}

#[derive(Default)]
pub struct BotUi {
    pub fleet: Fleet,
    pub active: i64,
    pub parked: HashMap<i64, super::assistant::Chat>,
    pub tools: bool,
    previous: Option<Page>,
    mode: Mode,
    name: TextEdit,
    instructions: TextEdit,
    project: Option<i64>,
    projects_open: bool,
    from_prompt: bool,
    examples: bool,
    menu: bool,
    expanded: Option<i64>,
    follow: Option<i64>,
    task_title: TextEdit,
    removing: Option<i64>,
    pub(super) error: Option<String>,
    pub(super) checked: Option<Instant>,
}

pub fn load(s: &mut App) {
    s.bot_ui = BotUi::default();
    if let Some(db) = s.store.reader() {
        match Fleet::load(db) {
            Ok(fleet) => s.bot_ui.fleet = fleet,
            Err(e) => s.bot_ui.error = Some(e),
        }
    }
    if s.page == Page::Assistant {
        s.chat.prompt.focused = true;
    }
}

pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let ui = &mut s.bot_ui;
    if !ui.fleet.jobs.iter().any(|j| j.enabled) {
        return false;
    }
    let interval = if ui.fleet.web_busy() {
        Duration::from_millis(300)
    } else {
        Duration::from_secs(15)
    };
    if let Some(last) = ui.checked
        && last.elapsed() < interval
    {
        tx.wake_after(interval.saturating_sub(last.elapsed()));
        return false;
    }
    tx.wake_after(interval);
    ui.checked = Some(Instant::now());
    match s.store.tick_bots(&mut ui.fleet) {
        Ok(changed) => changed,
        Err(e) => {
            ui.error = Some(e);
            true
        }
    }
}

fn active(s: &App) -> Option<&Bot> {
    s.bot_ui.fleet.bots.iter().find(|b| b.id == s.bot_ui.active)
}
pub(super) fn scope(s: &App) -> Option<i64> {
    active(s).and_then(|b| b.project)
}
fn name(s: &App) -> &str {
    active(s).map_or("Vestra", |b| b.name.as_str())
}

pub fn enter(s: &mut App, chat: bool) {
    if s.page != Page::Assistant {
        s.bot_ui.previous = Some(s.page);
    }
    if !chat {
        super::assistant::switch_bot(s, 0);
    }
    show_chat(s);
    s.page = Page::Assistant;
}
pub(super) fn show_chat(s: &mut App) {
    s.bot_ui.mode = Mode::Chat;
    s.bot_ui.menu = false;
    s.bot_ui.expanded = None;
    s.bot_ui.follow = None;
    s.bot_ui.removing = None;
    s.bot_ui.error = None;
    s.bot_ui.projects_open = false;
    s.chat.prompt.focused = true;
}

pub fn escape(s: &mut App) -> bool {
    if s.bot_ui.projects_open {
        s.bot_ui.projects_open = false;
    } else if s.bot_ui.menu {
        s.bot_ui.menu = false;
    } else if s.bot_ui.follow.is_some() {
        s.bot_ui.follow = None;
    } else if s.bot_ui.removing.is_some() {
        s.bot_ui.removing = None;
    } else if s.bot_ui.mode != Mode::Chat {
        show_chat(s);
    } else if s.bot_ui.examples {
        s.bot_ui.examples = false;
    } else if s.bot_ui.tools {
        s.bot_ui.tools = false;
    } else {
        return false;
    }
    true
}
pub fn back(k: &Kit) -> El {
    btn(Some(&ui::CHEVRON_LEFT), t("Back"), Look::Ghost, true, k)
        .key("bot-back")
        .on_press(|s: &mut App| {
            s.page = s.bot_ui.previous.take().unwrap_or(Page::Home);
            s.bot_ui.menu = false;
        })
}
pub fn title(s: &App) -> String {
    match s.bot_ui.mode {
        Mode::Chat if s.chat.current.is_some() => super::assistant_view::chat_name(s)
            .chars()
            .take(38)
            .collect(),
        Mode::Work => t("My work").into(),
        Mode::Add => t("Add bot").into(),
        _ => name(s).to_owned(),
    }
}

pub(super) fn change<T>(
    s: &mut App,
    f: impl FnOnce(&mut Fleet, &mut rusqlite::Connection) -> Result<T, String>,
) -> Option<T> {
    let ui = &mut s.bot_ui;
    let r = s.store.write(|db| f(&mut ui.fleet, db));
    ui.error = if r.is_none() {
        Some(
            s.store
                .error
                .clone()
                .unwrap_or_else(|| t("Not saved").into()),
        )
    } else {
        None
    };
    ui.checked = None;
    r
}

pub(super) fn add(s: &mut App, name: &str, role: &str) {
    let ui = &mut s.bot_ui;
    ui.mode = Mode::Add;
    ui.from_prompt = !name.is_empty() || !role.is_empty();
    ui.menu = false;
    ui.error = None;
    ui.name = TextEdit::new(name);
    ui.instructions = TextEdit::new(role);
    ui.project = None;
    ui.projects_open = false;
    ui.name.focused = true;
    let lower = role.to_lowercase();
    let mut matches = s
        .store
        .projects
        .iter()
        .filter(|p| lower.contains(&p.name.to_lowercase()));
    if let Some(p) = matches.next()
        && matches.next().is_none()
    {
        ui.project = Some(p.id);
    }
}

fn profile(s: &mut App) {
    let Some(b) = active(s).cloned() else { return };
    add(s, &b.name, &b.instructions);
    s.bot_ui.project = b.project;
    s.bot_ui.mode = Mode::Profile;
}

fn create(s: &mut App) {
    let name = s.bot_ui.name.text.trim().to_owned();
    let role = s.bot_ui.instructions.text.trim().to_owned();
    let scope = s.bot_ui.project;
    if name.chars().count() > 40 || role.chars().count() > 2000 {
        s.bot_ui.error =
            Some(t("Use up to 40 characters for the name and 2,000 for instructions.").into());
        return;
    }
    if name.is_empty() {
        s.bot_ui.error = Some(t("Enter a bot name.").into());
        return;
    }
    if s.bot_ui.mode == Mode::Profile {
        let id = s.bot_ui.active;
        if change(s, |f, db| f.edit_bot(db, id, name, role)).is_some() {
            show_chat(s);
        }
    } else if let Some(id) = change(s, |f, db| f.add_scoped(db, name, role.clone(), scope)) {
        if s.bot_ui.from_prompt {
            s.chat.prompt = super::assistant::cleared_prompt();
        }
        super::assistant::switch_bot(s, id);
        show_chat(s);
        super::bot_requests::initial_job(s, &role);
    }
}

fn hint(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(12., 400.))
        .color(k.c.text_muted)
        .wrap()
}
fn label(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(13., 650.))
        .color(k.c.text_base)
        .truncate()
}
fn heading(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(ui::display(21., 800.))
        .color(k.c.text_base)
        .wrap()
}

fn has_work(s: &App) -> bool {
    s.bot_ui.fleet.runs.iter().any(|r| r.bot == s.bot_ui.active)
        || s.bot_ui.fleet.jobs.iter().any(|j| j.bot == s.bot_ui.active)
}
fn rail(s: &App, k: &Kit) -> El {
    let mut list = col()
        .w(220.)
        .h_full()
        .px(10.)
        .py(12.)
        .gap(4.)
        .border_sides([0., 1., 0., 0.], k.c.border_muted)
        .scroll(ScrollSpec::default())
        .key("bot-rail")
        .child(
            btn(Some(&ui::PLUS), t("Add bot"), Look::Outline, false, k)
                .w_full()
                .key("bot-add")
                .on_press(|s: &mut App| add(s, "", "")),
        )
        .child(
            el().pt(12.)
                .pb(4.)
                .px(8.)
                .child(ui::eyebrow(t("My bots"), k)),
        );
    for bot in &s.bot_ui.fleet.bots {
        let id = bot.id;
        let count = s
            .bot_ui
            .fleet
            .runs
            .iter()
            .filter(|r| r.bot == id && r.status == "pending")
            .count();
        let busy = if id == s.bot_ui.active {
            s.chat.busy()
        } else {
            s.bot_ui.parked.get(&id).is_some_and(|c| c.busy())
        };
        let mut item = row()
            .w_full()
            .h(34.)
            .px(8.)
            .gap(9.)
            .center_y()
            .radius(7.)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(bot.name.clone())
            .hover_fill(k.c.hover)
            .key(format!("bot-{id}"))
            .child(icon(&ui::ASSISTANT, 15.).color(if id == s.bot_ui.active {
                ui::active_ink(k)
            } else {
                k.c.text_muted
            }))
            .child(el().grow(1.).min_w(0.).child(label(&bot.name, k)));
        if s.bot_ui.active == id && s.bot_ui.mode != Mode::Add {
            item = item.fill(k.c.layer_02);
        }
        if busy {
            item = item.child(square_chip(t("Working…").into(), k));
        } else if count > 0 {
            item = item.child(square_chip(count.to_string(), k));
        }
        list = list.child(item.on_press(move |s: &mut App| {
            super::assistant::switch_bot(s, id);
            show_chat(s);
        }));
    }
    if has_work(s) {
        list = list.child(
            btn(Some(&ui::CLOCK), t("My work"), Look::Ghost, false, k)
                .w_full()
                .key("bot-work")
                .on_press(|s: &mut App| {
                    s.bot_ui.mode = Mode::Work;
                    s.bot_ui.menu = false;
                }),
        );
    }
    list = list.child(
        el().pt(10.).child(
            btn(Some(&ui::PLUS), t("New chat"), Look::Outline, false, k)
                .w_full()
                .key("chat-new")
                .on_press(super::assistant_view::new_chat),
        ),
    );
    super::assistant_view::history(s, k, list)
}

fn setup(s: &App, k: &Kit) -> El {
    let editing = s.bot_ui.mode == Mode::Profile;
    let ui = &s.bot_ui;
    let p = ui
        .project
        .and_then(|id| s.store.projects.iter().find(|p| p.id == id))
        .map(|p| p.name.as_str())
        .unwrap_or(t("Entire workspace"));
    if ui.mode == Mode::Archive {
        return col()
            .w_full()
            .max_w(560.)
            .gap(12.)
            .child(heading(name(s), k))
            .child(hint(
                t("Archiving pauses all its work. Saved conversations stay in this workspace."),
                k,
            ))
            .child(
                row()
                    .gap(8.)
                    .child(
                        btn(None, t("Archive bot"), Look::Danger, false, k)
                            .key("bot-archive-confirm")
                            .on_press(|s: &mut App| {
                                let id = s.bot_ui.active;
                                if s.chat.busy() {
                                    s.bot_ui.error = Some(
                                        t("Wait for the current reply before archiving.").into(),
                                    );
                                    return;
                                }
                                if change(s, |f, db| f.archive_bot(db, id)).is_some() {
                                    super::assistant::switch_bot(s, 0);
                                    s.bot_ui.parked.remove(&id);
                                    show_chat(s);
                                }
                            }),
                    )
                    .child(btn(None, t("Cancel"), Look::Outline, false, k).on_press(profile)),
            );
    }
    let mut body = col()
        .w_full()
        .max_w(560.)
        .gap(12.)
        .child(heading(
            t(if editing { "Bot settings" } else { "Add bot" }),
            k,
        ))
        .child(label(t("Bot name"), k))
        .child(
            TextInput::new(&ui.name)
                .width(None)
                .placeholder(t("Name your bot"))
                .on_edit(|s: &mut App| &mut s.bot_ui.name)
                .build(k)
                .key("bot-name"),
        )
        .child(label(t("What should this bot help with?"), k))
        .child(
            TextArea::new(&ui.instructions)
                .width(None)
                .auto_grow(3, 150)
                .placeholder(t("Optional. Describe the work in your own words."))
                .on_edit(|s: &mut App| &mut s.bot_ui.instructions)
                .build(k)
                .key("bot-instructions"),
        )
        .child(label(t("Workspace access"), k));
    if editing {
        body = body.child(hint(p, k));
        let count = ui
            .fleet
            .jobs
            .iter()
            .filter(|j| j.bot == ui.active && j.enabled)
            .count();
        if count > 0 {
            body=body.child(hint(t("Saved routines keep their current instructions. You can edit each one in My work."),k))
              .child(btn(None,&t("Pause all active jobs ({0})").replace("{0}",&count.to_string()),Look::Outline,false,k)
               .key("bot-pause-all").on_press(|s:&mut App|{
                     let bot=s.bot_ui.active;
                     change(s,|fleet,db|fleet.pause_all(db,bot));
               }));
        }
    } else {
        body = body.child(
            btn(Some(&ui::CHEVRON_DOWN), p, Look::Outline, false, k)
                .key("bot-scope")
                .on_press(|s: &mut App| s.bot_ui.projects_open = !s.bot_ui.projects_open),
        );
        if ui.projects_open {
            for (id, title) in std::iter::once((None, t("Entire workspace"))).chain(
                s.store
                    .projects
                    .iter()
                    .map(|p| (Some(p.id), p.name.as_str())),
            ) {
                let title = match id {
                    Some(id) => format!("{title} · #{id}"),
                    None => title.to_string(),
                };
                body = body.child(
                    btn(None, &title, Look::Ghost, true, k)
                        .key(format!("bot-project-{}", id.unwrap_or(0)))
                        .on_press(move |s: &mut App| {
                            s.bot_ui.project = id;
                            s.bot_ui.projects_open = false;
                        }),
                );
            }
        }
    }
    body = body
        .child(hint(
            t("Instructions guide replies. You review any recurring work before it starts."),
            k,
        ))
        .child(
            row()
                .gap(8.)
                .child(
                    btn(
                        None,
                        &if editing {
                            t("Save changes").into()
                        } else if ui.name.text.trim().is_empty() {
                            t("Create bot").to_owned()
                        } else {
                            t("Create {0}").replace(
                                "{0}",
                                &ui.name.text.trim().chars().take(28).collect::<String>(),
                            )
                        },
                        Look::Primary,
                        false,
                        k,
                    )
                    .key("bot-create")
                    .on_press(create),
                )
                .child(
                    btn(None, t("Cancel"), Look::Ghost, false, k)
                        .key("bot-cancel")
                        .on_press(show_chat),
                )
                .children((editing && ui.active != 0).then(|| {
                    btn(None, t("Archive bot"), Look::Danger, false, k)
                        .key("bot-archive")
                        .on_press(|s: &mut App| s.bot_ui.mode = Mode::Archive)
                })),
        );
    body
}

pub(super) fn menu_button(k: &Kit) -> El {
    btn(Some(&ui::PANEL), t("My bots"), Look::Ghost, true, k)
        .key("bot-menu")
        .on_press(|s: &mut App| s.bot_ui.menu = true)
}
pub(super) fn chat_link(s: &App, k: &Kit) -> El {
    let short: String = name(s).chars().take(24).collect();
    btn(Some(&ui::SETTINGS), &short, Look::Ghost, true, k)
        .key("bot-profile")
        .label(t("Bot settings"))
        .on_press(profile)
}

pub(super) fn welcome(s: &App, k: &Kit) -> El {
    let mut body = col().w_full().max_w(720.).px(20.).pt(24.).pb(16.).gap(10.);
    if let Some(id) = scope(s) {
        body = body.child(hint(
            s.store
                .project_name(Some(id))
                .unwrap_or(t("This project is unavailable.")),
            k,
        ));
    }
    body.child(heading(t("What would you like to get done?"), k))
}
pub(super) fn suggestions(s: &App, k: &Kit) -> El {
    let mut body = col().w_full().max_w(720.).px(20.).gap(8.).pb(20.);
    body = body.child(
        btn(
            Some(&ui::CHEVRON_DOWN),
            t(if s.bot_ui.examples {
                "Hide examples"
            } else {
                "Show examples"
            }),
            Look::Ghost,
            true,
            k,
        )
        .key("bot-examples")
        .on_press(|s: &mut App| s.bot_ui.examples = !s.bot_ui.examples),
    );
    if s.bot_ui.examples {
        let mut choices = vec![];
        if s.store.tasks.iter().any(|task| {
            scope(s).is_none_or(|id| task.project_id == Some(id))
                && !matches!(task.status.as_str(), "done" | "cancelled")
        }) {
            choices.push(("What should I work on today?", true));
        }
        choices.push(("Take follow-ups from these notes", false));
        choices.push(("Create a task", false));
        if choices.len() < 3 {
            choices.push(("Search the web", false));
        }
        for (i, (title, now)) in choices.into_iter().enumerate() {
            body = body.child(
                btn(None, t(title), Look::Outline, false, k)
                    .key(format!("bot-example-{i}"))
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                        let suffix = if now {
                            ""
                        } else if title.starts_with("Take") {
                            ":\n"
                        } else {
                            " "
                        };
                        s.chat.prompt = TextEdit::new(format!("{}{suffix}", t(title)));
                        if now {
                            super::assistant::ask(s, false);
                        }
                        tx.focus("chat-input", false);
                    }),
            );
        }
    }
    for r in s
        .bot_ui
        .fleet
        .runs
        .iter()
        .filter(|r| r.bot == s.bot_ui.active && r.status == "pending")
        .take(3)
    {
        let id = r.id;
        body = body.child(
            btn(Some(&ui::CHEVRON_RIGHT), &r.title, Look::Ghost, false, k)
                .key(format!("bot-latest-{id}"))
                .on_press(move |s: &mut App| {
                    s.bot_ui.mode = Mode::Work;
                    s.bot_ui.expanded = Some(id);
                }),
        );
    }
    body
}

fn work(s: &App, k: &Kit) -> El {
    let mut body = col().w_full().max_w(800.).gap(12.).child(
        row()
            .w_full()
            .center_y()
            .child(heading(t("My work"), k))
            .child(spacer())
            .child(
                btn(Some(&ui::CHEVRON_LEFT), name(s), Look::Outline, false, k)
                    .key("bot-return")
                    .on_press(show_chat),
            ),
    );
    for job in s
        .bot_ui
        .fleet
        .jobs
        .iter()
        .filter(|j| j.bot == s.bot_ui.active)
    {
        let id = job.id;
        let enabled = job.enabled;
        let web = job.web_url().is_some();
        let mut actions = row()
            .gap(6.)
            .flex_wrap()
            .child(
                btn(
                    None,
                    t(if enabled { "Pause" } else { "Resume" }),
                    Look::Outline,
                    true,
                    k,
                )
                .key(format!("job-toggle-{id}"))
                .on_press(move |s: &mut App| {
                    change(s, |f, db| f.enable_job(db, id, !enabled));
                }),
            )
            .child(
                btn(None, t("Edit"), Look::Ghost, true, k)
                    .key(format!("job-edit-{id}"))
                    .on_press(move |s: &mut App| {
                        show_chat(s);
                        super::bot_requests::edit_job(s, id);
                    }),
            )
            .child(
                btn(None, t("Try now"), Look::Ghost, true, k)
                    .key(format!("job-try-{id}"))
                    .on_press(move |s: &mut App| {
                        if web {
                            change(s, |f, db| f.retry_web(db, id));
                            return;
                        }
                        if let Some(run) = change(s, |f, db| {
                            let j = f
                                .jobs
                                .iter()
                                .find(|j| j.id == id)
                                .cloned()
                                .ok_or_else(|| t("Not found").to_string())?;
                            f.run_job(db, &j)
                        }) {
                            s.bot_ui.expanded = Some(run);
                        }
                    }),
            );
        if s.bot_ui.removing == Some(id) {
            actions = actions
                .child(
                    btn(None, t("Delete this routine"), Look::Danger, true, k)
                        .key("job-delete-confirm")
                        .on_press(move |s: &mut App| {
                            change(s, |f, db| f.delete_job(db, id));
                            s.bot_ui.removing = None;
                        }),
                )
                .child(
                    btn(None, t("Cancel"), Look::Ghost, true, k)
                        .on_press(|s: &mut App| s.bot_ui.removing = None),
                );
        } else {
            actions = actions.child(
                btn(None, t("Delete"), Look::Ghost, true, k)
                    .key(format!("job-delete-{id}"))
                    .on_press(move |s: &mut App| s.bot_ui.removing = Some(id)),
            );
        }
        let mut section = col()
            .w_full()
            .py(10.)
            .gap(8.)
            .border_sides([0., 0., 1., 0.], k.c.border_muted)
            .child(label(t(if enabled { "Active" } else { "Paused" }), k))
            .child(
                text(job.summary())
                    .font(face(13., 500.))
                    .color(k.c.text_base)
                    .wrap(),
            );
        if let Some(last) = job.last.and_then(chrono::DateTime::from_timestamp_millis) {
            section = section.child(hint(
                &format!(
                    "{} · {}",
                    t("Last run"),
                    last.with_timezone(&chrono::Local).format("%d %b %Y %H:%M")
                ),
                k,
            ));
        }
        body = body.child(section.child(actions));
    }
    if s.bot_ui.fleet.runs.iter().any(|r| r.bot == s.bot_ui.active) {
        body = body.child(ui::eyebrow(t("Activity"), k));
    }
    for r in s
        .bot_ui
        .fleet
        .runs
        .iter()
        .filter(|r| r.bot == s.bot_ui.active)
    {
        let id = r.id;
        let open = s.bot_ui.expanded == Some(id);
        body = body.child(
            row()
                .w_full()
                .gap(8.)
                .py(10.)
                .center_y()
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(r.title.clone())
                .key(format!("report-{id}"))
                .hover_fill(k.c.hover)
                .child(
                    icon(
                        if open {
                            &ui::CHEVRON_DOWN
                        } else {
                            &ui::CHEVRON_RIGHT
                        },
                        14.,
                    )
                    .color(k.c.text_muted),
                )
                .child(el().min_w(0.).grow(1.).child(label(&r.title, k)))
                .child(square_chip(
                    t(match r.status.as_str() {
                        "saved" => "Saved to Notes",
                        "dismissed" => "Dismissed",
                        _ => "Report",
                    })
                    .into(),
                    k,
                ))
                .on_press(move |s: &mut App| {
                    s.bot_ui.expanded = (!open).then_some(id);
                    s.bot_ui.follow = None;
                }),
        );
        if !open {
            continue;
        }
        body = body.child(super::assistant_view::article(&r.body, k));
        let mut actions = row().gap(6.).flex_wrap();
        if r.status == "pending" {
            actions = actions
                .child(
                    btn(
                        Some(&ui::NOTES),
                        t("Save to Notes"),
                        Look::Primary,
                        false,
                        k,
                    )
                    .key("bot-save")
                    .on_press(move |s: &mut App| {
                        change(s, |f, db| f.resolve(db, id, true));
                    }),
                )
                .child(
                    btn(None, t("Dismiss"), Look::Ghost, false, k)
                        .key("bot-dismiss")
                        .on_press(move |s: &mut App| {
                            change(s, |f, db| f.resolve(db, id, false));
                        }),
                );
        }
        if let Some(note) = r.note {
            actions = actions.child(
                btn(None, t("Open note"), Look::Outline, false, k)
                    .key("bot-open-note")
                    .on_press(move |s: &mut App| {
                        super::open_note(s, note);
                        s.page = Page::Notes;
                    }),
            );
        }
        if let Some(task) = r.follow_up {
            actions = actions.child(
                btn(None, t("Open task"), Look::Outline, false, k)
                    .key("bot-open-task")
                    .on_press(move |s: &mut App| s.edit_task(task)),
            );
        } else if s.bot_ui.follow != Some(id) {
            actions = actions.child(
                btn(
                    Some(&ui::PLUS),
                    t("Create follow-up task"),
                    Look::Outline,
                    false,
                    k,
                )
                .key("bot-follow-up")
                .on_press(move |s: &mut App| {
                    s.bot_ui.follow = Some(id);
                    s.bot_ui.task_title = TextEdit::new("");
                    s.bot_ui.task_title.focused = true;
                }),
            );
        }
        body = body.child(actions);
        if s.bot_ui.follow == Some(id) && r.follow_up.is_none() {
            body = body
                .child(hint(
                    t("The report will be included in the task description."),
                    k,
                ))
                .child(
                    TextInput::new(&s.bot_ui.task_title)
                        .width(None)
                        .placeholder(t("What needs to move forward?"))
                        .on_edit(|s: &mut App| &mut s.bot_ui.task_title)
                        .build(k)
                        .key("bot-task-title"),
                )
                .child(
                    row()
                        .gap(8.)
                        .child(
                            btn(None, t("Create task"), Look::Primary, false, k)
                                .key("bot-task-confirm")
                                .on_press(move |s: &mut App| {
                                    let title = s.bot_ui.task_title.text.trim().to_string();
                                    if change(s, |f, db| f.follow_up(db, id, title)).is_some() {
                                        s.bot_ui.follow = None;
                                    }
                                }),
                        )
                        .child(
                            btn(None, t("Cancel"), Look::Ghost, false, k)
                                .on_press(|s: &mut App| s.bot_ui.follow = None),
                        ),
                );
        }
    }
    body
}

pub fn assistant(s: &App, k: &Kit, layer: &mut Vec<El>, width: f32) -> El {
    let mut page = row().key("bot-shell").w_full().h_full();
    if s.bot_ui.menu {
        return page.child(rail(s, k)).child(
            el().grow(1.)
                .h_full()
                .on_press(|s: &mut App| s.bot_ui.menu = false)
                .child(
                    btn(None, t("Close"), Look::Ghost, true, k)
                        .on_press(|s: &mut App| s.bot_ui.menu = false),
                ),
        );
    }
    if width >= 820. && (!s.chat.wide || s.bot_ui.mode != Mode::Chat) {
        page = page.child(rail(s, k));
    }
    let mut content = col().key("bot-body").w(0.).grow(1.).h_full();
    if let Some(err) = &s.bot_ui.error {
        content = content.child(
            el().px(18.)
                .py(8.)
                .child(text(err.clone()).color(k.c.danger.fg).font(k.ty.ui).wrap()),
        );
    }
    if s.bot_ui.mode == Mode::Chat {
        page.child(content.child(super::assistant_view::assistant(s, k, layer, width)))
    } else {
        let inner = if s.bot_ui.mode == Mode::Work {
            work(s, k)
        } else {
            setup(s, k)
        };
        page.child(
            content
                .px(26.)
                .py(24.)
                .items_center()
                .scroll(ScrollSpec::default())
                .child(inner),
        )
    }
}
