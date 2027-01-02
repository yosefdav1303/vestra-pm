use super::bot_documents;
use super::parts::{Look, btn, face, square_chip, tool};
use crate::bots::{Bot, Fleet, Run};
use crate::i18n::t;
use crate::{App, Page, ui};
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, Kit, TextArea, TextInput};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Default, PartialEq, Clone, Copy)]
enum Mode {
    #[default]
    Chat,
    Work,
    Tasks,
    Make,
    Add,
    Profile,
    Settings,
    Group,
}

pub struct BotUi {
    pub(super) make:super::bot_make::State,
    pub(super) m2_tasks:super::bot_tasks::State,
    pub(super) group: super::bot_group::State,
    pub(super) connectors: super::bot_connectors::State,
    pub(super) skill_review: super::skill_review::State,
    pub(super) active_retest: super::skill_active_retest::State,
    pub fleet: Fleet,
    pub active: i64,
    pub parked: HashMap<i64, super::assistant::Chat>,
    /// What bots did for Vestra, on its way to their own chats.
    pub(super) mail: Vec<super::bot_turn::hand::Help>,
    pub tools: bool,
    /// The search behind the + of the composer.
    pub(super) plus: super::assistant_plus::Plus,
    previous: Option<Page>,
    mode: Mode,
    pub(super) name: TextEdit,
    pub(super) instructions: TextEdit,
    project: Option<i64>,
    projects_open: bool,
    from_prompt: bool,
    pub(super) menu: bool,
    /// The conversations panel of older versions, and what the open chat is searched for.
    history: bool,
    pub(super) find: TextEdit,
    /// The bot list's search field, when it is open.
    search: Option<TextEdit>,
    pub(super) look: (crate::bots::Animal, crate::bots::Motion),
    /// The colour picked in the open form, saved with Save or Create.
    pub(super) color: super::bot_color::Pick,
    /// The colour the open profile was saved with.
    pub(super) saved_color: super::bot_color::Pick,
    /// The way of working that is open in the profile.
    pub(super) learn: super::bot_learn::Panel,
    pub(super) profile_advanced: bool,
    pub(super) pose: super::mascot::Pose,
    /// The lit dot beside a working face.
    pub(super) beat: Option<usize>,
    /// What the bot reads is shown while it works.
    pub(super) process: bool,
    /// The answer whose sources are open, and the one that lists everything it did.
    pub(super) details: Option<usize>,
    /// The pointer rests on the switcher at the top left, which then says what its number counts.
    pub(super) tip: bool,
    pub(super) unfolded: Option<usize>,
    /// The answer that shows which bots helped with it.
    pub(super) helped: Option<usize>,
    /// The bot under the right-click menu and where it was pressed, and the one about to be deleted.
    row_menu: Option<(i64, f32, f32)>,
    /// The text of the chat message under the right-click Copy menu, taken when it opened,
    /// and where it was pressed.
    pub(super) msg_menu: Option<(String, f32, f32)>,
    deleting: Option<i64>,
    expanded: Option<i64>,
    /// The report that is shown beside the chat, because it cannot join the conversation now.
    peek: Option<i64>,
    /// My work lists every report instead of the latest ones.
    all_reports: bool,
    /// The report whose pages are listed.
    pages: Option<i64>,
    removing: Option<i64>,
    pub(super) error: Option<String>,
    pub(super) routine_notice: Option<super::bot_routine::RunningNotice>,
    pub(super) checked: Option<Instant>,
    pub(super) remind: super::bot_remind::State,
    pub(super) form: Option<super::bot_form::Form>,
    /// The panel beside the chat, with the routine that is open over it.
    pub(super) panel: super::bot_panel::State,
    /// When the routines were last looked at.
    pub(super) asked: Option<Instant>,
    /// Another app has the keyboard, so the user may not see the bot page.
    pub away: bool,
}

impl Default for BotUi {
    fn default() -> Self {
        BotUi {
            make:Default::default(),
            m2_tasks:Default::default(),
            group: Default::default(),
            connectors: Default::default(),
            skill_review: Default::default(),
            active_retest: Default::default(),
            fleet: Fleet::default(),
            active: 0,
            parked: HashMap::new(),
            mail: Vec::new(),
            tools: false,
            plus: Default::default(),
            previous: None,
            mode: Mode::Chat,
            name: TextEdit::new(""),
            instructions: TextEdit::new(""),
            project: None,
            projects_open: false,
            from_prompt: false,
            menu: false,
            history: false,
            find: TextEdit::new(""),
            search: None,
            look: (crate::bots::Animal::Fox, crate::bots::Motion::Blink),
            color: Default::default(),
            saved_color: Default::default(),
            learn: Default::default(),
            profile_advanced: false,
            pose: Default::default(),
            beat: None,
            process: false,
            details: None,
            tip: false,
            unfolded: None,
            helped: None,
            row_menu: None,
            msg_menu: None,
            deleting: None,
            expanded: None,
            peek: None,
            all_reports: false,
            pages: None,
            removing: None,
            error: None,
            routine_notice: None,
            checked: None,
            remind: Default::default(),
            form: None,
            panel: Default::default(),
            asked: None,
            away: false,
        }
    }
}

/// The first line with words in it, without its Markdown marks. The code of a drawing is none.
fn opening(words: &str) -> String {
    let mut fenced = false;
    words
        .lines()
        .filter(|line| {
            let fence = line.trim_start().starts_with("```");
            fenced ^= fence;
            !fence && !fenced
        })
        .map(unlinked)
        .map(|line| {
            line.trim_matches(|c: char| c.is_whitespace() || "#*->|`".contains(c)).to_owned()
        })
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect()
}

/// A line with the names of its links only. Source numbers such as "[1]" are left out.
fn unlinked(line: &str) -> String {
    let mut shown = String::new();
    let mut rest = line;
    while let Some(at) = rest.find("](") {
        let start = rest[..at]
            .rmatch_indices('[')
            .map(|(open, _)| open)
            .find(|open| !rest[..*open].ends_with('\\'));
        let (Some(start), Some(end)) = (start, rest[at..].find(')')) else {
            break;
        };
        let label = rest[start + 1..at].replace('\\', "");
        shown.push_str(&rest[..start]);
        if label.trim_matches(['[', ']']).parse::<u32>().is_err() {
            shown.push_str(&label);
        } else {
            shown.truncate(shown.trim_end().len());
        }
        rest = &rest[at + end + 1..];
    }
    shown.push_str(rest);
    shown.replace("**", "").replace('\\', "")
}

#[cfg(test)]
#[test]
fn the_list_shows_words_and_no_marks() {
    let line = r"Tinggi **Monas** 132 meter [\[1\]](https://a.example/x), lihat [Tugu](https://b.example).";
    assert_eq!(opening(line), "Tinggi Monas 132 meter, lihat Tugu.");
    assert_eq!(opening("## Ringkasan [draf]"), "Ringkasan [draf]");
    assert_eq!(opening("```mermaid\nflowchart LR\n a --> b\n```\nTiap push dites dulu."), "Tiap push dites dulu.");
}

#[cfg(test)]
#[test]
fn one_chat_has_no_conversation_drawer_or_new_chat_button() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    load(&mut app);
    app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
    enter(&mut app, true);
    app.chat.thread = vec![(true, "halo".into()), (false, "Halo.".into())];
    super::assistant::save_chats(&mut app);
    let mut rt = rune::Runtime::new(app, crate::view, (1280., 860.), rune::Env::new(true, 1.0));
    (0..6).for_each(|_| drop(rt.frame(1.0 / 60.0)));
    assert!(rt.find("chat-new").is_none());
    assert!(rt.find("chat-history").is_none());
    assert!(rt.find("bot-search").is_some());
    assert!(rt.find("chat-thread-scroll").is_some());
}

pub fn load(s: &mut App) {
    s.bot_ui = BotUi {
        away: s.bot_ui.away,
        panel: super::bot_panel::State::read(&s.store),
        ..Default::default()
    };
    if let Some(db) = s.store.reader() {
        let loaded = Fleet::load(db).and_then(|mut fleet| {
            fleet.seed_reminder(db)?;
            Ok(fleet)
        });
        match loaded {
            Ok(fleet) => {
                s.bot_ui.fleet=fleet;
                if let Some(root)=s.store.root.as_deref(){if let Err(error)=crate::bots::control::recover(db,root).and_then(|_|crate::bots::local_fixture::recover(db,root)){s.bot_ui.error=Some(error);}}
            }
            Err(e) => s.bot_ui.error = Some(e),
        }
    }
    super::bot_group::load(s);
    if s.page == Page::Assistant {
        s.chat.prompt.focused = true;
    }
}

pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let moved = super::mascot::tick(s, tx);
    let changed = super::bot_group::tick(s, tx) | poll_jobs(s, tx) | super::bot_routine::poll(s, tx) | super::bot_connectors::poll(s, tx) | super::skill_review::poll(s, tx) | super::skill_active_retest::poll(s,tx) | super::skill_active_retest::poll_recovery(s,tx);
    let changed = super::bot_hunt_view::deliver(s) | super::canvas_workflow_trigger_ui::poll(s,tx) | super::control_ui::poll(s,tx) | changed;
    super::bot_remind::announce(s);
    changed || moved
}

fn poll_jobs(s: &mut App, tx: &mut Tx) -> bool {
    let ui = &mut s.bot_ui;
    if !ui.fleet.active() {
        return false;
    }
    let interval = if ui.fleet.web_busy() {
        Duration::from_millis(300)
    } else {
        Duration::from_secs(15)
    };
    if let Some(last) = ui.checked
        && last.elapsed() < interval
    {
        tx.wake_after(interval.saturating_sub(last.elapsed()));
        return false;
    }
    tx.wake_after(interval);
    ui.checked = Some(Instant::now());
    match s.store.tick_bots(&mut ui.fleet) {
        Ok(changed) => changed,
        Err(e) => {
            ui.error = Some(e);
            true
        }
    }
}

pub(super) fn active(s: &App) -> Option<&Bot> {
    s.bot_ui.fleet.bots.iter().find(|b| b.id == s.bot_ui.active)
}
pub(super) fn scope(s: &App) -> Option<i64> {
    active(s).and_then(|b| b.project)
}
pub(super) fn allows(s: &App, what: crate::bots::Builtin) -> bool {
    active(s).is_none_or(|b| !b.off.contains(&what))
}
pub(super) fn name(s: &App) -> &str {
    active(s).map_or("Vestra", |b| b.name.as_str())
}

pub fn enter(s: &mut App, chat: bool) {
    super::switcher::met(s);
    if s.page != Page::Assistant {
        s.bot_ui.previous = Some(s.page);
    }
    if !chat {
        super::assistant::switch_bot(s, 0);
    }
    show_chat(s);
    s.page = Page::Assistant;
}
/// Opens the chat of one bot, from wherever the user is.
pub fn open_group(s:&mut App){
    enter(s,true);
    super::bot_group::clear_source_focus(s);
    s.bot_ui.mode=Mode::Group;
    s.bot_ui.menu=false;
    s.chat.prompt.focused=false;
}

pub fn open_chat(s: &mut App, bot: i64) {
    enter(s, true);
    super::assistant::switch_bot(s, bot);
    show_chat(s);
}
/// The Notch points at an exact local routine source or saved version owned by this bot.
pub fn open_skill_review(s:&mut App,bot:i64,id:i64){
    let found=s.store.read(crate::bots::skill_routine::waiting).ok().and_then(|all|all.into_iter().find(|n|n.bot==bot&&n.candidate==id));
    let Some(found)=found else{return};
    open_chat(s,bot);
    if s.bot_ui.active!=bot{return}
    if let Some((skill,version))=found.activated{
        super::bot_learn::show(s,skill);
        if s.bot_ui.learn.open==Some(skill){s.bot_ui.learn.compare=Some(version);}
    }else{profile(s);super::skill_review::focus_routine(s,bot,id);}
}
/// Open the exact sensitive declaration diff from the Notch; viewing is not approval.
pub fn open_skill_permission(s:&mut App,bot:i64,id:i64){
    let found=s.store.read(crate::bots::skill_permission::waiting).ok().and_then(|all|all.into_iter().find(|n|n.candidate.bot==bot&&n.candidate.id==id));
    let Some(found)=found else{return};
    open_chat(s,bot);
    if s.bot_ui.active==bot{super::bot_learn::show(s,found.candidate.skill);}
}
pub fn show_make(s:&mut App){
    enter(s,true);s.chat.prompt.focused=false;s.bot_ui.mode=Mode::Make;
}
pub(super) fn show_tasks(s:&mut App){
    enter(s,true);s.chat.prompt.focused=false;s.bot_ui.mode=Mode::Tasks;
}

fn navigation(words: &str) -> Option<Mode> {
    match words.trim().to_lowercase().as_str() {
        "tampilkan daftar tugas" | "lihat daftar tugas" | "show my tasks" | "show tasks" => Some(Mode::Tasks),
        "tampilkan hasil yang dibuat" | "lihat hasil yang dibuat" | "show my outputs" | "show created files" => Some(Mode::Make),
        _ => None,
    }
}

/// Exact owner-side navigation, not a model capability. Never pass list rows,
/// output bytes or an attached draft into a provider for this request.
pub(super) fn open_context_request(s: &mut App, prompt: &str) -> bool {
    if s.page != Page::Assistant || !chatting(s) || s.chat.busy() || s.chat.history_locked { return false; }
    let Some(mode) = navigation(prompt) else { return false; };
    s.chat.error = None;
    s.chat.said = None;
    s.chat.connect = false;
    let words = match mode {
        Mode::Tasks => "Opened the local task list. Nothing was changed.",
        Mode::Make => "Opened local outputs. No file was changed.",
        _ => return false,
    };
    // Record only the neutral navigation acknowledgement. This does not
    // consume attachments and allows the existing queue claim to stay exact.
    super::bot_requests::answer(s, prompt, t(words), Default::default());
    match mode {
        Mode::Tasks => show_tasks(s),
        Mode::Make => show_make(s),
        _ => unreachable!(),
    }
    true
}

pub(super) fn crm_settings_visible(s:&App)->bool {s.page==crate::Page::Assistant && s.bot_ui.mode==Mode::Settings}

pub(super) fn show_connector_settings(s:&mut App){
    let mcp_context=s.chat.mcp_connect;
    show_chat(s);s.chat.mcp_connect=false;s.chat.prompt.focused=false;s.bot_ui.mode=Mode::Settings;
    super::bot_crm::sync(s);s.bot_ui.connectors.load();super::bot_mcp::sync(s);super::bot_github::sync(s);
    s.bot_ui.connectors.mcp.advanced=mcp_context;
}

pub(super) fn show_chat(s: &mut App) {
    // A context dismissal cannot leave an armed file-removal confirmation.
    if s.bot_ui.mode == Mode::Make {
        s.bot_ui.make.confirm = None;
    }
    s.bot_ui.mode = Mode::Chat;
    s.bot_ui.connectors.close();
    s.bot_ui.menu = false;
    s.bot_ui.history = false;
    s.bot_ui.row_menu = None;
    (s.bot_ui.details, s.bot_ui.unfolded, s.bot_ui.helped) = (None, None, None);
    (s.bot_ui.expanded, s.bot_ui.pages, s.bot_ui.peek) = (None, None, None);
    s.bot_ui.removing = None;
    s.bot_ui.error = None;
    s.bot_ui.projects_open = false;
    s.bot_ui.remind.close();
    s.bot_ui.form = None;
    s.chat.prompt.focused = true;
}

/// Whether a conversation is on screen, and not a list, a form or a profile over it.
pub(super) fn chatting(s: &App) -> bool {
    s.bot_ui.mode == Mode::Chat && s.bot_ui.form.is_none() && !s.bot_ui.history
}

/// Opens My work, with one report unfolded when it is given.
pub(super) fn show_work(s: &mut App, run: Option<i64>) {
    show_chat(s);
    s.chat.prompt.focused = false;
    s.bot_ui.mode = Mode::Work;
    s.bot_ui.expanded = run;
}

/// Shows a report over the right side of the chat, which stays where it is.
pub(super) fn peek(s: &mut App, run: i64) {
    show_chat(s);
    s.chat.prompt.focused = false;
    s.bot_ui.peek = Some(run);
}

fn peek_close(s: &mut App) {
    (s.bot_ui.peek, s.bot_ui.pages) = (None, None);
    s.chat.prompt.focused = true;
}

