//! Ways of working a bot learns from its user. A correction typed under an answer is noted.
//! When the same kind of work is corrected again and again, the bot asks once, in plain words,
//! whether to always do it that way. Only what the user types counts: pages, files, reports and
//! the answers of the model never teach it anything.

use super::assistant::{bot_key, cleared_prompt, save_chats};
use super::bot_do::{self, Kind};
use super::{assistant_side as memory, bot_turn, bot_view};
use crate::App;
use crate::bots::learn::{self, Match, Said};
use crate::bots::{Correction, Origin, Skill};
use crate::i18n::{speaking, spoken, t};
use rune::TextEdit;

const MODE: &str = "bot.learns";
/// The bot asks at most once in this many seconds, whatever it noticed.
const APART: i64 = 20 * 3600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mode {
    /// Asks before a repeated correction becomes a way of working.
    Ask,
    /// Requires verified automatic review. Until then it leaves the active skills unchanged.
    Auto,
    Off,
}

impl Mode {
    pub(super) const ALL: [(Mode, &'static str); 3] = [(Mode::Ask, "ask"), (Mode::Auto, "auto"), (Mode::Off, "off")];
}

pub(super) fn mode(s: &App) -> Mode {
    let saved = s.store.setting(&bot_key(MODE, s.bot_ui.active)).unwrap_or_default();
    Mode::ALL.iter().find(|(_, name)| *name == saved).map_or(Mode::Ask, |(mode, _)| *mode)
}

/// Turning it off also drops what was noted and led to nothing.
pub(super) fn set_mode(s: &mut App, mode: Mode) {
    let bot = s.bot_ui.active;
    let key = bot_key(MODE, bot);
    let name = Mode::ALL.iter().find(|(each, _)| *each == mode).map_or("ask", |(_, name)| *name);
    bot_view::change(s, |fleet, db| {
        vestra_core::write_setting(db, &key, name)?;
        if mode != Mode::Auto {crate::bots::skill_review::disable(db,bot)?;}
        if mode == Mode::Off {
            db.execute("UPDATE bot_skill_routine_sources SET notice=0 WHERE bot=?1",[bot]).map_err(|e|e.to_string())?;
            fleet.discard_skill_reviews(db, bot)?;
            fleet.clear_corrections(db, bot)
        } else { Ok(()) }
    });
}

/// What the open chat holds of this.
#[derive(Default)]
pub(super) struct Learning {
    /// The way of working that went along with the latest request: its chat, its answer, its
    /// number and its name.
    used: Option<(Option<i64>, usize, i64, String)>,
    /// What was pasted into the message box since Vestra started. It is somebody's text, and
    /// not what the user typed.
    pasted: Vec<String>,
    file_warning: Option<String>,
}

impl Learning {
    pub(super) fn busy(&self) -> bool {
        false // No external review worker until independent, proven retest is implemented.
    }
}

/// Most pastes kept in mind.
const PASTES: usize = 30;
/// Words in a row that make a message the same as something pasted, or as an answer. An answer
/// often repeats a few words of the user, a paste does not.
const PASTED: usize = 3;
const ANSWERED: usize = 5;

/// Text came into the message box without being typed there.
pub(super) fn pasted(s: &mut App, words: &str) {
    let held = &mut s.chat.learning.pasted;
    if words.trim().is_empty() {
        return;
    }
    if held.len() >= PASTES {
        held.remove(0);
    }
    held.push(words.to_owned());
}

/// The saved ways of working of the open bot, also the ones that are paused.
pub(super) fn kept(s: &App) -> Vec<Skill> {
    let bot = s.bot_ui.active;
    let all = s.store.read(|db| s.bot_ui.fleet.skills(db, bot)).unwrap_or_default();
    all.into_iter().filter(|skill| skill.active.is_some()).collect()
}

/// The name of a saved way of working, paused or not.
pub(super) fn name(skill: &Skill) -> &str {
    skill.active.and_then(|number| skill.version(number)).map_or("", |version| version.body.name.as_str())
}

/// The one that fits a request.
fn fitting(s: &App, request: &str) -> Option<Skill> {
    let (bot, project) = (s.bot_ui.active, memory::project(s));
    let skills = s.store.read(|db| s.bot_ui.fleet.usable_skills(db, bot, project)).ok()?;
    match learn::matching(&skills, request) {
        Match::One(skill) => Some(skill.clone()),
        Match::Several(skills) => skills.first().map(|skill| (*skill).clone()),
        Match::Unsure(_) | Match::None => None,
    }
}

/// The request that the answer before turn `end` was for. Corrections in between change it and
/// are no request of their own.
fn request(s: &App, end: usize) -> Option<&str> {
    const BACK: usize = 12;
    let before = s.chat.thread.get(..end)?;
    let mine = before.iter().rev().take(BACK).filter(|(mine, _)| *mine).map(|(_, words)| words.as_str());
    let mut mine = mine.filter(|words| learn::agreed(words).is_none());
    mine.find(|words| !learn::corrects(words))
}

/// The way of working for a message: the one that fits it, or the one of the work it corrects.
fn way(s: &App, asked: &str, turn: usize) -> Option<Skill> {
    fitting(s, asked).or_else(|| fitting(s, request(s, turn).filter(|_| learn::corrects(asked))?))
}

/// What the model is told when one of them fits this message.
pub(super) struct BoundRule {
    pub text:String,
    pub ticket:Option<crate::bots::UseTicket>,
}

/// The exact rule selected while assembling the actual system message. Never derive a
/// version from whatever happens to be active when a response returns.
pub(super) fn bound_rule(s:&App,asked:&str)->Option<BoundRule> {
    let skill=way(s,asked,s.chat.thread.len())?;
    let version=skill.in_force()?;
    let managed=s.store.read(|db|s.bot_ui.fleet.managed_skill(db,skill.bot,skill.id)).ok()?;
    if !managed {return Some(BoundRule{text:learn::instructions(&version.body),ticket:None})}
    let (approved,digest)=s.store.read(|db|s.bot_ui.fleet.approved_skill_markdown(db,skill.bot,skill.id)).ok()??;
    let root=s.store.root.as_deref()?;
    let current=crate::bots::skill_files::read_managed(root,skill.bot,skill.id).ok()??;
    let exact=crate::bots::skill_files::digest(&current)==digest;
    let raw=if exact{current}else{approved};
    let permission=s.store.read(|db|crate::bots::skill_permission::accepted(db,skill.bot,skill.id,version.number,&digest)).ok()?;
    let text=if let Some(permission)=permission{
        crate::bots::skill_files::managed_instructions_for_permission(&raw,permission).ok()?
    }else{crate::bots::skill_files::managed_instructions(&raw).ok()?};
    Some(BoundRule{text,ticket:Some(crate::bots::UseTicket{bot:skill.bot,skill:skill.id,version:version.number,raw_digest:digest,model_digest:String::new(),name:version.body.name.clone(),exact_file:exact,score_eligible:permission.is_none(),performance_trial:!learn::corrects(asked)&&learn::agreed(asked).is_none()})})
}

pub(super) fn rule(s:&App,asked:&str)->Option<String> {
    bound_rule(s,asked).map(|rule|rule.text)
}

/// An actual dispatch-pinned model identity, never a current model guessed after the reply.
pub(super) fn pin_use_model(ticket:&mut Option<crate::bots::UseTicket>,digest:Result<String,String>){
    if let Some(use_ref)=ticket{
        if let Ok(digest)=digest{use_ref.model_digest=digest;}
        else{*ticket=None}
    }
}

pub(super) fn record_actual_use(s:&mut App,ticket:&crate::bots::UseTicket,turn:usize,request:&str,plain:bool){
    if ticket.bot!=s.bot_ui.active{return}
    let Some(chat)=s.chat.current else{return};
    let Some((false,result))=s.chat.thread.get(turn).cloned() else{return};
    s.chat.learning.used=Some((Some(chat),turn,ticket.skill,ticket.name.clone()));
    let allow_auto=mode(s)==Mode::Auto;
    let fleet=&s.bot_ui.fleet;
    if s.store.write(|db|fleet.record_managed_use(db,ticket,chat,turn,request,&result,plain,allow_auto)).is_none(){
        s.chat.said=Some(t("Skill usage could not be recorded; performance was not scored.").into());
        return;
    }
    apply_pending_rollbacks(s);
}

pub(super) fn apply_pending_rollbacks(s:&mut App){
    let bot=s.bot_ui.active;
    let Some(root)=s.store.root.clone() else{return};
    let pending=s.store.read(|db|s.bot_ui.fleet.pending_skill_rollbacks(db,bot)).unwrap_or_default();
    for rollback in pending {
        if rollback.reason=="retest"{continue;}
        if let Some(true)=bot_view::change(s,|fleet,db|fleet.apply_managed_rollback(db,&root,&rollback)){
            let words=if let Some(previous)=rollback.previous{
                t("Skill automatically rolled back to version {0} after verified performance decline.").replace("{0}",&previous.to_string())
            }else{t("Skill disabled after a verified retest failed.").to_owned()};
            s.chat.said=Some(words);
        }else if let Some(error)=s.bot_ui.error.clone(){s.chat.said=Some(error);}
    }
}


/// Existing SQLite approvals get an exact local mirror; this is not a new learned
/// version and never activates an inactive procedure or overwrites a reserved file.
pub(super) fn mirror_legacy(s:&mut App)->Option<String>{
    let (bot,Some(root))=(s.bot_ui.active,s.store.root.clone()) else{return None};
    match s.store.read(|db|s.bot_ui.fleet.legacy_needs_mirror(db,bot)){
        Ok(false)=>None,
        Ok(true)=>if bot_view::change(s,|fleet,db|fleet.mirror_legacy_skills(db,&root,bot)).is_some(){None}
            else{Some(s.bot_ui.error.clone().unwrap_or_else(||t("A skill file needs review before recovery can continue.").into()))},
        Err(error)=>Some(t(&error).to_owned()),
    }
}

/// Consume only durable independently evaluated failures, never model output or a
/// generic provider success. Each bot is exact, including a parked/background bot.
pub(super) fn consume_active_retest_failures(s:&mut App)->bool{
    let Some(root)=s.store.root.clone() else{return false};
    let pending=s.store.read(crate::bots::skill_active_retest::pending_active_failures).unwrap_or_default();
    let mut changed=false;
    for (bot,skill,version,digest) in pending{
        let prepared=s.store.read(|db|s.bot_ui.fleet.prepared_retest_rollbacks(db,bot)).unwrap_or_default().into_iter().find(|j|j.skill==skill);
        let (done,previous)=if let Some(j)=prepared{
            if j.current!=version||j.evidence_digest!=digest{continue}
            let Ok(proof)=s.store.read(|db|crate::bots::skill_active_retest::verified_active_failure(db,bot,skill,version,&digest)) else{continue};
            if !super::skill_active_retest::route_stamp_matches(s,bot,&proof.evidence.config){continue}
            let done=bot_view::change(s,|fleet,db|fleet.resume_verified_retest_rollback(db,&root,&proof)).is_some();
            (done,j.previous)
        }else{
            let Ok(proof)=super::skill_active_retest::verified_active_failure(s,bot,skill,version,&digest) else{continue};
            let Some(Some(rollback))=bot_view::change(s,|fleet,db|fleet.schedule_verified_retest_rollback(db,&proof)) else{continue};
            let done=bot_view::change(s,|fleet,db|fleet.apply_verified_retest_rollback(db,&root,&rollback,&proof))==Some(true);
            (done,rollback.previous)
        };
        if done{
            let words=if let Some(previous)=previous{
                t("Skill rolled back to version {0} after a verified independent retest failed.").replace("{0}",&previous.to_string())
            }else{t("Skill paused after a verified independent retest failed.").to_owned()};
            super::skill_active_retest::rollback_notice(s,bot,skill,&words);
            if s.bot_ui.active==bot{s.chat.said=Some(words);}
            changed=true;
        }else if let Some(error)=s.bot_ui.error.clone(){
            super::skill_active_retest::rollback_notice(s,bot,skill,&error);
        }
    }
    changed
}

/// Before actual dispatch, record ordinary direct local file edits as new versions; no unknown
/// permissions or missing path are activated. No new model request is started here.
pub(super) fn sync_managed(s:&mut App) {
    s.chat.learning.file_warning=None;
    let (bot,Some(root))=(s.bot_ui.active,s.store.root.clone()) else { return };
    super::skill_review::recover_publications(s,bot);
    consume_active_retest_failures(s);
    let needs=s.store.read(|db|s.bot_ui.fleet.managed_needs_sync(db,&root,bot));
    let failure=match needs {
        Ok(false)=>None,
        Ok(true)=>if bot_view::change(s,|fleet,db|fleet.sync_managed_disk_edits(db,&root,bot)).is_some() {None}
            else {Some(s.bot_ui.error.clone().unwrap_or_else(||t("A skill file needs review before recovery can continue.").into()))},
        Err(error)=>Some(t(&error).to_owned())
    };
    let failure=failure.or_else(||mirror_legacy(s));
    if let Some(error)=failure {
        s.chat.learning.file_warning=Some(error.clone());
        s.chat.said=Some(error);
    }
    apply_pending_rollbacks(s);
}

/// The words of the way of working that goes along with this message. They are the user's own,
/// so a search must not carry them away.
pub(super) fn words(s: &App, asked: &str) -> Option<String> {
    let skill = way(s, asked, s.chat.thread.len())?;
    let body = &skill.in_force()?.body;
    let lines = [&body.steps, &body.limits, &body.stops].into_iter().flatten();
    Some(lines.fold(body.name.clone(), |all, line| format!("{all}\n{line}")))
}

/// The way of working behind an answer, for the line under it.
pub(super) fn used(s: &App, turn: usize) -> Option<(i64, &str)> {
    let (chat, at, id, name) = s.chat.learning.used.as_ref()?;
    (*chat == s.chat.current && *at == turn).then_some((*id, name.as_str()))
}

/// The user's message as something to learn from. `None` when it is anything else, or when its
/// words were pasted or stand in an answer already.
fn correction(s: &App, typed: &str, turn: usize) -> Option<Said> {
    // The corrected answer stands right under a message of the user. A report of a routine does
    // not, so what is said about it belongs to no request.
    let answered = turn >= 3 && !s.chat.thread[turn - 2].0 && s.chat.thread[turn - 3].0;
    if !answered || !learn::corrects(typed) || bot_turn::for_vestra(typed) {
        return None;
    }
    let request = learn::about(request(s, turn - 1)?)?;
    // Never retain text that the local secret masker would alter.
    if crate::bots::skill_files::mask(typed) != typed || crate::bots::skill_files::mask(&request) != request { return None; }
    let pasted = |words: &str| s.chat.learning.pasted.iter().any(|held| learn::copied(words, held, PASTED));
    let answers = s.chat.thread[..turn].iter().filter(|(mine, _)| !mine);
    let copied = answers.into_iter().any(|(_, words)| learn::copied(typed, words, ANSWERED));
    (!copied && !pasted(typed) && !pasted(&request)).then(|| Said { request, words: typed.trim().to_owned() })
}

/// An answer has landed. `typed` is what the user wrote for it, and `None` when a file came
/// along or the answer has a format of its own.
pub(super) fn landed(s: &mut App, turn: usize, typed: Option<&str>) {
    if let Some(warning)=s.chat.learning.file_warning.take() {
        s.chat.said=Some(s.chat.said.take().map_or(warning.clone(),|note|format!("{note}\n{warning}")));
    }
    let Some(typed) = typed else { return };
    let way = way(s, typed, turn.saturating_sub(1));
    if !s.chat.learning.used.as_ref().is_some_and(|(chat,at,_,_)|*chat==s.chat.current&&*at==turn){
        s.chat.learning.used=way.as_ref().filter(|way|s.store.read(|db|s.bot_ui.fleet.managed_skill(db,way.bot,way.id)).ok()==Some(false))
            .map(|way|(s.chat.current,turn,way.id,name(way).to_owned()));
    }
    // The message made or changed something, so it was an order. Remembering it is no reason to
    // ask any less often about the way of working.
    let acted = s.chat.deeds.iter().any(|deed| deed.turn == turn && !matches!(deed.kind, Kind::Fact(_)));
    let mode = mode(s);
    if mode == Mode::Off || acted {
        return;
    }
    let Some(said) = correction(s, typed, turn) else { return };
    if mode==Mode::Ask {
        if let Some(way)=way.as_ref().filter(|_|learn::lasting(typed)) {
            if revise(s,way,&[said],turn,None){save_chats(s);}
            return;
        }
    }
    let (bot, project, now) = (s.bot_ui.active, bot_view::scope(s), chrono::Local::now().timestamp());
    let source_chat=s.chat.current;
    let result_digest=response_digest(&s.chat.thread[turn].1);
    let noted=bot_view::change(s,|fleet,db|{
        let noted=fleet.note_correction(db,bot,project,&said,now)?;
        if mode==Mode::Auto && let (Some(chat),Some(newest))=(source_chat,noted.last()){
            fleet.bind_skill_review_evidence(db,bot,project,newest.id,chat,turn,&result_digest)?;
        }
        Ok(noted)
    }).unwrap_or_default();
    if mode==Mode::Auto{
        // Historical Ask-only rows have no actual response provenance and cannot be used
        // as automatic evidence. The newest eligible correction belongs to this saved turn.
        let eligible=s.store.read(|db|{
            let mut held=Vec::new();
            for each in &noted {
                let bound:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_evidence WHERE correction=?1 AND bot=?2 AND project IS ?3)",rusqlite::params![each.id,bot,project],|r|r.get(0)).map_err(|e|e.to_string())?;
                if bound{held.push((*each).clone());}
            }
            Ok(held)
        }).unwrap_or_default();
        let Some(latest)=eligible.last() else{return};
        if let Some(way)=way.as_ref().filter(|_|learn::lasting(typed)){
            if let Some(base)=way.in_force(){
                let next=crate::bots::skill_review::replacement_for_explicit_rule(&base.body,&latest.said.words)
                    .or_else(||learn::taught(&base.body,&latest.said.words));
                if let Some(body)=next{stage(s,turn,Some((way.id,base.number)),&body,&[latest.id]);}
            }
            return;
        }
        let all:Vec<_>=eligible.iter().map(|c|c.said.clone()).collect();
        let one=vec![latest.said.clone()];
        let source=if (crate::bots::skill_review::new_source_threshold(&one)
            && !crate::bots::skill_review::new_source_threshold(&all))
            || (!learn::repeated(&all)&&learn::explicitly_lasting(typed)){vec![(*latest).clone()]}else{eligible};
        let words:Vec<_>=source.iter().map(|c|c.said.clone()).collect();
        if !learn::repeated(&words)&&!learn::explicitly_lasting(typed){return}
        if let Some(body)=learn::plainly(&words){
            let ids:Vec<_>=source.iter().map(|c|c.id).collect();
            stage(s,turn,None,&body,&ids);
        }else{review_unavailable(s);}
        return;
    }
    let repeated=learn::repeated(&noted.iter().map(|held|held.said.clone()).collect::<Vec<_>>());
    let noted=if repeated{noted}else if learn::explicitly_lasting(typed){noted.last().cloned().into_iter().collect()}else{return};
    if noted.is_empty(){return;}
    // Pages stand at the end of an answer from the web, and the question would hide them.
    let answer = &s.chat.thread[turn].1;
    let asked = s.store.read(|db| s.bot_ui.fleet.asked_since(db, bot, now - APART)).unwrap_or(true);
    if (asked && !learn::explicitly_lasting(typed)) || s.chat.halt.is_some() || s.chat.said.is_some() || !memory::listed(answer).pages.is_empty() {
        return;
    }
    let question = speaking(spoken(&format!("{} {}", said.request, said.words)), || question(&noted));
    if bot_view::change(s, |fleet, db| fleet.open_lesson(db, bot, &noted, &question, now)).is_some() {
        s.chat.thread[turn].1.push_str(&format!("\n\n{question}"));
        save_chats(s);
    }
}

fn response_digest(answer: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(answer.as_bytes()))
}

