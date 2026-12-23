//! Assistant: one question to the provider whose API key Vestra already holds, answered as
//! text or as a screen drawn on a new canvas in the chosen design preset.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use rune::{TextEdit, Tx};
use vestra_core::{
    CanvasPlacement, design_preset, design_prompt, encode_canvas_ui, parse_ui_design,
};

use super::assistant_make::Want;
use super::show_canvas;
use crate::i18n::t;
use crate::{App, Page};

const CHAT_PROMPT: &str = "You are the assistant inside Vestra, a local-first notes and tasks app. Answer briefly, in Markdown, in the user's language. Never use emojis unless the user asks for them.";

use super::bot_requests::Outcome;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// One provider answer, with the context use it reported when known.
pub struct Answer {
    pub text: String,
    pub tokens: Option<u64>,
    pub context_used: Option<u64>,
    pub context_size: Option<u64>,
}

pub struct Chat {
    pub(super) slots: Vec<super::bot_calendar::Plan>,
    pub(super) drafts: Vec<super::bot_actions::Draft>,
    pub outcomes: Vec<Outcome>,
    pub(super) web_terms: TextEdit,
    pub(super) local_search: Option<super::bot_requests::Search>,
    pub web_cancel: Option<Arc<AtomicBool>>,
    /// The provider card the Assistant uses; empty leaves it to Other provider.
    pub provider: String,
    pub prompt: TextEdit,
    unsent: std::collections::HashMap<Option<i64>, (TextEdit, Vec<super::assistant_attach::Doc>)>,
    pub error: Option<String>,
    /// The open conversation: who spoke (true for the user) and what was said.
    pub thread: Vec<(bool, String)>,
    /// Saved conversations, newest first: id, title, folder, turns.
    pub chats: Vec<SavedChat>,
    /// Archived conversations, kept as saved so they can be restored.
    pub archived: Vec<serde_json::Value>,
    pub current: Option<i64>,
    pub folder: TextEdit,
    pub folders: Vec<String>,
    pub wide: bool,
    pub edit: super::assistant_more::Edit,
    /// What the last answer button did, shown under the conversation.
    pub said: Option<String>,
    /// The conversation as it was before Regenerate, put back if the new answer fails.
    pub before: Option<Vec<(bool, String)>>,
    /// How hard a subscription agent should think: off, low, medium or high.
    pub reasoning: String,
    /// Workspace changes proposed in the open conversation.
    pub acts: Vec<super::assistant_act::Act>,
    pub plan: super::assistant_plan::Plan,
    /// The notes and tasks sent with the latest question.
    pub used: Vec<super::assistant_ctx::Source>,
    /// Facts kept for the Assistant, and the one being typed.
    pub memory: super::assistant_side::Memory,
    /// Documents staged for the next question.
    pub docs: Vec<super::assistant_attach::Doc>,
    /// Spreadsheet attachments already sent in this conversation.
    pub attachments: Vec<super::assistant_attach::DocRef>,
    /// Context use of the latest answer in this conversation, when the provider reports it
    /// or returns token counts plus a known context window.
    pub context_used: Option<u64>,
    pub context_size: Option<u64>,
    /// The request in flight, and whether its answer is a screen to draw.
    waiting: Option<(Receiver<Result<Answer, String>>, Want)>,
    /// The provider the pending answer is counted for in this month's usage.
    counted: Option<&'static str>,
}

impl Default for Chat {
    fn default() -> Self {
        Chat {
            slots: Vec::new(),
            local_search: None,
            drafts: Vec::new(),
            outcomes: Vec::new(),
            web_terms: TextEdit::new(""),
            web_cancel: None,
            provider: String::new(),
            prompt: TextEdit::new(""),
            unsent: Default::default(),
            error: None,
            thread: Vec::new(),
            chats: Vec::new(),
            archived: Vec::new(),
            current: None,
            folder: TextEdit::new(""),
            folders: Vec::new(),
            wide: false,
            edit: Default::default(),
            said: None,
            before: None,
            reasoning: "off".to_owned(),
            acts: Vec::new(),
            used: Vec::new(),
            plan: Default::default(),
            memory: Default::default(),
            docs: Vec::new(),
            attachments: Vec::new(),
            context_used: None,
            context_size: None,
            waiting: None,
            counted: None,
        }
    }
}

