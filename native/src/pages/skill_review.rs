//! One independently routed, fictional formatting example. Never receives the learned text.
use super::parts::{Look, btn};
use super::{ai, assistant_view, bot_learn, bot_model, bot_view};
use crate::{
    App,
    bots::{ModelRef, skill_review as db_review},
    i18n::t,
};
use rune::{El, Tx, col};
use rune_kit::Kit;
use std::{
    io::Read,
    sync::mpsc::{Receiver, TryRecvError, channel},
    time::Duration,
};

const CHOOSE: &str = "Choose a distinct authorized reviewer before testing.";
const COST: &str = "One fictional example per new eligible candidate, using this API model. Charges may apply. At most 3 attempts and 3072 reserved tokens per UTC day. No chat, learned text, or files are sent.";
const FILES: &str = "Existing file skills require manual review.";
const PAUSED: &str = "Reviewer route changed or was disconnected. Enable it again to continue.";

#[derive(Default)]
pub(super) struct State {
    worker: Option<(std::path::PathBuf, db_review::Evidence, Receiver<Retest>)>,
    notice: Option<(i64, String)>,
    queued: std::collections::VecDeque<(i64, i64)>,
    routine_focus:Option<(i64,i64)>,
}
pub(super) struct Retest {
    pub(super) answer: Option<String>,
    pub(super) tokens: Option<u64>,
}

fn eligible_choice(model: &ModelRef) -> bool {
    if model.model.is_empty()
        || model.model.len() > 128
        || !model
            .model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
    {
        return false;
    }
    (model.via == "key" && ["chatgpt", "claude", "antigravity"].contains(&model.provider.as_str()))
        || (cfg!(test) && model.via == "custom")
}

pub(super) fn route(s: &App, model: &ModelRef) -> Option<(ai::Route, String)> {
    if !eligible_choice(model) {
        return None;
    }
    let route = ai::route_to(s, model).ok().flatten()?;
    let official = model.via == "key"
        && matches!(route.kind.as_str(), "openai" | "google" | "anthropic")
        && route.base == ai::kind_base(&route.kind)
        && route.key.is_some();
    // The fake endpoint exists in native tests only, never a production fallback.
    let fixture = cfg!(test)
        && model.via == "custom"
        && route.kind == "ollama"
        && route.base.starts_with("http://127.0.0.1:")
        && route.key.is_none();
    if !(official || fixture) {
        return None;
    }
    let stamp = db_review::digest(
        &serde_json::to_string(&(
            model,
            &route.kind,
            &route.base,
            route.key.as_deref().map(db_review::digest),
        ))
        .ok()?,
    );
    Some((route, stamp))
}

fn file_conflict(s: &App, bot: i64) -> bool {
    s.store.root.as_deref().is_none_or(|root| {
        let loaded = crate::bots::skill_files::load(root, bot);
        !loaded.skills.is_empty() || !loaded.rejected.is_empty()
    })
}

pub(super) fn verified(
    s: &App,
    bot: i64,
    id: i64,
    digest: &str,
) -> Result<db_review::Proof, String> {
    let proof = s
        .store
        .read(|db| db_review::verified_candidate(db, bot, id, digest))?;
    let (_, stamp) = route(s, &proof.evidence.config.model).ok_or_else(|| t(PAUSED).to_owned())?;
    if stamp != proof.evidence.config.stamp {
        return Err(t(PAUSED).into());
    }
    if file_conflict(s, bot) {
        return Err(t(FILES).into());
    }
    Ok(proof)
}

/// Publish only after rechecking the actual current route and the exact proof. The owner may
/// be parked; publication never switches the active chat or copies the candidate to it.
pub(super) fn activate_verified(s:&mut App,bot:i64,id:i64,digest:&str)->Result<(i64,i64),String>{
    let proof=verified(s,bot,id,digest)?;
    let root=s.store.root.clone().ok_or_else(||t("The skill path could not be verified").to_owned())?;
    let fleet=&s.bot_ui.fleet;
    s.store.write(|db|fleet.publish_reviewed_skill(db,&root,&proof))
        .ok_or_else(||s.store.error.clone().unwrap_or_else(||t("A skill file needs review before recovery can continue.").into()))
}

