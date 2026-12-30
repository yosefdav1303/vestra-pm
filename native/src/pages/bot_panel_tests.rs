//! The panel, the switch and the dialog as they run: clicks and keys through the window, with
//! the routines in a real workspace.

use super::*;
use crate::Page;
use crate::bots::history;
use crate::bots::routine::{Ask, When};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

struct Window {
    rt: Runtime<App>,
    root: tempfile::TempDir,
}

const LONG: &str = "Look for IT Treasury jobs in Indonesia for Business Analyst and QA.\n\nCompare them with the last list. Check each one on the company's own site, join the same advertisement and name the source. Mark pages that did not open, so they are checked again.\n\nWrite here only when there is a new job, a confirmed closing or an important change. Leave out transport and cash handling. Put OPICS, Murex and Calypso first, then everything else that fits.";

fn job(bot: i64, what: &str, name: Option<&str>) -> Job {
    let now = chrono::Local::now();
    let ask = Ask { what: what.into(), web: Some("IT Treasury".into()), ..Ask::default() };
    let mut job = Job::asking(bot, ask, When::Days(0b0011111, 8 * 60 + 45), now).unwrap();
    job.name = name.map(str::to_owned);
    job.approve(now);
    job
}

impl Window {
    fn open(size: (f32, f32)) -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        change(&mut app, |f, db| {
            vestra_core::write_setting(db, "native.onboarded", "1")?;
            vestra_core::write_setting(db, SETTING, "open")?;
            let bot = f.add(db, "Research Analyst".into(), "Watches jobs in banking.".into())?;
            f.save_job(db, &job(bot, LONG, Some("Morning scan")))?;
            f.save_job(db, &job(0, "Tell me about birds", None))
        })
        .unwrap();
        app.bot_ui.panel = State::read(&app.store);
        app.page = Page::Assistant;
        Self::show(app, root, size)
    }

    fn show(app: App, root: tempfile::TempDir, size: (f32, f32)) -> Self {
        let mut window = Self { rt: Runtime::new(app, crate::view, size, Env::new(true, 1.0)), root };
        window.settle();
        window
    }

    /// The same workspace after Vestra was closed and opened again.
    fn again(self, size: (f32, f32)) -> Self {
        let Self { rt, root } = self;
        drop(rt);
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        app.page = Page::Assistant;
        Self::show(app, root, size)
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn click(&mut self, key: &str) {
        assert!(self.has(key), "no {key}");
        self.rt.click(key);
        self.settle();
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    fn press(&mut self, key: Key) {
        self.rt.key(KeyEvent { key, mods: Mods::default() });
        self.settle();
    }

    fn escape(&mut self) {
        self.press(Key::Escape);
    }

    /// Goes through the page with Tab, as someone without a mouse does.
    fn walk_to(&mut self, key: &str) {
        for _ in 0..80 {
            if self.rt.presented_focus_key() == Some(key) {
                return;
            }
            self.rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
            self.rt.frame(1.0 / 60.0);
        }
        panic!("Tab never reached {key}");
    }

    fn app(&mut self) -> &mut App {
        &mut self.rt.state
    }

    fn job(&self, name: &str) -> &Job {
        self.rt.state.bot_ui.fleet.jobs.iter().find(|job| job.short() == name).unwrap()
    }
}

const WIDE_WINDOW: (f32, f32) = (1440., 900.);

#[test]
fn the_list_follows_the_open_bot() {
    let mut window = Window::open(WIDE_WINDOW);
    let (scan, birds) = (window.job("Morning scan").id, window.job("Tell me about birds").id);
    // Vestra lists the routines of every bot, any other bot only its own.
    assert!(window.has(&format!("panel-routine-{birds}")) && window.has(&format!("panel-routine-{scan}")));
    window.click("bot-1");
    assert!(window.has(&format!("panel-routine-{scan}")) && !window.has(&format!("panel-routine-{birds}")));
}

#[test]
fn closing_the_panel_gives_the_chat_its_width_and_keeps_the_draft() {
    let mut window = Window::open(WIDE_WINDOW);
    window.app().chat.prompt = rune::TextEdit::new("Half a sent");
    window.settle();
    let narrow = window.rt.presented("chat-input").unwrap().0[2];
    window.click("bot-panel-toggle");
    assert!(!window.has("bot-panel"));
    let wide = window.rt.presented("chat-input").unwrap().0[2];
    assert!(wide >= narrow, "{wide} {narrow}");
    assert_eq!(window.rt.state.chat.prompt.text, "Half a sent");
    // The choice is there after a restart, and the panel comes back when asked for.
    let mut window = window.again(WIDE_WINDOW);
    assert!(!window.has("bot-panel"));
    window.click("bot-panel-toggle");
    assert!(window.has("bot-panel"));
    let window = window.again(WIDE_WINDOW);
    assert!(window.has("bot-panel"));
}

#[test]
fn over_a_narrow_chat_it_opens_on_demand_and_escape_closes_it() {
    let mut window = Window::open((900., 760.));
    assert!(!window.has("bot-panel"));
    window.click("bot-panel-toggle");
    assert!(window.has("bot-panel"));
    window.escape();
    assert!(!window.has("bot-panel"));
    let window = window.again(WIDE_WINDOW);
    assert!(window.has("bot-panel"), "a narrow window decides nothing for a wide one");
}

#[test]
fn the_switch_pauses_for_good_and_opens_nothing() {
    let mut window = Window::open(WIDE_WINDOW);
    window.click("bot-1");
    let id = window.job("Morning scan").id;
    window.click(&format!("panel-switch-{id}"));
    assert!(!window.job("Morning scan").enabled);
    assert!(!window.has("routine-switch"), "the switch must not open the dialog");
    let mut window = window.again(WIDE_WINDOW);
    assert!(!window.job("Morning scan").enabled);
    window.click("bot-1");
    window.click(&format!("panel-switch-{id}"));
    assert!(window.job("Morning scan").enabled);
    assert_eq!(window.rt.state.bot_ui.fleet.jobs.len(), 2);
}

#[test]
fn a_press_on_the_name_opens_the_routine_and_escape_goes_back_to_it() {
    let mut window = Window::open(WIDE_WINDOW);
    window.click("bot-1");
    let row = format!("panel-routine-{}", window.job("Morning scan").id);
    window.walk_to(&row);
    window.press(Key::Enter);
    for key in ["routine-switch", "routine-words", "routine-more", "routine-history", "routine-delete", "routine-run", "routine-edit"] {
        assert!(window.has(key), "{key}");
    }
    let folded = window.rt.presented("routine-words").unwrap().0[3];
    window.click("routine-more");
    assert!(window.rt.presented("routine-words").unwrap().0[3] > folded);
    window.escape();
    assert!(!window.has("routine-words"));
    assert_eq!(window.rt.presented_focus_key(), Some(&*row));
}

#[test]
fn deleting_asks_first() {
    let mut window = Window::open(WIDE_WINDOW);
    window.click("bot-1");
    let row = format!("panel-routine-{}", window.job("Morning scan").id);
    window.click(&row);
    window.click("routine-delete");
    assert_eq!(window.rt.state.bot_ui.fleet.jobs.len(), 2);
    window.click("routine-delete-cancel");
    assert_eq!(window.rt.state.bot_ui.fleet.jobs.len(), 2);
    window.click("routine-delete");
    window.click("routine-delete-confirm");
    assert_eq!(window.rt.state.bot_ui.fleet.jobs.len(), 1);
    assert!(!window.has(&row) && !window.has("routine-delete-confirm"));
}

#[test]
fn a_run_without_a_report_is_in_the_history_and_one_with_a_report_opens_it() {
    let mut window = Window::open(WIDE_WINDOW);
    let bot = 1;
    let id = window.job("Morning scan").id;
    change(window.app(), |_, db| {
        db.execute_batch(&format!(
            "INSERT INTO bot_runs(id,bot,title,body,at,job,sources,status,mark,extra) VALUES(9,{bot},'Morning scan · today','Two new jobs',5000,{id},'[]','pending',1,'\"Answer\"');
             INSERT INTO bot_executions(id,job,bot,at,came,run,calls,tokens) VALUES(1,{id},{bot},5000,'sent',9,1,NULL),(2,{id},{bot},9000,'quiet',NULL,0,0);"
        ))
        .map_err(|e| e.to_string())
    })
    .unwrap();
    change(window.app(), |f, db| f.enable_job(db, id, true)).unwrap();
    window.click("bot-1");
    window.click("panel-run-2");
    assert!(window.has("run-1") && window.has("routine-back"), "a quiet run leads to the history");
    window.click("run-1");
    assert!(!window.has("routine-back"));
    assert_eq!(window.rt.state.chat.thread.last().unwrap().1, "Two new jobs");
    assert!(!window.rt.state.bot_ui.fleet.runs[0].unread());
    let db = window.rt.state.store.reader().unwrap();
    let costs: Vec<_> = history::of(db, id, 9).iter().map(detail::cost).collect();
    assert_eq!(costs, ["0 AI calls", "1 AI call · Tokens unknown"]);
}

#[test]
fn a_change_is_written_in_words_and_shown_before_it_is_saved() {
    let mut window = Window::open(WIDE_WINDOW);
    let id = window.job("Morning scan").id;
    change(window.app(), |f, db| f.enable_job(db, id, true)).unwrap();
    window.click("bot-1");
    window.click(&format!("panel-routine-{id}"));
    window.click("routine-edit");
    let words = |window: &mut Window, words: &str| {
        let state = window.app().bot_ui.panel.detail.as_mut().unwrap();
        detail::write(state, words);
        window.rt.invalidate();
        window.settle();
    };
    words(&mut window, "at 9, add Summit");
    window.click("routine-wish-look");
    assert_eq!(window.job("Morning scan").ask().unwrap().web.as_deref(), Some("IT Treasury"));
    assert!(window.has("routine-shares-more"), "a new search is new sharing");
    // Other words need another look before anything can be saved.
    words(&mut window, "at 9");
    assert!(!window.has("routine-wish-save"));
    window.click("routine-wish-look");
    assert!(!window.has("routine-shares-more"));
    window.click("routine-wish-save");
    let saved = window.job("Morning scan");
    assert_eq!((saved.id, saved.when(), saved.enabled), (id, Some(When::Days(0b0011111, 540)), true));
    assert!(window.has("routine-edit") && !window.has("routine-wish"));
    // The complete form is still one press away.
    window.click("routine-edit");
    window.click("routine-form-open");
    assert!(window.has("routine-form"));
}

/// Nothing but the name stands above the chat until the user presses it.
#[test]
fn the_card_is_closed_until_the_name_is_pressed() {
    let mut window = Window::open(WIDE_WINDOW);
    window.click("bot-panel-close");
    for gone in ["bot-panel", "chat-model", "bot-work", "chat-history", "bot-profile"] {
        assert!(!window.has(gone), "{gone}");
    }
    window.click("bot-panel-toggle");
    assert!(window.has("panel-settings"));
    // From a page over the chat the name leads back to the chat with the card.
    window.click("bot-settings");
    window.click("bot-panel-toggle");
    assert!(window.has("bot-panel") && window.has("chat-input"));
}

/// Vestra stands on top of the list in a row of its own, larger than the others.
#[test]
fn vestra_has_a_row_of_its_own() {
    let window = Window::open(WIDE_WINDOW);
    let rect = |key: &str| window.rt.presented(key).unwrap_or_else(|| panic!("{key}")).0;
    let (first, line, next) = (rect("bot-0"), rect("bot-line"), rect("bot-1"));
    assert!(first[1] + first[3] <= line[1] && line[1] + line[3] <= next[1]);
    assert!(first[3] > next[3] && rect("bot-face-0")[2] > rect("bot-face-1")[2]);
}

#[test]
fn a_search_goes_to_a_message_however_old_it_is() {
    let mut window = Window::open(WIDE_WINDOW);
    let turns = (0..200).map(|n| (n % 2 == 0, format!("pesan nomor {n}")));
    window.app().chat.thread = turns.collect();
    window.app().chat.thread[21].1 = "Harga **beras** medium Rp13.500".into();
    window.rt.invalidate();
    window.settle();
    assert!(window.has("chat-older") && !window.has("chat-turn-21"), "only the latest messages are drawn");
    window.app().bot_ui.find = rune::TextEdit::new("harga beras");
    window.rt.invalidate();
    window.settle();
    window.click("panel-found-21");
    window.rt.update(|s, tx| {
        crate::pages::poll_chat(s, tx);
    });
    window.settle();
    assert!(window.has("chat-turn-21"));
    let y = window.rt.presented("chat-turn-21").unwrap().0[1];
    assert!((44.0..900.0).contains(&y), "{y}");
}

#[test]
fn sharing_work_is_set_in_the_card_of_vestra_alone() {
    let mut window = Window::open(WIDE_WINDOW);
    assert_eq!(hand::mode(window.app()), Mode::Ask);
    window.click("panel-share-auto");
    assert_eq!(hand::mode(window.app()), Mode::Auto);
    let mut window = window.again(WIDE_WINDOW);
    assert_eq!(hand::mode(window.app()), Mode::Auto);
    window.click("panel-share-off");
    let mut window = window.again(WIDE_WINDOW);
    assert_eq!(hand::mode(window.app()), Mode::Off);
    window.click("bot-1");
    assert!(!window.has("panel-share-ask"));
}

#[test]
fn an_archived_chat_is_one_press_away() {
    let mut window = Window::open(WIDE_WINDOW);
    window.app().chat.thread = vec![(true, "baru".into()), (false, "Oke.".into())];
    crate::pages::assistant::save_chats(window.app());
    window.app().chat.archived = vec![serde_json::json!({"id":0,"title":"Resep","turns":[[true,"resep soto"],[false,"Kunyit."]]})];
    window.rt.invalidate();
    window.settle();
    window.click("panel-restore-0");
    assert_eq!(window.rt.state.chat.thread.len(), 4);
    assert!(!window.has("panel-restore-0") && window.has("chat-mine-0"));
}