/// Persist an inactive candidate with only local source references. No reviewer is invoked.
fn stage(s: &mut App, turn: usize, target: Option<(i64, i64)>, body: &crate::bots::Procedure, ids: &[i64]) {
    let (bot, project, now) = (s.bot_ui.active, bot_view::scope(s), chrono::Local::now().timestamp());
    let origin = Origin { chat: s.chat.current, turn: Some(turn), manual: false };
    let digest = response_digest(&s.chat.thread[turn].1);
    if let Some(id)=bot_view::change(s, |fleet, db| fleet.stage_skill_review(db, bot, project, target, body, &origin, ids, &digest, now)) {
        s.chat.said = Some(t("Skill candidate saved locally for review. No skill was changed.").into());
        super::skill_review::on_staged(s,id);
    } else {
        review_unavailable(s);
    }
}

pub(super) fn pending(s: &App) -> Option<i64> {
    s.store.read(|db| s.bot_ui.fleet.pending_skill_reviews(db, s.bot_ui.active)).ok()
}

/// Successful delivery is not proof of task success or an independent example retest.
/// Until the actual review exists, automatic activation must remain closed.
fn review_unavailable(s: &mut App) {
    s.chat.said = Some(t("This correction needs manual review. No skill was changed. Use Ask first.").into());
}