/// Resume an exact, durable reviewed publication after a crash only if its current reviewer
/// route/config and source proof are still valid. No new provider call or untrusted file overwrite.
pub(super) fn recover_publications(s:&mut App,bot:i64){
    let Some(root)=s.store.root.clone() else{return};
    let pending=s.store.read(|db|s.bot_ui.fleet.reviewed_journal_candidates(db,bot)).unwrap_or_default();
    for (id,digest) in pending{
        let result=verified(s,bot,id,&digest).and_then(|proof|{
            let fleet=&s.bot_ui.fleet;
            s.store.write(|db|fleet.resume_reviewed_skill(db,&root,&proof))
                .ok_or_else(||s.store.error.clone().unwrap_or_else(||t("A skill file needs review before recovery can continue.").into()))
        });
        s.bot_ui.skill_review.notice=Some((bot,match result{
            Ok((_,version))=>t("Reviewed skill activated as version {0}.").replace("{0}",&version.to_string()),
            Err(error)=>error,
        }));
    }
}

/// Enable only in response to the explicit UI consent button, not model output.
pub(super) fn enable(s: &mut App, model: ModelRef) {
    let bot = s.bot_ui.active;
    if bot_learn::mode(s) != bot_learn::Mode::Auto
        || bot_model::of(s, bot).is_none_or(|author| {
            author.model.eq_ignore_ascii_case(&model.model)
                || (!cfg!(test) && author.provider == model.provider)
        })
    {
        s.bot_ui.skill_review.notice = Some((bot, t(CHOOSE).into()));
        return;
    }
    let Some((_, stamp)) = route(s, &model) else {
        s.bot_ui.skill_review.notice = Some((bot, t(PAUSED).into()));
        return;
    };
    if s.store
        .write(|db| db_review::enable(db, bot, &model, &stamp))
        .is_some()
    {
        s.bot_ui.skill_review.notice = None;
    }
}
fn disable(s: &mut App) {
    let bot = s.bot_ui.active;
    s.store.write(|db| db_review::disable(db, bot));
    s.bot_ui.skill_review.notice = None;
}

pub(super) fn start(s: &mut App, id: i64) {
    launch(s, s.bot_ui.active, id, false);
}
pub(super) fn on_staged(s: &mut App, id: i64) {
    let bot=s.bot_ui.active;
    on_staged_for(s,bot,id);
}
pub(super) fn on_staged_for(s:&mut App,bot:i64,id:i64){
    if s.store
        .read(|db| db_review::config(db, bot))
        .ok()
        .flatten()
        .is_some_and(|c| c.enabled && id > c.after_id)
    {
        if s.bot_ui.skill_review.worker.is_some() {
            if s.bot_ui.skill_review.queued.len() < 32
                && !s.bot_ui.skill_review.queued.contains(&(bot, id))
            {
                s.bot_ui.skill_review.queued.push_back((bot, id));
            }
        } else {
            launch(s, bot, id, true);
        }
    }
}
fn launch(s: &mut App, bot: i64, id: i64, automatic: bool) {
    if s.bot_ui.skill_review.worker.is_some() {
        return;
    }
    if file_conflict(s, bot) {
        s.bot_ui.skill_review.notice = Some((bot, t(FILES).into()));
        return;
    }
    let proof = match s.store.read(|db| db_review::preview(db, bot, id)) {
        Ok(p) => p,
        Err(e) => {
            s.bot_ui.skill_review.notice = Some((bot, e));
            return;
        }
    };
    let Some((route, stamp)) = route(s, &proof.config.model) else {
        s.bot_ui.skill_review.notice = Some((bot, t(PAUSED).into()));
        return;
    };
    if stamp != proof.config.stamp {
        s.bot_ui.skill_review.notice = Some((bot, t(PAUSED).into()));
        return;
    }
    // Durable single claim before contacting any provider. No retry after interruption.
    let proof = match s
        .store
        .write(|db| Ok(db_review::claim(db, bot, id, &stamp, automatic)))
    {
        Some(Ok(proof)) => proof,
        Some(Err(error)) => {
            s.bot_ui.skill_review.notice = Some((bot, error));
            return;
        }
        None => return,
    };
    let Some(root) = s.store.root.clone() else {
        return;
    };
    let count = proof.count;
    let (out, inbox) = channel();
    std::thread::spawn(move || {
        let _ = out.send(retest(&route, count));
    });
    s.bot_ui.skill_review.worker = Some((root, proof, inbox));
    s.bot_ui.skill_review.notice = None;
}

