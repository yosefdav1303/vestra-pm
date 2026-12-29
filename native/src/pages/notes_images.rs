//! Pictures in a note: a pasted image is saved to Files and the note keeps a
//! `![name](vestra-file:id)` line that points at it.

use std::collections::HashMap;
use std::sync::OnceLock;

use rune::{El, Image, ImageCache, col, el, text};
use rune_kit::Kit;

use super::notes_page::{face, lines};
use super::notes_text as doc;
use crate::App;
use crate::i18n::t;

static CACHE: OnceLock<ImageCache> = OnceLock::new();

pub(super) fn cache() -> &'static ImageCache {
    CACHE.get_or_init(|| ImageCache::new(std::sync::Arc::new(super::focus::wake_windows)))
}

/// Decoded pictures of the open note, by file id.
#[derive(Default)]
pub struct Pictures(HashMap<i64, Image>);

impl Pictures {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn get(&self, id: i64) -> Option<&Image> {
        self.0.get(&id)
    }
}

/// The name and file id an image line points at.
pub fn reference(line: &str) -> Option<(&str, i64)> {
    let rest = line.trim().strip_prefix("![")?;
    let (name, rest) = rest.split_once("](vestra-file:")?;
    let id = rest.strip_suffix(')')?.parse().ok()?;
    Some((name, id))
}

pub use vestra_core::image_line;

/// Widest a picture is drawn on the page, in points.
const PAGE_WIDTH: f32 = 560.0;

/// The picture at the size the page draws it on a display at 200%. A note can hold any number
/// of screenshots, and each one takes about 20 MiB at full size. Animations keep their frames.
pub(super) fn page_picture(name: &str, bytes: Vec<u8>) -> Image {
    if super::files::animated_preview(&super::files::extension(name), &bytes) {
        return cache().load(bytes);
    }
    // Scaling limits the longest side, so a tall picture needs more to keep the page's width.
    let tall = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .map_or(1.0, |(w, h)| (h as f32 / w.max(1) as f32).max(1.0));
    cache().load_scaled(bytes, PAGE_WIDTH * tall, 2.0)
}

fn stored(s: &App, id: i64) -> Option<(String, Vec<u8>)> {
    let file = s.store.files.iter().find(|file| file.id == id)?;
    let path = file.disk_path(s.store.root.as_ref()?).ok()?;
    Some((file.name.clone(), std::fs::read(path).ok()?))
}

/// The picture previewed large. Its full size is held only while the preview is open.
pub struct Zoom {
    pub id: i64,
    full: Option<Image>,
    ready: bool,
    /// View-only: opening a picture starts fitted and does not change the note or file.
    pub(super) view: rune_kit::ZoomPan,
}

impl Zoom {
    pub fn open(s: &App, id: i64) -> Self {
        Self::new(id, stored(s, id).map(|(_, bytes)| cache().load(bytes)))
    }

    pub(super) fn new(id: i64, full: Option<Image>) -> Self {
        Self {
            id,
            full,
            ready: false,
            view: rune_kit::ZoomPan::new(),
        }
    }

    /// The full picture once it has decoded and the window has been told to redraw.
    pub fn full(&self) -> Option<&Image> {
        self.full.as_ref().filter(|_| self.ready)
    }

    pub(super) fn loading(&self) -> bool {
        self.full.is_some() && !self.ready
    }

    /// True once, when the full picture has decoded.
    pub fn tick(&mut self) -> bool {
        let landed = !self.ready && self.full.as_ref().is_some_and(Image::is_ready);
        self.ready |= landed;
        landed
    }
}

/// The canvas uses a fixed longest side regardless of whether it is drawing the small
/// page preview or full image. Loading the full pixels therefore does not reset magnification.
pub(super) fn view_size(image: &Image) -> Option<[f32; 2]> {
    let [w, h] = image.intrinsic_size()?;
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let ratio = 1024.0 / w.max(h);
    Some([(w * ratio).max(1.0), (h * ratio).max(1.0)])
}

/// Lands the full picture of an open preview, in a note or in a task.
pub fn tick_zoom(s: &mut App) -> bool {
    s.nv.zoom.as_mut().is_some_and(Zoom::tick) | s.edits.zoom.as_mut().is_some_and(Zoom::tick)
}

