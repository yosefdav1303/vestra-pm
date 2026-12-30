//! Vestra Bot in the pill: a bot's face moves there while it thinks and shows for five seconds
//! that it is done. Only for a chat the user is not looking at, and never with its words.

use std::sync::Mutex;
use std::time::Duration;

use rune::{El, Sequence, Tx, el, icon, row, text};
use rune_kit::Kit;

use super::assistant::Chat;
use super::bot_avatar::{self, ThinkingMotion};
use super::mascot;
use super::notch::{self, face, ink};
use crate::bots::Animal;
use crate::i18n::t;
use crate::{App, NotchJump, Page, ui};

/// An answer that comes sooner than this never shows in the pill. All times in milliseconds.
const PATIENCE: u64 = 1000;
/// How long a bot shows that it is done.
const DONE: u64 = 5000;
/// A press this soon after a mark came was meant for the pill as it was.
const SETTLE: u64 = 700;
/// How often the Notch asks whether another app fills the screen.
const LOOK: u64 = 1000;
/// Faces side by side; the rest is a number.
const FACES: usize = 3;
const FACE: f32 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Thinks,
    Done,
    /// The request failed and can be sent again from the chat.
    Failed,
    /// The bot cannot go on before the user answers it.
    Asks,
}

/// Where one bot stands, as the main window last told the Notch.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    bot: i64,
    name: String,
    animal: Animal,
    /// The bot's own colour; `None` keeps the animal's colour.
    color: Option<[u8; 3]>,
    stage: Stage,
    /// When this stage began, on `mascot::clock`.
    since: u64,
    /// The user is looking at this chat.
    seen: bool,
    /// Real steps reported while thinking (T02); empty outside thinking.
    steps: Vec<String>,
    // An exact committed Make output, with the originating workspace fingerprint.
    make: Option<(i64,[u8;32])>,
}

/// The chats belong to the main window, so it writes this list and every Notch reads it.
static MARKS: Mutex<Vec<Mark>> = Mutex::new(Vec::new());
static MAKE_DONE:Mutex<Vec<(i64,i64,[u8;32],u64)>>=Mutex::new(Vec::new());
/// A committed output can be ready after the model is already idle (for example
/// an actual approval click). Queue only its durable id, never any file contents.
pub(super) fn made(s:&App,id:i64){made_for(s,s.bot_ui.active,id)}
/// Exact non-chat producers use the originating bound bot, never the active
/// unrelated conversation; called only after the committed Make receipt.
pub(super) fn made_for(s:&App,origin_bot:i64,id:i64){
    let Some(root)=super::bot_make::root_fingerprint(s)else{return;};
    let now=mascot::clock();
    if let Ok(mut held)=MAKE_DONE.lock(){
        held.retain(|(bot,_,scope,at)|*scope==root&&now.saturating_sub(*at)<DONE&&*bot!=origin_bot);
        held.push((origin_bot,id,root,now));
    }
    super::focus::wake_windows();
}

#[cfg(test)]
pub(super) fn committed_make_origin_for_test(s:&App,id:i64)->Option<i64>{
    let root=super::bot_make::root_fingerprint(s)?;
    MAKE_DONE.lock().ok()?.iter().find(|(_,item,scope,_)|*item==id&&*scope==root).map(|(bot,_,_,_)|*bot)
}
/// What a bot's chat says about itself now.
#[derive(Clone, Copy, Default)]
struct Told {
    busy: bool,
    failed: bool,
    asks: bool,
    seen: bool,
}

/// The stage after `old`. A chat the user looks at needs no mark once its bot has stopped, and
/// neither does an answer that came at once.
fn next(old: Option<(Stage, u64)>, told: Told, now: u64) -> Option<(Stage, u64)> {
    if told.busy {
        return Some(old.filter(|(stage, _)| *stage == Stage::Thinks).unwrap_or((Stage::Thinks, now)));
    }
    let (stage, since) = old.filter(|_| !told.seen)?;
    match stage {
        Stage::Thinks if told.failed => Some((Stage::Failed, now)),
        Stage::Thinks if told.asks => Some((Stage::Asks, now)),
        Stage::Thinks => (now.saturating_sub(since) >= PATIENCE).then_some((Stage::Done, now)),
        Stage::Done => (now.saturating_sub(since) < DONE).then_some((stage, since)),
        Stage::Failed | Stage::Asks => Some((stage, since)),
    }
}

