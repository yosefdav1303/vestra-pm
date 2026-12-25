//! What a bot is doing with the current request. Every line is something that happened in
//! the app or that the provider reported; nothing is estimated and no reasoning is shown.

use super::parts::{Look, btn, face};
use crate::App;
use crate::i18n::t;
use crate::ui;
use rune::{El, col, el, icon, row, spacer, text};
use rune_kit::Kit;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Files(Vec<String>),
    Sources(Vec<String>),
    /// Its name, its version and why it was chosen.
    Skill(String, i64, String),
    /// The words that went to a search page.
    Searching(String),
    /// The sites whose pages are open.
    Reading(Vec<String>),
    Starting,
    Session,
    Waiting(String),
    Thinking,
    Writing,
    Answered,
    Stopped,
}

impl Step {
    fn words(&self) -> String {
        match self {
            Step::Files(_) => t("Attached files added").into(),
            Step::Sources(_) => t("Read from your workspace").into(),
            Step::Skill(name, version, _) => {
                format!("{} {name} · {} {version}", t("Using skill:"), t("version"))
            }
            Step::Searching(_) => t("Searching the web").into(),
            Step::Reading(_) => t("Reading pages").into(),
            Step::Starting => t("Starting the AI agent").into(),
            Step::Session => t("Opening a session").into(),
            Step::Waiting(model) if model.is_empty() => t("Waiting for the model").into(),
            Step::Waiting(model) => t("Waiting for {0}").replace("{0}", model),
            Step::Thinking => t("The model is thinking").into(),
            Step::Writing => t("Writing the answer").into(),
            Step::Answered => t("Answer received").into(),
            Step::Stopped => t("Stopped").into(),
        }
    }

    fn items(&self) -> &[String] {
        match self {
            Step::Files(names) | Step::Sources(names) | Step::Reading(names) => names,
            Step::Skill(_, _, words) | Step::Searching(words) => std::slice::from_ref(words),
            _ => &[],
        }
    }
}

pub struct Work {
    started: Instant,
    steps: Vec<(Duration, Step)>,
    inbox: Receiver<Step>,
    took: Option<Duration>,
    /// Where the answer landed, so the record sits under it.
    turn: Option<usize>,
    shown: u64,
}

impl Work {
    /// The answer text has started to arrive.
    pub(super) fn writing(&self) -> bool {
        self.steps.iter().any(|(_, step)| matches!(step, Step::Writing))
    }

    pub fn start(known: impl IntoIterator<Item = Step>) -> (Self, Sender<Step>) {
        let (report, inbox) = channel();
        let steps = known.into_iter().map(|step| (Duration::ZERO, step)).collect();
        let work = Work {
            started: Instant::now(),
            steps,
            inbox,
            took: None,
            turn: None,
            shown: 0,
        };
        (work, report)
    }

    /// Takes in what was reported. True when the display changed, which is at most once a
    /// second while nothing else happens.
    pub fn refresh(&mut self) -> bool {
        if self.took.is_some() {
            return false;
        }
        let now = self.started.elapsed();
        let mut changed = false;
        for step in self.inbox.try_iter() {
            // Agents repeat a state for every piece of text. After another search the same
            // states count again.
            let searched = |(_, held): &(Duration, Step)| matches!(held, Step::Reading(_));
            let since = self.steps.iter().rposition(searched).unwrap_or(0);
            if !self.steps[since..].iter().any(|(_, held)| *held == step) {
                self.steps.push((now, step));
                changed = true;
            }
        }
        let second = now.as_secs();
        changed |= std::mem::replace(&mut self.shown, second) != second;
        changed
    }

    pub fn finish(&mut self, turn: usize) {
        if self.took.is_some() {
            return;
        }
        self.close(turn, Step::Answered);
    }

    pub fn stop(&mut self, turn: usize) {
        if self.took.is_some() {
            return;
        }
        self.close(turn, Step::Stopped);
    }

    /// The provider has the request, so it may finish and count it even after Stop.
    pub fn with_model(&mut self) -> bool {
        self.refresh();
        let asked = |step: &Step| matches!(step, Step::Waiting(_) | Step::Thinking | Step::Writing);
        self.steps.iter().any(|(_, step)| asked(step))
    }

    pub fn stopped(&self) -> bool {
        matches!(self.steps.last(), Some((_, Step::Stopped)))
    }

    fn close(&mut self, turn: usize, last: Step) {
        self.refresh();
        let took = self.started.elapsed();
        self.steps.push((took, last));
        (self.took, self.turn) = (Some(took), Some(turn));
    }
}

/// The step an agent's report stands for.
pub fn reported(kind: &str, words: &str, model: &str) -> Option<Step> {
    match (kind, words) {
        ("phase", "booting") => Some(Step::Starting),
        ("phase", "session") => Some(Step::Session),
        ("phase", "prompting") => Some(Step::Waiting(model.to_owned())),
        ("thought", _) => Some(Step::Thinking),
        ("text", _) => Some(Step::Writing),
        _ => None,
    }
}

fn time(took: Duration) -> String {
    format!("{}:{:02}", took.as_secs() / 60, took.as_secs() % 60)
}

/// How long an answer took, in words.
fn lasted(took: Duration) -> String {
    match took.as_secs() {
        0 | 1 => t("1 second").to_owned(),
        seconds @ 2..60 => t("{0} seconds").replace("{0}", &seconds.to_string()),
        _ => time(took),
    }
}

