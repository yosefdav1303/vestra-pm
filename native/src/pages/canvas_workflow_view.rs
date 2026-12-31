//! Canvas workflow inspector and explicit local Test, separate from diagram items.
use super::canvas_workflow::{self as model, Action, Definition, DryRun, Edge, Kind, Node, Route, Saved, Status, Transform, Trigger, MAX_NODES};
use super::parts::{btn, face, Look};
use super::canvas_workflow_run as live;
use super::{canvas_workflow_trigger_ui as trigger_ui, canvas_workflow_triggers as triggers};
use crate::{App, Page};
use rune::{col, el, row, text, El, TextEdit, Tx, WakeKey};
use rune_kit::{Kit, TextInput};
use std::{path::PathBuf,time::Instant};

const DRY_RUN_WAKE: WakeKey = WakeKey::new(0x57464c4f);

struct Form {
    label: TextEdit,
    first: TextEdit,
    skill: TextEdit,
    cloud: TextEdit,
    sample: TextEdit,
}
impl Default for Form {
    fn default()->Self{Self{label:TextEdit::new(""),first:TextEdit::new(""),skill:TextEdit::new(""),cloud:TextEdit::new(""),sample:TextEdit::new("")}}
}
impl Form {
    fn for_node(n:&Node)->Self{
        let mut f=Self::default();
        f.label=TextEdit::new(n.label.clone());
        match &n.kind {
            Kind::Trigger{pattern,..}=>f.first=TextEdit::new(pattern.clone()),
            Kind::Transform{value,..}=>f.first=TextEdit::new(value.clone()),
            Kind::BotStep{bot_id,skill,cloud_model,sample,..}=>{
                f.first=TextEdit::new(bot_id.to_string());f.skill=TextEdit::new(skill.clone());
                f.cloud=TextEdit::new(cloud_model.clone());f.sample=TextEdit::new(sample.clone());
            }
            Kind::Condition{contains}=>f.first=TextEdit::new(contains.clone()),
            Kind::Action{title,..}=>f.first=TextEdit::new(title.clone()),
        }
        f
    }
    fn edited(&self,n:&Node)->Result<Node,String>{
        if [self.label.text.len(),self.first.text.len(),self.skill.text.len(),self.cloud.text.len(),self.sample.text.len()].iter().any(|n|*n>model::MAX_INPUT){return Err("Field exceeds workflow input limit".into());}
        let mut n=n.clone();n.label=self.label.text.clone();
        match &mut n.kind {
            Kind::Trigger{pattern,..}=>*pattern=self.first.text.clone(),
            Kind::Transform{value,..}=>*value=self.first.text.clone(),
            Kind::BotStep{bot_id,skill,cloud_model,sample,..}=>{
                *bot_id=self.first.text.trim().parse().map_err(|_|"Enter a numeric Bot ID")?;
                *skill=self.skill.text.clone();*cloud_model=self.cloud.text.clone();*sample=self.sample.text.clone();
            }
            Kind::Condition{contains}=>*contains=self.first.text.clone(),
            Kind::Action{title,..}=>*title=self.first.text.clone(),
        }
        Ok(n)
    }
}