/// Tells the Notch where the bots of the main window stand.
pub fn share(s: &App) {
    let Ok(mut marks) = MARKS.lock() else { return };
    let now = mascot::clock();
    let open = s.bot_ui.active;
    let looking = s.page == Page::Assistant && !s.bot_ui.away && !crate::corners::main_minimized();
    let mark = |(bot, chat): (i64, &Chat)| {
        let old = marks.iter().find(|mark| mark.bot == bot).map(|mark| (mark.stage, mark.since));
        let told = Told {
            busy: chat.busy(),
            failed: chat.error.is_some(),
            asks: chat.halt.is_some(),
            seen: looking && bot == open,
        };
        let (stage, since) = next(old, told, now)?;
        let known = s.bot_ui.fleet.bots.iter().find(|known| known.id == bot);
        let steps = if stage == Stage::Thinks {
            let mut list = chat
                .work
                .as_ref()
                .map(super::bot_work::Work::status_steps)
                .unwrap_or_default();
            if chat.local_search.is_some() {
                let searching = t("Searching your notes and files").to_owned();
                if list.last().is_none_or(|prev| prev != &searching) {
                    list.push(searching);
                }
            }
            list
        } else {
            Vec::new()
        };
        Some(Mark {
            bot,
            name: known.map_or("Vestra", |known| known.name.as_str()).to_owned(),
            animal: known.map(|known| known.animal).unwrap_or_default(),
            color: known.and_then(|known| known.color),
            stage,
            since,
            seen: told.seen,
            steps,
            make: None,
        })
    };
    let parked = s.bot_ui.parked.iter().map(|(id, chat)| (*id, chat));
    let mut told: Vec<_> = std::iter::once((open, &s.chat)).chain(parked).filter_map(mark).collect();
    if let (Some(root),Ok(mut ready))=(super::bot_make::root_fingerprint(s),MAKE_DONE.lock()){
        ready.retain(|(_,_,scope,at)|*scope==root&&now.saturating_sub(*at)<DONE);
        for (bot,id,scope,at) in ready.iter().copied(){
            if let Some(existing)=told.iter_mut().find(|m|m.bot==bot){
                // Never displace a live question, failure or current model.
                if existing.stage==Stage::Done{existing.make=Some((id,scope));existing.since=at;existing.seen=false;}
            }else{
                let Some(known)=s.bot_ui.fleet.bots.iter().find(|b|b.id==bot)else{continue;};
                told.push(Mark{bot,name:known.name.clone(),animal:known.animal,color:known.color,stage:Stage::Done,since:at,seen:false,steps:Vec::new(),make:Some((id,scope))});
            }
        }
    }
    told.sort_by_key(|mark| (mark.since, mark.bot));
    if *marks == told {
        return;
    }
    *marks = told;
    drop(marks);
    super::focus::wake_windows();
}

/// The main window closed. A question or a failed request went with it; an answer is saved.
pub fn left() {
    if let Ok(mut marks) = MARKS.lock() {
        marks.retain(|mark| mark.stage == Stage::Done);
    }
}

/// The clock of one Notch's bot pill. By default it is the clock shared by every window.
#[derive(Default)]
enum Clock {
    #[default]
    System,
    #[cfg(test)]
    Manual(std::sync::Arc<std::sync::atomic::AtomicU64>),
}

impl Clock {
    fn now(&self) -> u64 {
        match self {
            Self::System => mascot::clock(),
            #[cfg(test)]
            Self::Manual(time) => time.load(std::sync::atomic::Ordering::Relaxed),
        }
    }
}

/// What one Notch window shows of the bots.
#[derive(Default)]
pub struct Bots {
    /// The marks to draw, the ones that wait for the user first.
    shown: Vec<Mark>,
    thinking: ThinkingMotion,
    clock: Clock,
    /// Another app fills the screen, as last asked.
    covered: bool,
    asked: Option<u64>,
}

/// The marks to draw now, and how long until that changes by itself.
fn visible(marks: &[Mark], now: u64) -> (Vec<Mark>, Option<u64>) {
    let mut wait = None;
    let mut soon = |left: u64| wait = Some(wait.map_or(left, |wait: u64| wait.min(left)));
    let mut shown: Vec<_> = marks
        .iter()
        .filter(|mark| {
            let been = now.saturating_sub(mark.since);
            match mark.stage {
                _ if mark.seen => false,
                Stage::Thinks if been < PATIENCE => {
                    soon(PATIENCE - been);
                    false
                }
                Stage::Done if been < DONE => {
                    soon(DONE - been);
                    true
                }
                Stage::Done => false,
                Stage::Thinks | Stage::Failed | Stage::Asks => true,
            }
        })
        .cloned()
        .collect();
    shown.sort_by_key(|mark| mark.stage == Stage::Thinks);
    (shown, wait)
}