/// One plain question with the user's own words in it, and no buttons.
fn question(noted: &[Correction]) -> String {
    let short = |words: &str| {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let cut: String = words.chars().take(70).collect();
        if cut.len() < words.len() { format!("“{}…”", cut.trim_end()) } else { format!("“{words}”") }
    };
    let newest = &noted[noted.len().saturating_sub(learn::OFTEN)..];
    let words: Vec<_> = newest.iter().map(|held| short(&held.said.words)).collect();
    t("You have corrected work like this {0} times: {1}. Shall I always do it that way from now on?")
        .replace("{0}", &noted.len().to_string())
        .replace("{1}", &words.join(", "))
}

/// Whether a lesson question still waits for fresh input from this user.
pub(super) fn awaits_lesson(s: &App, answer: &str) -> bool {
    s.store.read(|db| s.bot_ui.fleet.asked_lesson(db, s.bot_ui.active, answer))
        .map_or(true, |held| held.is_some())
}

/// "Iya" and "ga usah" typed under that question decide it. Any other message goes past it.
pub(super) fn replied(s: &mut App, prompt: &str) -> bool {
    let Some(yes) = learn::agreed(prompt) else { return false };
    let Some((false, last)) = s.chat.thread.last().cloned() else { return false };
    let bot = s.bot_ui.active;
    let held = s.store.read(|db| s.bot_ui.fleet.asked_lesson(db, bot, &last)).ok().flatten();
    let Some((lesson, noted)) = held else { return false };
    s.chat.thread.push((true, prompt.to_owned()));
    s.chat.prompt = cleared_prompt();
    let turn = s.chat.thread.len();
    speaking(spoken(&last), || {
        let words = match yes {
            true => t("Okay, I will work this way from now on."),
            false => t("Okay, I will not make it a habit, and I will not ask about this again."),
        };
        s.chat.thread.push((false, words.to_owned()));
        if yes {
            if !learned(s, lesson, &noted, turn) {
                let retry=last.rsplit("\n\n").next().unwrap_or(last.as_str());
                s.chat.thread[turn].1=format!("{}\n\n{retry}",t("The skill could not be saved. Existing skills were not changed."));
            }
        } else {
            bot_view::change(s, |fleet, db| fleet.refuse_lesson(db, lesson));
        }
    });
    save_chats(s);
    true
}

