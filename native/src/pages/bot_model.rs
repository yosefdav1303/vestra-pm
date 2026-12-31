//! The one way a bot's request reaches its model. Chat, web answers and routines use it.

use std::path::PathBuf;

use super::ai::{self, MAKERS, Route};
use super::assistant::Answer;
use crate::App;
use crate::acp::{self, AiImageInput, StreamHandler, errors};
use crate::bots::ModelRef;
use crate::i18n::t;

/// The model picked for this bot, when it has one of its own.
pub(super) fn own(s: &App, bot: i64) -> Option<&ModelRef> {
    let bot = s.bot_ui.fleet.bots.iter().find(|held| held.id == bot)?;
    bot.model.as_ref()
}

/// The model this bot answers with: its own, else the default from Settings.
pub(super) fn of(s: &App, bot: i64) -> Option<ModelRef> {
    own(s, bot).cloned().or_else(|| ai::default_model(s))
}

/// Why a bot's model cannot be asked.
#[derive(Debug, PartialEq)]
pub(super) enum Shut {
    NoModel,
    /// The model lost its key, address or account. Another model never takes over.
    Gone,
    Failed(String),
}

impl Shut {
    /// What the user can do about it.
    pub fn words(&self, s: &App, bot: i64) -> String {
        match (self, of(s, bot)) {
            (Self::Failed(error), _) => t(error).to_owned(),
            (Self::Gone, Some(to)) => {
                let maker = MAKERS.iter().find(|maker| maker.id == to.provider);
                let name = maker.map_or(to.model.as_str(), |maker| maker.name);
                t("{0} can’t answer right now. Connect it again in Settings or choose another model.")
                    .replace("{0}", name)
            }
            _ => t("Connect an AI in Settings first.").to_owned(),
        }
    }
}

enum Way {
    Account { root: PathBuf, index: usize },
    Route(Route),
}

/// One bot's connection to its model, ready to move into a worker thread. It keeps this
/// route even when the bot's model changes before the answer arrives.
pub(super) struct Line {
    pub to: ModelRef,
    way: Way,
}

/// The signed-in account a choice answers through. An account not checked yet is tried.
fn subscription(s: &App, to: &ModelRef) -> Option<usize> {
    let index = MAKERS
        .iter()
        .position(|maker| to.via == "subscription" && maker.id == to.provider)?;
    (super::settings_sub::signed(s, index) || !s.set.ai.subs.known(index)).then_some(index)
}

pub(super) fn line(s: &App, bot: i64) -> Result<Line, Shut> {
    let to = of(s, bot).ok_or(Shut::NoModel)?;
    line_to(s,to)
}

pub(super) fn line_to(s: &App,to: ModelRef) -> Result<Line, Shut> {
    #[cfg(test)]
    if let Some(route) = super::routine_model::simulated_route(&to) { return Ok(Line { to, way: Way::Route(route) }); }
    if let Some((index, root)) = subscription(s, &to).zip(super::settings_sub::root()) {
        let way = Way::Account { root, index };
        return Ok(Line { to, way });
    }
    match ai::route_to(s, &to) {
        Ok(Some(route)) => Ok(Line {
            to,
            way: Way::Route(route),
        }),
        Ok(None) => Err(Shut::Gone),
        Err(error) => Err(Shut::Failed(error)),
    }
}

impl Line {
    /// Non-secret identity of the actual resolved primary model route for comparable skill uses.
    pub fn skill_use_route_digest(&self)->Result<String,String>{
        let resolved=match &self.way {
            Way::Route(route)=>("route",Some(route.kind.as_str()),Some(route.base.as_str())),
            Way::Account{index,..}=>("account",Some(MAKERS[*index].id),None),
        };
        serde_json::to_string(&(&self.to,resolved)).map(|raw|crate::bots::skill_files::digest(&raw)).map_err(|e|e.to_string())
    }

    /// History authorization has a stricter route identity than skill performance.
    /// Reuse the local one-way credential stamp scheme used by independent skill review.
    /// Never persist or report the key itself. Subscription account identity is unknown.
    pub fn history_route_digest(&self)->Result<String,String>{
        let Way::Route(route)=&self.way else { return Err("Account identity is not available for history reuse.".into()); };
        let credential=route.key.as_deref().map(crate::bots::skill_files::digest);
        serde_json::to_string(&("chat-history-v1",&self.to,&route.kind,&route.base,&route.model,credential))
            .map(|raw|crate::bots::skill_files::digest(&raw)).map_err(|e|e.to_string())
    }

