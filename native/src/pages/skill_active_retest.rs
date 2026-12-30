//! Explicit one-shot independent retest of a reviewed managed file. No active writes.
use super::{bot_model,bot_view,skill_review};
use super::parts::{Look,btn};
use crate::{App,bots::{skill_active_retest as db_retest,skill_review as db_review},i18n::t};
use rune::{El,Tx,col};
use rune_kit::Kit;
use std::{sync::mpsc::{Receiver,TryRecvError,channel},time::Duration};
const BLOCKED:&str="Active skill retest evidence or reviewer is unavailable or has changed.";
const COST:&str="Retest this exact version with one fictional API example. Charges may apply; uses the same daily reviewer limit. No chat, learned text, or file is sent.";
#[derive(Default)]
pub(super) struct State{
    worker:Option<(std::path::PathBuf,db_retest::Claim,Receiver<skill_review::Retest>)>,
    notice:Option<(i64,i64,String)>,
    recovery_due:bool,
    recovery_at:Option<std::time::Instant>,
}
/// Route-only recheck for a prepared journal whose target file may already be swapped.
/// This does not prove the canonical file or authorize a switch.
pub(super) fn route_stamp_matches(s:&App,bot:i64,config:&db_review::Config)->bool{
    let distinct=bot_model::of(s,bot).is_some_and(|author|!author.model.eq_ignore_ascii_case(&config.model.model)
        &&(cfg!(test)||(author.via=="key"&&["chatgpt","claude","antigravity"].contains(&author.provider.as_str())&&author.provider!=config.model.provider)));
    distinct&&skill_review::route(s,&config.model).is_some_and(|(_,stamp)|stamp==config.stamp)
}
fn canonical(s:&App,e:&db_retest::ActiveEvidence)->bool{
    let Some(root)=s.store.root.as_deref() else{return false};
    let raw=crate::bots::skill_files::read_managed(root,e.bot,e.skill).ok().flatten();
    raw.as_deref().is_some_and(|raw|db_review::digest(raw)==e.raw_digest)
        &&s.store.read(|db|s.bot_ui.fleet.approved_skill_markdown(db,e.bot,e.skill)).ok().flatten().is_some_and(|(approved,digest)|raw.as_deref()==Some(approved.as_str())&&digest==e.raw_digest)
}
fn eligible(s:&App,bot:i64,skill:i64)->Result<db_retest::ActiveEvidence,String>{
    let e=s.store.read(|db|db_retest::active_evidence(db,bot,skill))?;
    if !canonical(s,&e)||!route_stamp_matches(s,bot,&e.config){return Err(t(BLOCKED).into())}
    Ok(e)
}
pub(super) fn verified_active_failure(s:&App,bot:i64,skill:i64,version:i64,digest:&str)->Result<db_retest::ActiveFailureProof,String>{
    let proof=s.store.read(|db|db_retest::verified_active_failure(db,bot,skill,version,digest))?;
    if !canonical(s,&proof.evidence)||!route_stamp_matches(s,bot,&proof.evidence.config){return Err(t(BLOCKED).into())}
    Ok(proof)
}
/// Only explicit version-bound button, never startup or automatic retry.
pub(super) fn start(s:&mut App,bot:i64,skill:i64,expected_version:i64,expected_identity:&str){
    if s.bot_ui.active!=bot||s.bot_ui.learn.open!=Some(skill)||s.bot_ui.active_retest.worker.is_some(){return;}
    let e=match eligible(s,bot,skill){
        Ok(e) if e.version==expected_version&&e.identity==expected_identity=>e,
        _=>{s.bot_ui.active_retest.notice=Some((bot,skill,t(BLOCKED).into()));return;}
    };
    let Some((route,stamp))=skill_review::route(s,&e.config.model) else{return;};
    let Some(root)=s.store.root.clone() else{return;};
    let claim=match s.store.write(|db|Ok(db_retest::claim(db,&e,&stamp))){
        Some(Ok(c))=>c,Some(Err(error))=>{s.bot_ui.active_retest.notice=Some((bot,skill,error));return;},None=>return
    };
    let count=e.count;
    let (send,inbox)=channel();
    std::thread::spawn(move||{let _=send.send(skill_review::retest(&route,count));});
    s.bot_ui.active_retest.worker=Some((root,claim,inbox));
    s.bot_ui.active_retest.notice=None;
}
pub(super) fn poll(s:&mut App,tx:&mut Tx)->bool{
    let Some((_,_,inbox))=&s.bot_ui.active_retest.worker else{return false};
    let result=match inbox.try_recv(){
        Ok(r)=>r,
        Err(TryRecvError::Empty)=>{tx.wake_after(Duration::from_millis(150));return false;},
        Err(TryRecvError::Disconnected)=>skill_review::Retest{answer:None,tokens:None}
    };
    let (root,claim,_)=s.bot_ui.active_retest.worker.take().unwrap();
    if s.store.root.as_ref()!=Some(&root){return true;}
    let e=&claim.evidence;
    let stamp=eligible(s,e.bot,e.skill).ok().filter(|current|current==e).map(|current|current.config.stamp);
    let result=s.store.write(|db|Ok(db_retest::finish(db,&claim,stamp.as_deref(),result.answer.as_deref(),result.tokens))).and_then(Result::ok);
    if matches!(&result,Some(db_retest::ResultState::Failed(_))){s.bot_ui.active_retest.recovery_due=true;}
    let notice=t(match result{
        Some(db_retest::ResultState::Passed)=>"Independent active-version retest passed.",
        Some(db_retest::ResultState::Failed(_))=>"Independent active-version retest found a verified failure. Rollback review is pending.",
        _=>"Active-version retest outcome is unknown or stale. No rollback is authorized."
    });
    s.bot_ui.active_retest.notice=Some((e.bot,e.skill,notice.into()));
    true
}
pub(super) fn rollback_notice(s:&mut App,bot:i64,skill:i64,words:&str){
    s.bot_ui.active_retest.notice=Some((bot,skill,words.to_owned()));
}
/// Polling the real application after a worker completion, or after restart, applies the
/// exact durable failure. A worker never directly changes the active version.
pub(super) fn poll_recovery(s:&mut App,_tx:&mut Tx)->bool{
    let state=&mut s.bot_ui.active_retest;
    if !state.recovery_due&&state.recovery_at.is_some_and(|at|at.elapsed()<Duration::from_secs(1)){
        return false
    }
    state.recovery_due=false;
    state.recovery_at=Some(std::time::Instant::now());
    super::bot_learn::consume_active_retest_failures(s)
}
pub(super) fn panel(s:&App,k:&Kit,skill:i64,version:i64)->Option<El>{
    let bot=s.bot_ui.active;
    if !s.store.read(|db|db_retest::has_receipt(db,bot,skill)).unwrap_or(false){return None;}
    let mut panel=col().w_full().gap(7.0).key("bot-active-retest-panel")
        .child(bot_view::label(t("Independent active-version retest"),k)).child(bot_view::hint(t(COST),k))
        .child(bot_view::hint(t("This version requires the same previously verified reviewer route."),k));
    let latest=s.store.read(|db|db_retest::latest(db,bot,skill,version)).ok().flatten();
    if let Some((id,state,consumed,invalidated))=&latest{
        let running=s.bot_ui.active_retest.worker.as_ref().is_some_and(|(_,c,_)|c.id==*id&&c.evidence.bot==bot&&c.evidence.skill==skill);
        let status=if *consumed{t("Verified failure receipt consumed.")}else if *invalidated{t("Retest evidence became stale.")}else{match state.as_str(){
            "passed"=>t("Independent active-version retest passed."),
            "failed"=>t("Independent active-version retest found a verified failure. Rollback review is pending."),
            "running" if running=>t("Reviewing fictional example"),
            "running"=>t("Review interrupted. It will not be retried automatically."),
            _=>t("Active-version retest outcome is unknown or stale. No rollback is authorized.")
        }};
        panel=panel.child(bot_view::hint(status,k));
    }
    match eligible(s,bot,skill){
        Ok(e) if e.version==version=>{
            panel=panel.child(bot_view::hint(&format!("{}: {} ({})",t("Reviewer"),super::assistant_view::maker_and_model(s,&e.config.model),e.config.model.model),k));
            let label=t("Run independent retest (API charges may apply)");
            let allowed=s.store.read(|db|db_retest::can_attempt(db,&e)).unwrap_or(false);
            let identity=e.identity;
            if s.bot_ui.active_retest.worker.is_none()&&allowed{
                panel=panel.child(btn(None,label,Look::Outline,true,k).key(format!("bot-active-retest-{skill}"))
                    .on_press(move|s:&mut App|start(s,bot,skill,version,&identity)));
            }
        }
        _=>{panel=panel.child(bot_view::hint(t(BLOCKED),k));}
    }
    if let Some((owner,which,notice))=&s.bot_ui.active_retest.notice && *owner==bot&&*which==skill{
        panel=panel.child(bot_view::hint(notice,k));
    }
    Some(panel)
}
