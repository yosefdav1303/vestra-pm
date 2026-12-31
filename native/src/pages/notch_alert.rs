//! The card a reminder shows in the Notch. It comes at the reminder's own day and time and
//! stays until the user closes it. A new report of Vestra Bot uses the same card.

use std::time::{Duration, Instant};

use chrono::Local;
use rune::{Color, El, Tx, col, el, row, text};

use super::island;
use super::notch::{self, button, face, hint};
use crate::i18n::t;
use crate::ui::{self, day_of};
use crate::{App, NotchJump, bots};

/// A press this soon after a card came was meant for what was there before it.
const SETTLE: Duration = Duration::from_millis(700);
const LOOK: Duration = Duration::from_secs(1);
/// Minutes a reminder is set aside.
const SNOOZE: i64 = 10;
/// More letters than this take two lines of the card.
const LINE: usize = 38;
const BELL: u32 = 0xc98a14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum What {
    Reminder(i64),
    Report(i64),
    SkillRoutine(i64,i64), // exact owner, candidate
    SkillPermission(i64,i64,i64,[u8;64]), // owner, candidate, base, exact SHA-256 hex
    Brief,
    WorkflowProgress(i64),
    WorkflowReview(i64,[u8;64]),
    WorkflowNotice(i64),
    WorkflowLaunch(i64,[u8;64]),
    Group,
    WhatsApp(i64),
    WhatsAppApproval(i64,[u8;32]),
    PhoneCapture(i64,[u8;64]),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Alert {
    pub what: What,
    pub words: String,
    /// The bot a report comes from; a task reminder names none.
    from: Option<String>,
    /// The time it was set for, in seconds since 1970.
    pub at: i64,
    /// How many others wait behind it.
    pub more: usize,
}

impl Alert {
    /// Whether the words need a second line.
    pub fn long(&self) -> bool {
        self.words.chars().count() > LINE
    }
}

/// The card of one Notch window.
#[derive(Default)]
pub struct Card {
    alert: Option<Alert>,
    looked: Option<Instant>,
    came: Option<Instant>,
}

impl Card {
    pub(super) fn alert(&self) -> Option<&Alert> {
        self.alert.as_ref()
    }

    /// Whether the card came only just now, under a pointer that was about to press.
    fn fresh(&self) -> bool {
        self.came.is_some_and(|at| at.elapsed() < SETTLE)
    }
}

/// What waits for the user now: the latest of the reminders and reports that are still open.
pub(super) fn current(s: &App, now: i64) -> Option<Alert> {
    let reports = s.store.reader().map(bots::waiting).unwrap_or_default();
    let skills=s.store.read(bots::skill_routine::waiting).unwrap_or_default();
    let permissions=s.store.read(bots::skill_permission::waiting).unwrap_or_default();
    let mut found: Vec<Alert> = notch::ringing(s, now)
        .into_iter()
        .map(|(id, words, at)| Alert { what: What::Reminder(id), words, from: None, at, more: 0 })
        .chain(reports.into_iter().map(|report| Alert {
            what: What::Report(report.id),
            words: report.title,
            from: (!report.reminder).then_some(report.bot),
            at: report.at,
            more: 0,
        }))
        .chain(skills.into_iter().map(|skill|Alert{
            what:What::SkillRoutine(skill.bot,skill.candidate),
            words:if let Some((_,version))=skill.activated{format!("{} · v{version}",t(if skill.active{"Verified routine skill activated"}else{"Verified routine skill version saved"}))}else{t("Verified routine skill suggestion").into()},
            from:Some(skill.name),at:skill.at,more:0,
        }))
        .chain(permissions.into_iter().filter_map(|notice|{
            let c=notice.candidate;
            let hash:[u8;64]=c.digest.as_bytes().try_into().ok()?;
            Some(Alert{
                what:What::SkillPermission(c.bot,c.id,c.base,hash),
                words:format!("{}: [] → [{}]",t("Sensitive skill permission"),c.permission.word()),
                from:Some(format!("{} · {}",notice.name,t(c.permission.label()))),at:c.at,more:0,
            })
        }))
        .collect();
    if let Some((id,at,words))=super::bot_whatsapp::notice(s){
        found.push(Alert{what:What::WhatsApp(id),words,from:Some(t("WhatsApp Beta").into()),at,more:0});
    }
    if let Some((ticket,at))=super::bot_whatsapp_approval::alert(s){
        found.push(Alert{what:What::WhatsAppApproval(ticket.id,ticket.digest),words:t("WhatsApp owner note review").into(),from:Some(t("WhatsApp Beta").into()),at,more:0});
    }
    if let Some((ticket,at))=super::phone_capture::alert(s){found.push(Alert{what:What::PhoneCapture(ticket.id,ticket.hash),words:t("Phone capture draft review").into(),from:Some(t("Phone capture Beta").into()),at,more:0});}
    // A convenience brief must never displace an existing reminder/report,
    // active Bot status (including consent), or a running Focus session. It
    // remains accessible from Today and resumes its card when these clear.
    if super::notch_bot::width(s).is_none() && s.timer.running.is_none() {
        if let Some((words,at))=super::morning_brief::alert(s,now){
            found.push(Alert{what:What::Brief,words,from:None,at,more:0});
        }
    }
    if let Some(run)=super::canvas_workflow_run::current(s){
        let what=run.pending.as_ref().and_then(|p|<[u8;64]>::try_from(p.digest.as_bytes()).ok()).map_or(What::WorkflowProgress(run.id),|hash|What::WorkflowReview(run.id,hash));
        found.push(Alert{what,words:if run.pending.is_some(){"Canvas workflow: action waiting for review".into()}else{"Canvas workflow: running".into()},from:Some(run.binding.name),at:now,more:0});
    }
    if let Some(run)=super::canvas_workflow_run::notice(s){
        if let Some(p)=run.notice{found.push(Alert{what:What::WorkflowNotice(run.id),words:format!("{}: {}",p.title,p.body),from:Some(run.binding.name),at:now,more:0});}
    }
    if let Some(launch)=super::canvas_workflow_trigger_ui::next_launch(s){
        if let Ok(hash)=<[u8;64]>::try_from(launch.digest.as_bytes()){
            found.push(Alert{what:What::WorkflowLaunch(launch.id,hash),words:"Canvas workflow ready for fresh launch review".into(),from:Some(launch.spec.binding.name),at:(launch.created/1000) as i64,more:0});
        }
    }
    // Group status is read-only; don't displace any existing local action,
    // reminder, provider, workflow, WhatsApp, brief or Focus card.
    if found.is_empty()&&super::notch_bot::width(s).is_none()&&s.timer.running.is_none(){
        if let Some(words)=super::bot_group::notch_words(s){
            found.push(Alert{what:What::Group,words,from:None,at:0,more:0});
        }
    }
    let more = found.len().saturating_sub(1);
    // Preserve the existing newest-first ordering, then the lower priority brief.
    found.sort_by_key(|alert| (match alert.what{What::Brief|What::WorkflowProgress(_)=>3,What::WorkflowLaunch(..)=>2,What::WorkflowReview(..)|What::WorkflowNotice(_)|What::WhatsApp(_)|What::WhatsAppApproval(..)|What::PhoneCapture(..)=>1,_=>0},std::cmp::Reverse(alert.at)));
    found.into_iter().next().map(|alert| Alert { more, ..alert })
}

/// Looks once a second for a reminder whose time has come; true when the card changed.
pub(super) fn tick(s: &mut App, tx: &mut Tx) -> bool {
    let brief_changed=super::morning_brief::poll(s,Local::now(),tx);
    if brief_changed { s.island.card.looked=None; }
    if let Some(wait) = s.island.card.looked.and_then(|at| LOOK.checked_sub(at.elapsed())) {
        if s.island.card.alert.is_some() {
            tx.wake_after(wait);
        }
        return false;
    }
    s.island.card.looked = Some(Instant::now());
    let found = current(s, Local::now().timestamp());
    let card = &mut s.island.card;
    if card.alert == found {
        return false;
    }
    if found.as_ref().map(|alert| alert.what) != card.alert.as_ref().map(|alert| alert.what) {
        card.came = Some(Instant::now());
    }
    card.alert = found;
    true
}

/// Runs what a button of the card does, unless the card only just came under the pointer.
fn press(s: &mut App, tx: &mut Tx, act: impl FnOnce(&mut App)) {
    if s.island.card.fresh() {
        return;
    }
    act(s);
    s.island.card.looked = None;
    super::focus::wake_windows();
    tx.request_poll();
    tx.wake_after(Duration::ZERO);
}

pub(super) fn close(s: &mut App, what: What) {
    match what {
        What::Reminder(id) => _ = notch::close_reminder(s, id),
        What::Report(id) => _ = s.store.write(|db| bots::close_waiting(db, id)),
        What::SkillRoutine(bot,id)=>_ = s.store.write(|db|bots::skill_routine::close_notice(db,bot,id)),
        What::SkillPermission(bot,id,_,hash)=>_ = s.store.write(|db|bots::skill_permission::reject(db,bot,id,String::from_utf8_lossy(&hash).as_ref())),
        What::Brief => super::morning_brief::dismiss(s),
        What::WorkflowNotice(id)=>super::canvas_workflow_run::close_notice(s,id),
        What::WorkflowProgress(id)=>super::canvas_workflow_run::stop_from_notch(s,id),
        What::WorkflowReview(..)=>{},
        What::WorkflowLaunch(id,hash)=>{super::canvas_workflow_trigger_ui::dismiss(s,&super::canvas_workflow_triggers::LaunchRef{id,digest:String::from_utf8_lossy(&hash).into_owned()});}
        What::Group=>{},
        What::WhatsApp(id)=>super::bot_whatsapp::dismiss(s,id),
        What::WhatsAppApproval(id,digest)=>super::bot_whatsapp_approval::reject(s,super::bot_whatsapp_approval::Ticket{id,digest}),
        What::PhoneCapture(id,hash)=>super::phone_capture::reject(s,super::phone_capture::Ticket{id,hash}),
    }
}

pub(super) fn snooze(s: &mut App, id: i64) {
    notch::snooze_reminder(s, id, Local::now().timestamp() + SNOOZE * 60);
}

/// "09:00", with its day when that is not today.
fn when(at: i64) -> String {
    let clock = super::calendar::clock(at);
    match day_of(at) {
        Some(day) if day == ui::today() => clock,
        Some(day) if ui::today().pred_opt() == Some(day) => format!("{} {clock}", t("Yesterday")),
        Some(day) => format!("{} {clock}", super::date_picker::short_day(day)),
        None => clock,
    }
}

fn about(alert: &Alert) -> String {
    let mut words=match (alert.what,&alert.from){
        (What::WorkflowProgress(_)|What::WorkflowReview(..)|What::WorkflowNotice(_),_)=>"Canvas workflow · Local action".into(),
        (What::WorkflowLaunch(..),_)=>"Canvas workflow · Local trigger (no model call)".into(),
        (What::Brief,_)=>t("Source: Local").to_owned(),
        (What::Group,_)=>t("Group chat").to_owned(),
        (What::WhatsApp(_) | What::WhatsAppApproval(..),_)=>t("WhatsApp Beta").to_owned(),
        (What::PhoneCapture(..),_)=>t("Phone capture Beta").to_owned(),
        (What::SkillPermission(_,_,base,hash),Some(bot))=>format!("{bot} · v{base} · SHA {}",String::from_utf8_lossy(&hash)),
        (What::SkillRoutine(..),Some(bot))=>format!("{bot} · {} · {}",t("Skill suggestion"),when(alert.at)),
        (_,Some(bot))=>format!("{bot} · {} · {}",t("New report"),when(alert.at)),
        (_,None)=>format!("{} · {}",t("Reminder"),when(alert.at)),
    };
    if alert.more > 0 {
        words.push_str(&format!(" · +{}", alert.more));
    }
    words
}

fn buttons(alert: &Alert) -> El {
    let what = alert.what;
    let close = |primary: bool| {
        button(None, t("Close"), primary)
            .key("notch-alert-close")
            .on_press_tx(move |s: &mut App, tx| press(s, tx, |s| close(s, what)))
    };
    let line = row().gap(6.0).center_y();
    match what {
        What::WorkflowLaunch(id,hash)=>line
            .child(button(None,"Dismiss",false).key("notch-workflow-launch-dismiss").on_press_tx(move|s:&mut App,tx|press(s,tx,|s|self::close(s,what))))
            .child(button(None,"Review launch",true).key("notch-workflow-launch-review").on_press_tx(move|s:&mut App,tx|{if !s.island.card.fresh(){crate::open_in_main(NotchJump::WorkflowLaunch(id,hash),tx);}})),
        What::WorkflowProgress(id)=>line.child(button(None,"Stop",false).key("notch-workflow-stop").on_press_tx(move|s:&mut App,tx|press(s,tx,|s|super::canvas_workflow_run::stop_from_notch(s,id)))),
        What::WorkflowReview(id,hash)=>line.child(button(None,"Review",true).key("notch-workflow-review").on_press_tx(move|s:&mut App,tx|{if !s.island.card.fresh(){super::canvas_workflow_run::open_review(s,tx,id,Some(String::from_utf8_lossy(&hash).into_owned()));}})),
        What::WorkflowNotice(id)=>line.child(close(false)).child(button(None,"Open",true).key("notch-workflow-open").on_press_tx(move|s:&mut App,tx|super::canvas_workflow_run::open_notice(s,tx,id))),
        What::Reminder(id) => line
            .child(
                button(None, t("Snooze 10 min"), false)
                    .key("notch-alert-snooze")
                    .on_press_tx(move |s: &mut App, tx| press(s, tx, |s| snooze(s, id))),
            )
            .child(close(true)),
        What::Group=>line.child(button(None,t("Open group"),true).key("notch-group-open")
            .on_press_tx(|_:&mut App,tx|crate::open_in_main(NotchJump::Group,tx))),
        What::WhatsApp(_)=>line.child(close(true)),
        What::WhatsAppApproval(id,digest)=>line.child(close(false)).child(button(None,t("Review owner request"),true).key("wa-approval-review").on_press_tx(move|s:&mut App,tx|super::bot_whatsapp_approval::open(s,tx,super::bot_whatsapp_approval::Ticket{id,digest}))),
        What::PhoneCapture(id,hash)=>line.child(close(false)).child(button(None,t("Review capture"),true).key("phone-review-open").on_press_tx(move|s:&mut App,tx|super::phone_capture::open(s,tx,super::phone_capture::Ticket{id,hash}))),
        What::Brief => line.child(close(false)).child(
            button(None,t("Open"),true).key("notch-brief-open")
                .on_press_tx(super::morning_brief::open),
        ),
        What::Report(id) => line.child(close(false)).child(
            button(None, t("Open"), true)
                .key("notch-alert-open")
                .on_press_tx(move |_: &mut App, tx| crate::open_in_main(NotchJump::Report(id), tx)),
        ),
        What::SkillRoutine(bot,id)=>line.child(close(false)).child(
            button(None,t("Review skill"),true).key("notch-skill-review-open")
                .on_press_tx(move |_:&mut App,tx|crate::open_in_main(NotchJump::SkillReview(bot,id),tx)),
        ),
        What::SkillPermission(bot,id,_,hash)=>line.child(
            button(None,t("Reject"),false).key("notch-skill-permission-reject")
                .on_press_tx(move |s:&mut App,tx|press(s,tx,|s|{
                    let _=s.store.write(|db|bots::skill_permission::reject(db,bot,id,String::from_utf8_lossy(&hash).as_ref()));
                })),
        ).child(
            button(None,t("Accept"),true).key("notch-skill-permission-accept")
                .on_press_tx(move |s:&mut App,tx|press(s,tx,|s|{
                    let Some(root)=s.store.root.clone() else{return};
                    let _=super::bot_view::change(s,|fleet,db|fleet.accept_sensitive_permission(db,&root,bot,id,String::from_utf8_lossy(&hash).as_ref()));
                })),
        ),
    }
}

fn mark(s: &App, alert: &Alert, size: f32) -> El {
    static RING: [rune::Beat; 4] = [
        rune::Beat::new(0.0).scale(0.7),
        rune::Beat::new(0.12).scale(1.25),
        rune::Beat::new(0.24).scale(0.95),
        rune::Beat::new(0.34),
    ];
    let (glyph, tone, id) = match alert.what {
        What::Reminder(id) => (&ui::BELL, BELL, id),
        What::Report(id) if alert.from.is_none() => (&ui::BELL, BELL, id),
        What::Report(id) => (&ui::ASSISTANT, notch::ASK_TILE, id),
        What::SkillRoutine(_,id)=>(&ui::ASSISTANT,notch::ASK_TILE,id),
        What::SkillPermission(_,id,..)=>(&ui::BELL,BELL,id),
        What::Brief | What::Group => (&ui::ASSISTANT, notch::ASK_TILE, 0),
        What::WorkflowProgress(id)|What::WorkflowReview(id,_)|What::WorkflowNotice(id)|What::WorkflowLaunch(id,_)=>(&ui::ASSISTANT,notch::ASK_TILE,id),
        What::WhatsApp(id)|What::WhatsAppApproval(id,_)=>(&ui::BELL,BELL,id),
        What::PhoneCapture(id,_)=>(&ui::BELL,BELL,id),
    };
    let tile = el().child(ui::tile(glyph, tone, size));
    if s.island.reduced_motion.get() {
        return tile;
    }
    tile.sequence(rune::Sequence::new(&RING)).key(format!("notch-alert-mark-{id}"))
}

/// The words of the card. Pressing them opens the report, or the Notch with today's list.
fn told(alert: &Alert, lines: usize) -> El {
    let words = text(alert.words.clone()).font(face(13.5, 650.0)).color(Color::WHITE);
    let words = if lines > 1 { words.max_lines(lines) } else { words.truncate() };
    let what = alert.what;
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(words)
        .child(hint(about(alert)).font(face(11.5, 500.0)).truncate())
        .role("button")
        .label(format!("{}, {}", alert.words, about(alert)))
        .key("notch-alert-words")
        .on_press_tx(move |s: &mut App, tx| match what {
            What::Report(id) => crate::open_in_main(NotchJump::Report(id), tx),
            What::SkillRoutine(bot,id)=>crate::open_in_main(NotchJump::SkillReview(bot,id),tx),
            What::SkillPermission(bot,id,_,_)=>crate::open_in_main(NotchJump::SkillPermission(bot,id),tx),
            What::Brief => super::morning_brief::open(s,tx),
            What::WorkflowLaunch(id,hash)=>{if !s.island.card.fresh(){crate::open_in_main(NotchJump::WorkflowLaunch(id,hash),tx);}},
            What::WorkflowProgress(id)=>super::canvas_workflow_run::open_review(s,tx,id,None),
            What::WorkflowReview(id,hash)=>{if !s.island.card.fresh(){super::canvas_workflow_run::open_review(s,tx,id,Some(String::from_utf8_lossy(&hash).into_owned()));}},
            What::WorkflowNotice(id)=>super::canvas_workflow_run::open_notice(s,tx,id),
            What::Group=>crate::open_in_main(NotchJump::Group,tx),
            What::WhatsApp(_)=>{},
            What::WhatsAppApproval(id,digest)=>super::bot_whatsapp_approval::open(s,tx,super::bot_whatsapp_approval::Ticket{id,digest}),
            What::PhoneCapture(id,hash)=>super::phone_capture::open(s,tx,super::phone_capture::Ticket{id,hash}),
            What::Reminder(_) if !s.island.shell.open() => island::toggle_panel(s, tx),
            What::Reminder(_) => {}
        })
}

/// The collapsed Notch while something waits.
pub(super) fn card(s: &App, alert: &Alert) -> El {
    row()
        .w_full()
        .h_full()
        .px(14.0)
        .gap(10.0)
        .center_y()
        .role("alert")
        .key("notch-alert")
        .child(mark(s, alert, 24.0))
        .child(told(alert, if alert.long() { 2 } else { 1 }))
        .child(buttons(alert))
}

/// Avoid duplicating the brief alert beneath the same open brief. Other alerts
/// continue to wait in their existing strip.
pub(super) fn panel_alert(s: &App) -> Option<&Alert> {
    s.island.card.alert().filter(|a| {
        (a.what != What::Brief || s.island.detail != Some(notch::Detail::MorningBrief))
            && (!matches!(a.what,What::WorkflowProgress(_)|What::WorkflowReview(..)|What::WorkflowNotice(_))||s.island.detail!=Some(notch::Detail::Workflow))
            && (!matches!(a.what,What::WhatsAppApproval(..)) || match a.what { What::WhatsAppApproval(id,digest)=>s.island.detail!=Some(notch::Detail::WhatsAppApproval(id,digest)), _=>true })
            && (!matches!(a.what,What::PhoneCapture(..)) || match a.what { What::PhoneCapture(id,hash)=>s.island.detail!=Some(notch::Detail::PhoneCaptureApproval(id,hash)), _=>true })
    })
}

/// The same in one line under the open panel.
pub(super) fn strip(s: &App, alert: &Alert) -> El {
    row()
        .w_full()
        .h(island::STRIP)
        .px(24.0)
        .pb(8.0)
        .gap(10.0)
        .center_y()
        .role("alert")
        .key("notch-alert")
        .child(mark(s, alert, 22.0))
        .child(told(alert, 1))
        .child(buttons(alert))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws the Notch with its card, and gives back what the card shows under its words
    /// and the colour of the tile beside them.
    fn drawn_card(reminder: bool) -> (String, Color) {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        crate::pages::bot_view::load(&mut app);
        let extra = if reminder { r#"{"Reminder":{"reasons":[{"Untouched":4}],"more":0}}"# } else { "" };
        app.store
            .with_bots(|db| {
                db.execute(
                    "INSERT INTO bot_runs(bot,title,body,at,sources,status,extra,mark,card)
                     VALUES(0,'Weekly report · Mon','1 task needs your attention.',?1,'[]','pending',?2,1,1)",
                    rusqlite::params![chrono::Local::now().timestamp_millis(), extra],
                )
            })
            .unwrap();
        let alert = current(&app, chrono::Local::now().timestamp()).expect("a card waits in the Notch");
        app.notch = true;
        app.island.card.alert = Some(alert);
        let mut rt = rune::Runtime::new(app, crate::view, (780.0, 330.0), rune::Env::new(true, 1.0));
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let all = rt.elements();
        let words = all.iter().find(|el| el.key.as_deref() == Some("notch-alert-words")).expect("the card is drawn");
        let label = words.label.clone().unwrap_or_default();
        let tile = all
            .iter()
            .filter(|el| el.fill.a > 0.9 && (el.rect[2] - 24.0).abs() < 0.5 && (el.rect[3] - 24.0).abs() < 0.5)
            .map(|el| el.fill)
            .next()
            .expect("the card has its tile");
        (label, tile)
    }

    #[test]
    fn a_task_reminder_in_the_notch_is_named_reminder_not_by_its_bot() {
        let (reminder, _) = drawn_card(true);
        let (report, _) = drawn_card(false);
        assert!(reminder.contains(&format!("{} ·", t("Reminder"))), "reminder card says: {reminder}");
        assert!(!reminder.contains(t("New report")), "reminder card says: {reminder}");
        assert!(report.contains(t("New report")), "report card says: {report}");
    }

    #[test]
    fn a_task_reminder_in_the_notch_has_the_bell_tile() {
        let (_, reminder) = drawn_card(true);
        let (_, report) = drawn_card(false);
        assert_eq!(reminder, ui::solid(BELL), "the reminder tile is the bell's amber");
        assert_eq!(report, ui::solid(notch::ASK_TILE), "a report keeps the bot tile");
    }

    #[test]
    fn a_press_right_after_the_card_came_does_nothing() {
        let card = |ago: Duration| Card { came: Instant::now().checked_sub(ago), ..Card::default() };
        assert!(card(Duration::ZERO).fresh());
        assert!(!card(SETTLE).fresh());
        assert!(!Card::default().fresh());
    }
}