/// The Notch's turn; true when the pill changed.
pub(super) fn tick(s: &mut App, tx: &mut Tx) -> bool {
    let now = s.island.bots.clock.now();
    let on = s.island.shell.prefs.bot;
    let still = s.island.reduced_motion.get();
    let bots = &mut s.island.bots;
    let Ok(mut marks) = MARKS.lock() else { return false };
    if !on || marks.is_empty() {
        bots.asked = None;
        bots.thinking.reset();
        return !std::mem::take(&mut bots.shown).is_empty();
    }
    if bots.asked.is_none_or(|at| now.saturating_sub(at) >= LOOK) {
        (bots.covered, bots.asked) = (covered(), Some(now));
    }
    if bots.covered {
        // The five seconds start when there is somebody to see them.
        marks.iter_mut().filter(|mark| mark.stage == Stage::Done).for_each(|mark| mark.since = now);
        bots.thinking.reset();
        tx.wake_after(Duration::from_millis(LOOK));
        return !std::mem::take(&mut bots.shown).is_empty();
    }
    let (shown, wait) = visible(&marks, now);
    drop(marks);
    if let Some(wait) = wait {
        tx.wake_after(Duration::from_millis(wait));
    }
    let any_thinks = shown.iter().any(|mark| mark.stage == Stage::Thinks);
    let step_count = shown
        .iter()
        .find(|mark| mark.stage == Stage::Thinks)
        .map_or(0, |mark| mark.steps.len());
    bots.thinking.set_thinking(any_thinks, now, still);
    let (avatar_changed, avatar_wait) = bots.thinking.tick(now, step_count, still);
    if let Some(wait) = avatar_wait {
        tx.wake_after(Duration::from_millis(wait));
    }
    let changed = std::mem::replace(&mut bots.shown, shown) != bots.shown;
    changed || avatar_changed
}

/// A game, a film or a presentation has the screen, or nobody is signed in to see it.
#[cfg(windows)]
fn covered() -> bool {
    use windows::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };
    // SAFETY: takes nothing and returns one value.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| {
        [QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN].contains(&state)
    })
}

#[cfg(not(windows))]
fn covered() -> bool {
    false
}

/// How wide the pill is with these bots in it, in points; `None` without any.
pub(super) fn width(s: &App) -> Option<u16> {
    let bots = &s.island.bots;
    let first = bots.shown.first()?;
    if timing(s) {
        return Some(if first.stage == Stage::Thinks { 278 } else { 297 });
    }
    let faces = bots.shown.len().min(FACES);
    let marked = bots.shown.iter().take(FACES).filter(|mark| mark.stage != Stage::Thinks).count();
    let thinks = bots.shown.iter().any(|mark| mark.stage == Stage::Thinks);
    let mut wide = 30 + faces * 22 + (faces - 1) * 6 + marked * 19;
    if s.island.shell.prefs.idle_text {
        wide += 46;
    }
    if bots.shown.len() > FACES {
        wide += 26;
    }
    if thinks {
        wide += 26 + word(s).map_or(0, |word| 8 + word.chars().count() * 7);
    }
    Some(wide as u16)
}

fn timing(s: &App) -> bool {
    s.island.shell.prefs.focus && s.timer.running.is_some()
}

/// Without motion the face and the dots say nothing, so a word does.
fn word(s: &App) -> Option<&'static str> {
    s.island.reduced_motion.get().then(|| t("Thinking"))
}

/// The bot whose chat a press on the pill opens.
pub(super) fn waiting(s: &App) -> Option<i64> {
    let mark = s.island.bots.shown.first().filter(|mark| mark.stage != Stage::Thinks)?;
    let now = s.island.bots.clock.now();
    if mark.stage == Stage::Done && mark.make.is_some() {
        // Unlike a generic answer, this visibly completed, committed Make item
        // is an explicit output destination. Opening Today during its first
        // 700ms made an actual visible result click miss the exact item.
        return make_target(mark, now).map(|_| mark.bot);
    }
    (now.saturating_sub(mark.since) >= SETTLE).then_some(mark.bot)
}

fn make_target(mark: &Mark, now: u64) -> Option<(i64, [u8; 32])> {
    (mark.stage == Stage::Done && !mark.seen && now.saturating_sub(mark.since) < DONE)
        .then_some(mark.make).flatten()
}

/// Whether a mark came just now, so the pill holds still for a press on it. Later the pill
/// steps aside or opens as it always does.
pub(super) fn fresh(s: &App) -> bool {
    let now = s.island.bots.clock.now();
    let came = |mark: &Mark| mark.stage != Stage::Thinks && now.saturating_sub(mark.since) < DONE;
    s.island.bots.shown.first().is_some_and(came)
}