/// These corrections hold from now on: as new steps of the way of working that fits already, or
/// as a new one in the user's own words. The approved wording remains unchanged.
fn learned(s: &mut App, lesson: i64, noted: &[Correction], turn: usize) -> bool {
    let said: Vec<Said> = noted.iter().map(|held| held.said.clone()).collect();
    if let Some(way) = said.last().and_then(|newest| fitting(s, &newest.request)) {
        return revise(s, &way, &said, turn, Some(lesson));
    }
    let Some(body) = learn::plainly(&said) else { return false };
    let (bot, project) = (s.bot_ui.active, bot_view::scope(s));
    let Some(root)=s.store.root.clone() else { return false };
    let origin = Origin { chat: s.chat.current, turn: Some(turn), manual: false };
    let Some((id,now))=bot_view::change(s, |fleet, db| fleet.publish_manual_skill(db,&root,bot,project,None,&body,&origin,Some(lesson))) else {return false};
    bot_do::record_skill(s, turn, body.name.clone(), Kind::Skill { id, was: None, now: Some(now) }, None);
    true
}

/// Adds the user's explicit rule using canonical file publication; Undo uses the same journal.
fn revise(s: &mut App, way: &Skill, said: &[Said], turn: usize, lesson: Option<i64>) -> bool {
    let Some(held) = way.in_force() else { return false };
    let next = said.iter().fold(held.body.clone(), |body, said| learn::taught(&body, &said.words).unwrap_or(body));
    if next == held.body {
        return lesson.is_some_and(|lesson|bot_view::change(s,|fleet,db|fleet.lesson_learned(db,lesson,way.id)).is_some());
    }
    let step = next.steps.last().cloned().unwrap_or_default();
    let (bot, id, was) = (s.bot_ui.active, way.id, way.active);
    let Some(root)=s.store.root.clone() else { return false };
    let origin = Origin { chat: s.chat.current, turn: Some(turn), manual: false };
    let Some((_,now)) = bot_view::change(s, |fleet, db| fleet.publish_manual_skill(db,&root,bot,way.project,Some(id),&next,&origin,lesson)) else {
        return false;
    };
    bot_do::record_skill(s, turn, step, Kind::Skill { id, was, now: Some(now) }, Some(next.name));
    true
}