pub(super) struct WorkflowView {
    pub active: bool,
    scope: Option<(PathBuf,i64,u64)>,
    saved: Saved,
    draft: Definition,
    pick: Option<u32>,
    form: Form,
    connect: Option<(u32,Route)>,
    choose_bot: bool,
    choose_model: bool,
    choose_skill: bool,
    timeout: TextEdit,
    hops: TextEdit,
    input: TextEdit,
    pub run: Option<DryRun>,
    pub(super) live: live::Live,
    pub(super) trigger_setup: trigger_ui::Setup,
    launch:Option<triggers::LaunchRef>,
    message: String,
    loaded: bool,
}
impl Default for WorkflowView {
    fn default()->Self{
        let saved=Saved::default();
        Self{active:false,scope:None,draft:saved.definition.clone(),saved,pick:None,form:Form::default(),
            connect:None,choose_bot:false,choose_model:false,choose_skill:false,timeout:TextEdit::new("30000"),hops:TextEdit::new("32"),input:TextEdit::new("sample.xlsx"),
            run:None,live:live::Live::default(),trigger_setup:trigger_ui::Setup::default(),launch:None,message:String::new(),loaded:false}
    }
}
fn scope(s:&App)->Option<(PathBuf,i64,u64)>{
    Some((s.store.root.clone()?,s.store.canvas,s.store.revision().0))
}
fn current(s:&App)->bool{
    let w=&s.board.workflow;
    w.loaded && w.scope.is_some() && w.scope==scope(s)
}
fn running(w:&WorkflowView)->bool{w.live.running() || w.run.as_ref().is_some_and(|r|!r.done)}
fn selected(w:&WorkflowView)->Option<&Node>{w.draft.nodes.iter().find(|n|Some(n.id)==w.pick)}
fn dirty(w:&WorkflowView)->bool{
    w.draft!=w.saved.definition || w.timeout.text!=w.draft.timeout_ms.to_string() || w.hops.text!=w.draft.hop_limit.to_string()
        || selected(w).is_some_and(|n| w.form.edited(n).map_or(true,|edited|edited!=*n))
}
pub(super) fn can_switch(s:&mut App,_id:i64)->bool{
    if !current(s){return true;}
    if running(&s.board.workflow){s.board.menu=false;s.board.workflow.message="Stop the active workflow before switching canvases.".into();return false;}
    if !dirty(&s.board.workflow){return true;}
    s.board.workflow.active=true;
    s.board.menu=false;
    s.board.workflow.message="Save or discard the unsaved workflow before switching canvases.".into();
    false
}
fn load_here(s:&mut App){
    let scope=scope(s);
    let result=s.store.read(|db|model::load(db,s.store.canvas));
    let mut w=WorkflowView{active:true,scope,..WorkflowView::default()};
    match result{
        Ok(saved)=>{
            w.loaded=true;w.timeout=TextEdit::new(saved.definition.timeout_ms.to_string());
            w.hops=TextEdit::new(saved.definition.hop_limit.to_string());
            w.draft=saved.definition.clone(); w.saved=saved;
            if let Some(ctx)=live::context(s) {
                if let Ok(Some(run))=s.store.read(|db|super::canvas_workflow_live::latest(db,&ctx,s.store.canvas)){
                    let usage=run.attempt.as_ref().map(|a|a.usage.total.map_or("usage unknown".to_owned(),|n|format!("{n} reported tokens"))).unwrap_or("no model claim".into());
                    let result=run.receipt.map_or(String::new(),|r|format!(" · receipt {:?} #{}",r.output,r.id));
                    w.live.words=format!("Previous run #{}: {} · {}{}",run.id,if run.phase.active(){"Interrupted or waiting; no automatic replay.".into()}else{run.words},usage,result);
                }
            }
        }
        Err(error)=>{w.message=error;}
    }
    *s.board.workflow=w;
}
pub(super) fn toggle(s:&mut App,tx:&mut Tx){
    if s.board.workflow.active{
        live::stop(s,tx,"Stopped by leaving Workflow");
        if let Some(r)=&mut s.board.workflow.run {r.stop(Instant::now());}
        tx.cancel_wake(DRY_RUN_WAKE);
        s.board.workflow.active=false;
        s.board.workflow.trigger_setup=trigger_ui::Setup::default();
        s.board.workflow.launch=None;
        return;
    }
    if !super::canvas::commit_editing(s){return;}
    s.board.menu=false;
    s.board.tools.fly=None;
    if !current(s){load_here(s)}else{s.board.workflow.active=true;}
}
pub(crate) fn tick(s:&mut App,tx:&mut Tx)->bool{
    let live_changed=live::tick(s,tx);
    if s.board.workflow.scope.is_some() && s.board.workflow.scope!=scope(s){
        live::stop(s,tx,"Workspace or canvas changed");
        tx.cancel_wake(DRY_RUN_WAKE);*s.board.workflow=WorkflowView::default();return true;
    }
    let w=&mut s.board.workflow;
    let Some(run)=&mut w.run else{return live_changed;};
    if run.done{return live_changed;}
    if s.page!=Page::Canvas || !w.active {run.stop(Instant::now());tx.cancel_wake(DRY_RUN_WAKE);return true;}
    let now=Instant::now();
    let changed=run.tick(now);
    if let Some(delay)=run.next_wake(now){tx.wake_after_key(DRY_RUN_WAKE,delay);}else{tx.cancel_wake(DRY_RUN_WAKE);}
    changed
}
fn apply_form(w:&mut WorkflowView)->Result<(),String>{
    if let Some(i)=w.draft.nodes.iter().position(|n| Some(n.id)==w.pick){
        let edited=w.form.edited(&w.draft.nodes[i])?;
        w.draft.nodes[i]=edited;
    }
    w.draft.timeout_ms=w.timeout.text.trim().parse().map_err(|_|"Enter timeout in milliseconds")?;
    w.draft.hop_limit=w.hops.text.trim().parse().map_err(|_|"Enter hop limit")?;
    Ok(())
}
fn apply(w:&mut WorkflowView)->bool{
    let before=w.draft.clone();
    match apply_form(w){Ok(())=>{if before!=w.draft{w.run=None;}true},Err(e)=>{w.message=e;false}}
}
fn editable(s:&App)->bool{current(s)&&!running(&s.board.workflow)&&s.board.workflow.live.preview.is_none()}
fn choose(s:&mut App,id:u32){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if !apply(w){return;}
    if let Some((from,route))=w.connect.take(){
        if from==id || !w.draft.nodes.iter().any(|n|n.id==id){
            w.message="Choose a different existing target node".into();return;
        }
        w.draft.edges.retain(|e|!(e.from==from&&e.route==route));
        w.draft.edges.push(Edge{from,to:id,route});w.message="Edge connected; Save or Test to validate.".into();
        w.run=None;
    }
    if let Some(n)=w.draft.nodes.iter().find(|n|n.id==id){
        w.form=Form::for_node(n);w.pick=Some(id);w.choose_bot=false;w.choose_model=false;w.choose_skill=false;
    }
}
#[derive(Clone,Copy)]
enum Add{Trigger,Transform,Bot,Condition,Action}
fn add(s:&mut App,kind:Add){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if !apply(w){return;}
    if w.draft.nodes.len()>=MAX_NODES{w.message="Workflow node limit reached".into();return;}
    if matches!(kind,Add::Trigger)&&w.draft.nodes.iter().any(|n|matches!(&n.kind,Kind::Trigger{..})){
        w.message="A workflow can have only one trigger".into();return;
    }
    let Some(id)=w.draft.nodes.iter().map(|n|n.id).max().unwrap_or(0).checked_add(1) else{
        w.message="Node ID limit reached".into();return;
    };
    let (label,kind)=match kind{
        Add::Trigger=>("File Trigger",Kind::Trigger{source:Trigger::File,pattern:".xlsx".into()}),
        Add::Transform=>("Transform",Kind::Transform{operation:Transform::Trim,value:String::new()}),
        Add::Bot=>("Bot Step",Kind::BotStep{bot_id:1,skill:"Sample review".into(),cloud_model:"Sample model (simulation only)".into(),sample:"Synthetic result".into(),fail_sample:false}),
        Add::Condition=>("Condition",Kind::Condition{contains:"match".into()}),
        Add::Action=>("Create Note",Kind::Action{output:Action::Note,title:"Workflow preview".into()}),
    };
    if !matches!(&kind,Kind::Trigger{..}){
        if let Some(parent)=selected(w).filter(|n|!matches!(&n.kind,Kind::Condition{..}|Kind::Action{..}))
            .filter(|n|!w.draft.edges.iter().any(|e|e.from==n.id)).map(|n|n.id){
            w.draft.edges.push(Edge{from:parent,to:id,route:Route::Next});
        }
    }
    let n=Node{id,label:label.into(),kind};
    w.form=Form::for_node(&n);w.draft.nodes.push(n);w.pick=Some(id);w.connect=None;w.choose_bot=false;w.choose_model=false;w.choose_skill=false;w.choose_skill=false;w.run=None;
    w.message="Unsaved workflow".into();
}
fn remove(s:&mut App){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if let Some(id)=w.pick.take(){
        w.draft.nodes.retain(|n|n.id!=id);w.draft.edges.retain(|e|e.from!=id&&e.to!=id);
        w.form=Form::default();w.connect=None;w.choose_bot=false;w.choose_model=false;w.choose_skill=false;w.choose_skill=false;w.run=None;w.message="Node removed from unsaved definition".into();
    }
}
fn link(s:&mut App,route:Route){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if !apply(w){return;}
    if let Some(id)=w.pick{
        w.connect=Some((id,route));w.message=format!("Select target card for {route:?} edge.");
    }
}
fn unlink(s:&mut App,route:Route){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if let Some(id)=w.pick{w.draft.edges.retain(|e|!(e.from==id&&e.route==route));w.connect=None;w.run=None;}
}
fn change_kind(s:&mut App){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if !apply(w){return;}
    let Some(n)=w.draft.nodes.iter_mut().find(|n|Some(n.id)==w.pick) else{return;};
    match &mut n.kind{
        Kind::Trigger{source,..}=>*source=match source{Trigger::File=>Trigger::Schedule,Trigger::Schedule=>Trigger::File},
        Kind::Transform{operation,..}=>*operation=match operation{Transform::Trim=>Transform::Uppercase,Transform::Uppercase=>Transform::Lowercase,Transform::Lowercase=>Transform::FilterContains,Transform::FilterContains=>Transform::Trim},
        Kind::Action{output,..}=>*output=match output{Action::Note=>Action::Pptx,Action::Pptx=>Action::Word,Action::Word=>Action::Excel,Action::Excel=>Action::Notch,Action::Notch=>Action::Markdown,Action::Markdown=>Action::Note},
        Kind::BotStep{fail_sample,..}=>*fail_sample=!*fail_sample,
        Kind::Condition{..}=>return,
    }
    w.run=None;
}
fn save(s:&mut App){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if !apply(w){return;}
    if let Err(e)=model::validate_saved(&w.draft){w.message=e;return;}
    let (definition,revision,id)=(w.draft.clone(),w.saved.revision,s.store.canvas);
    let saved=s.store.write(|db|model::save(db,id,revision,&definition));
    let w=&mut s.board.workflow;
    if let Some(revision)=saved{w.saved=Saved{revision,definition};w.message="Workflow saved locally".into();}
    else {w.message="Save failed. Reload if the definition changed elsewhere.".into();}
}
fn test(s:&mut App,tx:&mut Tx){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if !apply(w){return;}
    w.live=live::Live::default();
    let now=Instant::now();
    match DryRun::start(&w.draft,&w.input.text,now){
        Ok(run)=>{if let Some(delay)=run.next_wake(now){tx.wake_after_key(DRY_RUN_WAKE,delay);}w.run=Some(run);w.connect=None;w.message="Dry run started using typed example input only.".into();}
        Err(e)=>{w.run=None;w.message=e;}
    }
}
fn stop(s:&mut App,tx:&mut Tx){live::stop(s,tx,"Stopped by user; no downstream action");if let Some(r)=&mut s.board.workflow.run{r.stop(Instant::now());}tx.cancel_wake(DRY_RUN_WAKE);}
fn discard(s:&mut App){if !running(&s.board.workflow){load_here(s);}}
fn review_live(s:&mut App){
    if !editable(s){return;}
    let w=&mut s.board.workflow;
    if dirty(w){w.message="Save the exact workflow before live review.".into();return;}
    w.run=None;w.live.steps.clear();w.message.clear();
    let (canvas,revision,d,input,launch)=(s.store.canvas,w.saved.revision,w.saved.definition.clone(),w.input.text.clone(),w.launch.clone());
    live::review(s,canvas,revision,d,input,launch);
}
fn start_live(s:&mut App,tx:&mut Tx){
    if !current(s)||running(&s.board.workflow){return;}
    let w=&s.board.workflow;
    let (canvas,revision,d,input)=(s.store.canvas,w.saved.revision,w.saved.definition.clone(),w.input.text.clone());
    live::start(s,tx,canvas,revision,d,input);
    if s.board.workflow.live.running(){s.board.workflow.launch=None;}
}
fn trigger_setup(s:&mut App){
    if !editable(s){return;}
    if dirty(&s.board.workflow)||s.board.workflow.saved.revision<=0{
        s.board.workflow.message="Save the exact workflow before configuring a trigger.".into();return;
    }
    let d=s.board.workflow.saved.definition.clone();
    if !d.nodes.iter().any(|n|matches!(&n.kind,Kind::Trigger{..})){s.board.workflow.message="Add and save one File or Schedule trigger first.".into();return;}
    trigger_ui::open(s,&d);
}
fn dismiss_launch(s:&mut App){
    if let Some(reference)=s.board.workflow.launch.take(){trigger_ui::dismiss(s,&reference);}
    s.board.workflow.live.preview=None;s.board.workflow.live.words="Launch or review cancelled; nothing sent.".into();
}
pub(crate) fn open_trigger_launch(s:&mut App,reference:triggers::LaunchRef){
    let Some(ctx)=live::context(s)else{return;};
    let offer=match s.store.read(|db|triggers::inspect(db,&ctx,&reference,trigger_ui::wall_now())){
        Ok(offer)=>offer,Err(e)=>{s.board.workflow.message=e;return;}
    };
    let canvas=offer.spec.canvas;
    if !can_switch(s,canvas){return;}
    if s.store.canvas!=canvas{super::canvas::show_canvas(s,canvas);}
    if s.store.canvas!=canvas{return;}
    s.page=Page::Canvas;
    if !current(s){load_here(s);}
    if !current(s)||dirty(&s.board.workflow)||running(&s.board.workflow){return;}
    s.board.workflow.active=true;s.board.workflow.trigger_setup=trigger_ui::Setup::default();
    s.board.workflow.launch=Some(reference);s.board.workflow.live.preview=None;
    s.board.workflow.input=TextEdit::new("");
    s.board.workflow.message=format!("{} Enter only the current text you want to send. No model has been called.",trigger_ui::source_words(&offer));
}