/// Opens that chat in the main window.
fn jump_for_bot(s: &App, bot: i64) -> NotchJump {
    let now = s.island.bots.clock.now();
    s.island.bots.shown.iter().find(|m| m.bot == bot).and_then(|m| make_target(m, now))
        .map_or(NotchJump::Chat(bot), |(id, root)| NotchJump::Make(id, root))
}
pub(super) fn open(s:&App,bot:i64,tx:&mut Tx){
    crate::open_in_main(jump_for_bot(s, bot), tx);
}

/// What the pill says, for a screen reader.
pub(super) fn label(s: &App) -> String {
    let said = |mark: &Mark| {
        let words = match mark.stage {
            Stage::Thinks => t("{0} is thinking"),
            Stage::Done => t("{0} is done"),
            Stage::Failed => t("{0} could not answer"),
            Stage::Asks => t("{0} needs your answer"),
        };
        let mut label=words.replace("{0}",&mark.name);
        if mark.make.is_some(){label.push_str(" · Make");}
        label
    };
    s.island.bots.shown.iter().map(said).collect::<Vec<_>>().join(", ")
}

/// Lands, hops twice, and once more before it leaves.
static LANDS: [rune::Beat; 15] = [
    rune::Beat::new(0.0).scale(0.7),
    rune::Beat::new(0.12).scale(1.25),
    rune::Beat::new(0.24).scale(0.95),
    rune::Beat::new(0.34),
    rune::Beat::new(0.8),
    rune::Beat::new(0.95).translate(0.0, -4.0).rotate(-0.14),
    rune::Beat::new(1.1),
    rune::Beat::new(1.25).translate(0.0, -4.0).rotate(0.14),
    rune::Beat::new(1.4),
    rune::Beat::new(3.0),
    rune::Beat::new(3.15).translate(0.0, -4.0).rotate(-0.14),
    rune::Beat::new(3.3),
    rune::Beat::new(3.45).translate(0.0, -4.0).rotate(0.14),
    rune::Beat::new(3.6),
    rune::Beat::new(5.0),
];

static MARKED: [rune::Beat; 4] = [
    rune::Beat::new(0.0).opacity(0.0).scale(0.0),
    rune::Beat::new(0.24).opacity(0.0).scale(0.0),
    rune::Beat::new(0.42).scale(1.3),
    rune::Beat::new(0.56),
];

/// The bot's colour on this Notch's background.
fn tint(s: &App, mark: &Mark) -> mascot::Tint {
    let theme = s.island.shell.prefs.theme;
    let ground = super::notch_style::THEMES.get(theme).map_or("#000000", |theme| theme.2);
    mascot::Tint {
        color: mark.color,
        surface: rune::color::hex(ground).unwrap_or(rune::Color::BLACK),
    }
}

/// A bot with what it has to say beside it: done, failed or waiting for the user.
fn bot(s: &App, mark: &Mark, size: f32, k: &Kit) -> El {
    let still = s.island.reduced_motion.get();
    let key = |part: &str| format!("notch-bot-{part}-{}-{}", mark.bot, mark.since);
    if mark.stage == Stage::Thinks {
        return el()
            .key(format!("notch-bot-face-{}", mark.bot))
            .child(bot_avatar::face(mark.animal, Some(s.island.bots.thinking.frame()), size, still, Some(tint(s, mark)), k));
    }
    let dot = |tone: &str| el().size(7.0, 7.0).radius(3.5).fill(ui::rgb(tone));
    let sign = match mark.stage {
        Stage::Failed => dot(notch::RED),
        Stage::Asks => dot(notch::HOT),
        _ => el()
            .size(14.0, 14.0)
            .center()
            .radius(7.0)
            .fill(ui::rgb(notch::GREEN))
            .child(icon(&ui::CHECK, 11.0).color(rune::Color::BLACK)),
    };
    let exit_frame = s.island.bots.thinking.springs_active().then_some(s.island.bots.thinking.frame());
    let look = el().child(bot_avatar::face(mark.animal, exit_frame, size, still, Some(tint(s, mark)), k));
    let sign = el().size(14.0, 14.0).center().child(sign);
    let (look, sign) = match (still, mark.stage) {
        (true, _) => (look, sign),
        (_, Stage::Done) => (
            look.sequence(Sequence::new(&LANDS)).key(key("face")),
            sign.sequence(Sequence::new(&MARKED)).key(key("sign")),
        ),
        _ => (look, sign.sequence(Sequence::new(&MARKED)).key(key("sign"))),
    };
    row()
        .gap(5.0)
        .center_y()
        .child(el().key(format!("notch-bot-face-{}", mark.bot)).child(look))
        .child(sign)
}

