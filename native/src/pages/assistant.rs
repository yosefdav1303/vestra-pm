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

/// The web search of the request in flight is done, so its plan can move to the answer step.
static WEB_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One provider answer, with the context use it reported when known.
pub struct Answer {
    pub text: String,
    pub tokens: Option<u64>,
    pub context_used: Option<u64>,
    pub context_size: Option<u64>,
}

pub struct Chat {
    /// The provider card the Assistant uses; empty leaves it to Other provider.
    pub provider: String,
    pub prompt: TextEdit,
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
            provider: String::new(),
            prompt: TextEdit::new(""),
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

pub fn load_chats(s: &mut App) {
    s.chat.waiting = None;
    s.chat.counted = None;
    s.chat.thread.clear();
    s.chat.current = None;
    s.chat.acts.clear();
    s.chat.attachments.clear();
    s.chat.context_used = None;
    s.chat.context_size = None;
    s.chat.before = None;
    s.chat.reasoning = s
        .store
        .setting(REASONING)
        .filter(|value| matches!(value.as_str(), "off" | "low" | "medium" | "high"))
        .unwrap_or_else(|| "off".to_owned());
    s.chat.memory.facts = s
        .store
        .setting(super::assistant_side::MEMORY)
        .map(|raw| super::assistant_side::parse(&raw))
        .unwrap_or_default();
    let saved: serde_json::Value = s
        .store
        .setting(CHATS)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .or_else(|| super::assistant_old::read(s.store.root.as_deref()?))
        .unwrap_or_default();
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
        let id = s
            .chat
            .current
            .unwrap_or_else(|| s.chat.chats.iter().map(|chat| chat.id).max().unwrap_or(0) + 1);
        s.chat.current = Some(id);
        let turns = s.chat.thread.clone();
        match s.chat.chats.iter_mut().find(|chat| chat.id == id) {
            Some(chat) => {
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
    let chats: Vec<serde_json::Value> = s
        .chat
        .chats
        .iter()
        .map(|chat| {
            serde_json::json!({ "id": chat.id, "title": chat.title, "folder": chat.folder, "turns": chat.turns, "acts": chat.acts, "attachments": chat.attachments, "context_used": chat.context_used, "context_size": chat.context_size })
        })
        .collect();
    let raw = serde_json::json!({ "folders": s.chat.folders, "chats": chats, "archived": s.chat.archived })
        .to_string();
    s.store
        .write(|connection| vestra_core::write_setting(connection, CHATS, &raw));
}

/// What the workspace itself can say without a provider: matching notes, tasks, projects, and files.
fn local_answer(s: &App, prompt: &str) -> String {
    let lower = prompt.to_lowercase();
    let mut words: Vec<String> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.len() > 3)
        .map(str::to_owned)
        .collect();
    if words.is_empty() {
        words = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| word.len() >= 2)
            .map(str::to_owned)
            .collect();
    }
    let hit = |text: &str| {
        let text = text.to_lowercase();
        words.iter().any(|word| text.contains(word))
    };
    let mut lines = Vec::new();
    for note in s
        .store
        .notes
        .iter()
        .filter(|note| note.deleted_at.is_none() && (hit(&note.title) || hit(&note.body)))
        .take(5)
    {
        lines.push(format!("- **{}** ({})", note.title, t("Pages")));
    }
    for task in s
        .store
        .tasks
        .iter()
        .filter(|task| task.deleted_at.is_none() && (hit(&task.title) || hit(&task.description)))
        .take(5)
    {
        lines.push(format!(
            "- **{}** ({})",
            task.title,
            t(crate::ui::status_label(&task.status))
        ));
    }
    for project in s
        .store
        .projects
        .iter()
        .filter(|project| hit(&project.name) || hit(&project.description))
        .take(5)
    {
        lines.push(format!("- **{}** ({})", project.name, t("Projects")));
    }
    for file in s
        .store
        .files
        .iter()
        .filter(|file| hit(&file.name) || hit(&file.folder))
        .take(5)
    {
        lines.push(format!("- **{}** ({})", file.name, t("Files")));
    }
    if lines.is_empty() {
        t("Nothing in local notes, tasks, projects, or files matches that. Set up a provider in Settings for full answers.").to_owned()
    } else {
        format!("{}\n\n{}", t("From your workspace:"), lines.join("\n"))
    }
}

impl Chat {
    pub fn busy(&self) -> bool {
        self.waiting.is_some()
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
    if !design && s.chat.docs.is_empty() && super::palette::local(s, &prompt) {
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
            let answer = local_answer(s, &prompt);
            s.chat.plan = Default::default();
            let docs = std::mem::take(&mut s.chat.docs);
            super::assistant_attach::remember(s, &docs);
            s.chat
                .thread
                .push((true, super::assistant_attach::shown(&prompt, &docs)));
            s.chat.thread.push((false, answer));
            (s.chat.prompt, s.chat.error) = (cleared_prompt(), None);
            return save_chats(s);
        }
        Err(error) => return s.chat.error = Some(t(&error).to_owned()),
    };
    let docs = std::mem::take(&mut s.chat.docs);
    super::assistant_attach::remember(s, &docs);
    let earlier = s.chat.thread.clone();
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
        false => remembered.or_else(|| super::assistant_excel::workspace_target(s)),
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
    let web = (!design && super::assistant_web::wants(&prompt)).then(|| prompt.clone());
    // The plan panel is for work with real steps — designs, documents, diagrams, web or
    // spreadsheet work. A plain question just gets its answer, no ceremony.
    s.chat.plan = if want != Want::Chat || web.is_some() || excel_target.is_some() {
        let mut plan = super::assistant_plan::answering(want, web.is_some());
        if web.is_some() {
            // Understanding and evidence are already gathered above; the web search is in hand.
            plan.at = 2;
        }
        plan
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
    let (reply, inbox) = channel();
    WEB_DONE.store(false, std::sync::atomic::Ordering::Relaxed);
    let work = move || {
        let hits = match web.as_deref().map(super::assistant_web::search) {
            Some(Ok(hits)) => {
                WEB_DONE.store(true, std::sync::atomic::Ordering::Relaxed);
                hits
            }
            Some(Err(error)) => {
                reply.send(Err(error)).ok();
                return super::focus::wake_windows();
            }
            None => Vec::new(),
        };
        let mut prompt = super::assistant_web::context(&hits, &prompt);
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
                None => super::assistant_web::cited(answer.text, &hits),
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

/// Takes the answer once it has arrived. True when something on screen changed.
pub fn poll_chat(s: &mut App, tx: &mut Tx) -> bool {
    let Some((inbox, want)) = &s.chat.waiting else {
        return false;
    };
    let want = *want;
    let reply = match inbox.try_recv() {
        Ok(reply) => reply,
        Err(TryRecvError::Empty) => {
            // The web search is done and the model is writing: move the plan's pulse along.
            if WEB_DONE.load(std::sync::atomic::Ordering::Relaxed)
                && s.chat.plan.at == 2
                && s.chat.plan.steps.len() > 3
            {
                s.chat.plan.at = s.chat.plan.steps.len() - 1;
                tx.wake_after(std::time::Duration::from_millis(150));
                return true;
            }
            tx.wake_after(std::time::Duration::from_millis(150));
            return false;
        }
        Err(TryRecvError::Disconnected) => Err("The request stopped before it answered".to_owned()),
    };
    s.chat.waiting = None;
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
