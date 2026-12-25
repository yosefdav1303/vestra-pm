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
        AMBER, Detail, GREEN, RED, action, boxed, button as button_with, face, heading, hint, ink,
        scroll, title_of, tool,
    },
};
use crate::{App, i18n::t, ui};
mod view;
pub(super) use view::{button, view};

#[derive(Clone, Default)]
struct Shelf {
    paths: Vec<PathBuf>,
}
impl Shelf {
    fn collect_paths(&mut self, paths: &[PathBuf]) {
        for path in paths {
            if !self.paths.contains(path) {
                self.paths.push(path.clone());
            }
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
    shelf.collect_paths(&paths);
    *shared = Arc::new(shelf);
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Files,
    Tasks,
    Confirm(i64),
}

#[derive(Default)]
pub(super) struct Tray {
    snapshot: Arc<Shelf>,
    page: Page,
    previous: Option<Detail>,
    field: TextEdit,
    notice: Option<(String, Instant)>,
    pub(super) hovering: bool,
    missing: Vec<PathBuf>,
    /// Bytes of each file, read with `missing`.
    sizes: Vec<(PathBuf, u64)>,
    checked: Option<Instant>,
    /// Files on their way to a task, then the ones that got there.
    sending: Vec<PathBuf>,
    attached: Vec<PathBuf>,
    pending: Option<mpsc::Receiver<Result<usize, String>>>,
}

impl Tray {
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
        self.snapshot = latest;
        self.show(Page::Files);
        true
    }
    // Index-based actions are valid only against the snapshot the user saw.
    fn change(&mut self, edit: impl FnOnce(&mut Shelf)) {
        if self.sync() {
            self.say("Archive changed. Try again.");
            return;
        }
        let mut shared = SHELF.lock().unwrap();
        if !Arc::ptr_eq(&shared, &self.snapshot) {
            return;
        }
        let mut updated = (**shared).clone();
        edit(&mut updated);
        *shared = Arc::new(updated);
        self.snapshot = shared.clone();
        self.show(Page::Files);
        drop(shared);
        super::focus::wake_windows();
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

/// Whether the tray shows a step past its files, with a way back to them.
pub(super) fn nested(s: &App) -> bool {
    s.island.tray.page != Page::Files
}

pub(super) fn leave(s: &mut App) {
    let tray = &mut s.island.tray;
    tray.show(Page::Files);
    tray.hovering = false;
}

pub(super) fn back(s: &mut App) {
    let tray = &mut s.island.tray;
    if tray.hovering {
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
            }
            s.island.tray.hovering = over;
        })
        .on_drop_move(|_: &mut App, _, tx| {
            tx.set_drop_operation(Some(rune::DragOperation::Copy));
        })
        .on_drop_files(|s: &mut App, paths, tx| {
            island::open_drop(s, tx);
            if s.island.detail != Some(Detail::Tray) {
                open(s);
            }
            let tray = &mut s.island.tray;
            tray.hovering = false;
            if paths.is_empty() || !paths.iter().all(|p| vestra_core::local_file(p)) {
                tray.say("Drop available local files only.");
                return;
            }
            tray.change(|shelf| shelf.collect_paths(paths));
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
    s.island.tray.pending = Some(recv);
    s.island.tray.sending = paths.clone();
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
                let sent = std::mem::take(&mut tray.sending);
                match result.unwrap_or_else(|_| Err("Import failed. Try again.".into())) {
                    Ok(count) => {
                        if count == sent.len() {
                            tray.attached.extend(sent);
                        }
                        if s.notch {
                            if matches!(tray.page, Page::Confirm(_)) {
                                tray.show(Page::Files);
                            }
                            tray.say(&format!("{} · {count}", t("Attached to task")));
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
    if tray.page == Page::Files && !tray.hovering && !tray.snapshot.paths.is_empty() {
        let interval = Duration::from_secs(3);
        if tray.checked.is_none_or(|since| since.elapsed() >= interval) {
            let missing: Vec<_> = tray
                .snapshot
                .paths
                .iter()
                .filter(|path| !vestra_core::local_file(path))
                .cloned()
                .collect();
            changed |= missing != tray.missing;
            tray.missing = missing;
            let sizes: Vec<_> = tray
                .snapshot
                .paths
                .iter()
                .filter_map(|path| Some((path.clone(), std::fs::metadata(path).ok()?.len())))
                .collect();
            changed |= sizes != tray.sizes;
            tray.sizes = sizes;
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
    fn repeated_drop_is_unique_and_removing_one_path_keeps_the_rest() {
        let mut shelf = Shelf::default();
        let one = PathBuf::from("Desktop/brief.txt");
        let two = PathBuf::from("Downloads/price.pdf");
        shelf.collect_paths(&[one.clone(), one.clone()]);
        shelf.collect_paths(&[two.clone()]);
        assert_eq!(shelf.paths, vec![one, two.clone()]);
        shelf.paths.remove(0);
        assert_eq!(shelf.paths, vec![two]);
    }

    #[test]
    fn switching_workspaces_clears_the_shelf() {
        let mut shelf = Shelf::default();
        shelf.collect_paths(&[PathBuf::from("Desktop/brief.txt")]);
        let mut tray = Tray {
            snapshot: Arc::new(shelf),
            ..Default::default()
        };
        *SHELF.lock().unwrap() = tray.snapshot.clone();
        reset();
        assert!(tray.sync());
        assert!(tray.snapshot.paths.is_empty());
    }
}