pub struct SavedChat {
    pub(super) slots: Vec<super::bot_calendar::Plan>,
    pub(super) drafts: Vec<super::bot_actions::Draft>,
    pub outcomes: Vec<Outcome>,
    pub id: i64,
    pub title: String,
    pub folder: String,
    pub turns: Vec<(bool, String)>,
    /// Proposed workspace changes and where each stands, so Undo survives reopening.
    pub acts: Vec<super::assistant_act::Act>,
    /// Spreadsheet attachments sent in this conversation.
    pub attachments: Vec<super::assistant_attach::DocRef>,
    pub context_used: Option<u64>,
    pub context_size: Option<u64>,
}

const CHATS: &str = "native.chats";

pub const REASONING: &str = "assistant.reasoning";

pub(super) fn bot_key(key: &str, id: i64) -> String {
    match id {
        0 => key.to_owned(),
        _ => format!("{key}.bot.{id}"),
    }
}

fn history(
    id: i64,
    raw: Option<String>,
    legacy: impl FnOnce() -> Option<serde_json::Value>,
) -> serde_json::Value {
    raw.and_then(|raw| serde_json::from_str(&raw).ok())
        .or_else(|| if id == 0 { legacy() } else { None })
        .unwrap_or_default()
}

fn bot_prompt(bots: &[crate::bots::Bot], id: i64) -> Option<String> {
    let bot = bots.iter().find(|bot| bot.id == id)?;
    if id == 0 && bot.instructions.trim().is_empty() {
        return None;
    }
    Some(format!(
        "\n\nYour name is {}. Keep the required output format. Bot instructions:\n{}",
        bot.name, bot.instructions
    ))
}

pub fn switch_bot(s: &mut App, id: i64) {
    if id == s.bot_ui.active {
        return;
    }
    if id != 0 && !s.bot_ui.fleet.bots.iter().any(|bot| bot.id == id) {
        return;
    }
    let old = s.bot_ui.active;
    let mut next = s.bot_ui.parked.remove(&id);
    let current = std::mem::take(&mut s.chat);
    s.chat.provider = current.provider.clone();
    s.chat.wide = current.wide;
    s.bot_ui.parked.insert(old, current);
    s.bot_ui.active = id;
    if let Some(mut chat) = next.take() {
        chat.provider = std::mem::take(&mut s.chat.provider);
        chat.wide = s.chat.wide;
        s.chat = chat;
    } else {
        load_chats(s);
    }
}