pub(super) fn retest(route: &ai::Route, count: usize) -> Retest {
    fn call(route: &ai::Route, count: usize) -> Option<Retest> {
        let system = "Return only a plain Markdown list. No heading, introduction, nested list, code or tools.";
        let prompt = db_review::fictional_prompt(count);
        let (url, mut body) = ai::request(route, system, &prompt);
        match route.kind.as_str() {
            "anthropic" => body["max_tokens"] = 128.into(),
            "google" => {
                body["generationConfig"] =
                    serde_json::json!({"maxOutputTokens":128,"thinkingConfig":{"thinkingBudget":0}})
            }
            "openai" => body["max_completion_tokens"] = 128.into(),
            "ollama" if cfg!(test) => body["max_tokens"] = 128.into(),
            _ => return None,
        }
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(35))
            .build();
        let mut req = agent.post(&url);
        if let Some(key) = &route.key {
            req = match route.kind.as_str() {
                "anthropic" => req
                    .set("x-api-key", key)
                    .set("anthropic-version", "2023-06-01"),
                "google" => req.set("x-goog-api-key", key),
                _ => req.set("authorization", &format!("Bearer {key}")),
            };
        }
        let response = req.send_json(body).ok()?;
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(32769)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 32768 {
            return None;
        }
        let data: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let tokens = match route.kind.as_str() {
            "anthropic" => data["usage"]["input_tokens"]
                .as_u64()
                .and_then(|n| n.checked_add(data["usage"]["output_tokens"].as_u64()?)),
            "ollama" => data["prompt_eval_count"]
                .as_u64()
                .and_then(|n| n.checked_add(data["eval_count"].as_u64()?)),
            _ => ai::tokens_used(&route.kind, &data),
        };
        let plain = match route.kind.as_str() {
            "anthropic" => {
                data["stop_reason"] == "end_turn"
                    && data["content"]
                        .as_array()
                        .is_some_and(|parts| parts.len() == 1 && parts[0]["type"] == "text")
            }
            "google" => data["candidates"].as_array().is_some_and(|c| {
                c.len() == 1
                    && c[0]["finishReason"] == "STOP"
                    && c[0]["content"]["parts"].as_array().is_some_and(|parts| {
                        parts.len() == 1
                            && parts[0]["text"].is_string()
                            && parts[0]["thought"].as_bool() != Some(true)
                    })
            }),
            _ => data["choices"].as_array().is_some_and(|c| {
                c.len() == 1
                    && c[0]["finish_reason"] == "stop"
                    && c[0]["message"]["tool_calls"].is_null()
                    && c[0]["message"]["function_call"].is_null()
            }),
        };
        let actual = if route.kind == "google" {
            data["modelVersion"].as_str()
        } else {
            data["model"].as_str()
        };
        let answer = (plain && actual == Some(route.model.as_str()))
            .then(|| ai::answer_text(&route.kind, &data))
            .filter(|s| s.len() <= 1024);
        Some(Retest { answer, tokens })
    }
    call(route, count).unwrap_or(Retest {
        answer: None,
        tokens: None,
    })
}

pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if let Some((_, _, inbox)) = &s.bot_ui.skill_review.worker {
        let result = match inbox.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(150));
                return false;
            }
            Err(TryRecvError::Disconnected) => Retest {
                answer: None,
                tokens: None,
            },
        };
        let (root, proof, _) = s.bot_ui.skill_review.worker.take().unwrap();
        if s.store.root.as_ref() != Some(&root) {
            s.bot_ui.skill_review.queued.clear();
            return true;
        }
        let stamp = route(s, &proof.config.model)
            .map(|(_, stamp)| stamp)
            .filter(|_| !file_conflict(s, proof.bot));
        let passed = s
            .store
            .write(|db| {
                Ok(db_review::finish(
                    db,
                    &proof,
                    stamp.as_deref(),
                    result.answer.as_deref(),
                    result.tokens,
                ))
            })
            .and_then(Result::ok)
            .unwrap_or(false);
        let notice=if passed{
            match activate_verified(s,proof.bot,proof.id,&proof.body_digest){
                Ok((_,version))=>t("Reviewed skill activated as version {0}.").replace("{0}",&version.to_string()),
                Err(error)=>format!("{} {error}",t("Independent review passed, but file publication is blocked. The previous version is unchanged.")),
            }
        }else{t("Independent retest failed or became stale. No skill was changed.").into()};
        s.bot_ui.skill_review.notice=Some((proof.bot,notice));
        return true;
    }
    if let Some((bot, id)) = s.bot_ui.skill_review.queued.pop_front() {
        launch(s, bot, id, true);
        return true;
    }
    false
}