fn line(words:impl Into<String>,k:&Kit)->El{text(words.into()).font(face(12.0,450.0).lh(16.0)).color(k.c.text_muted).wrap()}
fn title(words:impl Into<String>,k:&Kit)->El{text(words.into()).font(face(13.0,600.0)).color(k.c.text_base).wrap()}
fn field(label:&str,key:&str,value:&TextEdit,edit:fn(&mut App)->&mut TextEdit,k:&Kit)->El{
    col().w_full().gap(4.0).child(line(label,k)).child(
        el().key(key.to_owned()).w_full().child(TextInput::new(value).label(label).placeholder(label).width(None).reveal_caret_on_focus(true).on_edit(edit).build(k)))
}
fn picker(words:&str,key:&str,k:&Kit)->El{
    row().key(key.to_owned()).w_full().h(28.0).px(7.0).gap(4.0).center_y().radius(7.0)
        .fill(k.c.layer_02).hover_fill(k.c.hover).role("button").label(words.to_owned()).focusable(true).press_on_return()
        .child(text(words.to_owned()).font(face(12.0,500.0)).color(k.c.text_base).truncate().grow(1.0).w(0.0))
}
fn kind_name(kind:&Kind)->String{match kind{
    Kind::Trigger{source,..}=>format!("{source:?} trigger"),
    Kind::Transform{operation,..}=>format!("Transform · {operation:?}"),
    Kind::BotStep{..}=>"Bot Step".into(),
    Kind::Condition{..}=>"Condition".into(),
    Kind::Action{output,..}=>format!("Action · {output:?}"),
}}
fn status_word(status:&Status)->&'static str{match status{Status::Idle=>"Idle",Status::Running=>"Running",Status::Success=>"Success",Status::Error=>"Error",Status::WaitingAccept=>"Waiting Accept",Status::Skipped=>"Skipped"}}
fn status_color(status:&Status,k:&Kit)->rune::Color{match status{
    Status::Success=>crate::ui::rgb(if crate::ui::theme().light {"#147445"}else{"#4fcf8c"}),Status::Error=>k.c.danger.fg,
    Status::Running|Status::WaitingAccept=>crate::ui::rgb(if crate::ui::theme().light {"#855800"}else{"#edbe5a"}),_=>k.c.text_muted,
}}
/// Display edges in their actual traversal order. Invalid drafts remain editable,
/// including a loop or a disconnected node, without recursive rendering forever.
fn graph_order(definition:&Definition)->Vec<(u32,usize,Option<(u32,Route)>)>{
    fn visit(definition:&Definition,id:u32,depth:usize,via:Option<(u32,Route)>,seen:&mut std::collections::HashSet<u32>,out:&mut Vec<(u32,usize,Option<(u32,Route)>)>){
        if !seen.insert(id) || depth>MAX_NODES || !definition.nodes.iter().any(|n|n.id==id){return;}
        out.push((id,depth,via));
        for e in definition.edges.iter().filter(|e|e.from==id){visit(definition,e.to,depth+1,Some((id,e.route)),seen,out);}
    }
    let mut out=vec![];let mut seen=std::collections::HashSet::new();
    for n in definition.nodes.iter().filter(|n|matches!(&n.kind,Kind::Trigger{..})){visit(definition,n.id,0,None,&mut seen,&mut out);}
    for n in &definition.nodes {visit(definition,n.id,0,None,&mut seen,&mut out);}
    out
}
fn graph(s:&App,k:&Kit)->El{
    let w=&s.board.workflow;
    let mut items=col().w_full().gap(8.0).padding(8.0);
    if w.draft.nodes.is_empty(){items=items.child(line("Add a trigger, then connect steps and actions.",k));}
    for (id,depth,via) in graph_order(&w.draft){
        let Some(n)=w.draft.nodes.iter().find(|n|n.id==id) else{continue;};
        let indent=depth.min(3) as f32*12.0;
        if let Some((from,route))=via{
            items=items.child(row().w_full().pl(indent).gap(6.0).center_y()
                .child(el().w(18.0).h(22.0).center().child(text("↓").color(k.c.text_muted)))
                .child(line(format!("#{from} · {route:?} → #{id}"),k)));
        }
        let step=w.live.steps.iter().find(|x|x.id==id).or_else(||w.run.as_ref().and_then(|r|r.steps.iter().find(|x|x.id==id)));
        let status=step.map_or(Status::Idle,|x|x.status.clone());
        let mut card=col().key(format!("workflow-node-{id}")).w_full().padding(10.0).gap(5.0).radius(9.0)
            .fill(k.c.layer_01).border(1.0,if w.pick==Some(id){crate::ui::rgb("#edbe5a")}else{k.c.border_muted})
            .role("button").label(format!("Node {id}: {}",n.label)).focusable(true).press_on_return()
            .child(title(format!("#{id}  {}",n.label),k))
            .child(line(kind_name(&n.kind),k))
            .child(text(format!("{}{}",status_word(&status),step.map_or(String::new(),|x|format!(" · {} ms",x.duration_ms)))).font(face(12.0,600.0)).color(status_color(&status,k)))
            .on_press(move |s:&mut App|choose(s,id));
        if let Some(step)=step.filter(|x|!x.detail.is_empty()){
            card=card.child(line(step.detail.chars().take(400).collect::<String>(),k));
        }
        for edge in w.draft.edges.iter().filter(|e|e.from==id){
            card=card.child(line(format!("{:?} → #{}",edge.route,edge.to),k));
        }
        items=items.child(el().w_full().pl(indent).child(card));
    }
    items
}
fn buttons(s:&App,k:&Kit)->El{
    let mut palette=col().w_full().gap(4.0);
    if !editable(s){return palette.child(line("Stop or wait for the test to finish before editing.",k));}
    for (name,kind,key) in [("Trigger",Add::Trigger,"trigger"),("Transform / Filter",Add::Transform,"transform"),("Bot Step",Add::Bot,"bot"),("Condition",Add::Condition,"condition"),("Action",Add::Action,"action")]{
        palette=palette.child(btn(None,name,Look::Outline,true,k).key(format!("workflow-add-{key}")).w_full().on_press(move |s:&mut App|add(s,kind)));
    }
    palette
}
fn edges(route:Route,k:&Kit)->El{
    let name=format!("{route:?}");
    row().w_full().gap(4.0)
        .child(btn(None,&format!("Link {name}"),Look::Outline,true,k).key(format!("workflow-link-{name}")).grow(1.0).on_press(move|s:&mut App|link(s,route)))
        .child(btn(None,"Clear",Look::Ghost,true,k).key(format!("workflow-clear-{name}")).on_press(move|s:&mut App|unlink(s,route)))
}
fn inspector(s:&App,k:&Kit)->El{
    let w=&s.board.workflow;
    let mut pane=col().w_full().gap(8.0).padding(10.0);
    if !editable(s){return pane.child(line("Editing disabled while a workflow is in progress.",k));}
    pane=pane.child(title("Add node",k)).child(buttons(s,k));
    if let Some(n)=selected(w){
        pane=pane.child(el().h(1.0).w_full().fill(k.c.border_muted))
            .child(title(format!("Node #{} · {}",n.id,kind_name(&n.kind)),k))
            .child(field("Label","workflow-label",&w.form.label,|s|&mut s.board.workflow.form.label,k));
        let (param,change)=match &n.kind{
            Kind::Trigger{source,..}=>(if *source==Trigger::File{"Filename extension (e.g. .xlsx)"}else{"Schedule description"},"Switch File / Schedule"),
            Kind::Transform{operation,..}=>(if *operation==Transform::FilterContains{"Filter contains"}else{"Optional value"},"Change transform"),
            Kind::BotStep{fail_sample,..}=>( "Bot ID (definition)",if *fail_sample{"Simulate success"}else{"Simulate failure"}),
            Kind::Condition{..}=>("If input contains",""),
            Kind::Action{..}=>("Output title","Change output type"),
        };
        if let Kind::BotStep{..}=&n.kind{
            let bot_id=w.form.first.text.parse::<i64>().ok();
            let bots=s.store.read(super::canvas_workflow_live::bot_choices).unwrap_or_default();
            let selected_bot=bots.iter().find(|(id,_,_)|Some(*id)==bot_id)
                .map_or_else(||format!("#{} · sample / unavailable",w.form.first.text),|(_,name,_)|name.clone());
            pane=pane.child(line("Bot reference",k))
                .child(picker(&selected_bot,"workflow-pick-bot",k)
                    .on_press(|s:&mut App|s.board.workflow.choose_bot=!s.board.workflow.choose_bot));
            if w.choose_bot{
                for (id,name,_) in &bots{
                    let id=*id;
                    pane=pane.child(picker(name,&format!("workflow-bot-{id}"),k)
                        .on_press(move|s:&mut App|{if editable(s){s.board.workflow.form.first=TextEdit::new(id.to_string());s.board.workflow.form.skill=TextEdit::new("Choose approved skill");s.board.workflow.choose_bot=false;}}));
                }
                if bots.is_empty(){pane=pane.child(line("No bot available. Test uses synthetic output only.",k));}
            }
            let skills=bot_id.zip(s.store.root.as_ref()).and_then(|(bot,root)|s.store.read(|db|super::canvas_workflow_live::skill_choices(db,root,bot)).ok()).unwrap_or_default();
            let selected_skill=skills.iter().find(|(value,_)|value==&w.form.skill.text).map_or_else(||w.form.skill.text.clone(),|(_,label)|label.clone());
            pane=pane.child(line("Approved skill reference",k)).child(picker(&selected_skill,"workflow-pick-skill",k)
                .on_press(|s:&mut App|s.board.workflow.choose_skill=!s.board.workflow.choose_skill));
            if w.choose_skill{
                if skills.is_empty(){pane=pane.child(line("No current, approved permission-free managed skill for this bot.",k));}
                for (value,label) in skills{
                    pane=pane.child(picker(&label,&format!("workflow-skill-{value}"),k)
                        .on_press(move|s:&mut App|{if editable(s){s.board.workflow.form.skill=TextEdit::new(value.clone());s.board.workflow.choose_skill=false;}}));
                }
            }
            let models=live::available_models(s);
            let selected_model=models.iter().find(|(value,_,_)|*value==w.form.cloud.text)
                .map_or_else(||if w.form.cloud.text=="Sample model (simulation only)"{w.form.cloud.text.clone()}else{format!("{} · unavailable",w.form.cloud.text)},|(_,label,_)|label.clone());
            pane=pane.child(line("Exact model reference",k))
                .child(picker(&selected_model,"workflow-pick-model",k)
                    .on_press(|s:&mut App|s.board.workflow.choose_model=!s.board.workflow.choose_model));
            if w.choose_model{
                pane=pane.child(btn(None,"Simulation only",Look::Ghost,true,k).key("workflow-model-sample")
                    .on_press(|s:&mut App|{if editable(s){s.board.workflow.form.cloud=TextEdit::new("Sample model (simulation only)");s.board.workflow.choose_model=false;}}));
                if models.is_empty(){pane=pane.child(line("No connected direct model available",k));}
                for (value,label,_) in models{
                    pane=pane.child(picker(&label,&format!("workflow-model-{value}"),k)
                        .on_press(move|s:&mut App|{if editable(s){s.board.workflow.form.cloud=TextEdit::new(value.clone());s.board.workflow.choose_model=false;}}));
                }
            }
            pane=pane.child(field("Synthetic output","workflow-sample-output",&w.form.sample,|s|&mut s.board.workflow.form.sample,k))
                .child(line("Test is synthetic; live requires exact approved skill and explicit direct model review.",k));
        }else{
            pane=pane.child(field(param,"workflow-param",&w.form.first,|s|&mut s.board.workflow.form.first,k));
        }
        if !change.is_empty() && !matches!(&n.kind,Kind::BotStep{..}){pane=pane.child(btn(None,change,Look::Outline,true,k).key("workflow-kind").on_press(change_kind));}
        pane=match &n.kind{
            Kind::Condition{..}=>pane.child(edges(Route::Yes,k)).child(edges(Route::No,k)),
            Kind::Action{..}=>pane.child(line("Action ends this branch. Preview only; execution requires Accept.",k)),
            _=>pane.child(edges(Route::Next,k)),
        };
        pane=pane.child(btn(None,"Remove node from draft",Look::Danger,true,k).key("workflow-remove").on_press(remove));
    }
    pane.child(el().h(1.0).w_full().fill(k.c.border_muted))
        .child(title("Test limits",k))
        .child(field("Timeout ms (max 30000)","workflow-timeout",&w.timeout,|s|&mut s.board.workflow.timeout,k))
        .child(field("Hop limit (max 32)","workflow-hops",&w.hops,|s|&mut s.board.workflow.hops,k))
}
pub(super) fn view(s:&App,k:&Kit)->El{
    let w=&s.board.workflow;
    if current(s)&&w.trigger_setup.open&&!running(w){return trigger_ui::view(s,k,&w.saved.definition,w.saved.revision);}
    let mut footer=col().w_full().gap(5.0).padding(8.0).fill(k.c.layer_01);
    if w.live.preview.is_some(){
        footer=footer.child(row().gap(6.0).child(btn(None,"Start live",Look::Primary,true,k).key("workflow-start-live").on_press_tx(start_live)).child(btn(None,"Cancel review",Look::Ghost,true,k).key("workflow-cancel-live").on_press(dismiss_launch)));
    }else if current(s)&&!running(w){
        footer=footer.child(field("Current typed input / test example","workflow-input",&w.input,|s|&mut s.board.workflow.input,k));
        footer=footer.child(row().w_full().gap(6.0)
            .child(btn(None,"Test",Look::Primary,true,k).key("workflow-test").on_press_tx(test))
            .child(btn(None,"Save",Look::Outline,true,k).key("workflow-save").on_press(save))
            .child(btn(None,"Discard / reload",Look::Ghost,true,k).key("workflow-discard").on_press(discard)))
            .child(row().w_full().gap(6.0)
                .child(btn(None,"Review live run",Look::Outline,true,k).key("workflow-review-live").grow(1.0).on_press(review_live))
                .child(btn(None,"Trigger settings",Look::Outline,true,k).key("workflow-trigger-settings").on_press(trigger_setup)));
        if w.launch.is_some(){footer=footer.child(btn(None,"Dismiss launch",Look::Ghost,true,k).key("workflow-launch-cancel").on_press(dismiss_launch));}
    }else if running(w){footer=footer.child(btn(None,if w.live.running(){"Stop live"}else{"Stop test"},Look::Danger,true,k).key("workflow-stop").on_press_tx(stop));}
    if !w.live.words.is_empty(){footer=footer.child(line(w.live.words.clone(),k));}
    if !w.message.is_empty(){footer=footer.child(line(w.message.clone(),k));}
    if let Some(r)=&w.run{footer=footer.child(title(r.summary.clone(),k));}
    if !current(s){return col().w_full().h_full().pt(54.0).child(footer).child(btn(None,"Reload workflow",Look::Outline,true,k).on_press(discard));}
    if let Some(preview)=live::preview(&w.live,k){return col().key("workflow-live-preview").w_full().h_full().pt(54.0).px(12.0).pb(8.0).gap(8.0).child(title("Review live model request",k)).child(preview).child(footer);}
    let left=col().key("workflow-graph").grow(1.0).w(0.0).h_full()
        .child(title("Workflow · Test, live and triggers",k))
        .child(line("Test is synthetic. Live and triggered offers use explicit current input; local actions require Notch Accept.",k))
        .child(col().key("workflow-graph-scroll").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(graph(s,k)));
    let width=(s.board.workflow_width()*0.42).clamp(156.0,260.0);
    // Keep the synthetic failure toggle reachable while the longer node form scrolls.
    let mut header=col().w_full().padding(8.0).gap(4.0).child(title("Inspector",k));
    if editable(s){
        if let Some(Node{kind:Kind::BotStep{fail_sample,..},..})=selected(w){
            header=header.child(btn(None,if *fail_sample{"Simulate success"}else{"Simulate failure"},Look::Outline,true,k)
                .key("workflow-kind").w_full().on_press(change_kind));
        }
    }
    let right=col().key("workflow-inspector").w(width).h_full().min_h(0.0).fill(k.c.layer_01)
        .child(header)
        .child(col().key("workflow-inspector-scroll").w_full().grow(1.0).min_h(0.0)
            .scroll(rune::ScrollSpec::default()).child(inspector(s,k)));
    col().key("workflow-root").w_full().h_full().pt(54.0).px(12.0).pb(8.0).gap(8.0)
        .child(row().w_full().grow(1.0).min_h(0.0).gap(8.0).child(left).child(right))
        .child(footer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canvas_mode_pointer_builds_saves_and_tests_without_diagram_mutation(){
        let dir=tempfile::tempdir().unwrap();let mut app=crate::test_app(dir.path());
        app.store.write(|db|{vestra_core::write_setting(db,"native.onboarded","1")?;Ok(())}).unwrap();
        app.page=Page::Canvas;
        let id=app.store.canvas;
        let mut rt=rune::Runtime::new(app,crate::view,(1000.0,680.0),rune::Env::new(true,1.0));
        fn press(rt:&mut rune::Runtime<App>,key:&str){
            for _ in 0..3{rt.frame(1.0/60.0);}
            let r=rt.elements().iter().find(|e|e.key.as_deref()==Some(key)).unwrap_or_else(||panic!("missing {key}; selected {:?}, running {}",rt.state.board.workflow.pick,running(&rt.state.board.workflow))).rect;
            let (x,y)=(r[0]+r[2]/2.0,r[1]+r[3]/2.0);
            rt.pointer_move(x,y);rt.frame(1.0/60.0);rt.pointer_down(x,y);rt.pointer_up(x,y);rt.frame(1.0/60.0);
        }
        press(&mut rt,"workflow-mode");
        assert!(rt.state.board.workflow.active);
        press(&mut rt,"workflow-add-trigger");press(&mut rt,"workflow-add-bot");press(&mut rt,"workflow-add-action");
        assert_eq!(rt.state.board.workflow.draft.nodes.len(),3);
        press(&mut rt,"workflow-save");
        assert_eq!(rt.state.store.read(|db|model::load(db,id)).unwrap().definition.nodes.len(),3);
        press(&mut rt,"workflow-test");
        assert!(rt.wake_deadline().is_some(),"Test schedules an actual runtime wake");
        let now=Instant::now();
        rt.update(|s,tx|{
            let run=s.board.workflow.run.as_mut().expect("Test started");
            for i in 1..=8{run.tick(now+std::time::Duration::from_millis(i*200));}
            if run.done{tx.cancel_wake(DRY_RUN_WAKE);}
        });
        let run=rt.state.board.workflow.run.as_ref().unwrap();
        assert!(run.done&&run.steps.iter().all(|step|step.status==Status::Success));
        assert!(rt.state.store.notes.is_empty());
        assert!(rt.state.store.canvas_items.is_empty());
        press(&mut rt,"workflow-mode");
        assert!(!rt.state.board.workflow.active);
        press(&mut rt,"workflow-mode");
        assert_eq!(rt.state.board.workflow.draft.nodes.len(),3);
        rt.set_viewport((1000.0,680.0),1.0);
        press(&mut rt,"workflow-node-2");
        let rect=|rt:&rune::Runtime<App>,key:&str|rt.elements().iter().find(|e|e.key.as_deref()==Some(key)).map(|e|e.rect);
        let panel=rect(&rt,"workflow-inspector-scroll").expect("inspector scroll viewport");
        let critical=rect(&rt,"workflow-kind").expect("pinned failure toggle");
        let within=|r:[f32;4],p:[f32;4]| r[1]>=p[1]-1.0 && r[1]+r[3]<=p[1]+p[3]+1.0;
        assert!(!rect(&rt,"workflow-hops").is_some_and(|r|within(r,panel)),"test must start with limits below physical viewport");
        rt.pointer_move(panel[0]+panel[2]/2.0,panel[1]+panel[3]/2.0);
        for _ in 0..12{
            rt.wheel_event(rune::WheelEvent::new(0.0,-120.0).at(panel[0]+panel[2]/2.0,panel[1]+panel[3]/2.0).notch(true));
            for _ in 0..30{rt.frame(1.0/60.0);}
            if rect(&rt,"workflow-hops").is_some_and(|r|within(r,panel)) && rt.scroll_at_bottom("workflow-inspector-scroll")==Some(true){break;}
        }
        assert!(rect(&rt,"workflow-hops").is_some_and(|r|within(r,panel)) && rt.scroll_at_bottom("workflow-inspector-scroll")==Some(true),"physical wheel must expose bottom limits: panel {panel:?}, field {:?}, bottom {:?}",rect(&rt,"workflow-hops"),rt.scroll_at_bottom("workflow-inspector-scroll"));
        assert!((rect(&rt,"workflow-kind").unwrap()[1]-critical[1]).abs()<1.0,"critical toggle stays pinned");
        press(&mut rt,"workflow-hops");
        assert!(rt.state.board.workflow.hops.focused,"physical wheel exposed a usable field");
        assert_eq!(rt.state.board.workflow.pick,Some(2));
        press(&mut rt,"workflow-kind");
        assert!(matches!(&rt.state.board.workflow.draft.nodes[1].kind,Kind::BotStep{fail_sample:true,..}));
        press(&mut rt,"workflow-test");
        let now=Instant::now();
        rt.update(|s,tx|{
            let run=s.board.workflow.run.as_mut().unwrap();
            for i in 1..=6{run.tick(now+std::time::Duration::from_millis(i*200));}
            if run.done{tx.cancel_wake(DRY_RUN_WAKE);}
        });
        let run=rt.state.board.workflow.run.as_ref().unwrap();
        assert_eq!(run.steps.iter().map(|step|step.status.clone()).collect::<Vec<_>>(),vec![Status::Success,Status::Error,Status::Idle]);
        press(&mut rt,"workflow-kind");
        press(&mut rt,"workflow-test");press(&mut rt,"workflow-stop");
        let run=rt.state.board.workflow.run.as_ref().unwrap();
        assert!(run.done && run.summary=="Stopped by user" && run.next_wake(Instant::now()).is_none());
        for (w,h) in [(800.0,600.0),(1440.0,900.0)]{
            rt.set_viewport((w,h),1.0);for _ in 0..4{rt.frame(1.0/60.0);}
            let all=rt.elements();
            for key in ["workflow-mode","workflow-inspector","workflow-test","workflow-save"]{
                let r=all.iter().find(|e|e.key.as_deref()==Some(key)).unwrap().rect;
                assert!(r[0]>=0.0 && r[1]>=0.0 && r[0]+r[2]<=w+1.0 && r[1]+r[3]<=h+1.0,"{key} {r:?} at {w}x{h}");
            }
        }
    }
}
