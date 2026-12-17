//! The open panel belongs to a display. Only file references are shared across displays.
use std::path::PathBuf;
use std::sync::{
    Arc, LazyLock, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit, TextInput};
use vestra_core::Destination;

use super::{
    island,
    notch::{
        AMBER, Detail, action, boxed, divider, face, heading, hint, ink, scroll, title_of, tool,
    },
};
use crate::{App, i18n::t, ui};
mod view;
pub(super) use view::{button, view};

#[derive(Clone, Default)]
struct Pocket {
    name: String,
    paths: Vec<PathBuf>,
}

#[derive(Clone)]
struct Shelf {
    pockets: Vec<Pocket>,
}
impl Default for Shelf {
    fn default() -> Self {
        Self {
            pockets: vec![Pocket {
                name: "Tray".into(),
                paths: vec![],
            }],
        }
    }
}

impl Shelf {
    fn collect_paths(&mut self, index: usize, paths: &[PathBuf], new: bool) -> usize {
        let mut target = index;
        if new {
            let mut n = self.pockets.len();
            loop {
                if let Ok(created) = self.create(&format!("Pocket {n}")) {
                    target = created;
                    break;
                }
                n += 1;
            }
        }
        let pocket = &mut self.pockets[target];
        for path in paths {
            if !pocket.paths.contains(path) {
                pocket.paths.push(path.clone());
            }
        }
        target
    }

    fn create(&mut self, name: &str) -> Result<usize, &'static str> {
        self.check_name(name, None)?;
        self.pockets.push(Pocket {
            name: name.trim().to_owned(),
            paths: vec![],
        });
        Ok(self.pockets.len() - 1)
    }
    fn check_name(&self, name: &str, except: Option<usize>) -> Result<(), &'static str> {
        let name = name.trim().to_lowercase();
        if name.is_empty()
            || self
                .pockets
                .iter()
                .enumerate()
                .any(|(i, p)| Some(i) != except && p.name.to_lowercase() == name)
        {
            return Err("Choose a unique pocket name.");
        }
        Ok(())
    }
    fn transfer(&mut self, from: usize, to: usize, index: usize) {
        let path = self.pockets[from].paths.remove(index);
        if !self.pockets[to].paths.contains(&path) {
            self.pockets[to].paths.push(path);
        }
    }
}

static SHELF: LazyLock<Mutex<Arc<Shelf>>> = LazyLock::new(Default::default);
static IMPORTING: AtomicBool = AtomicBool::new(false);
pub(crate) fn importing() -> bool {
    IMPORTING.load(Ordering::Acquire)
}
pub(crate) fn reset() {
    *SHELF.lock().unwrap() = Arc::default();
}

/// Throwaway local files across the card type colours, so `notch open tray traydemo`
/// photographs the populated queue without a drag and drop.
pub(crate) fn seed_demo() {
    let folder = std::env::temp_dir().join("vestra-tray-demo");
    let _ = std::fs::create_dir_all(&folder);
    let names = [
        "invoice-march.pdf",
        "mockup-v2.png",
        "notes-sprint.docx",
        "budget-2026.xlsx",
        "assets-final.zip",
        "demo-recording.mp4",
        "voice-note.mp3",
        "readme.txt",
    ];
    let mut paths = Vec::new();
    for name in names {
        let path = folder.join(name);
        if !path.exists() {
            let _ = std::fs::write(&path, b"tray demo");
        }
        paths.push(path);
    }
    let mut shared = SHELF.lock().unwrap();
    let mut shelf = (**shared).clone();
    shelf.collect_paths(0, &paths, false);
    *shared = Arc::new(shelf);
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Files,
    Pockets,
    New,
    Rename,
    Delete,
    Move(usize),
    Projects,
    Tasks,
    Confirm(i64),
}