/// Saving and leaving a report, wherever it is shown.
pub(super) fn keep_buttons(r: &crate::bots::Run, k: &Kit) -> Vec<El> {
    let id = r.id;
    let mut buttons = Vec::new();
    let kept = matches!(r.extra, crate::bots::Extra::Plain | crate::bots::Extra::Answer | crate::bots::Extra::Jobs(_));
    if r.status == "pending" && kept {
        buttons.push(
            btn(Some(&ui::NOTES), t("Save to Notes"), Look::Primary, false, k)
                .key("bot-save")
                .on_press(move |s: &mut App| {
                    change(s, |f, db| f.resolve(db, id, true));
                }),
        );
    }
    if let Some(note) = r.note {
        buttons.push(
            btn(None, t("Open note"), Look::Outline, false, k)
                .key("bot-open-note")
                .on_press(move |s: &mut App| {
                    super::open_note(s, note);
                    s.page = Page::Notes;
                }),
        );
    }
    buttons
}

pub fn escape(s: &mut App) -> bool {
    if s.bot_ui.connectors.escape() {
    } else if s.bot_ui.deleting.is_some() {
        s.bot_ui.deleting = None;
    } else if s.bot_ui.msg_menu.is_some() {
        s.bot_ui.msg_menu = None;
    } else if s.bot_ui.row_menu.is_some() {
        s.bot_ui.row_menu = None;
    } else if s.bot_ui.panel.escape() {
    } else if s.bot_ui.projects_open {
        s.bot_ui.projects_open = false;
    } else if s.bot_ui.menu {
        s.bot_ui.menu = false;
    } else if s.bot_ui.history {
        s.bot_ui.history = false;
    } else if s.bot_ui.peek.is_some() {
        peek_close(s);
    } else if s.bot_ui.form.is_some() {
        s.bot_ui.form = None;
    } else if s.bot_ui.remind.editing() {
        s.bot_ui.remind.close();
    } else if s.bot_ui.removing.is_some() {
        s.bot_ui.removing = None;
    } else if profile_open(s) && s.bot_ui.learn.markdown.is_some() {
        s.bot_ui.learn.markdown=None;
    } else if profile_open(s) && s.bot_ui.learn.compare.is_some() {
        s.bot_ui.learn.compare=None;
    } else if profile_open(s) && s.bot_ui.learn.open.is_some() {
        s.bot_ui.learn = Default::default();
    } else if s.bot_ui.mode != Mode::Chat {
        show_chat(s);
    } else if s.chat.preview.is_some() {
        bot_documents::close(s);
    } else if s.bot_ui.search.is_some() {
        s.bot_ui.search = None;
    } else if s.bot_ui.tools {
        super::assistant_plus::close(s);
    } else {
        return false;
    }
    true
}
/// Goes back to the page and project the user came from.
pub fn leave(s: &mut App) {
    s.page = s.bot_ui.previous.take().unwrap_or(Page::Home);
    s.bot_ui.menu = false;
}

pub(super) fn profile_open(s: &App) -> bool {
    matches!(s.bot_ui.mode, Mode::Profile)
}

/// The open bot's face, moving the way the bot was set to.
/// A bot's colour on the chat's background.
pub(super) fn tint(color: Option<[u8; 3]>, k: &Kit) -> super::mascot::Tint {
    super::mascot::Tint { color, surface: paper(k) }
}

/// The open bot's face, moving the way the bot was set to.
pub(super) fn moving_face(s: &App, size: f32, working: bool, k: &Kit) -> El {
    let (animal, motion) = active(s).map_or(Default::default(), |b| (b.animal, b.motion));
    let color = active(s).and_then(|b| b.color);
    super::mascot::face_in(animal, Some((motion, working, s.bot_ui.pose)), size, Some(tint(color, k)), k)
}

/// The fill and the words of the user's bubble, in the colour of the open bot.
pub(super) fn bubble(s: &App, k: &Kit) -> (rune::Color, rune::Color) {
    let bot = active(s);
    super::mascot::bubble(
        bot.map_or(Default::default(), |b| b.animal),
        bot.and_then(|b| b.color),
        k,
    )
}

pub(super) fn still_face(s: &App, size: f32, k: &Kit) -> El {
    let color = active(s).and_then(|b| b.color);
    super::mascot::face_in(active(s).map_or(Default::default(), |b| b.animal), None, size, Some(tint(color, k)), k)
}

pub(super) fn change<T>(
    s: &mut App,
    f: impl FnOnce(&mut Fleet, &mut rusqlite::Connection) -> Result<T, String>,
) -> Option<T> {
    super::bot_crm::invalidate(s);
    let ui = &mut s.bot_ui;
    let r = s.store.write(|db| f(&mut ui.fleet, db));
    ui.error = if r.is_none() {
        Some(
            s.store
                .error
                .clone()
                .unwrap_or_else(|| t("Not saved").into()),
        )
    } else {
        None
    };
    ui.checked = None;
    ui.asked = None;
    super::bot_mcp::sync(s); // revoke local MCP permission immediately on a scope change
    super::bot_github::sync(s);
    r
}

pub(super) fn add(s: &mut App, name: &str, role: &str) {
    let ui = &mut s.bot_ui;
    ui.mode = Mode::Add;
    ui.from_prompt = !name.is_empty() || !role.is_empty();
    ui.menu = false;
    ui.history = false;
    ui.error = None;
    ui.name = TextEdit::new(name);
    ui.instructions = TextEdit::new(role);
    ui.project = None;
    ui.projects_open = false;
    let next_id = ui.fleet.bots.iter().map(|b| b.id).max().unwrap_or(0).saturating_add(1);
    ui.look = (crate::bots::Animal::default_for(next_id), crate::bots::Motion::default());
    ui.color = Default::default();
    ui.saved_color = Default::default();
    ui.name.focused = true;
    let lower = role.to_lowercase();
    let mut matches = s
        .store
        .projects
        .iter()
        .filter(|p| lower.contains(&p.name.to_lowercase()));
    if let Some(p) = matches.next()
        && matches.next().is_none()
    {
        ui.project = Some(p.id);
    }
}

pub(super) fn profile(s: &mut App) {
    let Some(b) = active(s).cloned() else { return };
    add(s, &b.name, &b.instructions);
    s.bot_ui.project = b.project;
    s.bot_ui.look = (b.animal, b.motion);
    s.bot_ui.saved_color = super::bot_color::pick_of(b.color);
    s.bot_ui.color = s.bot_ui.saved_color;
    s.bot_ui.learn = Default::default();
    s.bot_ui.profile_advanced = false;
    s.bot_ui.history = false;
    s.bot_ui.name.focused = b.id != 0;
    s.bot_ui.instructions.focused = b.id == 0;
    s.bot_ui.mode = Mode::Profile;
    if let Some(error)=super::bot_learn::mirror_legacy(s){s.bot_ui.error=Some(error);}
}

/// The workspace is part of bot identity. Never allocate against an unverifiable owner path.
pub(super) fn identity_floor(s: &App) -> Result<i64, String> {
    let root = s.store.root.as_deref().ok_or_else(|| t("The skill path could not be verified").to_owned())?;
    crate::bots::skill_files::reserved_bot_floor(root).map_err(|error| t(&error).to_owned())
}

pub(super) fn create(s: &mut App) {
    let name = s.bot_ui.name.text.trim().to_owned();
    let role = s.bot_ui.instructions.text.trim().to_owned();
    let scope = s.bot_ui.project;
    if name.chars().count() > 40 || role.chars().count() > 2000 {
        s.bot_ui.error =
            Some(t("Use up to 40 characters for the name and 2,000 for instructions.").into());
        return;
    }
    if name.is_empty() {
        s.bot_ui.error = Some(t("Enter a bot name.").into());
        return;
    }
    let color = super::bot_color::chosen(s.bot_ui.color);
    if s.bot_ui.mode == Mode::Profile {
        let id = s.bot_ui.active;
        let (animal, motion) = s.bot_ui.look;
        let saved = change(s, |f, db| {
            f.edit_bot(db, id, name, role)?;
            f.set_look(db, id, animal, motion)?;
            f.set_color(db, id, color)
        });
        if saved.is_some() {
            show_chat(s);
        }
    } else {
        let (animal, motion) = s.bot_ui.look;
        let floor = match identity_floor(s) {
            Ok(floor) => floor,
            Err(error) => { s.bot_ui.error = Some(error); return; }
        };
        if let Some(id) = change(s, |f, db| {
            let id = f.add_scoped_with_floor(db, name, role.clone(), scope, floor)?;
            f.set_look(db, id, animal, motion)?;
            if color.is_some() {
                f.set_color(db, id, color)?;
            }
            Ok(id)
        }) {
            if s.bot_ui.from_prompt {
                s.chat.prompt = super::assistant::cleared_prompt();
            }
            super::assistant::switch_bot(s, id);
            show_chat(s);
            super::bot_requests::initial_job(s, &role);
        }
    }
}