/// Whether a file's name says it is a picture the app can draw.
pub(super) fn is_picture(name: &str) -> bool {
    matches!(
        super::files::extension(name).as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
}

/// A picture file's height for one of its width, read once from its header.
pub(super) fn shape(path: &std::path::Path) -> f32 {
    static SHAPES: OnceLock<std::sync::Mutex<HashMap<std::path::PathBuf, f32>>> = OnceLock::new();
    let shapes = SHAPES.get_or_init(Default::default);
    if let Some(known) = shapes.lock().unwrap().get(path) {
        return *known;
    }
    let read = image::ImageReader::open(path)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.into_dimensions().ok())
        .map_or(0.56, |(w, h)| h as f32 / w.max(1) as f32);
    shapes.lock().unwrap().insert(path.to_owned(), read);
    read
}

/// The first picture attached to a task, small enough for its card.
pub(super) fn cover(s: &App, task: i64) -> Option<(Image, String)> {
    let file = s
        .store
        .attachments
        .iter()
        .filter(|(owner, _)| *owner == task)
        .filter_map(|(_, id)| s.store.files.iter().find(|file| file.id == *id))
        .find(|file| is_picture(&file.name))?;
    let path = file.disk_path(s.store.root.as_ref()?).ok()?;
    Some((cache().file_scaled(path, 320.0, 2.0), file.name.clone()))
}

/// Starts decoding every picture the open note points at and has not loaded yet.
pub fn load(s: &mut App) {
    for line in lines(s) {
        let Some((_, id)) = reference(&line) else {
            continue;
        };
        if s.nv.tools.pictures.0.contains_key(&id) {
            continue;
        }
        if let Some((name, bytes)) = stored(s, id) {
            let image = page_picture(&name, bytes);
            s.nv.tools.pictures.0.insert(id, image);
        }
    }
}

/// Saves a pasted PNG to Files and puts its picture at the block being edited.
/// Saves image bytes of any common type to Files, returning the stored name and id.
pub fn import(s: &mut App, bytes: &[u8], mime: &str, ext: &str) -> Option<(String, i64)> {
    let root = s.store.root.clone()?;
    let name = format!(
        "pasted-{}.{ext}",
        chrono::Local::now().format("%Y-%m-%d-%H-%M-%S")
    );
    let file = s.store.write(|connection| {
        vestra_core::import_file_bytes(&root, connection, &name, mime, bytes, "Notes")
    })?;
    Some((file.name, file.id))
}

pub fn paste(s: &mut App, png: &[u8]) -> bool {
    let Some((name, id)) = import(s, png, "image/png", "png") else {
        return false;
    };
    insert(s, &name, id);
    true
}

/// Drops the note line that points at file `id`; false when the note does not hold it.
pub fn remove(s: &mut App, id: i64) -> bool {
    let all = doc::parts(&s.note_body.text);
    let Some(at) = all
        .iter()
        .position(|part| part.what == doc::What::Picture(id))
    else {
        return false;
    };
    doc::remove(&mut s.note_body, at);
    if !doc::parts(&s.note_body.text).iter().any(|part| part.what == doc::What::Picture(id)) {
        s.nv.tools.pictures.0.remove(&id);
    }
    super::notes::edited(s);
    true
}

/// Puts the stored picture on a line of its own at the caret, with a line under it to go on.
pub fn insert(s: &mut App, name: &str, id: i64) {
    doc::insert_lines(&mut s.note_body, &[image_line(name, id)]);
    super::notes::edited(s);
    load(s);
}

/// The picture block for an image line.
pub fn picture(s: &App, line: &str, k: &Kit) -> El {
    let Some((name, id)) = reference(line) else {
        return el();
    };
    match s.nv.tools.pictures.0.get(&id) {
        Some(image) => col().w_full().py(4.0).child(
            el().w_full()
                .max_w(PAGE_WIDTH)
                .radius(8.0)
                .label(name.to_owned())
                .pixels(image.pixels()),
        ),
        None => el().w_full().py(6.0).child(
            text(format!("{} {name}", t("Image not found:")))
                .font(face(13.0, 400.0))
                .color(k.c.text_faint),
        ),
    }
}