#[derive(Default)]
pub(super) struct Tray {
    snapshot: Arc<Shelf>,
    selected: usize,
    page: Page,
    previous: Option<Detail>,
    field: TextEdit,
    notice: Option<(String, Instant)>,
    pub(super) hovering: bool,
    gesture: Gesture,
    missing: Vec<PathBuf>,
    checked: Option<Instant>,
    pending: Option<mpsc::Receiver<Result<usize, String>>>,
    attaching: bool,
}

impl Tray {
    fn pocket(&self) -> &Pocket {
        &self.snapshot.pockets[self.selected]
    }
    fn show(&mut self, page: Page) {
        self.checked = None;
        self.page = page;
        self.field = TextEdit::default();
        self.notice = None;
    }
    fn say(&mut self, message: &str) {
        self.notice = Some((t(message).to_owned(), Instant::now()));
    }
    fn sync(&mut self) -> bool {
        let latest = SHELF.lock().unwrap().clone();
        if Arc::ptr_eq(&latest, &self.snapshot) {
            return false;
        }
        let name = &self.pocket().name;
        self.selected = latest
            .pockets
            .iter()
            .position(|p| &p.name == name)
            .unwrap_or(0);
        self.snapshot = latest;
        self.show(Page::Files);
        true
    }
    // Index-based actions are valid only against the snapshot the user saw.
    fn change(&mut self, edit: impl FnOnce(&mut Shelf, usize) -> Result<usize, &'static str>) {
        if self.sync() {
            self.say("Tray changed. Try again.");
            return;
        }
        let mut shared = SHELF.lock().unwrap();
        if !Arc::ptr_eq(&shared, &self.snapshot) {
            return;
        }
        let mut updated = (**shared).clone();
        match edit(&mut updated, self.selected) {
            Ok(index) => {
                *shared = Arc::new(updated);
                self.snapshot = shared.clone();
                self.selected = index;
                self.show(Page::Files);
                drop(shared);
                super::focus::wake_windows();
            }
            Err(error) => self.say(error),
        }
    }
}

#[derive(Default)]
struct Gesture {
    last: Option<(Instant, f32)>,
    direction: f32,
    turns: usize,
}
impl Gesture {
    fn moved(&mut self, x: f32) {
        if self.turns >= 3 {
            return;
        }
        if let Some((time, old)) = self.last
            && time.elapsed() < Duration::from_millis(550)
        {
            if (x - old).abs() < 38.0 {
                return;
            }
            let sign = (x - old).signum();
            if sign * self.direction < 0.0 {
                self.turns += 1;
            }
            self.direction = sign;
        } else {
            self.turns = 0;
            self.direction = 0.0;
        }
        self.last = Some((Instant::now(), x));
    }
}

fn open(s: &mut App) {
    s.open = None;
    if s.island.detail != Some(Detail::Tray) {
        s.island.tray.previous = s.island.detail;
        s.island.detail = Some(Detail::Tray);
    }
    s.island.tray.show(Page::Files);
    s.island.tray.sync();
}

pub(super) fn leave(s: &mut App) {
    let tray = &mut s.island.tray;
    tray.show(Page::Files);
    tray.hovering = false;
    tray.gesture = Gesture::default();
}

pub(super) fn back(s: &mut App) {
    let tray = &mut s.island.tray;
    if tray.hovering {
        tray.gesture = Gesture::default();
        tray.hovering = false;
    } else if tray.page == Page::Files {
        s.island.detail = tray.previous.take();
        return;
    }
    tray.show(Page::Files);
}