/// Three dots that pulse in turn while thinking, or stay still under reduced motion (T01/T05).
fn dots(s: &App) -> El {
    let still = s.island.reduced_motion.get();
    let shades = s.island.bots.thinking.frame().dots;
    let dot = |at: usize| {
        let shade = if still { 0.55 } else { shades[at] };
        el().size(4.0, 4.0).radius(2.0).fill(ink(shade))
    };
    row().gap(3.0).center_y().a11y_hidden().children((0..3).map(dot))
}

/// Real status step caption shown below the pill while a bot is thinking (T01/T02).
pub(super) fn status_caption(s: &App) -> Option<&str> {
    let mark = s.island.bots.shown.iter().find(|mark| mark.stage == Stage::Thinks)?;
    bot_avatar::status_text(&mark.steps, s.island.bots.thinking.frame().status_index)
}

/// The bots in the pill, after the clock where the pill shows one.
pub(super) fn line(s: &App, k: &Kit) -> El {
    let shown = &s.island.bots.shown;
    let small = |words: String| text(words).font(face(12.0, 600.0)).color(ink(0.9));
    let faces = shown.iter().take(FACES).map(|mark| bot(s, mark, FACE, k));
    let rest = shown.len().saturating_sub(FACES);
    let mut line = row().key("notch-bots").gap(8.0).center();
    if s.island.shell.prefs.idle_text {
        let time = chrono::Local::now().format("%H:%M").to_string();
        line = line.child(text(time).font(face(14.0, 650.0)).color(rune::Color::WHITE));
    }
    line = line.child(row().gap(6.0).center_y().children(faces));
    if rest > 0 {
        line = line.child(small(format!("+{rest}")));
    }
    if shown.iter().any(|mark| mark.stage == Stage::Thinks) {
        line = line.children(word(s).map(|word| small(word.to_owned()))).child(dots(s));
    }
    line
}

/// One bot at the end of the focus clock, which keeps the pill while a session runs.
pub(super) fn beside_timer(s: &App, k: &Kit) -> Option<El> {
    s.island.bots.shown.first().filter(|_| timing(s)).map(|mark| bot(s, mark, 20.0, k).key("notch-bots"))
}

/// `notch botthinks`, `botdone`, `botfailed`, `botasks` and `botsmany` draw those states.
pub(crate) fn seed_demo(words: &[String]) {
    let mark = |bot, name: &str, animal, stage| Mark {
        bot,
        name: name.to_owned(),
        animal,
        stage,
        color: None,
        since: if stage == Stage::Done { mascot::clock() } else { 0 },
        seen: false,
        steps: if stage == Stage::Thinks { vec![t("Thinking").to_owned()] } else { Vec::new() },
        make:None,
    };
    let one = |stage| vec![mark(0, "Vestra", Animal::Fox, stage)];
    let thinks = |bot, animal| mark(bot, "Research", animal, Stage::Thinks);
    let found = words.iter().find_map(|word| match word.as_str() {
        "botthinks" => Some(one(Stage::Thinks)),
        "botdone" => Some(one(Stage::Done)),
        "botfailed" => Some(one(Stage::Failed)),
        "botasks" => Some(one(Stage::Asks)),
        "botsmany" => Some(vec![
            mark(1, "Research", Animal::Cat, Stage::Done),
            thinks(0, Animal::Fox),
            thinks(2, Animal::Bear),
        ]),
        _ => None,
    });
    if let (Some(found), Ok(mut marks)) = (found, MARKS.lock()) {
        *marks = found;
    }
}

#[cfg(test)]
#[path = "notch_bot_tests.rs"]
mod tests;

/// Shows `bot` in the pill as done, with the colour it has in this workspace.
#[cfg(test)]
pub(crate) fn show_for_test(s: &mut App, bot: i64) {
    let known = s.bot_ui.fleet.bots.iter().find(|known| known.id == bot);
    let mark = Mark {
        bot,
        name: known.map_or("Vestra", |known| known.name.as_str()).to_owned(),
        animal: known.map(|known| known.animal).unwrap_or_default(),
        color: known.and_then(|known| known.color),
        stage: Stage::Done,
        since: mascot::clock(),
        seen: false,
        steps: Vec::new(),
        make:None,
    };
    s.island.bots.shown = vec![mark.clone()];
    if let Ok(mut marks) = MARKS.lock() {
        *marks = vec![mark];
    }
}