fn toggle(open: bool, flip: fn(&mut App), k: &Kit) -> El {
    btn(
        Some(if open {
            &ui::CHEVRON_UP
        } else {
            &ui::CHEVRON_DOWN
        }),
        t(if open {
            "Hide process"
        } else {
            "View process"
        }),
        Look::Ghost,
        true,
        k,
    )
    .key("bot-process")
    .on_press(flip)
}

fn steps(work: &Work, k: &Kit) -> El {
    let mut list = col()
        .key("bot-process-steps")
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .radius(12.0)
        .fill(crate::ui::sunk(k));
    let last = work.steps.len().saturating_sub(1);
    for (index, (at, step)) in work.steps.iter().enumerate() {
        let current = index == last && work.took.is_none();
        let mut words = col().grow(1.0).w(0.0).gap(3.0).child(
            text(step.words())
                .font(face(13.0, if current { 650.0 } else { 500.0 }).lh(18.0))
                .color(k.c.text_base)
                .wrap(),
        );
        if !step.items().is_empty() {
            words = words.child(
                text(step.items().join(", "))
                    .font(face(12.0, 400.0).lh(17.0))
                    .color(k.c.text_weak)
                    .wrap(),
            );
        }
        list = list.child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    text(time(*at))
                        .font(face(12.0, 400.0).lh(18.0))
                        .color(k.c.text_muted)
                        .w(34.0),
                )
                .child(el().size(16.0, 18.0).center().child(if current {
                    el().size(7.0, 7.0).radius(4.0).fill(k.c.text_base)
                } else {
                    el().child(icon(&ui::CHECK, 13.0).color(k.c.text_weak))
                }))
                .child(words),
        );
    }
    list
}

/// The bot at work: its face, the current step, how long it has taken and Stop.
pub(super) fn live(s: &App, k: &Kit) -> El {
    let words = match &s.chat.work {
        _ if s.chat.local_search.is_some() => t("Searching Files…").to_owned(),
        Some(work) => work
            .steps
            .last()
            .map_or_else(|| t("Preparing request…").to_owned(), |(_, step)| step.words()),
        None => t("Preparing request…").to_owned(),
    };
    let work = s
        .chat
        .work
        .as_ref()
        .filter(|_| s.chat.local_search.is_none());
    let mut head = row()
        .key("bot-working")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            el().offset(super::mascot::sway(s), 0.0)
                .child(super::bot_view::moving_face(s, 38.0, true, k)),
        )
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(2.0)
                .child(
                    text(words)
                        .font(face(14.0, 650.0).lh(20.0))
                        .color(k.c.text_base)
                        .truncate(),
                )
                .children(work.map(|work| {
                    let mut words = time(work.started.elapsed());
                    // The words that left and the sites being read, without opening the steps.
                    if let Some((_, step @ (Step::Searching(_) | Step::Reading(_)))) = work.steps.last() {
                        words = format!("{words} · {}", step.items().join(", "));
                    }
                    text(words)
                        .font(face(12.0, 400.0))
                        .color(k.c.text_muted)
                        .truncate()
                })),
        );
    if work.is_some() {
        head = head.child(toggle(
            s.bot_ui.process,
            |s| s.bot_ui.process = !s.bot_ui.process,
            k,
        ));
    }
    head = head.child(
        btn(None, t("Stop"), Look::Outline, true, k)
            .key("bot-stop")
            .on_press(super::assistant::stop),
    );
    col()
        .w_full()
        .gap(12.0)
        .child(head)
        .children(work.filter(|_| s.bot_ui.process).map(|work| steps(work, k)))
}

/// The record of the latest answer, above that answer.
pub(super) fn record(s: &App, turn: usize, pages: usize, k: &Kit) -> Option<El> {
    let work = s.chat.work.as_ref().filter(|w| w.turn == Some(turn))?;
    let ended = if work.stopped() { t("Stopped after {0}") } else { t("Finished in {0}") };
    let mut words = ended.replace("{0}", &lasted(work.took?));
    let sources = pages + s.chat.used.len();
    if sources > 0 {
        words.push_str(&format!(" · {}", t("Sources: {0}").replace("{0}", &sources.to_string())));
    }
    Some(
        col()
            .w_full()
            .gap(8.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text(words)
                            .font(face(12.0, 400.0))
                            .color(k.c.text_muted),
                    )
                    .child(toggle(s.bot_ui.record, |s| s.bot_ui.record = !s.bot_ui.record, k))
                    .child(spacer()),
            )
            .children(s.bot_ui.record.then(|| steps(work, k))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_reported_steps_appear_and_each_appears_once() {
        let (mut work, report) = Work::start([Step::Files(vec!["bank.csv".into()])]);
        for (kind, words) in [
            ("phase", "prompting"),
            ("thought", "private reasoning"),
            ("thought", "more"),
            ("text", "Hel"),
            ("text", "lo"),
            ("other", ""),
        ] {
            if let Some(step) = reported(kind, words, "one") {
                report.send(step).unwrap();
            }
        }
        assert!(work.refresh());
        let held: Vec<_> = work.steps.iter().map(|(_, step)| step.clone()).collect();
        assert_eq!(
            held,
            [
                Step::Files(vec!["bank.csv".into()]),
                Step::Waiting("one".into()),
                Step::Thinking,
                Step::Writing
            ]
        );
        assert!(held.iter().all(|step| !step.words().contains("private")));
        work.finish(1);
        report.send(Step::Session).unwrap();
        assert!(!work.refresh());
        assert_eq!(work.steps.len(), 5);
        assert_eq!(work.steps[4].1, Step::Answered);
    }
}