pub(super) fn hint(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(12., 400.))
        .color(k.c.text_muted)
        .wrap()
}
pub(super) fn label(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(13., 650.))
        .color(k.c.text_base)
        .truncate()
}
pub(super) fn heading(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(ui::display(21., 800.))
        .color(k.c.text_base)
        .wrap()
}

fn has_work(s: &App) -> bool {
    s.bot_ui.fleet.runs.iter().any(|r| r.bot == s.bot_ui.active)
        || s.bot_ui.fleet.jobs.iter().any(|j| j.bot == s.bot_ui.active)
}
/// One line about a bot: what it is good at, or that it works right now.
fn skill(s: &App, bot: &Bot) -> String {
    let chat = |id: i64| if id == s.bot_ui.active { Some(&s.chat) } else { s.bot_ui.parked.get(&id) };
    let helps = chat(0).filter(|chat| chat.busy()).and_then(|chat| chat.work.as_ref()).is_some_and(|work| work.helps(bot.id));
    if helps || chat(bot.id).is_some_and(|chat| chat.busy()) {
        return t("Working…").into();
    }
    match opening(&bot.instructions) {
        words if !words.is_empty() => words,
        _ if bot.id == 0 => t("Helps with everything").into(),
        _ => t("Helps with anything").into(),
    }
}

/// The bot list. `docked` when it stands beside the chat rather than over it.
fn rail(s: &App, docked: bool, lead: f32, k: &Kit) -> El {
    let find = s.bot_ui.search.as_ref().map(|edit| edit.text.trim().to_lowercase());
    let mut list = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(10.)
        .pb(12.)
        .gap(3.)
        .scroll(ScrollSpec::default());
    if let Some(edit) = &s.bot_ui.search {
        list = list.child(
            el().w_full().pb(8.).child(
                TextInput::new(edit)
                    .width(None)
                    .placeholder(t("Search bots"))
                    .on_edit(|s: &mut App| s.bot_ui.search.get_or_insert_default())
                    .build(k)
                    .key("bot-search-input"),
            ),
        );
    }
    let mut any = false;
    for bot in &s.bot_ui.fleet.bots {
        if find.as_ref().is_some_and(|words| !bot.name.to_lowercase().contains(words)) {
            continue;
        }
        any = true;
        let id = bot.id;
        // Vestra stands apart from the bots the user made: larger, with a line under it.
        let first = id == 0;
        let title = match first {
            true => text(bot.name.clone()).font(face(16., 750.)).color(k.c.text_base).truncate(),
            false => label(&bot.name, k),
        };
        let mut item = row()
            .w_full()
            .h(if first { 72. } else { 56. })
            .px(10.)
            .gap(12.)
            .center_y()
            .radius(10.)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(bot.name.clone())
            .hover_fill(k.c.hover)
            .key(format!("bot-{id}"))
            .child(
                el().key(format!("bot-face-{id}")).child(super::mascot::face_in(
                    bot.animal,
                    None,
                    if first { 46. } else { 34. },
                    Some(tint(bot.color, k)),
                    k,
                )),
            )
            .child(
                col().grow(1.).w(0.).gap(2.).child(title).child(
                    text(skill(s, bot)).font(face(12., 400.).lh(17.)).color(k.c.text_muted).truncate(),
                ),
            )
            .children(super::bot_remind::badge(s, id, k));
        if s.bot_ui.active == id && !matches!(s.bot_ui.mode,Mode::Add|Mode::Group) {
            item = item.fill(k.c.layer_02);
        }
        list = list.child(
            item.on_press(move |s: &mut App| {
                super::assistant::switch_bot(s, id);
                show_chat(s);
            })
            .on_secondary_press(move |s: &mut App, at, _| s.bot_ui.row_menu = Some((id, at.x, at.y))),
        );
        if first && s.bot_ui.fleet.bots.len() > 1 {
            list = list.child(el().key("bot-line").w_full().h(1.).my(7.).fill(k.c.border_muted));
        }
    }
    if !any {
        list = list.child(el().px(10.).child(hint(t("No bot matches this search."), k)));
    }
    let head = row()
        .w_full()
        .h(HEAD)
        .pl(if docked { lead.max(8.) } else { 14. })
        .pr(10.)
        .gap(6.)
        .center_y()
        .window_drag()
        .child(super::switcher::button(s, false, k))
        .child(spacer())
        .child(
            tool(&ui::SEARCH, t("Search bots"), s.bot_ui.search.is_some(), k)
                .key("bot-search")
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    s.bot_ui.search = match s.bot_ui.search {
                        Some(_) => None,
                        None => {
                            tx.focus("bot-search-input", false);
                            Some(TextEdit::new(""))
                        }
                    };
                }),
        )
        .child(
            tool(&ui::PLUS, t("Add bot"), false, k)
                .key("bot-add")
                .on_press(|s: &mut App| add(s, "", "")),
        )
        .children((!docked).then(|| {
            tool(&ui::CLOSE, t("Close"), false, k)
                .key("bot-menu-close")
                .on_press(|s: &mut App| s.bot_ui.menu = false)
        }));
    col()
        .key("bot-rail")
        .w(RAIL)
        .h_full()
        .fill(ui::side())
        .border_sides([0., 1., 0., 0.], k.c.border_muted)
        .child(head)
        .child(list)
        .child(el().w_full().px(10.).py(4.).child({
            let mut group=btn(Some(&ui::ASSISTANT),t("Group chat"),Look::Ghost,false,k).key("bot-group-open");
            if s.bot_ui.mode==Mode::Group{group=group.fill(k.c.layer_02);}
            group.on_press(open_group)
        }))
        // The sidebar that shows this card is not on the bot page.
        .children(super::update_card(s, k).map(|card| el().w_full().px(10.).pt(8.).pb(2.).child(card)))
        .child(el().w_full().px(10.).py(8.).child({
            let mut settings = btn(Some(&ui::SETTINGS), t("Settings"), Look::Ghost, false, k).key("bot-settings");
            if s.bot_ui.mode == Mode::Settings { settings = settings.fill(k.c.layer_02); }
            settings.on_press(show_connector_settings)
        }))
}

/// What the conversation is written on: a step lighter than the bot list beside it.
fn paper(k: &Kit) -> rune::Color {
    // The bot list stands on the side panel and the chat a step lighter; both follow the
    // theme, unlike layer_01, which stays dark in the light theme (#316 J10).
    k.c.page
}

const HEAD: f32 = 44.;
const RAIL: f32 = 290.;

/// The bar above the chat: which bot is open, with everything about it behind its name, and the
/// window's buttons.
fn header(s: &App, k: &Kit, docked: bool, width: f32, (lead, controls): (f32, El)) -> El {
    let chat = !matches!(s.bot_ui.mode, Mode::Work | Mode::Tasks | Mode::Make | Mode::Add | Mode::Settings);
    let space = width - if docked { RAIL } else { 0. };
    let mut bar = row()
        .key("assistant-toolbar")
        .w_full()
        .h(HEAD)
        .pl(if docked { 16. } else { lead.max(8.) })
        .pr(12.)
        .gap(4.)
        .center_y()
        .window_drag();
    if !docked {
        bar = bar.child(super::switcher::button(s, true, k)).child(
            tool(&ui::PANEL, t("My bots"), s.bot_ui.menu, k)
                .key("bot-menu")
                .on_press(|s: &mut App| s.bot_ui.menu = true),
        );
    }
    if s.bot_ui.mode==Mode::Group{
        return bar.child(label(t("Group chat"),k)).child(spacer()).child(controls);
    }
    if matches!(s.bot_ui.mode, Mode::Tasks | Mode::Make) {
        return bar.child(btn(Some(&ui::ARROW_LEFT), t("Back to chat"), Look::Ghost, false, k)
            .key("bot-context-close").on_press(show_chat)).child(spacer()).child(controls);
    }
    bar = bar
        .child(
            row()
                .key("bot-panel-toggle")
                .h(32.)
                .px(8.)
                .gap(9.)
                .center_y()
                .radius(8.)
                .hover_fill(k.c.hover)
                .role("button")
                .label(t("About {0}").replace("{0}", name(s)))
                .expanded(chat && super::bot_panel::shown(s, space))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| super::bot_panel::toggle(s, space))
                .child(el().key("bot-face-header").child(still_face(s, 24., k)))
                .child(
                    text(name(s).to_owned())
                        .font(face(14., 700.))
                        .color(k.c.text_base)
                        .max_w((space - 300.).max(60.))
                        .truncate(),
                )
                .child(icon(&ui::CHEVRON_DOWN, 13.).color(k.c.text_muted)),
        )
        .child(spacer());
    if chat {
        if let Some((&last, _)) = s.chat.documents.last_key_value() {
            bar = bar.child(tool(&ui::NOTES, t("Documents"), s.chat.preview.is_some(), k)
                .key("chat-documents")
                .on_press(move |s: &mut App| {
                    s.chat.preview = s.chat.preview.is_none().then_some(last);
                }));
        }
    }
    bar.child(controls)
}