/// Kept as a seam for independent local review; no background model request is started.
pub(super) fn poll(_s: &mut App) {}

/// Goes back to how it was before a row under an answer.
pub(super) fn take_back(s: &mut App, id: i64, was: Option<i64>, now: Option<i64>) -> bool {
    let bot = s.bot_ui.active;
    let all = s.store.read(|db| s.bot_ui.fleet.skills(db, bot)).unwrap_or_default();
    let Some(skill) = all.iter().find(|skill| skill.id == id) else {
        // Deleted in the profile since, which leaves nothing to take back.
        return was.is_none();
    };
    // The user has chosen another version since, and that choice stands.
    if skill.active != now {
        return false;
    }
    let root=s.store.root.clone();
    let done = bot_view::change(s, |fleet, db| match was {
        Some(_) => match root.as_deref(){
            Some(root)=>fleet.switch_managed_skill(db,root,bot,id,was),
            None=>Err(t("The skill path could not be verified").into()),
        },
        None => {
            fleet.refuse_skill(db, bot, id)?;
            fleet.delete_skill(db, bot, id)
        }
    });
    done.is_some()
}

/// "Lupain cara query itu" typed in the chat. Gives back its name and what Undo needs.
pub(super) fn drop_like(s: &mut App, words: &str) -> Option<(String, Kind)> {
    let split = |text: &str| -> Vec<String> {
        text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(str::to_owned).collect()
    };
    let wanted = split(words);
    let kept = kept(s);
    let shared = |skill: &&Skill| split(name(skill)).iter().filter(|word| wanted.contains(word)).count();
    let skill = kept.iter().max_by_key(shared).filter(|skill| shared(skill) * 2 > split(name(skill)).len())?;
    let (bot, id, was, name) = (s.bot_ui.active, skill.id, skill.active, name(skill).to_owned());
    bot_view::change(s, |fleet, db| fleet.use_version(db, bot, id, None))?;
    Some((name, Kind::Skill { id, was, now: None }))
}

/// What the profile shows of all this.
#[derive(Default)]
pub(super) struct Panel {
    pub(super) market: Option<Box<Market>>,
    pub(super) templates: Option<Box<TemplateShelf>>,
    /// The way of working that is open.
    pub(super) open: Option<i64>,
    /// Its steps, one on each line, while the user changes them.
    pub(super) steps: Option<TextEdit>,
    pub(super) markdown: Option<TextEdit>,
    pub(super) compare: Option<i64>,
    pub(super) deleting: bool,
}

