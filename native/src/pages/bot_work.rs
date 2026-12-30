//! What a bot is doing with the current request. Every step is something that happened in the
//! app or that the provider reported; nothing is estimated and no reasoning is shown.

use super::bot_turn::hand::{self, Help};
use super::parts::face;
use crate::App;
use crate::i18n::t;
use crate::ui;
use rune::{El, col, el, icon, row, text};
use rune_kit::Kit;
use std::sync::mpsc::{Receiver, Sender, channel};

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Files(Vec<String>),
    Sources(Vec<String>),
    /// The words that went to a search page.
    Searching(String),
    /// Words that were left out of a search, because they are the user's own.
    Kept(String),
    /// The sites whose pages are open.
    Reading(Vec<String>),
    /// A folder, a file or a page of the user's own.
    Looking(String),
    /// How far another bot is with the part it was given.
    Help(Box<Help>),
    Starting,
    Session,
    Waiting(String),
    Thinking,
    /// The terminal helper results are being combined by the coordinator.
    Combining,
    Writing,
    Answered,
    Stopped,
}

impl Step {
    /// What the line beside the face says while this is the latest step.
    pub(super) fn now(&self) -> String {
        match self {
            Step::Files(_) => t("Reading your files").into(),
            Step::Sources(_) => t("Looking through your notes and tasks").into(),
            Step::Searching(_) | Step::Kept(_) => t("Searching the web").into(),
            Step::Reading(_) => t("Reading pages").into(),
            Step::Looking(name) => t("Reading {0}").replace("{0}", name),
            Step::Help(help) => t("{0} is working on it").replace("{0}", &help.name),
            Step::Combining => t("Combining results").into(),
            Step::Writing | Step::Answered => t("Writing the answer").into(),
            _ => t("Thinking").into(),
        }
    }

    /// What was read or sent, for whoever opens the details. Steps of the AI itself have none.
    fn detail(&self) -> Option<(&'static str, String)> {
        match self {
            Step::Files(names) => Some((t("Your files"), names.join(", "))),
            Step::Sources(names) => Some((t("Your notes and tasks"), names.join(", "))),
            Step::Searching(words) => Some((t("Searched the web"), words.clone())),
            Step::Kept(words) => Some((t("Not sent, because it is yours"), words.clone())),
            Step::Reading(sites) => Some((t("Pages read"), sites.join(", "))),
            Step::Looking(name) => Some((t("Read for you"), name.clone())),
            _ => None,
        }
    }
}

pub struct Work {
    steps: Vec<Step>,
    inbox: Receiver<Step>,
    /// Where the answer landed, once it is there.
    turn: Option<usize>,
    /// The other bots that work on a part, each as far as it is.
    helped: Vec<Help>,
}

impl Work {
    pub fn start(known: impl IntoIterator<Item = Step>) -> (Self, Sender<Step>) {
        let (report, inbox) = channel();
        let steps = known.into_iter().collect();
        (Work { steps, inbox, turn: None, helped: Vec::new() }, report)
    }

    /// Takes in what was reported. True when there is something new to show.
    pub fn refresh(&mut self) -> bool {
        if self.turn.is_some() {
            return false;
        }
        let mut changed = false;
        for step in self.inbox.try_iter() {
            if let Step::Help(help) = step {
                changed |= hand::seen(&mut self.helped, *help);
                continue;
            }
            // Keep the truthful synthesis stage while the final provider reports its generic
            // thinking/writing phases. No helper is still running at this point.
            if self.steps.last() == Some(&Step::Combining) && matches!(step, Step::Starting | Step::Session | Step::Waiting(_) | Step::Thinking | Step::Writing) {
                continue;
            }
            // Agents repeat a state for every piece of text. After another search or file the
            // same states count again.
            let since = self.steps.iter().rposition(|held| held.detail().is_some()).unwrap_or(0);
            if !self.steps[since..].contains(&step) {
                self.steps.push(step);
                changed = true;
            }
        }
        changed
    }

    pub fn finish(&mut self, turn: usize) {
        self.close(turn, Step::Answered);
    }

    pub fn stop(&mut self, turn: usize) {
        self.close(turn, Step::Stopped);
        self.inbox = channel().1;
    }

    fn close(&mut self, turn: usize, last: Step) {
        if self.turn.is_some() {
            return;
        }
        self.refresh();
        self.steps.push(last);
        self.turn = Some(turn);
    }

    /// The provider has the request, so it may finish and count it even after Stop.
    pub fn with_model(&mut self) -> bool {
        self.refresh();
        let asked = |step: &Step| matches!(step, Step::Waiting(_) | Step::Thinking | Step::Combining | Step::Writing);
        self.steps.iter().any(asked)
    }

    /// Real steps that occurred so far, deduplicated in order, for the Notch thinking caption.
    pub(super) fn status_steps(&self) -> Vec<String> {
        let mut out = Vec::new();
        for step in &self.steps {
            let label = step.now();
            if out.last().is_none_or(|prev: &String| prev != &label) {
                out.push(label);
            }
        }
        out
    }

    /// Whether this bot works on a part of the answer now.
    pub(super) fn helps(&self, bot: i64) -> bool {
        self.helped.iter().any(|help| help.bot == bot && help.works())
    }

    #[cfg(test)]
    pub(super) fn names(&self) -> Vec<&str> {
        self.helped.iter().map(|help| help.name.as_str()).collect()
    }