const DOCKED: f32 = 820.;

/// A panel over the right side of the chat, below the window's own buttons.
fn drawer(key: &'static str, title: &str, wide: f32, close: fn(&mut App), k: &Kit) -> El {
    col()
        .key(key)
        .pin(None, Some(HEAD), Some(0.), Some(0.))
        .w(wide)
        .fill(k.c.layer_01)
        .border_sides([1., 0., 0., 1.], k.c.border_base)
        // Tab stays inside while the page behind is covered; Escape closes one step at a time.
        .modal(true, |s: &mut App| {
            escape(s);
        })
        .child(
            row()
                .w_full()
                .h(52.)
                .pl(22.)
                .pr(14.)
                .center_y()
                .child(text(title.to_owned()).font(face(15., 700.)).color(k.c.text_base).min_w(0.).shrink().truncate())
                .child(spacer())
                .child(
                    tool(&ui::CLOSE, t("Close"), false, k)
                        .key(format!("{key}-close"))
                        .on_press(close),
                ),
        )
}

fn scrim(key: &'static str, close: fn(&mut App)) -> El {
    el().key(key)
        .pin(Some(0.), Some(HEAD), Some(0.), Some(0.))
        .fill(rune::Color::BLACK.alpha(0.55))
        .on_press(close)
}

#[cfg(test)]
fn conversations(s: &App, wide: f32, k: &Kit) -> El {
    let list = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(22.)
        // Room for the field's border, which the scroll area would cut.
        .pt(2.)
        .pb(20.)
        .scroll(ScrollSpec::default())
        .child(
            TextInput::new(&s.bot_ui.find)
                .width(None)
                .placeholder(t("Search conversations"))
                .on_edit(|s: &mut App| &mut s.bot_ui.find)
                .build(k)
                .key("chat-find"),
        )
        .child(el().h(8.))
        // A fresh start stands with the conversations it leaves behind, so none of them seems gone.
        .child(
            btn(Some(&ui::PLUS), t("New chat"), Look::Outline, true, k)
                .key("chat-new")
                .on_press(super::assistant_view::new_chat),
        )
        .child(el().h(8.))
        .children(super::bot_remind::unread(s, "chat-report", k));
    drawer(
        "chat-history-panel",
        t("Conversations"),
        wide.min(360.),
        |s| s.bot_ui.history = false,
        k,
    )
    .child(super::assistant_view::history(s, k, &s.bot_ui.find.text, list))
}

/// Deletes a bot with its chats, memory and routines. Vestra itself always stays.
pub(super) fn remove(s: &mut App, id: i64) -> bool {
    let chat = if s.bot_ui.active == id { Some(&s.chat) } else { s.bot_ui.parked.get(&id) };
    if super::bot_group::member_busy(s,id) || chat.is_some_and(super::assistant::Chat::busy) {
        s.bot_ui.error = Some(t("Wait until this bot has answered, then delete it.").into());
        return false;
    }
    if change(s, |f, db| f.delete_bot(db, id)).is_none() {
        return false;
    }
    if s.bot_ui.active == id {
        super::assistant::switch_bot(s, 0);
        show_chat(s);
    }
    s.bot_ui.parked.remove(&id);
    true
}

/// What a right click on a bot offers.
fn row_menu(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some((id, x, y)) = s.bot_ui.row_menu else { return };
    layer.push(
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .key("bot-row-menu-dismiss")
            .on_press(|s: &mut App| s.bot_ui.row_menu = None)
            .on_secondary_press(|s: &mut App, _, _| s.bot_ui.row_menu = None),
    );
    let item = |key: &'static str, glyph, words: &'static str, danger: bool, act: fn(&mut App, i64)| {
        let ink = if danger { k.c.danger.fg } else { k.c.text_base };
        row()
            .key(key)
            .w_full()
            .h(30.)
            .px(9.)
            .gap(8.)
            .center_y()
            .radius(6.)
            .hover_fill(k.c.hover)
            .role("menuitem")
            .label(t(words))
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 14.).color(if danger { k.c.danger.fg } else { k.c.text_muted }))
            .child(text(t(words)).font(face(13., 500.)).color(ink))
            .on_press(move |s: &mut App| {
                s.bot_ui.row_menu = None;
                act(s, id);
            })
    };
    let menu = col()
        .key("bot-row-menu")
        .role("menu")
        .w(190.)
        .padding(4.)
        .gap(1.)
        .radius(10.)
        .absolute(x, y)
        .child(item("bot-row-edit", &ui::PENCIL, "Bot settings", false, |s, id| {
            super::assistant::switch_bot(s, id);
            show_chat(s);
            profile(s);
        }))
        .children((id != 0).then(|| item("bot-row-delete", &ui::TRASH, "Delete bot", true, ask_delete)));
    layer.push(ui::Finish::floating(menu, k));
}

pub(super) fn ask_delete(s: &mut App, id: i64) {
    s.bot_ui.deleting = Some(id);
}

/// Asks before a bot goes, because its memory cannot come back.
fn deletion(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(bot) = s.bot_ui.deleting.and_then(|id| s.bot_ui.fleet.bots.iter().find(|b| b.id == id)) else {
        return;
    };
    let id = bot.id;
    Dialog::new("bot-delete", t("Delete {0}?").replace("{0}", &bot.name))
        .description(t(
            "Its chats, memory, routines and reports are deleted for good. Tasks, notes and projects it made stay.",
        ))
        .width(430.)
        .fit()
        .open(true)
        .click_outside(false)
        .close_button(false)
        .on_close(|s: &mut App| s.bot_ui.deleting = None)
        .footer(
            row()
                .gap(8.)
                .child(
                    btn(None, t("Cancel"), Look::Outline, false, k)
                        .key("bot-delete-cancel")
                        .on_press(|s: &mut App| s.bot_ui.deleting = None),
                )
                .child(btn(None, t("Delete bot"), Look::Danger, false, k).key("bot-delete-confirm").on_press(
                    move |s: &mut App| {
                        s.bot_ui.deleting = None;
                        remove(s, id);
                    },
                )),
        )
        .build(k, layer);
}

fn setup(s: &App, k: &Kit) -> El {
    let ui = &s.bot_ui;
    let p = ui
        .project
        .and_then(|id| s.store.projects.iter().find(|p| p.id == id))
        .map(|p| p.name.as_str())
        .unwrap_or(t("Entire workspace"));
    let mut body = col()
        .w_full()
        .max_w(560.)
        .gap(12.)
        .child(heading(t("Add bot"), k))
        .child(label(t("Bot name"), k))
        .child(
            TextInput::new(&ui.name)
                .width(None)
                .placeholder(t("Name your bot"))
                .on_edit(|s: &mut App| &mut s.bot_ui.name)
                .build(k)
                .key("bot-name"),
        )
        .child(label(t("What should this bot help with?"), k))
        .child(
            TextArea::new(&ui.instructions)
                .width(None)
                .auto_grow(3, 150)
                .placeholder(t("Optional. Describe the work in your own words."))
                .on_edit(|s: &mut App| &mut s.bot_ui.instructions)
                .build(k)
                .key("bot-instructions"),
        )
        .child(col().w_full().gap(7.0).child(label(t("Bot type"), k)).child(super::bot_profile::faces(s, k)))
        .child(super::bot_color::section(s, k))
        .child(label(t("Workspace access"), k))
        .child(
            btn(Some(&ui::CHEVRON_DOWN), p, Look::Outline, false, k)
                .key("bot-scope")
                .on_press(|s: &mut App| s.bot_ui.projects_open = !s.bot_ui.projects_open),
        );
    if ui.projects_open {
        for (id, title) in std::iter::once((None, t("Entire workspace"))).chain(
            s.store
                .projects
                .iter()
                .map(|p| (Some(p.id), p.name.as_str())),
        ) {
            let title = match id {
                Some(id) => format!("{title} · #{id}"),
                None => title.to_string(),
            };
            body = body.child(
                btn(None, &title, Look::Ghost, true, k)
                    .key(format!("bot-project-{}", id.unwrap_or(0)))
                    .on_press(move |s: &mut App| {
                        s.bot_ui.project = id;
                        s.bot_ui.projects_open = false;
                    }),
            );
        }
    }
    let make = if ui.name.text.trim().is_empty() {
        t("Create bot").to_owned()
    } else {
        t("Create {0}").replace(
            "{0}",
            &ui.name.text.trim().chars().take(28).collect::<String>(),
        )
    };
    body.child(hint(
        t("Instructions guide replies. You review any recurring work before it starts."),
        k,
    ))
    .child(
        row()
            .gap(8.)
            .child(
                btn(None, &make, Look::Primary, false, k)
                    .key("bot-create")
                    .on_press(create),
            )
            .child(
                btn(None, t("Cancel"), Look::Ghost, false, k)
                    .key("bot-cancel")
                    .on_press(show_chat),
            ),
    )
}