/// Opens one in the bot's profile.
pub(super) fn show(s: &mut App, id: i64) {
    bot_view::profile(s);
    if kept(s).iter().any(|skill| skill.id == id) {
        s.bot_ui.learn.open = Some(id);
        (s.bot_ui.name.focused, s.bot_ui.instructions.focused) = (false, false);
    }
}

pub(super) fn forget(s: &mut App, id: i64) {
    let bot = s.bot_ui.active;
    if bot_view::change(s, |fleet, db| fleet.delete_skill(db, bot, id)).is_some() {
        s.bot_ui.learn = Panel::default();
    }
}

pub(super) fn pause(s: &mut App, id: i64, paused: bool) {
    let bot = s.bot_ui.active;
    bot_view::change(s, |fleet, db| fleet.pause_skill(db, bot, id, paused));
}

pub(super) fn switch(s: &mut App, id: i64, number: i64) {
    let bot = s.bot_ui.active;
    let Some(root)=s.store.root.clone() else {s.bot_ui.error=Some(t("The skill path could not be verified").into());return};
    bot_view::change(s, |fleet, db| fleet.switch_managed_skill(db,&root,bot,id,Some(number)));
}

pub(super) fn markdown(s:&App,id:i64)->Option<String> {
    s.store.read(|db|s.bot_ui.fleet.approved_skill_markdown(db,s.bot_ui.active,id)).ok().flatten().map(|(raw,_)|raw)
}

pub(super) fn performance(s:&App,id:i64,version:i64)->Option<crate::bots::Performance>{
    s.store.read(|db|s.bot_ui.fleet.skill_performance(db,s.bot_ui.active,id,version)).ok()
}

pub(super) fn changelog(s:&App,id:i64)->Vec<(i64,Option<i64>,String,i64)>{
    s.store.read(|db|s.bot_ui.fleet.managed_changelog(db,s.bot_ui.active,id)).unwrap_or_default()
}

pub(super) fn version_markdown(s:&App,id:i64,version:i64)->Option<String> {
    s.store.read(|db|s.bot_ui.fleet.managed_version_markdown(db,s.bot_ui.active,id,version)).ok().flatten()
}

pub(super) fn managed_warning(s:&App,id:i64)->Option<String> {
    let (raw,digest)=s.store.read(|db|s.bot_ui.fleet.approved_skill_markdown(db,s.bot_ui.active,id)).ok()??;
    let root=s.store.root.as_deref()?;
    match crate::bots::skill_files::read_managed(root,s.bot_ui.active,id) {
        Ok(Some(actual)) if crate::bots::skill_files::digest(&actual)==digest && actual==raw => None,
        Ok(Some(_))=>Some(t("The local skill file differs from its approved version. Review it before replacing the prior version.").into()),
        _=>Some(t("The skill path could not be verified").into()),
    }
}

/// Line-by-line changed block, keeping the shared prefix and suffix out of the way.
pub(super) fn line_diff(old:&str,new:&str)->String {
    let a:Vec<_>=old.lines().collect();
    let b:Vec<_>=new.lines().collect();
    let prefix=a.iter().zip(&b).take_while(|(a,b)|a==b).count();
    let suffix=a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(a,b)|a==b).count();
    a[prefix..a.len()-suffix].iter().map(|line|format!("- {line}"))
        .chain(b[prefix..b.len()-suffix].iter().map(|line|format!("+ {line}")))
        .collect::<Vec<_>>().join("\n")
}

pub(super) fn open_managed_folder(s:&mut App,id:i64) {
    let Some(root)=s.store.root.as_deref() else {return};
    match crate::bots::skill_files::managed_folder(root,s.bot_ui.active,id) {
        Ok(Some(path))=>if let Err(error)=vestra_core::open_in_os(&path){s.bot_ui.error=Some(error)},
        _=>s.bot_ui.error=Some(t("The skill path could not be verified").into()),
    }
}

pub(super) fn permission_proposal(s:&App,id:i64)->Option<crate::bots::skill_permission::Candidate>{
    let bot=s.bot_ui.active;
    s.store.read(crate::bots::skill_permission::waiting).ok()?.into_iter().find(|n|n.candidate.bot==bot&&n.candidate.skill==id).map(|n|n.candidate)
}
pub(super) fn save_markdown(s:&mut App) {
    let (Some(id),Some(root),Some(raw))=(s.bot_ui.learn.open,s.store.root.clone(),s.bot_ui.learn.markdown.as_ref().map(|e|e.text.clone())) else{return};
    if markdown(s,id).as_deref()==Some(raw.as_str()) {s.bot_ui.learn.markdown=None;return}
    let bot=s.bot_ui.active;
    match bot_view::change(s,|fleet,db|fleet.stage_sensitive_permission(db,&root,bot,id,&raw)){
        Some(Some(_))=>{
            s.bot_ui.learn.markdown=None;
            s.bot_ui.error=Some(t("Review the exact sensitive permission declaration in Notch. The approved skill is unchanged.").into());
            super::focus::wake_windows();
            return
        }
        Some(None)=>{},
        None=>return,
    }
    if bot_view::change(s,|fleet,db|fleet.edit_managed_markdown(db,&root,bot,id,&raw)).is_some() {s.bot_ui.learn.markdown=None;}
}