    /// The words of the user's own that no search for this answer took along.
    pub(super) fn kept(&self, turn: usize) -> Option<&str> {
        let mine = self.turn == Some(turn);
        self.steps.iter().rev().filter(|_| mine).find_map(|step| match step {
            Step::Kept(words) => Some(words.as_str()),
            _ => None,
        })
    }

    /// What was read or sent for the answer at this turn.
    pub(super) fn details(&self, turn: usize) -> Vec<(&'static str, String)> {
        let mine = self.turn == Some(turn);
        self.steps.iter().filter(|_| mine).filter_map(Step::detail).collect()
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

/// Three dots that light up one after the other for as long as the bot works.
fn dots(s: &App, k: &Kit) -> El {
    let dot = |at: usize| {
        let ink = match s.bot_ui.beat {
            Some(lit) if lit == at => 0.9,
            Some(_) => 0.25,
            None => 0.55,
        };
        el().size(4.0, 4.0).radius(2.0).fill(k.c.text_base.alpha(ink))
    };
    row().h(20.0).gap(3.0).center_y().a11y_hidden().children((0..3).map(dot))
}

/// What is going on, with the moving dots behind it.
pub(super) fn going(s: &App, words: &str, k: &Kit) -> El {
    row()
        .h(26.0)
        .gap(8.0)
        .center_y()
        .child(text(words.to_owned()).font(face(13.0, 500.0).lh(20.0)).color(k.c.text_muted).truncate())
        .child(dots(s, k))
}

/// One thing that was read or sent: its name, with the words or sites under it.
pub(super) fn detail((name, words): (&'static str, String), k: &Kit) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(el().h(17.0).center_y().child(icon(&ui::CHECK, 12.0).color(k.c.text_faint)))
        .child(
            text(format!("{name} · {words}"))
                .font(face(12.0, 400.0).lh(17.0))
                .color(k.c.text_muted)
                .wrap()
                .grow(1.0)
                .w(0.0),
        )
}

/// The bot at work, in one quiet line. A press shows what it read so far.
pub(super) fn live(s: &App, k: &Kit) -> El {
    let work = s.chat.work.as_ref().filter(|_| s.chat.local_search.is_none());
    let helped = work.map(|work| work.helped.as_slice()).unwrap_or_default();
    let words = match work.and_then(|work| work.steps.last()) {
        _ if s.chat.local_search.is_some() => t("Searching your notes and files").to_owned(),
        _ if helped.iter().any(Help::works) => hand::waiting(helped),
        Some(step) => step.now(),
        None => t("Thinking").to_owned(),
    };
    let read: Vec<_> = work.map(|work| work.steps.iter().filter_map(Step::detail).collect()).unwrap_or_default();
    // What goes to a search page stands in sight while it runs. A press folds it.
    let sent = work.is_some_and(|work| work.steps.iter().any(|step| matches!(step, Step::Searching(_))));
    let open = s.bot_ui.process != sent && !read.is_empty();
    let mut line = going(s, &words, k);
    if !read.is_empty() {
        let mark = if open { &ui::CHEVRON_UP } else { &ui::CHEVRON_DOWN };
        line = line
            .key("bot-process")
            .px(8.0)
            .ml(-8.0)
            .radius(7.0)
            .hover_fill(k.c.hover)
            .role("button")
            .label(words)
            .expanded(open)
            .focusable(true)
            .press_on_return()
            .on_press(|s: &mut App| s.bot_ui.process = !s.bot_ui.process)
            .child(icon(mark, 12.0).color(k.c.text_faint));
    }
    row()
        .key("bot-working")
        .w_full()
        .gap(12.0)
        .busy(true)
        .child(super::bot_view::moving_face(s, 26.0, true, k))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(6.0)
                .child(row().w_full().child(line))
                .children((!helped.is_empty()).then(|| hand::rows(s, helped, k)))
                .children(open.then(|| {
                    let rows = read.into_iter().map(|each| detail(each, k));
                    col().key("bot-process-steps").w_full().gap(4.0).children(rows)
                })),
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
        assert_eq!(
            work.steps,
            [
                Step::Files(vec!["bank.csv".into()]),
                Step::Waiting("one".into()),
                Step::Thinking,
                Step::Writing
            ]
        );
        assert!(work.steps.iter().all(|step| !step.now().contains("private")));
        assert!(work.with_model());
        work.finish(1);
        report.send(Step::Session).unwrap();
        assert!(!work.refresh());
        assert_eq!(work.steps.len(), 5);
        assert_eq!(work.steps[4], Step::Answered);
    }

    #[test]
    fn details_name_what_was_read_and_nothing_about_the_model() {
        let (mut work, report) = Work::start([]);
        for step in [
            Step::Waiting("one".into()),
            Step::Searching("harga kopi".into()),
            Step::Reading(vec!["a.example".into(), "b.example".into()]),
            Step::Waiting("one".into()),
            Step::Writing,
        ] {
            report.send(step).unwrap();
        }
        work.refresh();
        // The model was asked again after the pages, so that state counts twice.
        assert_eq!(work.steps.len(), 5);
        assert!(work.details(1).is_empty(), "nothing before the answer is there");
        work.finish(1);
        let named: Vec<_> = work.details(1).into_iter().map(|(_, words)| words).collect();
        assert_eq!(named, ["harga kopi", "a.example, b.example"]);
        assert!(work.details(3).is_empty());
    }
}