pub(super) fn welcome(s: &App, k: &Kit) -> El {
    let role = active(s).map(|b| opening(&b.instructions)).unwrap_or_default();
    let mut about = if role.is_empty() {
        t("Ask a question, have something looked up, or tell me to make a task, a note or a routine.").to_owned()
    } else {
        role
    };
    if let Some(id) = scope(s) {
        let project = s
            .store
            .project_name(Some(id))
            .unwrap_or(t("This project is unavailable."));
        about = format!("{about} · {project}");
    }
    col()
        .w_full()
        .px(20.)
        .pt(24.)
        .pb(22.)
        .gap(6.)
        .child(moving_face(s, 56., false, k))
        .child(
            text(t("What would you like to get done?"))
                .font(ui::display(30., 800.))
                .color(k.c.text_base)
                .wrap(),
        )
        .child(
            text(about)
                .font(face(14., 400.).lh(21.))
                .color(k.c.text_muted)
                .wrap(),
        )
}
/// The newest reports this bot has ready, under the empty chat.
pub(super) fn waiting(s: &App, k: &Kit) -> El {
    el().w_full().px(20.).pb(20.).children(super::bot_remind::unread(s, "bot-latest", k))
}

fn work(s: &App, k: &Kit) -> El {
    if let Some(form) = &s.bot_ui.form {
        return super::bot_form::view(s, form, k);
    }
    let mut body = col().w_full().max_w(800.).gap(12.).child(
        row()
            .w_full()
            .center_y()
            .child(heading(t("My work"), k))
            .children(
                (!allows(s, crate::bots::Builtin::Schedules)).then(|| {
                    hint(t("Schedules are turned off for this bot, so saved jobs do not run."), k)
                }),
            )
            .child(spacer())
            .child(
                btn(Some(&ui::CHEVRON_LEFT), name(s), Look::Outline, false, k)
                    .key("bot-return")
                    .on_press(show_chat),
            ),
    );
    if s.bot_ui.fleet.runs.iter().any(|r| r.bot == s.bot_ui.active) {
        body = body.child(activity(s, k));
    }
    body = body.child(super::bot_remind::settings(s, k));
    if !has_work(s) {
        body = body.child(hint(
            t("No work here yet. Ask for recurring work in chat to add some."),
            k,
        ));
    }
    for job in s
        .bot_ui
        .fleet
        .jobs
        .iter()
        .filter(|j| j.bot == s.bot_ui.active)
    {
        let id = job.id;
        let enabled = job.enabled;
        let web = job.web_url().is_some();
        let asks = job.ask().is_some();
        let running = asks && s.bot_ui.fleet.running(id, chrono::Local::now());
        let mut actions = row()
            .gap(6.)
            .flex_wrap()
            .children((!job.completed_once()).then(||
                btn(
                    None,
                    t(if enabled { "Pause" } else { "Resume" }),
                    Look::Outline,
                    true,
                    k,
                )
                .key(format!("job-toggle-{id}"))
                .on_press(move |s: &mut App| {
                    change(s, |f, db| f.enable_job(db, id, !enabled));
                })
            ))
            .child(
                btn(None, t("Edit"), Look::Ghost, true, k)
                    .key(format!("job-edit-{id}"))
                    .on_press(move |s: &mut App| super::bot_form::edit(s, id)),
            )
            .child(
                btn(None, t(if asks { "Run now" } else { "Try now" }), Look::Ghost, true, k)
                    .key(format!("job-try-{id}"))
                    .on_press(move |s: &mut App| {
                        if asks {
                            return super::bot_routine::run_now(s, id);
                        }
                        if web {
                            change(s, |f, db| f.retry_web(db, id));
                            return;
                        }
                        if let Some(run) = change(s, |f, db| {
                            let j = f
                                .jobs
                                .iter()
                                .find(|j| j.id == id)
                                .cloned()
                                .ok_or_else(|| t("Not found").to_string())?;
                            let run = f.run_job(db, &j)?;
                            f.seen(db, run)?;
                            Ok(run)
                        }) {
                            s.bot_ui.expanded = Some(run);
                        }
                    }),
            );
        if s.bot_ui.removing == Some(id) {
            actions = actions
                .child(
                    btn(None, t("Delete this routine"), Look::Danger, true, k)
                        .key("job-delete-confirm")
                        .on_press(move |s: &mut App| {
                            change(s, |f, db| f.delete_job(db, id));
                            s.bot_ui.removing = None;
                        }),
                )
                .child(
                    btn(None, t("Cancel"), Look::Ghost, true, k)
                        .on_press(|s: &mut App| s.bot_ui.removing = None),
                );
        } else {
            actions = actions.child(
                btn(None, t("Delete"), Look::Ghost, true, k)
                    .key(format!("job-delete-{id}"))
                    .on_press(move |s: &mut App| s.bot_ui.removing = Some(id)),
            );
        }
        let mut section = col()
            .w_full()
            .py(10.)
            .gap(8.)
            .border_sides([0., 0., 1., 0.], k.c.border_muted)
            .child(label(
                t(match (running, enabled) {
                    (true, _) => "Running now",
                    _ if job.completed_once() => "Completed",
                    (_, true) => "Active",
                    _ => "Paused",
                }),
                k,
            ))
            .child(if asks {
                super::assistant_view::article(&super::bot_routine::describe(s, job), k)
            } else {
                text(job.summary())
                    .font(face(13., 500.))
                    .color(k.c.text_base)
                    .wrap()
            });
        if let Some((words, next)) = s.bot_ui.fleet.trouble(id).filter(|_| !running) {
            let again = t("Tries again at {0}.").replace("{0}", &next.format("%H:%M").to_string());
            section = section.child(hint(&format!("{words} {again}"), k));
        }
        if let Some(last) = job.last.and_then(chrono::DateTime::from_timestamp_millis) {
            section = section.child(hint(
                &format!(
                    "{} · {}",
                    t("Last run"),
                    super::date_picker::stamp(last.with_timezone(&chrono::Local))
                ),
                k,
            ));
        }
        body = body.child(section.child(actions));
    }
    body.child(super::bot_form::starts(s, k))
}