/// Keeps the steps the user typed as a version of its own.
pub(super) fn save_steps(s: &mut App) {
    let Some(id) = s.bot_ui.learn.open else { return };
    let Some(lines) = s.bot_ui.learn.steps.as_ref().map(|steps| steps.text.clone()) else { return };
    let kept = kept(s);
    let Some(skill) = kept.iter().find(|skill| skill.id == id) else { return };
    let Some(held) = skill.active.and_then(|number| skill.version(number)) else { return };
    let same = held.body.steps.join("\n").trim() == lines.trim();
    let next = learn::rewritten(&held.body, &lines);
    let bot = s.bot_ui.active;
    let origin = Origin { manual: true, ..Origin::default() };
    match next {
        Some(next) => {
            let Some(root)=s.store.root.clone() else {s.bot_ui.error=Some(t("The skill path could not be verified").into());return};
            if bot_view::change(s, |fleet, db| fleet.publish_manual_skill(db,&root,bot,skill.project,Some(id),&next,&origin,None)).is_some() {
                s.bot_ui.learn.steps = None;
            }
        }
        None if same => s.bot_ui.learn.steps = None,
        None => s.bot_ui.error = Some(t("Write 1 to 12 short steps, one on each line.").to_owned()),
    }
}


/// Owner-only workspace-global template catalog. A boxed state keeps App's stack stable.
pub(super) struct TemplateShelf{
    pub(super) query:TextEdit,
    pub(super) category:Option<&'static str>,
    pub(super) review:Option<TemplateCopyReview>,
    pub(super) notice:Option<String>,
}
impl Default for TemplateShelf{
    fn default()->Self{Self{query:TextEdit::new(""),category:None,review:None,notice:None}}
}
#[derive(Clone)]
pub(super) struct TemplateCopyReview{
    pub(super) id:&'static str,
    pub(super) title:&'static str,
    pub(super) raw:String,
    pub(super) digest:String,
    actor:i64,
    root:std::path::PathBuf,
    revision:u64,
}

pub(super) fn template_market_available(s:&App)->bool{
    bot_view::profile_open(s)&&s.bot_ui.active==0&&bot_view::scope(s).is_none()
        && bot_view::active(s).is_some_and(|b|b.id==0)
        && s.store.root.is_some()
        && s.store.read(super::canvas_workflow::template_owner).unwrap_or(false)
}
pub(super) fn template_market_entries(query:&str,category:Option<&str>)->Vec<super::canvas_workflow::LocalTemplate>{
    let query=query.trim().to_lowercase();
    super::canvas_workflow::LOCAL_TEMPLATES.iter().filter_map(|id|super::canvas_workflow::local_template(id))
        .filter(|entry|{
            let searchable=format!("{} {} {} {}",entry.id,entry.title,entry.category,entry.about).to_lowercase();
            category.is_none_or(|tag|tag==entry.category)&&query.split_whitespace().all(|word|searchable.contains(word))
        }).collect()
}
pub(super) fn template_market_open(s:&mut App){
    if !template_market_available(s){return}
    s.bot_ui.learn=Panel{templates:Some(Box::new(TemplateShelf::default())),..Default::default()};
}
pub(super) fn template_market_preview(s:&mut App,id:&str){
    if !template_market_available(s){return}
    let Some(template)=super::canvas_workflow::local_template(id)else{return};
    let Some(root)=s.store.root.as_ref().and_then(|p|p.canonicalize().ok())else{
        s.bot_ui.error=Some("Current workspace path could not be verified.".into());return
    };
    let Ok((raw,digest))=super::canvas_workflow::template_review(&template)else{return};
    let review=TemplateCopyReview{id:template.id,title:template.title,raw,digest,actor:s.bot_ui.active,root,revision:s.store.revision().0};
    if let Some(shelf)=s.bot_ui.learn.templates.as_mut(){shelf.review=Some(review);shelf.notice=None;}
}
pub(super) fn template_market_cancel(s:&mut App){
    if let Some(shelf)=s.bot_ui.learn.templates.as_mut(){shelf.review=None;}
}
pub(super) fn template_market_confirm(s:&mut App){
    // Consume the precise visible preview before any operation. It can never be replayed.
    let Some(p)=s.bot_ui.learn.templates.as_mut().and_then(|shelf|shelf.review.take())else{return};
    let Some(template)=super::canvas_workflow::local_template(p.id)else{return};
    let valid=template_market_available(s)&&s.bot_ui.active==p.actor&&s.store.revision().0==p.revision
        && s.store.root.as_ref().and_then(|r|r.canonicalize().ok()).as_ref()==Some(&p.root)
        && template.title==p.title
        && super::canvas_workflow::template_review(&template).ok()==Some((p.raw.clone(),p.digest.clone()));
    if !valid{s.bot_ui.error=Some("Template review is stale; preview again. No Canvas was created.".into());return}
    // No selection change, workflow engine, model, connector, trigger or bot mutation. Only the
    // independent global Canvas definition and its exact receipt are written in a transaction.
    let copied=s.store.write(|db|super::canvas_workflow::install_local_template(db,p.actor,p.id,&p.digest));
    if let Some(shelf)=s.bot_ui.learn.templates.as_mut(){
        shelf.notice=Some(match copied{
            Some(id)=>format!("Created local Canvas #{}: {}. Open it under Work > Canvas, then choose Workflow. Nothing ran.",id,p.title),
            None=>s.store.error.clone().unwrap_or_else(||"No Canvas saved.".into()),
        });
    }
}

const MARKET: &[(&str,&str)] = &[
    ("meeting-summary","Writing"),
    ("document-review","Review"),
    ("data-check","Analysis"),
];