pub(super) fn drop_target(shape: El) -> El {
    shape
        .on_drop_hover(|s: &mut App, over, tx| {
            if over {
                tx.set_drop_operation(Some(rune::DragOperation::Copy));
                island::open_drop(s, tx);
                open(s);
                s.island.tray.gesture = Gesture::default();
            }
            s.island.tray.hovering = over;
        })
        .on_drop_move(|s: &mut App, point, tx| {
            tx.set_drop_operation(Some(rune::DragOperation::Copy));
            s.island.tray.gesture.moved(point.x);
        })
        .on_drop_files(|s: &mut App, paths, tx| {
            island::open_drop(s, tx);
            if s.island.detail != Some(Detail::Tray) {
                open(s);
            }
            let tray = &mut s.island.tray;
            tray.hovering = false;
            let new = std::mem::take(&mut tray.gesture).turns >= 3;
            if paths.is_empty() || !paths.iter().all(|p| vestra_core::local_file(p)) {
                tray.say("Drop available local files only.");
                return;
            }
            tray.change(|shelf, index| Ok(shelf.collect_paths(index, paths, new)));
            tx.request_poll();
        })
}

fn import(s: &mut App, dest: Destination, paths: Vec<PathBuf>, tx: &mut Tx) {
    let Some(root) = s.store.root.clone() else {
        return;
    };
    if s.store.location_changed() {
        return;
    }
    if s.island.tray.pending.is_some() || IMPORTING.swap(true, Ordering::AcqRel) {
        if s.notch {
            s.island.tray.say("Wait for the file import to finish.");
        } else {
            s.store.error = Some(t("Wait for the file import to finish.").into());
        }
        return;
    }
    let (send, recv) = mpsc::channel();
    s.island.tray.attaching = matches!(dest, Destination::Task { .. });
    s.island.tray.pending = Some(recv);
    std::thread::spawn(move || {
        let db_path = vestra_core::database_path(&root);
        let result = if db_path.is_file() {
            vestra_core::open_database(&db_path)
                .and_then(|mut db| vestra_core::import_files(&root, &mut db, &paths, &dest))
        } else {
            Err("No workspace folder found".into())
        };
        if result.is_ok() {
            crate::store::imported_files();
        }
        IMPORTING.store(false, Ordering::Release);
        let _ = send.send(result);
        super::focus::wake_windows();
    });
    tx.request_poll();
}

pub(super) fn copy_hover(_: &mut App, over: bool, tx: &mut Tx) {
    if over {
        tx.set_drop_operation(Some(rune::DragOperation::Copy));
    }
}

pub(super) fn attach(s: &mut App, id: i64, paths: &[PathBuf], tx: &mut Tx) {
    if let Some(task) = s.store.task(id) {
        import(s, Destination::task(task), paths.to_vec(), tx);
    }
}

pub(crate) fn tick(s: &mut App, tx: &mut Tx) -> bool {
    let tray = &mut s.island.tray;
    if s.store.location_changed() {
        *tray = Default::default();
        s.island.detail = None;
        return true;
    }
    let mut changed = false;
    if let Some(receiver) = &tray.pending {
        match receiver.try_recv() {
            Err(mpsc::TryRecvError::Empty) => tx.wake_after(Duration::from_millis(125)),
            result => {
                tray.pending = None;
                changed = true;
                match result.unwrap_or_else(|_| Err("Import failed. Try again.".into())) {
                    Ok(count) => {
                        if s.notch {
                            if matches!(tray.page, Page::Projects | Page::Confirm(_)) {
                                tray.show(Page::Files);
                            }
                            let message = if tray.attaching {
                                t("Attached to task")
                            } else {
                                t("Saved to Files")
                            };
                            tray.say(&format!("{message} · {count}"));
                        }
                    }
                    Err(error) => {
                        if s.notch {
                            tray.say(&error)
                        } else {
                            s.store.error = Some(t(&error).into());
                        }
                    }
                }
            }
        }
    }
    if s.island.detail != Some(Detail::Tray) || !s.island.shell.open() {
        return changed;
    }
    changed |= tray.sync();
    if tray.page == Page::Files && !tray.hovering && !tray.pocket().paths.is_empty() {
        let interval = Duration::from_secs(3);
        if tray.checked.is_none_or(|since| since.elapsed() >= interval) {
            let missing: Vec<_> = tray
                .pocket()
                .paths
                .iter()
                .filter(|path| !vestra_core::local_file(path))
                .cloned()
                .collect();
            changed |= missing != tray.missing;
            tray.missing = missing;
            tray.checked = Some(Instant::now());
        }
        tx.wake_after(interval);
    }
    if let Some((_, since)) = &tray.notice {
        let left = Duration::from_secs(3).saturating_sub(since.elapsed());
        if left.is_zero() {
            tray.notice = None;
            changed = true;
        } else {
            tx.wake_after(left);
        }
    }
    changed
}