/// The newest reports, above the settings, because they are what the user comes for.
fn activity(s: &App, k: &Kit) -> El {
    let reports: Vec<_> = s
        .bot_ui
        .fleet
        .runs
        .iter()
        .filter(|r| r.bot == s.bot_ui.active)
        .collect();
    let shown = if s.bot_ui.all_reports {
        reports.len()
    } else {
        // An opened report stays visible, however old it is.
        let open = reports.iter().position(|r| s.bot_ui.expanded == Some(r.id));
        reports.len().min(LATEST).max(open.map_or(0, |at| at + 1))
    };
    let mut body = col().w_full().gap(12.);
    if !reports.is_empty() {
        body = body.child(ui::eyebrow(t("Activity"), k));
    }
    for &r in &reports[..shown] {
        let id = r.id;
        let open = s.bot_ui.expanded == Some(id);
        body = body.child(
            row()
                .w_full()
                .gap(8.)
                .py(10.)
                .center_y()
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(r.title.clone())
                .key(format!("report-{id}"))
                .hover_fill(k.c.hover)
                .child(
                    icon(
                        if open {
                            &ui::CHEVRON_DOWN
                        } else {
                            &ui::CHEVRON_RIGHT
                        },
                        14.,
                    )
                    .color(k.c.text_muted),
                )
                .children(r.unread().then(|| super::bot_remind::dot(k)))
                .child(el().min_w(0.).grow(1.).child(label(&r.title, k)))
                .child(square_chip(
                    t(match r.status.as_str() {
                        "saved" => "Saved to Notes",
                        "dismissed" => "Dismissed",
                        _ => "Report",
                    })
                    .into(),
                    k,
                ))
                .on_press(move |s: &mut App| {
                    change(s, |f, db| f.seen(db, id));
                    s.bot_ui.expanded = (!open).then_some(id);
                    s.bot_ui.pages = None;
                }),
        );
        if !open {
            continue;
        }
        let Some(ref r) = s.store.reader().and_then(|db| s.bot_ui.fleet.report(db, id)) else {
            continue;
        };
        body = body.child(reported(s, r, true, k));
    }
    let hidden = reports.len() - shown;
    body.children((hidden > 0).then(|| {
        btn(
            None,
            &t("Show {0} older reports").replace("{0}", &hidden.to_string()),
            Look::Outline,
            false,
            k,
        )
        .key("bot-older-reports")
        .on_press(|s: &mut App| s.bot_ui.all_reports = true)
    }))
}

/// A report with what can be done about it, in My work or beside the chat.
fn reported(s: &App, r: &Run, listing: bool, k: &Kit) -> El {
    let id = r.id;
    let mut body = col().w_full().gap(12.);
    let reminder = super::bot_remind::is_reminder(r);
    let said = super::assistant_side::listed(&r.body);
    if !reminder {
        body = body.child(super::assistant_view::article(&said.shown(), k));
    }
    body = body.children(super::bot_remind::live(s, r, k));
    let failed = matches!(r.extra, crate::bots::Extra::Failed(_));
    let mut actions = row()
        .gap(6.)
        .flex_wrap()
        .children(keep_buttons(r, k))
        .children((listing && !reminder).then(|| {
            btn(None, t("Open in chat"), Look::Outline, false, k)
                .key("bot-open-chat")
                .on_press(move |s: &mut App| super::bot_remind::open(s, id))
        }));
    if r.status == "pending" {
        actions = actions.child(
            btn(None, t("Dismiss"), Look::Ghost, false, k)
                .key("bot-dismiss")
                .on_press(move |s: &mut App| {
                    change(s, |f, db| f.resolve(db, id, false));
                    s.bot_ui.peek = None;
                }),
        );
    }
    if reminder || failed {
        return body.child(actions);
    }
    if let Some(task) = r.follow_up {
        actions = actions.child(
            btn(None, t("Open task"), Look::Outline, false, k)
                .key("bot-open-task")
                .on_press(move |s: &mut App| s.edit_task(task)),
        );
    }
    let listed = s.bot_ui.pages == Some(id);
    if !said.pages.is_empty() {
        actions = actions.child(
            btn(None, t("Sources"), Look::Ghost, false, k)
                .key("bot-report-sources")
                .expanded(listed)
                .on_press(move |s: &mut App| s.bot_ui.pages = (!listed).then_some(id)),
        );
    }
    body.child(actions).children(listed.then(|| super::assistant_side::pages(&said, k)))
}

/// The report beside a chat it cannot join now.
fn peeked(s: &App, wide: f32, k: &Kit) -> Option<El> {
    let id = s.bot_ui.peek?;
    let run = s.store.reader().and_then(|db| s.bot_ui.fleet.report(db, id))?;
    let body = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(22.)
        .pb(20.)
        .scroll(ScrollSpec::default())
        .child(reported(s, &run, false, k));
    Some(drawer("report-panel", &run.title, wide.min(480.), peek_close, k).child(body))
}

/// Most reports My work lists before the rest are asked for.
const LATEST: usize = 5;

pub fn assistant(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    width: f32,
    frame: (f32, El),
) -> El {
    let docked = width >= DOCKED;
    let profile = matches!(s.bot_ui.mode, Mode::Profile);
    let lead = frame.0;
    let mut page = row().key("bot-shell").w_full().h_full();
    if docked {
        page = page.child(rail(s, true, lead, k));
    }
    let mut content = col()
        .key("bot-body")
        .w(0.)
        .grow(1.)
        .h_full()
        .fill(paper(k))
        .child(header(s, k, docked, width, frame));
    if let Some(notice) = s.bot_ui.routine_notice.as_ref().filter(|_| !profile) {
        content = content.child(
            el().key("routine-running-notice").px(18.).py(8.)
                .child(text(notice.words(s.bot_ui.active)).color(k.c.text_muted).font(k.ty.ui).wrap()),
        );
    }
    // The profile shows a problem where it is fixed.
    if let Some(err) = s.bot_ui.error.as_ref().filter(|_| !profile) {
        content = content.child(
            el().px(18.)
                .py(8.)
                .child(text(err.clone()).color(k.c.danger.fg).font(k.ty.ui).wrap()),
        );
    }
    let preview = s.bot_ui.mode == Mode::Chat && s.chat.preview.is_some();
    let space = width - if docked { RAIL } else { 0. };
    let split = preview && space >= 920.;
    let chatting = matches!(s.bot_ui.mode, Mode::Chat | Mode::Profile);
    let beside = !split && chatting && super::bot_panel::beside(s, space);
    let documents = (space * 0.4).min(600.);
    let chat = space - if split { documents } else if beside { super::bot_panel::WIDE } else { 0. };
    let inner = match s.bot_ui.mode {
        Mode::Chat | Mode::Profile => super::assistant_view::assistant(s, k, layer, chat),
        Mode::Group => super::bot_group::pane(s,k),
        mode => col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .px(26.)
            .py(24.)
            .items_center()
            .scroll(ScrollSpec::default())
            .child(match mode {
                Mode::Work => work(s, k),
                Mode::Tasks => super::bot_tasks::view(s,k),
                Mode::Make => super::bot_make::view(s,k),
                Mode::Settings => super::bot_connectors::pane(s, k, layer),
                _ => setup(s, k),
            }),
    };
    if split {
        let panel = col().key("document-panel").w(documents).h_full()
            .fill(k.c.layer_01).border_sides([0.,0.,0.,1.], k.c.border_muted)
            .child(row().w_full().h(46.).px(16.).center_y()
                .child(label(t("Documents"), k)).child(spacer())
                .child(tool(&ui::CLOSE, t("Close"), false, k)
                    .key("document-panel-close").on_press(bot_documents::close)));
        content = content.child(row().w_full().grow(1.).min_h(0.)
            .child(col().w(0.).grow(1.).h_full().min_w(0.).child(inner))
            .child(bot_documents::panel(s, k, panel)));
    } else if beside {
        content = content.child(row().w_full().grow(1.).min_h(0.)
            .child(col().w(0.).grow(1.).h_full().min_w(0.).child(inner))
            .child(super::bot_panel::aside(s, k, layer)));
    } else {
        content = content.child(inner);
    }
    page = page.child(content);
    row_menu(s, k, layer);
    deletion(s, k, layer);
    super::bot_connectors::dialog(s, k, layer);
    super::assistant_more::message_menu(s, k, layer);
    super::bot_routine_view::view(s, k, layer);
    if profile {
        let panel = drawer("bot-profile-panel", t("Bot profile"), width.min(480.), show_chat, k);
        page = page
            .child(scrim("bot-profile-scrim", show_chat))
            .child(super::bot_profile::panel(s, panel, k));
    } else if let Some(report) = peeked(s, width, k) {
        page = page.child(scrim("report-scrim", peek_close)).child(report);
    }
    let over = s.bot_ui.mode == Mode::Chat && super::bot_panel::over(s, space);
    if over && !preview && !s.bot_ui.history && !s.bot_ui.menu {
        let panel = drawer("bot-panel", t("About this bot"), width.min(super::bot_panel::WIDE + 20.), super::bot_panel::close, k);
        page = page.child(scrim("bot-panel-scrim", super::bot_panel::close))
            .child(panel.child(super::bot_panel::body(s, k, layer)));
    }
    if preview && !split && !s.bot_ui.history && !s.bot_ui.menu {
        let panel = drawer("document-panel", t("Documents"), width.min(500.), bot_documents::close, k);
        page = page.child(scrim("document-scrim", bot_documents::close))
            .child(bot_documents::panel(s, k, panel));
    }
    if docked || !s.bot_ui.menu {
        return page;
    }
    page.child(scrim("bot-menu-scrim", |s| s.bot_ui.menu = false))
        .child(
            col()
                .key("bot-menu-panel")
                .pin(Some(0.), Some(HEAD), None, Some(0.))
                .w(RAIL)
                .child(rail(s, false, lead, k)),
        )
}