fn catalog(id: &str) -> Option<crate::bots::Procedure> {
    let (name,purpose,triggers,steps):(&str,&str,&[&str],&[&str])=match id{
        "meeting-summary" => ("Meeting summary","Summarize meeting notes without inventing decisions",
            &["summarize a meeting","ringkas rapat"],
            &["List decisions first and distinguish proposals from confirmed decisions.","List action items, keeping owner and due date unknown when not stated.","Separate open questions and missing context."]),
        "document-review" => ("Document review","Review supplied document text for clarity and unresolved requirements",
            &["review a document","review dokumen"],
            &["Identify scope and explicit requirements.","Separate evidence, gaps and suggested revisions.","Quote only necessary supplied passages."]),
        "data-check" => ("Data check","Describe data-quality checks without changing files or inventing totals",
            &["check data quality","cek kualitas data"],
            &["Identify provided source and declared units.","Flag missing values, duplicates and inconsistent labels.","Do not estimate missing numbers or claim a calculation not performed."]),
        _=>return None,
    };
    let owned=|items:&[&str]|items.iter().map(|v|(*v).to_owned()).collect();
    Some(crate::bots::Procedure{
        name:name.into(),purpose:purpose.into(),triggers:owned(triggers),steps:owned(steps),
        limits:vec!["Use only supplied information. Do not send messages, run commands, delete or change files, or grant tool permissions.".into()],
        stops:vec!["Ask before relying on missing information or any action outside this instruction.".into()],
    })
}

#[derive(Clone)]
pub(super) struct MarketPreview{
    pub(super) id:&'static str,
    pub(super) raw:String,
    bot:i64,
    pub(super) bot_name:String,
    pub(super) project:Option<i64>,
    root:std::path::PathBuf,
    revision:u64,
}

pub(super) struct Market{
    pub(super) query:TextEdit,
    pub(super) tag:Option<&'static str>,
    pub(super) preview:Option<MarketPreview>,
}
impl Default for Market{
    fn default()->Self{Self{query:TextEdit::new(""),tag:None,preview:None}}
}
pub(super) fn marketplace_entries(query:&str,tag:Option<&str>)->Vec<(&'static str,&'static str,crate::bots::Procedure)>{
    let query=query.trim().to_lowercase();
    MARKET.iter().filter_map(|&(id,category)|{
        let body=catalog(id)?;
        let searchable=format!("{id} {category} {} {} {}",body.name,body.purpose,body.triggers.join(" ")).to_lowercase();
        (tag.is_none_or(|v|v==category)&&query.split_whitespace().all(|word|searchable.contains(word))).then_some((id,category,body))
    }).collect()
}
pub(super) fn market_open(s:&mut App){
    if !bot_view::profile_open(s)||bot_view::active(s).is_none(){return}
    s.bot_ui.learn=Panel{market:Some(Box::new(Market::default())),..Default::default()};
}
pub(super) fn market_preview(s:&mut App,id:&'static str){
    let Some(body)=catalog(id) else{return};
    let Some(bot)=bot_view::active(s) else{return};
    let Some(root)=s.store.root.as_ref().and_then(|r|r.canonicalize().ok()) else {
        s.bot_ui.error=Some("The skill path could not be verified".into());return
    };
    let Ok(raw)=crate::bots::skill_files::render_managed(&body,1)else{return};
    let preview=MarketPreview{id,raw,bot:bot.id,bot_name:bot.name.clone(),project:bot.project,root,revision:s.store.revision().0};
    if let Some(m)=s.bot_ui.learn.market.as_mut(){m.preview=Some(preview);}
}
pub(super) fn market_cancel(s:&mut App){
    if let Some(m)=s.bot_ui.learn.market.as_mut(){m.preview=None;}
}
pub(super) fn market_install(s:&mut App){
    // Consume the exact live review first: a repeat click or stale callback never reuses it.
    let Some(p)=s.bot_ui.learn.market.as_mut().and_then(|m|m.preview.take())else{return};
    let Some(body)=catalog(p.id)else{return};
    let valid=bot_view::profile_open(s)
        && bot_view::active(s).is_some_and(|b|b.id==p.bot&&b.name==p.bot_name&&b.project==p.project)
        && s.store.revision().0==p.revision
        && s.store.root.as_ref().and_then(|r|r.canonicalize().ok()).as_ref()==Some(&p.root)
        && p.project.is_none_or(|id|s.store.projects.iter().any(|project|project.id==id))
        && crate::bots::skill_files::render_managed(&body,1).ok().as_deref()==Some(p.raw.as_str());
    if !valid{
        s.bot_ui.error=Some("The catalog review is stale. Preview again; no skill was installed.".into());
        return;
    }
    let origin=Origin{manual:true,..Origin::default()};
    let fleet=&s.bot_ui.fleet;
    let result=s.store.write(|db|{
        let (name,project):(String,Option<i64>)=db.query_row("SELECT name,project FROM bots WHERE id=?1 AND archived=0",[p.bot],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|e|e.to_string())?;
        if name!=p.bot_name||project!=p.project{return Err("The catalog destination changed; preview again.".into());}
        // Recovery is the existing managed-file journal; do not create a second copy after
        // a prior interrupted publication completed. Detect the original recipe in version
        // history as well as current names, even if the editable copy was renamed or paused.
        fleet.recover_managed_skills(db,&p.root,p.bot)?;
        if fleet.skills(db,p.bot)?.iter().any(|skill|skill.versions.iter().any(|v|
            v.body==body||v.body.name.eq_ignore_ascii_case(&body.name))){
            return Err("This bot already has this skill or name. Edit the existing local copy.".into());
        }
        fleet.publish_manual_skill(db,&p.root,p.bot,p.project,None,&body,&origin,None)
    });
    if result.is_some(){s.bot_ui.error=None;s.bot_ui.learn=Panel::default();}
    else{s.bot_ui.error=Some(s.store.error.clone().unwrap_or_else(||"The local skill was not saved.".into()));}
}

#[cfg(test)]
#[path = "bot_learn_tests.rs"]
mod tests;
