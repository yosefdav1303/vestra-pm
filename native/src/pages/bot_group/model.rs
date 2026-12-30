//! Durable, local-only group room state. It never reads ordinary Bot history.
//! All mutations are saved before a worker may start. A restored pending/running
//! task is held, never replayed. Stable Bot IDs, not labels, are the authority.
use serde::{Deserialize,Serialize};
use super::workspace::{Action,State as ActionState};

pub(super) const MAX_HOPS:usize=3;
pub(super) const MAX_TASK:usize=12_000;
const MAX_ROWS:usize=2_000;
const MAX_QUEUE:usize=16;
pub(super) const MAX_ROOM_BYTES:usize=32_000_000;
const REPLY_RESERVE:usize=1_700_000;

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Member{
    pub id:i64,pub name:String,pub color:Option<[u8;3]>,
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(super) enum Status {Queued,Running,Done,Failed,Stopped,Held}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub(super) enum Decision {Pending,Accepted,Rejected,Stopped}
impl Status{
    pub fn pending(self)->bool{matches!(self,Self::Queued|Self::Running)}
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Job{
    pub id:u64,pub to:Member,pub from:Option<Member>,pub parent:Option<u64>,pub task:String,
    pub chain:Vec<i64>,pub stamp:String,pub model:String,pub status:Status,
    pub answer:Option<String>,pub answer_raw:Option<String>,pub error:Option<String>,pub tokens:Option<u64>,
    pub proposed:Option<Proposal>,pub decision:Option<Decision>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub action:Option<Action>,
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Proposal{
    pub job:u64,pub to:Member,pub task:String,pub stamp:String,pub model:String,
    pub capped:bool,
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Room{
    pub schema:u32,pub members:Vec<Member>,pub leader:i64,pub next:u64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub identity:Option<String>,
    pub jobs:Vec<Job>,pub proposal:Option<Proposal>,pub paused:bool,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(super) enum MentionError { Empty,Unknown,Ambiguous,TooLong }
fn valid_stamp(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn valid_member(m:&Member)->bool{m.id>=0&&!m.name.trim().is_empty()&&m.name.chars().count()<=256}
fn valid_task(s:&str)->bool{!s.trim().is_empty()&&s.len()<=MAX_TASK}
impl Room{
    pub fn create(members:Vec<Member>)->Option<Self>{
        let leader=members.first()?.id;
        let room=Self{schema:1,members,leader,next:1,identity:None,jobs:vec![],proposal:None,paused:false};
        room.valid().then_some(room)
    }
    pub fn member(&self,id:i64)->Option<&Member>{self.members.iter().find(|m|m.id==id)}
    pub fn valid(&self)->bool{
        use std::collections::BTreeSet;
        let ids=self.members.iter().map(|m|m.id).collect::<BTreeSet<_>>();
        if self.schema!=1||self.identity.as_ref().is_some_and(|id|!valid_stamp(id))||!(2..=4).contains(&self.members.len())||ids.len()!=self.members.len()||
            !ids.contains(&self.leader)||!self.members.iter().all(valid_member)||self.next==0||self.jobs.len()>MAX_ROWS{return false}
        let mut last=0;let mut running=0;let mut pending_actions=0;
        let mut receipts=BTreeSet::new();
        for j in &self.jobs{
            if j.id<=last||j.id>=self.next||!ids.contains(&j.to.id)||!valid_member(&j.to)||!valid_task(&j.task)
                ||!valid_stamp(&j.stamp)||j.model.trim().is_empty()||j.model.chars().count()>512||
                j.chain.is_empty()||j.chain.len()>MAX_HOPS+1||j.chain.last()!=Some(&j.to.id)
                ||j.chain.iter().any(|id|!ids.contains(id))||j.chain.iter().copied().collect::<BTreeSet<_>>().len()!=j.chain.len()
                ||j.from.as_ref().is_some_and(|m|!ids.contains(&m.id)||!valid_member(m))
                ||j.answer.as_ref().is_some_and(|a|a.len()>128_000)||j.answer_raw.as_ref().is_some_and(|a|a.len()>128_000)
                ||j.error.as_ref().is_some_and(|e|e.len()>2048){return false}
            if j.status==Status::Running {running+=1}
            if j.status==Status::Done && (j.answer.is_none()||j.answer_raw.is_none()){return false}
            if j.from.is_some()!=j.parent.is_some(){return false}
            if let Some(parent)=j.parent{
                let Some(prior)=self.jobs.iter().find(|p|p.id==parent&&p.id<j.id&&p.status==Status::Done)else{return false};
                if j.from.as_ref()!=Some(&prior.to)||prior.decision!=Some(Decision::Accepted){return false}
                let Some(p)=&prior.proposed else{return false};
                if p.to!=j.to||p.task!=j.task||p.stamp!=j.stamp||p.model!=j.model{return false}
                let mut chain=if p.capped{vec![]}else{prior.chain.clone()};chain.push(j.to.id);
                if chain!=j.chain{return false}
            }else if j.chain!=[j.to.id]{return false}
            if j.proposed.is_some()!=j.decision.is_some(){return false}
            if let Some(p)=&j.proposed{
                if p.job!=j.id||!ids.contains(&p.to.id)||!valid_member(&p.to)||!valid_task(&p.task)||!valid_stamp(&p.stamp)||p.model.trim().is_empty()||p.model.chars().count()>512{return false}
                if p.capped!=(j.chain.len()>MAX_HOPS)||!p.capped&&j.chain.contains(&p.to.id){return false}
                if j.decision==Some(Decision::Pending)&&self.proposal.as_ref()!=Some(p){return false}
            }
            if let Some(action)=&j.action{
                if j.status!=Status::Done||j.proposed.is_some()||!action.valid_for(j,self.identity.as_deref()){return false}
                match action.state{
                    ActionState::Pending=>pending_actions+=1,
                    ActionState::Accepted{id,..}=>if !receipts.insert((action.request.kind(),id)){return false},
                    _=>{}
                }
            }
            last=j.id;
        }
        if running>1||pending_actions>1||pending_actions>0&&(self.proposal.is_some()||running>0){return false}
        for j in &self.jobs{
            let children=self.jobs.iter().filter(|child|child.parent==Some(j.id)).count();
            if children!=(if j.decision==Some(Decision::Accepted){1}else{0}){return false}
        }
        if let Some(p)=&self.proposal{
            if !ids.contains(&p.to.id)||!valid_member(&p.to)||!valid_task(&p.task)||!valid_stamp(&p.stamp)
                ||p.model.trim().is_empty()||p.model.chars().count()>512{return false}
            let Some(j)=self.jobs.iter().find(|j|j.id==p.job&&j.status==Status::Done)else{return false};
            if p.capped!=(j.chain.len()>MAX_HOPS)||!p.capped&&j.chain.contains(&p.to.id)||j.proposed.as_ref()!=Some(p)||j.decision!=Some(Decision::Pending){return false}
        }
        true
    }
    /// A user can name an exact stable ID, or one unique full display name.
    /// A name that is a prefix of another selected name is ambiguous, not guessed.
    pub fn mention(&self,words:&str)->Result<(i64,String),MentionError>{
        let words=words.trim();
        if words.len()>MAX_TASK{return Err(MentionError::TooLong)}
        if words.is_empty(){return Err(MentionError::Empty)}
        let Some(rest)=words.strip_prefix('@')else{return Ok((self.leader,words.to_owned()))};
        if let Some(number)=rest.strip_prefix('#'){
            let end=number.find(char::is_whitespace).unwrap_or(number.len());
            let id=number[..end].parse::<i64>().map_err(|_|MentionError::Unknown)?;
            if self.member(id).is_none(){return Err(MentionError::Unknown)}
            let task=number[end..].trim();
            if !valid_task(task){return Err(MentionError::Empty)}
            return Ok((id,task.to_owned()))
        }
        let mut matched=Vec::new();
        for m in &self.members{
            let n=m.name.len();
            if let Some(prefix)=rest.get(..n){
                if prefix.to_lowercase()==m.name.to_lowercase()&&rest.get(n..).is_some_and(|r|r.is_empty()||r.chars().next().is_some_and(char::is_whitespace)){
                    matched.push((m.id,n));
                }
            }
        }
        let [(id,n)]=matched.as_slice()else{return Err(if matched.is_empty(){MentionError::Unknown}else{MentionError::Ambiguous})};
        let task=rest[*n..].trim();
        if !valid_task(task){return Err(MentionError::Empty)}
        Ok((*id,task.to_owned()))
    }
    pub fn push(&mut self,to:Member,from:Option<Member>,parent:Option<u64>,task:String,chain:Vec<i64>,stamp:String,model:String)->Option<u64>{
        let pending=self.jobs.iter().filter(|j|j.status.pending()).count();
        let size=serde_json::to_vec(self).ok()?.len();
        // Reserve the worst-case escaped wire/receipt space before any model call.
        // Never truncate old history to make room for a new request.
        if size.saturating_add((pending+1).saturating_mul(REPLY_RESERVE)).saturating_add(task.len().saturating_mul(6))>MAX_ROOM_BYTES{return None}
        if self.jobs.len()>=MAX_ROWS||pending>=MAX_QUEUE||
            !valid_task(&task)||!valid_stamp(&stamp)||!valid_member(&to)||self.member(to.id).is_none()||
            chain.is_empty()||chain.len()>MAX_HOPS+1||chain.last()!=Some(&to.id)||
            chain.iter().any(|id|self.member(*id).is_none())||
            chain.iter().collect::<std::collections::BTreeSet<_>>().len()!=chain.len(){return None}
        let id=self.next;
        self.next=self.next.checked_add(1)?;
        self.jobs.push(Job{id,to,from,parent,task,chain,stamp,model,status:Status::Queued,answer:None,answer_raw:None,error:None,tokens:None,proposed:None,decision:None,action:None});
        Some(id)
    }
    pub fn pending_action(&self)->Option<&Action>{self.jobs.iter().filter_map(|job|job.action.as_ref()).find(|a|a.state==ActionState::Pending)}
    pub fn next_queued(&self)->Option<u64>{
        if self.paused||self.proposal.is_some()||self.pending_action().is_some()||self.jobs.iter().any(|j|j.status==Status::Running){return None}
        self.jobs.iter().find(|j|j.status==Status::Queued).map(|j|j.id)
    }
    pub fn job_mut(&mut self,id:u64)->Option<&mut Job>{self.jobs.iter_mut().find(|j|j.id==id)}
    pub fn recovery(&mut self)->bool{
        let mut changed=false;
        for j in &mut self.jobs{
            if let Some(action)=j.action.as_mut(){
                if action.state==ActionState::Pending{action.state=ActionState::Interrupted;changed=true;}
            }
            if j.status.pending(){
                j.status=Status::Held;
                j.error=Some("Interrupted. Not replayed; send a new request to authorize it again.".into());
                changed=true;
            }
        }
        changed
    }
    pub fn stop(&mut self){
        for j in &mut self.jobs{
            if let Some(action)=j.action.as_mut(){if action.state==ActionState::Pending{action.state=ActionState::Stopped;}}
            if j.status.pending(){j.status=Status::Stopped;j.error=Some("Stopped by the user.".into());}
        }
        if let Some(p)=self.proposal.take(){if let Some(j)=self.job_mut(p.job){j.decision=Some(Decision::Stopped);}}
        self.paused=true;
    }
    pub fn approve(&mut self,proposal:&Proposal)->Option<u64>{
        if self.proposal.as_ref()!=Some(proposal){return None}
        let j=self.jobs.iter().find(|j|j.id==proposal.job&&j.status==Status::Done)?;
        let from=j.to.clone();
        let mut chain=if proposal.capped{vec![]}else{j.chain.clone()};
        if !proposal.capped&&(chain.len()>MAX_HOPS||chain.contains(&proposal.to.id)){return None}
        chain.push(proposal.to.id);
        let id=self.push(proposal.to.clone(),Some(from),Some(proposal.job),proposal.task.clone(),chain,proposal.stamp.clone(),proposal.model.clone())?;
        self.job_mut(proposal.job)?.decision=Some(Decision::Accepted);
        self.proposal=None;
        self.paused=false;
        Some(id)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Handoff {pub bot:i64,pub task:String}
/// Only the final, exact group-handoff block is considered. All other model
/// output, including Vestra workspace orders, is text and cannot execute.
pub(super) fn split_reply(raw:&str)->(String,Option<Handoff>){
    let raw=raw.trim();
    let Some((body,tail))=raw.rsplit_once("\n```group-handoff\n")else{return (raw.into(),None)};
    let Some(json)=tail.strip_suffix("\n```")else{return (raw.into(),None)};
    let Ok(hand)=serde_json::from_str::<Handoff>(json)else{return (raw.into(),None)};
    if !valid_task(&hand.task){return (raw.into(),None)}
    (body.trim().to_owned(),Some(hand))
}

#[cfg(test)]
mod tests{
    use super::*;
    fn m(id:i64,name:&str)->Member{Member{id,name:name.into(),color:None}}
    fn room()->Room{Room::create(vec![m(1,"Ann"),m(2,"Ann Marie"),m(3,"Three"),m(4,"Four")]).unwrap()}
    #[test]
    fn stable_mentions_and_ambiguous_prefix_never_guess(){
        let r=room();
        assert_eq!(r.mention("No mention").unwrap(),(1,"No mention".into()));
        assert_eq!(r.mention("@#2 Exact task").unwrap(),(2,"Exact task".into()));
        assert_eq!(r.mention("@Ann Marie Exact task"),Err(MentionError::Ambiguous));
        assert_eq!(r.mention("@#9 Unknown"),Err(MentionError::Unknown));
        assert_eq!(r.mention("@Th Wrong"),Err(MentionError::Unknown));
    }
    #[test]
    fn only_three_hops_and_no_loop_until_explicit_new_epoch(){
        let mut r=room();let stamp="a".repeat(64);
        let id=r.push(m(1,"Ann"),None,None,"task".into(),vec![1],stamp.clone(),"model".into()).unwrap();
        for target in [2,3,4]{
            let prev=r.jobs.last_mut().unwrap();prev.status=Status::Done;prev.answer=Some("answer".into());prev.answer_raw=prev.answer.clone();
            let proposal=Proposal{job:prev.id,to:r.members.iter().find(|m|m.id==target).unwrap().clone(),task:"next exact".into(),stamp:stamp.clone(),model:"model".into(),capped:false};
            r.job_mut(proposal.job).unwrap().proposed=Some(proposal.clone());r.job_mut(proposal.job).unwrap().decision=Some(Decision::Pending);
            r.proposal=Some(proposal.clone());assert!(r.approve(&proposal).is_some());assert!(r.valid());
        }
        assert_eq!(r.jobs.last().unwrap().chain,vec![1,2,3,4]);assert_eq!(id,1);
        let prev=r.jobs.last_mut().unwrap();prev.status=Status::Done;prev.answer=Some("final".into());prev.answer_raw=prev.answer.clone();
        let invalid=Proposal{job:prev.id,to:m(1,"Ann"),task:"loop".into(),stamp:stamp.clone(),model:"model".into(),capped:false};
        r.proposal=Some(invalid.clone());assert!(r.approve(&invalid).is_none());
        let next=Proposal{capped:true,..invalid};r.job_mut(next.job).unwrap().proposed=Some(next.clone());r.job_mut(next.job).unwrap().decision=Some(Decision::Pending);r.proposal=Some(next.clone());
        assert!(r.valid());assert!(r.approve(&next).is_some());
        assert_eq!(r.jobs.last().unwrap().chain,vec![1]);assert!(r.valid());
    }
    #[test]
    fn queued_and_running_are_held_on_restart_with_raw_history(){
        let mut r=room();let stamp="a".repeat(64);
        r.push(m(1,"Ann"),None,None,"old task".into(),vec![1],stamp.clone(),"model".into()).unwrap();
        r.push(m(2,"Ann Marie"),None,None,"queued".into(),vec![2],stamp,"model".into()).unwrap();
        r.jobs[0].status=Status::Running;
        let raw=serde_json::to_string(&r).unwrap();
        // Legacy read-only group rooms have no action field. Preserve their exact wire format.
        assert!(!raw.contains("\"action\""));
        let mut restored:Room=serde_json::from_str(&raw).unwrap();
        assert_eq!(serde_json::to_string(&restored).unwrap(),raw);
        assert!(restored.valid()&&restored.recovery());
        assert_eq!(restored.jobs[0].task,"old task");assert!(restored.jobs.iter().all(|j|j.status==Status::Held));
        assert!(restored.next_queued().is_none());assert!(restored.valid());
    }
    #[test]
    fn only_exact_group_handoff_block_is_recognized(){
        let (body,proposal)=split_reply("Answer\n```group-handoff\n{\"bot\":2,\"task\":\"Use only this\"}\n```");
        assert_eq!(body,"Answer");assert_eq!(proposal.unwrap().bot,2);
        assert!(split_reply("Answer\n```vestra\n{\"do\":\"delete\"}\n```").1.is_none());
    }
}