    /// Whether an account answers. Only accounts report their steps while they work.
    pub fn account(&self) -> bool {
        matches!(self.way, Way::Account { .. })
    }

    /// The provider card that counts this request, when it has one.
    pub fn maker(&self) -> Option<&'static str> {
        MAKERS
            .iter()
            .find(|maker| maker.id == self.to.provider)
            .map(|maker| maker.id)
    }

    /// Waits for the answer, so call it from a worker thread. An error that an agent sends as
    /// its answer comes back as an error.
    pub fn ask(
        &self,
        system: &str,
        prompt: &str,
        images: &[AiImageInput],
        reasoning: &str,
        steps: Option<Box<StreamHandler>>,
    ) -> Result<Answer, String> {
        let answer = self.send(system, prompt, images, reasoning, steps).and_then(|answer| match errors::posing(&answer.text) {
            true => Err(answer.text),
            false => Ok(answer),
        });
        answer.map_err(|error| if errors::full(&error) { t(errors::FULL).to_owned() } else { error })
    }

    /// A routine keeps the provider's reported token parts without inventing them.
    pub fn routine_ask(&self, system: &str, prompt: &str, reasoning: &str) -> Result<(Answer, crate::bots::routine_models::TokenUsage), String> {
        use crate::bots::routine_models::TokenUsage;
        let answer = match &self.way {
            Way::Route(route) => ai::send_detail(route,system,prompt,&[]).map(|(text,usage)| (
                Answer { text, tokens:usage.total, context_used:usage.total, context_size:route.context_size, ..Answer::default() }, usage)),
            Way::Account {..} => self.ask(system,prompt,&[],reasoning,None).map(|answer| {
                let usage=TokenUsage { input:None,output:None,total:answer.tokens };
                (answer,usage)
            }),
        };
        answer.and_then(|(answer,usage)| if errors::posing(&answer.text) { Err(answer.text) } else { Ok((answer,usage)) })
            .map_err(|error| if errors::full(&error) { t(errors::FULL).to_owned() } else { error })
    }

    /// A workflow must not authorize a different key/account at the same model route.
    /// The nonce never leaves the process; no reusable secret or key fingerprint is logged.
    pub(super) fn workflow_route_digest(&self)->Result<String,String>{
        static NONCE:std::sync::OnceLock<Option<String>>=std::sync::OnceLock::new();
        let nonce=NONCE.get_or_init(||rusqlite::Connection::open_in_memory().and_then(|db|db.query_row("SELECT lower(hex(randomblob(32)))",[],|r|r.get(0))).ok()).as_ref().ok_or("Workflow route binding unavailable")?;
        let Way::Route(route)=&self.way else{return Err("Workflow direct route required".into());};
        let exact=serde_json::to_string(&(nonce,&self.to,&route.kind,&route.base,&route.key)).map_err(|_|"Workflow route binding unavailable")?;
        Ok(crate::bots::skill_files::digest(&exact))
    }

    pub(super) fn workflow_ask(&self,system:&str,prompt:&str,timeout:std::time::Duration)->Result<(String,crate::bots::routine_models::TokenUsage),String>{
        match &self.way{
            Way::Route(route)=>ai::send_workflow(route,system,prompt,timeout),
            Way::Account{..}=>Err("Workflow subscription routes are not supported".into()),
        }
    }

    /// Group workers use the exact directly connected API route; subscription agents
    /// have no independently cancellable/current credential-bound group transport.
    pub(super) fn group_route(&self)->Option<ai::Route>{
        match &self.way{Way::Route(route)=>Some(route.clone()),Way::Account{..}=>None}
    }

    fn send(
        &self,
        system: &str,
        prompt: &str,
        images: &[AiImageInput],
        reasoning: &str,
        steps: Option<Box<StreamHandler>>,
    ) -> Result<Answer, String> {
        match &self.way {
            Way::Route(route) => {
                let (text, tokens) = ai::send(route, system, prompt, images)?;
                Ok(Answer { text, tokens, context_used: tokens, context_size: route.context_size, ..Answer::default() })
            }
            Way::Account { root, index } => {
                let provider = MAKERS[*index].id;
                let words = format!("{system}\n\n{prompt}");
                let model = &self.to.model;
                let answer =
                    acp::ask_stream(root, provider, model, reasoning, &words, images, steps)?;
                Ok(Answer {
                    text: answer.text,
                    tokens: answer.tokens,
                    context_used: answer.used,
                    context_size: answer.size,
                    ..Answer::default()
                })
            }
        }
    }
}

#[cfg(test)]
#[path = "bot_model_tests.rs"]
mod tests;