#[cfg(test)]
#[test]
fn group_room_opens_from_real_bot_rail_and_creates_two_stable_members_without_changing_private_chat() {
    let dir=tempfile::tempdir().unwrap();
    let mut app=crate::test_app(dir.path());
    load(&mut app);
    app.store.write(|db|vestra_core::write_setting(db,"native.onboarded","1")).unwrap();
    let peer=change(&mut app,|fleet,db|fleet.add_scoped_with_floor(db,"Group tester".into(),"Synthetic group role".into(),None,0)).unwrap();
    enter(&mut app,true);
    app.chat.thread=vec![(true,"Private ordinary chat marker".into()),(false,"Private ordinary answer".into())];
    super::assistant::save_chats(&mut app);
    let before=app.chat.thread.clone();
    let mut rt=rune::Runtime::new(app,crate::view,(1280.,860.),rune::Env::new(true,1.));
    for _ in 0..12 {rt.frame(1./60.);}
    assert!(rt.find("bot-group-open").is_some(),"real Bot rail must provide a Group chat entry");
    rt.click("bot-group-open");
    for _ in 0..12 {rt.frame(1./60.);}
    assert!(rt.find("bot-group-create").is_some());
    rt.click("group-member-0");
    rt.click(&format!("group-member-{peer}"));
    rt.click("bot-group-create");
    for _ in 0..12 {rt.frame(1./60.);}
    assert!(rt.find("bot-group-shell").is_some(),"actual two-member group room must open");
    assert!(rt.find("group-member-live-0").is_some());
    assert!(rt.find(&format!("group-member-live-{peer}")).is_some());
    assert!(rt.find("group-input").is_some());
    assert!(rt.find("group-stop").is_some(),"Stop must stay visible");
    assert_eq!(rt.state.chat.thread,before,"isolated group entry must not alter private Bot timeline");
    rt.click("bot-0");
    for _ in 0..12 {rt.frame(1./60.);}
    assert!(rt.find("chat-thread-scroll").is_some());
    assert_eq!(rt.state.chat.thread,before);
}

#[cfg(test)]
#[test]
fn bot_context_actions_are_not_permanent_rail_modes_wide_or_narrow() {
    for width in [1100., 760.] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        load(&mut app);
        app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
        enter(&mut app, true);
        let mut rt = rune::Runtime::new(app, crate::view, (width, 700.), rune::Env::new(true, 1.));
        for _ in 0..24 { rt.frame(1./60.); }
        assert!(rt.find("chat-input").is_some());
        if width < DOCKED {
            assert!(rt.find("bot-menu").is_some());
            rt.click("bot-menu");
            for _ in 0..24 { rt.frame(1./60.); }
        }
        assert!(rt.find("bot-rail").is_some(), "actual bot rail must be visible before checking for hidden controls");
        assert!(rt.find("bot-m2-tasks").is_none(), "Tasks may not remain a permanent Bot rail button");
        assert!(rt.find("bot-m2-make").is_none(), "Make may not remain a permanent Bot rail button");
    }
}

#[cfg(test)]
#[test]
fn chat_local_task_and_output_reads_stay_in_same_conversation() {
    for (width, commands) in [
        (1100., ["tampilkan daftar tugas", "tampilkan hasil yang dibuat"]),
        (760., ["show my tasks", "show my outputs"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        load(&mut app);
        app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
        enter(&mut app, true);
        app.chat.thread = vec![(true, "Synthetic prior request".into()), (false, "Synthetic prior answer".into())];
        super::assistant::save_chats(&mut app);
        let task = super::bot_tasks::create(&mut app, "Synthetic exact local task marker", "", None).unwrap();
        super::bot_make::markdown(&mut app, 1);
        let outputs = super::bot_make::list(&app).unwrap();
        assert_eq!(outputs.len(), 1);
        let prefix = app.chat.thread.clone();
        let bot = app.bot_ui.active;
        let chat = app.chat.current;
        let mut rt = rune::Runtime::new(app, crate::view, (width, 700.), rune::Env::new(true, 1.));
        for _ in 0..24 { rt.frame(1./60.); }
        for (words, mode) in commands.into_iter().zip([Mode::Tasks, Mode::Make]) {
            let before = rt.state.store.tasks.len();
            rt.state.chat.prompt = TextEdit::new(words);
            for _ in 0..12 { rt.frame(1./60.); }
            rt.click("ask");
            for _ in 0..24 { rt.frame(1./60.); }
            assert!(rt.state.bot_ui.mode == Mode::Chat, "explicit local read must not leave single chat: {words}");
            assert!(!rt.state.chat.busy() && rt.state.store.tasks.len() == before, "opening context must not dispatch a model or write a task");
            assert_eq!(rt.state.bot_ui.active, bot);
            assert_eq!(rt.state.chat.current, chat);
            assert_eq!(&rt.state.chat.thread[..prefix.len()], &prefix);
            assert!(rt.find("m2-task-create").is_none());
            assert!(rt.find("bot-context-close").is_none());
            assert!(rt.state.store.task(task).is_some());
            assert_eq!(super::bot_make::list(&rt.state).unwrap(), outputs);
            let answer = &rt.state.chat.thread.last().unwrap().1;
            if mode == Mode::Tasks {
                assert!(answer.contains("Synthetic exact local task marker"), "local task report must contain the scoped task, not only an acknowledgement");
            } else {
                assert!(answer.to_lowercase().contains("markdown") || answer.to_lowercase().contains(".md"), "local output report must name its actual saved format");
            }
            assert!(rt.state.bot_ui.mode == Mode::Chat && rt.find("chat-input").is_some());
            assert_eq!(rt.state.bot_ui.active, bot);
            assert_eq!(rt.state.chat.current, chat);
        }
    }
}

#[cfg(test)]
#[test]
fn context_read_requires_an_exact_owner_request_and_stays_without_mutating() {
    for words in ["show my tasks for tomorrow", "make a presentation", "explain my outputs", "do not show my tasks", "/task show my tasks", "tampilkan daftar tugas dan hapus semua"] {
        assert!(navigation(words).is_none(), "ordinary or ambiguous request is not navigation: {words}");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    load(&mut app);
    app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
    enter(&mut app, true);
    let bot = app.bot_ui.active;
    let path = dir.path().join("draft-private.txt");
    std::fs::write(&path, "PRIVATE_DRAFT_SENTINEL").unwrap();
    app.chat.docs = vec![super::assistant_attach::read(&path).unwrap()];
    let draft = app.chat.docs[0].text.clone();
    let mut rt = rune::Runtime::new(app, crate::view, (760., 700.), rune::Env::new(true, 1.));
    for _ in 0..24 { rt.frame(1./60.); }
    rt.state.chat.prompt = TextEdit::new("show my outputs");
    for _ in 0..12 { rt.frame(1./60.); }
    rt.click("ask");
    for _ in 0..24 { rt.frame(1./60.); }
    assert!(rt.state.bot_ui.mode == Mode::Chat);
    assert!(rt.find("chat-input").is_some() && rt.find("bot-context-close").is_none());
    assert!(!rt.state.chat.busy());
    assert_eq!(rt.state.chat.docs[0].text,draft);
    assert!(!rt.state.chat.thread.iter().any(|(_,text)| text.contains("PRIVATE_DRAFT_SENTINEL")));
    let chat = rt.state.chat.current;
    rt.state.chat.prompt = TextEdit::new("Unsent draft remains");
    assert!(rt.state.bot_ui.mode == Mode::Chat);
    assert_eq!(rt.state.bot_ui.active,bot);
    assert_eq!(rt.state.chat.current,chat);
    assert_eq!(rt.state.chat.prompt.text,"Unsent draft remains");
    assert_eq!(rt.state.chat.docs[0].text,draft);
    rt.state.chat.history_locked = true;
    assert!(!open_context_request(&mut rt.state,"show my tasks"));
    assert!(rt.state.bot_ui.mode == Mode::Chat);
}