pub(super) fn focus_routine(s:&mut App,bot:i64,id:i64){
    s.bot_ui.skill_review.routine_focus=Some((bot,id));
}
/// Show only the exact proposed procedure and optional base diff, never report data.
pub(super) fn routine_focus_panel(s:&App,k:&Kit)->Option<El>{
    let(bot,id)=s.bot_ui.skill_review.routine_focus?;
    if s.bot_ui.active!=bot{return None}
    let (body,old)=s.store.read(|db|{
        let(raw,target,base):(String,Option<i64>,Option<i64>)=db.query_row("SELECT body,target,base_version FROM bot_skill_review_candidates WHERE bot=?1 AND id=?2 AND state='pending' AND id IN (SELECT candidate FROM bot_skill_routine_sources WHERE bot=?1)",rusqlite::params![bot,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(|e|e.to_string())?;
        let body:crate::bots::Procedure=serde_json::from_str(&raw).map_err(|e|e.to_string())?;
        let old=if let(Some(skill),Some(version))=(target,base){
            s.bot_ui.fleet.skills(db,bot)?.into_iter().find(|s|s.id==skill).and_then(|s|s.version(version).map(|v|v.body.clone()))
        }else{None};
        Ok((body,old))
    }).ok()?;
    let mut panel=col().w_full().gap(7.0).key("bot-routine-skill-draft")
        .child(bot_view::label(&format!("{} #{id}",t("Verified routine skill suggestion")),k))
        .child(bot_view::hint(&body.name,k))
        .child(bot_view::hint(&body.purpose,k))
        .child(bot_view::hint(&body.steps.join("\n"),k))
        .child(bot_view::hint(t("Only the formatting property was verified, not the content of the routine."),k));
    if let Some(old)=old{
        panel=panel.child(bot_view::hint(&super::bot_learn::line_diff(&old.steps.join("\n"),&body.steps.join("\n")),k));
    }
    if super::bot_learn::mode(s)!=super::bot_learn::Mode::Auto{
        panel=panel.child(bot_view::hint(t("Choose Automatic and configure an independent reviewer to activate this routine suggestion."),k));
    }
    Some(panel)
}

pub(super) fn reviewer_panel(s: &App, k: &Kit) -> El {
    let bot = s.bot_ui.active;
    let cfg = s.store.read(|db| db_review::config(db, bot)).ok().flatten();
    let mut panel = col()
        .w_full()
        .gap(7.0)
        .key("bot-skill-reviewer")
        .child(bot_view::label(t("Independent skill reviewer"), k))
        .child(bot_view::hint(t(COST), k));
    if let Some(cfg) = cfg.as_ref().filter(|c| c.enabled) {
        let current = route(s, &cfg.model).is_some_and(|(_, stamp)| stamp == cfg.stamp);
        let conflict = file_conflict(s, bot);
        panel = panel.child(bot_view::hint(
            &format!(
                "{}: {}",
                t("Reviewer"),
                assistant_view::maker_and_model(s, &cfg.model)
            ),
            k,
        ));
        if !current {
            panel = panel.child(bot_view::hint(t(PAUSED), k));
        }
        panel = panel.child(
            btn(None, t("Disable reviewer"), Look::Outline, true, k)
                .key("bot-skill-review-disable")
                .on_press(move |s: &mut App| {
                    if s.bot_ui.active == bot {
                        disable(s);
                    }
                }),
        );
        for (id, state) in s
            .store
            .read(|db| db_review::pending(db, bot))
            .unwrap_or_default()
            .into_iter()
            .take(20)
        {
            let proof = s.store.read(|db| db_review::preview(db, bot, id));
            let status = match state.as_str() {
                "verified" => {
                    if proof.as_ref().is_ok_and(|p| {
                        current
                            && !conflict
                            && s.store
                                .read(|db| {
                                    db_review::verified_candidate(db, bot, id, &p.body_digest)
                                })
                                .is_ok()
                    }) {
                        t("Independent fictional retest passed. No skill was changed.")
                    } else {
                        t("Skill review evidence is incomplete or has changed.")
                    }
                }
                "running" => {
                    if s.bot_ui
                        .skill_review
                        .worker
                        .as_ref()
                        .is_some_and(|(_, p, _)| p.id == id && p.bot == bot)
                    {
                        t("Reviewing fictional example")
                    } else {
                        t("Review interrupted. It will not be retried automatically.")
                    }
                }
                "failed" => t("Independent retest failed or became stale. No skill was changed."),
                _ => {
                    if proof.is_ok() && current && !conflict {
                        t("Pending fictional retest")
                    } else {
                        t("Skill review evidence is incomplete or has changed.")
                    }
                }
            };
            panel = panel.child(bot_view::hint(&format!("#{id}: {status}"), k));
            if state == "pending"
                && proof.is_ok()
                && current
                && !conflict
                && s.bot_ui.skill_review.worker.is_none()
            {
                panel = panel.child(
                    btn(None, t("Run fictional retest"), Look::Outline, true, k)
                        .key(format!("bot-skill-review-run-{id}"))
                        .on_press(move |s: &mut App| {
                            if s.bot_ui.active == bot {
                                start(s, id);
                            }
                        }),
                );
            }
        }
    } else if s.bot_ui.profile_advanced || super::bot_learn::pending(s).is_some_and(|n|n>0) || s.bot_ui.skill_review.routine_focus.is_some_and(|(owner,_)|owner==bot) {
        panel = panel.child(bot_view::hint(t(CHOOSE), k)).child(bot_view::hint(t("A different direct API provider and model is required. Subscription and custom routes cannot verify an independent model."),k));
        let (options, _) = assistant_view::model_picks(s);
        for (value, _, _) in options {
            let mut parts = value.splitn(3, '|');
            let (Some(provider), Some(via), Some(model)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let base = (via == "custom")
                .then(|| s.store.setting("provider.url"))
                .flatten();
            let to = ModelRef {
                provider: provider.into(),
                via: via.into(),
                model: model.into(),
                base,
            };
            if bot_model::of(s, bot).is_none_or(|author| {
                author.model.eq_ignore_ascii_case(model)
                    || (!cfg!(test) && author.provider == provider)
            }) || !eligible_choice(&to)
            {
                continue;
            }
            let words = format!(
                "{}: {}",
                t("Enable reviewer (API charges may apply)"),
                assistant_view::maker_and_model(s, &to)
            );
            panel = panel.child(
                btn(None, &words, Look::Outline, true, k)
                    .key(format!("bot-skill-review-enable-{provider}-{model}"))
                    .on_press(move |s: &mut App| {
                        if s.bot_ui.active == bot {
                            enable(s, to.clone());
                        }
                    }),
            );
        }
    }
    if let Some((owner, notice)) = &s.bot_ui.skill_review.notice
        && *owner == bot
    {
        panel = panel.child(bot_view::hint(notice, k));
    }
    panel
}