pub(super) fn attachments(s: &App, task: i64, k: &Kit) -> El {
    let mut list = ui::card(k)
        .w_full()
        .px(10.0)
        .py(10.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(icon(&ui::PAPERCLIP, 16.0).color(k.c.text_muted))
                .child(ui::muted(t("Attachments"), k))
                .child(ui::label(t("Drop files here"), k)),
        )
        .on_drop_hover(copy_hover)
        .on_drop_files(move |s: &mut App, paths, tx| attach(s, task, paths, tx))
        .key("task-attachments");
    for &(id, file) in &s.store.attachments {
        if id != task {
            continue;
        }
        let Some(asset) = s.store.files.iter().find(|f| f.id == file) else {
            continue;
        };
        let path = asset.relative_path.clone();
        list = list.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(asset.name.clone())
                                .font(k.ty.ui)
                                .color(k.c.text_base)
                                .truncate(),
                        )
                        .role("button")
                        .focusable(true)
                        .press_on_return()
                        .label(asset.name.clone())
                        .on_press(move |s: &mut App| super::files::open_file(s, &path, false)),
                )
                .child(
                    Button::new(t("Detach"))
                        .variant(ButtonVariant::Outline)
                        .on_press(move |s: &mut App| {
                            s.store.write(|db| vestra_core::detach_file(db, task, file));
                        })
                        .build(k),
                )
                .key(format!("attachment-{file}")),
        );
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pockets_isolate_same_names_and_remove_only_references() {
        let mut shelf = Shelf::default();
        let a = shelf.create("Client A").unwrap();
        let b = shelf.create("Client B").unwrap();
        assert!(shelf.create(" CLIENT a ").is_err());
        let one = PathBuf::from("Downloads/price.pdf");
        let two = PathBuf::from("Documents/price.pdf");
        shelf.pockets[a].paths.push(one.clone());
        shelf.pockets[b].paths.push(two.clone());
        shelf.transfer(a, b, 0);
        assert!(shelf.pockets[a].paths.is_empty());
        assert_eq!(shelf.pockets[b].paths, vec![two, one]);
        shelf.pockets.remove(b);
        assert!(shelf.pockets[0].paths.is_empty());
    }

    #[test]
    fn repeated_drop_is_unique_and_switching_workspaces_clears_the_shelf() {
        let mut shelf = Shelf::default();
        let source = PathBuf::from("Desktop/brief.txt");
        let paths = [source.clone(), source];
        let target = shelf.collect_paths(0, &paths, true);
        shelf.collect_paths(target, &paths, false);
        assert_eq!(shelf.pockets[target].paths.len(), 1);
        let mut tray = Tray {
            snapshot: Arc::new(shelf),
            selected: target,
            ..Default::default()
        };
        *SHELF.lock().unwrap() = tray.snapshot.clone();
        reset();
        assert!(tray.sync());
        assert_eq!(tray.selected, 0);
        assert_eq!(tray.snapshot.pockets.len(), 1);
        assert!(tray.pocket().paths.is_empty());
    }

    #[test]
    fn three_deliberate_reversals_preview_a_new_pocket() {
        let mut gesture = Gesture::default();
        for x in [0., 2., 5., -5., 1., 3., 45., 90., 140., 85., 140.] {
            gesture.moved(x);
        }
        assert_eq!(gesture.turns, 2);
        gesture.moved(80.);
        assert_eq!(gesture.turns, 3);
    }
}