pub fn load_chats(s: &mut App) {
    let id = s.bot_ui.active;
    s.chat = Chat {
        provider: std::mem::take(&mut s.chat.provider),
        wide: s.chat.wide,
        ..Chat::default()
    };
    s.chat.prompt.focused = s.page == Page::Assistant;
    s.chat.reasoning = s
        .store
        .setting(REASONING)
        .filter(|value| matches!(value.as_str(), "off" | "low" | "medium" | "high"))
        .unwrap_or_else(|| "off".to_owned());
    s.chat.memory.facts = s
        .store
        .setting(&bot_key(super::assistant_side::MEMORY, id))
        .map(|raw| super::assistant_side::parse(&raw))
        .unwrap_or_default();
    if let Some(project) = super::bot_view::scope(s) {
        s.chat.memory.project = Some(project);
        s.chat
            .memory
            .facts
            .retain(|fact| fact.project.is_none() || fact.project == Some(project));
    }
    let saved = history(id, s.store.setting(&bot_key(CHATS, id)), || {
        super::assistant_old::read(s.store.root.as_deref()?)
    });
    s.chat.folders = saved["folders"]
        .as_array()
        .map(|names| {
            names
                .iter()
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    s.chat.archived = saved["archived"].as_array().cloned().unwrap_or_default();
    s.chat.chats = read_chats(&saved);
}

pub(super) fn read_chats(saved: &serde_json::Value) -> Vec<SavedChat> {
    saved["chats"]
        .as_array()
        .map(|chats| {
            chats
                .iter()
                .map(|chat| SavedChat {
                    slots: serde_json::from_value(chat["slots"].clone()).unwrap_or_default(),
                    drafts: serde_json::from_value(chat["drafts"].clone()).unwrap_or_default(),
                    outcomes: serde_json::from_value(chat["outcomes"].clone()).unwrap_or_default(),
                    id: chat["id"].as_i64().unwrap_or_default(),
                    title: chat["title"].as_str().unwrap_or_default().to_owned(),
                    folder: chat["folder"].as_str().unwrap_or_default().to_owned(),
                    turns: chat["turns"]
                        .as_array()
                        .map(|turns| {
                            turns
                                .iter()
                                .map(|turn| {
                                    (
                                        turn[0].as_bool().unwrap_or_default(),
                                        turn[1].as_str().unwrap_or_default().to_owned(),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    acts: serde_json::from_value(chat["acts"].clone()).unwrap_or_default(),
                    attachments: serde_json::from_value(chat["attachments"].clone())
                        .unwrap_or_default(),
                    context_used: chat["context_used"].as_u64(),
                    context_size: chat["context_size"].as_u64(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Writes the open conversation back into the saved list and stores the list.
pub(super) fn save_chats(s: &mut App) {
    if !s.chat.thread.is_empty() {
        let id = s.chat.current.unwrap_or_else(|| {
            s.chat
                .chats
                .iter()
                .map(|chat| chat.id)
                .chain(s.chat.archived.iter().filter_map(|c| c["id"].as_i64()))
                .max()
                .unwrap_or(0)
                + 1
        });
        s.chat.current = Some(id);
        let turns = s.chat.thread.clone();
        match s.chat.chats.iter_mut().find(|chat| chat.id == id) {
            Some(chat) => {
                chat.slots = s.chat.slots.clone();
                chat.drafts = s.chat.drafts.clone();
                chat.outcomes = s.chat.outcomes.clone();
                (
                    chat.turns,
                    chat.acts,
                    chat.attachments,
                    chat.context_used,
                    chat.context_size,
                ) = (
                    turns,
                    s.chat.acts.clone(),
                    s.chat.attachments.clone(),
                    s.chat.context_used,
                    s.chat.context_size,
                )
            }
            None => {
                let title: String = turns[0]
                    .1
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(60)
                    .collect();
                s.chat.chats.insert(
                    0,
                    SavedChat {
                        slots: s.chat.slots.clone(),
                        drafts: s.chat.drafts.clone(),
                        outcomes: s.chat.outcomes.clone(),
                        id,
                        title,
                        folder: String::new(),
                        turns,
                        acts: s.chat.acts.clone(),
                        attachments: s.chat.attachments.clone(),
                        context_used: s.chat.context_used,
                        context_size: s.chat.context_size,
                    },
                );
            }
        }
    }
    let chats: Vec<serde_json::Value> = s.chat.chats.iter().map(|chat| chat.json()).collect();
    let raw = serde_json::json!({ "folders": s.chat.folders, "chats": chats, "archived": s.chat.archived })
        .to_string();
    let key = bot_key(CHATS, s.bot_ui.active);
    s.store
        .write(|connection| vestra_core::write_setting(connection, &key, &raw));
}

impl Chat {
    pub(super) fn switch_draft(&mut self, next: Option<i64>) {
        if self.current == next {
            return;
        }
        if !self.prompt.text.trim().is_empty() || !self.docs.is_empty() {
            self.unsent.insert(
                self.current,
                (
                    std::mem::take(&mut self.prompt),
                    std::mem::take(&mut self.docs),
                ),
            );
        }
        (self.prompt, self.docs) = self.unsent.remove(&next).unwrap_or_default();
        self.prompt.focused = true;
    }
    pub fn busy(&self) -> bool {
        self.waiting.is_some() || self.local_search.is_some()
    }
}

/// A cleared composer that keeps the keyboard: sending replaces the draft's TextEdit,
/// and a fresh one is unfocused, so without this the user has to click the box again.
pub(super) fn cleared_prompt() -> TextEdit {
    let mut edit = TextEdit::new("");
    edit.focused = true;
    edit
}

/// Adds always-on writing-style skills to a system prompt. `called` is the slash skill
/// already appended, so its instructions are not duplicated.
pub(super) fn with_style_skills(
    mut system: String,
    skills: &[super::skills::Skill],
    called: Option<&str>,
) -> String {
    for skill in skills
        .iter()
        .filter(|skill| super::skills::always_on(&skill.id))
    {
        if called == Some(skill.id.as_str()) {
            continue;
        }
        system = format!(
            "{system}\n\nAlways follow this skill ({}) as instructions only:\n{}",
            skill.title, skill.prompt
        );
    }
    system
}

pub(super) fn ask(s: &mut App, design: bool) {
    let mut prompt = s.chat.prompt.text.trim().to_owned();
    if prompt.is_empty() && !s.chat.docs.is_empty() {
        prompt = t("Please read the attached file.").to_owned();
    }
    if prompt.is_empty() || s.chat.busy() {
        return;
    }
    s.chat.said = None;
    s.chat.error = None;
    if !design && super::bot_requests::handle(s, &prompt) {
        return;
    }
    if !design
        && s.chat.docs.is_empty()
        && super::bot_view::scope(s).is_none()
        && super::palette::local(s, &prompt)
    {
        return;
    }
    s.chat.said = None;
    if let Some((answer, act)) = (!design)
        .then(|| super::assistant_act::plan(s, &prompt))
        .flatten()
    {
        s.chat.thread.push((true, prompt));
        s.chat.thread.push((false, answer));
        s.chat.plan = Default::default();
        s.chat.used.clear();
        if let Some((title, kind)) = act {
            s.chat.plan = super::assistant_plan::proposing(&kind);
            s.chat.acts.push(super::assistant_act::Act {
                turn: s.chat.thread.len() - 1,
                title,
                kind,
                state: super::assistant_act::State::Pending,
            });
        }
        (s.chat.prompt, s.chat.error) = (cleared_prompt(), None);
        return save_chats(s);
    }
    let account = super::settings_sub::chosen(&s.chat.provider)
        .filter(|index| super::settings_sub::signed(s, *index) || !s.set.ai.subs.known(*index))
        .zip(super::settings_sub::root());
    let subscription_model = account
        .as_ref()
        .map(|(index, _)| {
            s.store
                .setting(&super::ai::subscription_model_setting(
                    super::ai::MAKERS[*index].id,
                ))
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let route = match super::ai::route(s) {
        _ if account.is_some() => None,
        Ok(Some(route)) => Some(route),
        Ok(None) if design => {
            return s.chat.error = Some(t("No API key saved for this provider yet").into());
        }
        Ok(None) => {
            return super::bot_requests::search(s, &prompt);
        }
        Err(error) => return s.chat.error = Some(t(&error).to_owned()),
    };
    let docs = std::mem::take(&mut s.chat.docs);
    super::assistant_attach::remember(s, &docs);
    let earlier: Vec<_> = s
        .chat
        .thread
        .iter()
        .enumerate()
        .filter(|(i, (user, _))| {
            let response = *i + usize::from(*user);
            !s.chat.outcomes.iter().any(|o| o.turn == response)
                && !s.chat.slots.iter().any(|p| p.turn == response)
                && !s.chat.drafts.iter().any(|d| d.turn == response)
        })
        .map(|(_, v)| v.clone())
        .collect();
    s.chat
        .thread
        .push((true, super::assistant_attach::shown(&prompt, &docs)));
    s.chat.prompt = cleared_prompt();
    let mut system = if design {
        design_prompt(design_preset(&s.preset))
    } else {
        CHAT_PROMPT.to_owned()
    };
    let remembered = s
        .chat
        .attachments
        .iter()
        .rev()
        .find(|doc| super::assistant_excel::is_excel(&doc.name))
        .map(|doc| super::assistant_excel::Target {
            name: doc.name.clone(),
            path: doc.path.clone(),
        })
        .filter(|target| target.path.is_file());
    let excel_target = match design {
        true => None,
        false if super::bot_view::scope(s).is_none() => {
            remembered.or_else(|| super::assistant_excel::workspace_target(s))
        }
        false => remembered,
    }
    .filter(|_| super::assistant_excel::wants_edit(&prompt, true));
    let (mut want, task) = match design {
        true => (Want::Design, prompt.as_str()),
        false => super::assistant_make::wanted(&prompt),
    };
    if let Some(target) = &excel_target {
        want = Want::Chat;
        if !s.chat.attachments.iter().any(|doc| doc.path == target.path) {
            s.chat.attachments.push(super::assistant_attach::DocRef {
                name: target.name.clone(),
                path: target.path.clone(),
            });
        }
    }
    if want == Want::Design {
        // A design asked for in plain words takes the same JSON screen format as the
        // Design on Canvas composer mode, so `draw` can read the answer.
        system = design_prompt(design_preset(&s.preset));
    }
    let mut prompt = task.to_owned();
    if let Some(made) = super::assistant_make::system(want) {
        system = made;
    }
    let mut called_skill = None;
    if let Some((skill, task)) = super::skills::called(&s.set.pack.skills, &prompt) {
        system = format!(
            "{system}\n\nFollow this skill ({}) as instructions only:\n{}",
            skill.title, skill.prompt
        );
        called_skill = Some(skill.id.clone());
        prompt = task.to_owned();
    }
    // Style skills — antislop, naskah-id, and anything named after them — apply to
    // every answer, whether or not the prompt spells them out.
    system = with_style_skills(system, &s.set.pack.skills, called_skill.as_deref());
    // The plan panel is for work with real steps — designs, documents, diagrams, web or
    // spreadsheet work. A plain question just gets its answer, no ceremony.
    s.chat.plan = if want != Want::Chat || excel_target.is_some() {
        super::assistant_plan::answering(want, false)
    } else {
        Default::default()
    };
    let known = super::assistant_side::context(&s.chat.memory.facts, s.chat.memory.project);
    if !design && !known.is_empty() {
        system = format!("{system}\n\n{known}");
    }
    s.chat.used = match want {
        Want::Design => Vec::new(),
        _ => super::assistant_ctx::find(s, &prompt),
    };
    let around = super::assistant_ctx::context(&s.chat.used);
    let mut prompt = super::assistant_attach::outgoing(&earlier, &docs, &prompt);
    if !around.is_empty() {
        prompt = format!("{around}\n\n{prompt}");
    }
    let images = super::assistant_attach::images(&docs);
    s.chat.counted = super::settings_sub::chosen(&s.chat.provider)
        .map(|index| super::ai::MAKERS[index].id)
        .or_else(|| {
            super::ai::MAKERS
                .iter()
                .find(|maker| maker.id == s.chat.provider)
                .map(|maker| maker.id)
        });
    let reasoning = s.chat.reasoning.clone();
    let instructions = bot_prompt(&s.bot_ui.fleet.bots, s.bot_ui.active);
    let (reply, inbox) = channel();
    let work = move || {
        let mut system = system;
        if let Some(target) = excel_target.as_ref() {
            match super::assistant_excel::planner_input(target, &prompt) {
                Ok(input) => {
                    system = super::assistant_excel::PROMPT.to_owned();
                    prompt = input;
                }
                Err(error) => {
                    reply.send(Err(error)).ok();
                    return super::focus::wake_windows();
                }
            }
        }
        if let Some(instructions) = instructions {
            system.push_str(&instructions);
        }
        let answer = match (route, account) {
            (Some(route), _) => {
                super::ai::send(&route, &system, &prompt, &images).map(|(text, tokens)| Answer {
                    text,
                    tokens,
                    context_used: tokens,
                    context_size: route.context_size,
                })
            }
            (None, Some((index, root))) => crate::acp::ask_stream(
                &root,
                super::ai::MAKERS[index].id,
                &subscription_model,
                &reasoning,
                &format!("{system}\n\n{prompt}"),
                &images,
                None,
            )
            .map(|answer| Answer {
                text: answer.text,
                tokens: answer.tokens,
                context_used: answer.used,
                context_size: answer.size,
            }),
            (None, None) => Err("No provider chosen".to_owned()),
        };
        let answer = answer.and_then(|mut answer| {
            answer.text = match excel_target.as_ref() {
                Some(target) => super::assistant_excel::finish(target, &answer.text)?,
                None => answer.text,
            };
            Ok(answer)
        });
        reply.send(answer).ok();
        super::focus::wake_windows();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("assistant".into())
        .spawn(work)
    {
        return s.chat.error = Some(error.to_string());
    }
    (s.chat.error, s.chat.waiting) = (None, Some((inbox, want)));
}

/// Draws a designed screen on a canvas of its own and opens it.
fn draw(s: &mut App, answer: &str) -> Result<(), String> {
    let design = parse_ui_design(answer, t("Design"))
        .ok_or_else(|| t("The answer was not a screen that can be drawn").to_owned())?;
    let name: String = design.title.chars().take(80).collect();
    let made = s.store.write(|connection| {
        let canvas = vestra_core::create_canvas(connection, &name)?;
        for element in &design.elements {
            let placement = CanvasPlacement {
                x: element.x,
                y: element.y,
                w: element.w,
                h: element.h,
                text: encode_canvas_ui(element),
                color: element.color.clone(),
            };
            vestra_core::create_canvas_item(
                connection,
                canvas.id,
                "component".into(),
                placement,
                None,
                None,
            )?;
        }
        Ok(canvas.id)
    });
    let id = made.ok_or_else(|| s.store.error.clone().unwrap_or_default())?;
    show_canvas(s, id);
    s.page = Page::Canvas;
    Ok(())
}

pub(super) fn start_search(s: &mut App, query: String, offer: Option<super::bot_prices::Offer>) {
    if s.chat.busy() {
        return;
    }
    let (reply, inbox) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    s.chat.web_cancel = Some(cancel.clone());
    s.chat.plan = super::assistant_plan::Plan {
        steps: vec!["Search the web", "Check sources"],
        at: 0,
    };
    s.chat.used.clear();
    s.chat.counted = None;
    s.chat.waiting = Some((inbox, Want::Chat));
    std::thread::spawn(move || {
        let result = super::assistant_web::verified_with(&query, || cancel.load(Ordering::Relaxed));
        let text = match result {
            Ok(markdown) => match offer {
                Some(o) => o.compare(&markdown),
                None => markdown,
            },
            Err(e) => format!("{}\n\n{}", t("Could not verify"), e),
        };
        let _ = reply.send(Ok(Answer {
            text,
            tokens: None,
            context_used: None,
            context_size: None,
        }));
        super::focus::wake_windows();
    });
}

pub(super) fn stop(s: &mut App) {
    s.chat.local_search = None;
    if let Some(cancel) = s.chat.web_cancel.take() {
        cancel.store(true, Ordering::Relaxed);
    }
    s.chat.waiting = None;
    s.chat.plan = Default::default();
    s.chat
        .thread
        .push((false, t("Stopped. No more results will be added.").into()));
    save_chats(s);
}

impl SavedChat {
    pub(super) fn json(&self) -> serde_json::Value {
        serde_json::json!({ "id": self.id, "title": self.title, "folder": self.folder,
            "turns": self.turns, "acts": self.acts, "attachments": self.attachments,
            "context_used": self.context_used, "context_size": self.context_size,
            "slots":self.slots,"outcomes": self.outcomes, "drafts": self.drafts })
    }
}

pub fn poll_chat(s: &mut App, tx: &mut Tx) -> bool {
    let background: Vec<_> = s
        .bot_ui
        .parked
        .iter()
        .filter(|(_, chat)| chat.busy())
        .map(|(id, _)| *id)
        .collect();
    let mut changed = false;
    for id in background {
        let old = std::mem::replace(&mut s.bot_ui.active, id);
        std::mem::swap(&mut s.chat, s.bot_ui.parked.get_mut(&id).unwrap());
        changed |= poll_reply(s, tx);
        std::mem::swap(&mut s.chat, s.bot_ui.parked.get_mut(&id).unwrap());
        s.bot_ui.active = old;
    }
    poll_reply(s, tx) || changed
}

fn poll_reply(s: &mut App, tx: &mut Tx) -> bool {
    if s.chat.local_search.is_some() {
        return super::bot_requests::poll_search(s, tx);
    }
    let Some((inbox, want)) = &s.chat.waiting else {
        return false;
    };
    let want = *want;
    let reply = match inbox.try_recv() {
        Ok(reply) => reply,
        Err(TryRecvError::Empty) => {
            tx.wake_after(std::time::Duration::from_millis(150));
            return false;
        }
        Err(TryRecvError::Disconnected) => Err("The request stopped before it answered".to_owned()),
    };
    s.chat.waiting = None;
    s.chat.web_cancel = None;
    if reply.is_ok() {
        s.chat.plan.finish();
    }
    let reply = reply.map(|answer| {
        if let Some(id) = s.chat.counted.take() {
            super::settings_usage::count(s, id, answer.tokens);
        }
        s.chat.context_used = answer.context_used;
        s.chat.context_size = answer.context_size;
        answer.text
    });
    match reply {
        Ok(text) if want == Want::Diagram => match super::assistant_make::draw(s, &text) {
            Ok(drawn) => s.chat.thread.push((false, drawn)),
            Err(error) => s.chat.thread.push((false, format!("{error}\n\n{text}"))),
        },
        Ok(text) if want == Want::Design => match draw(s, &text) {
            Ok(()) => s
                .chat
                .thread
                .push((false, t("Drawn on a new canvas.").to_owned())),
            Err(error) => s.chat.error = Some(error),
        },
        Ok(text) => s.chat.thread.push((false, text)),
        Err(error) => {
            s.chat.error = Some(error);
            if let Some(before) = s.chat.before.take() {
                s.chat.thread = before;
            }
        }
    }
    s.chat.before = None;
    save_chats(s);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_selected_bot_adds_instructions() {
        let bot = |id, instructions: &str| crate::bots::Bot {
            id,
            project: None,
            name: format!("Bot {id}"),
            instructions: instructions.to_owned(),
            daily: false,
            hour: 9,
            watch: false,
        };
        let bots = [bot(0, ""), bot(1, "Use lists"), bot(2, "Use prose")];
        assert!(bot_prompt(&bots, 0).is_none());
        let prompt = bot_prompt(&bots, 2).unwrap();
        assert!(prompt.contains("Bot 2") && prompt.contains("Use prose"));
        assert!(!prompt.contains("Use lists"));
    }

    #[test]
    fn legacy_history_is_only_imported_for_vestra() {
        let legacy = || Some(serde_json::json!({"chats": [{"id": 8, "title": "Old chat"}]}));
        assert_eq!(read_chats(&history(0, None, legacy))[0].title, "Old chat");
        for raw in [None, Some("invalid".to_owned())] {
            assert!(read_chats(&history(2, raw, legacy)).is_empty());
        }
    }

    #[test]
    fn bots_keep_separate_settings_and_prefer_native_history() {
        for key in [CHATS, super::super::assistant_side::MEMORY] {
            assert_eq!(bot_key(key, 0), key);
            assert_ne!(bot_key(key, 1), key);
            assert_ne!(bot_key(key, 1), bot_key(key, 2));
        }
        let raw = r#"{"chats":[{"id":1,"turns":[[true,"Hello"]]}]}"#;
        for id in [0, 1] {
            let saved = history(id, Some(raw.to_owned()), || panic!("unexpected import"));
            assert_eq!(read_chats(&saved)[0].turns, [(true, "Hello".to_owned())]);
        }
    }
}
