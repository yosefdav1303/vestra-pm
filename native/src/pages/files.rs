//! Files: folders on the left, the list, and the picked file's details.

use rune::{El, Icon, TextEdit, TextStyle, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};
use vestra_core::FileAsset;

use super::files_actions as act;
use super::parts::{Look, ago, btn, cell, dim, face, search, strong, th, tool};
use crate::i18n::t;
use crate::illus::{self, Shape};
use crate::ui::{self, Finish};
use crate::{App, Page};

const FOLDERS: [&str; 4] = ["Exports", "Files", "Notes", "Projects"];
const TYPES: [(&str, &Icon); 3] = [
    ("Documents", &ui::NOTES),
    ("Images", &ui::IMAGE),
    ("Spreadsheet", &ui::SHEET),
];
const PREVIEW_CHARS: usize = 1200;

#[derive(Default)]
pub struct FilesView {
    pub pdf: super::pdf_tools::View,
    pub term: rune::TextEdit,
    pub folder: Option<String>,
    pub kind: Option<usize>,
    pub project: Option<i64>,
    /// 0 newest, 1 name, 2 size.
    pub sort: u8,
    /// Rows instead of cards.
    pub rows: bool,
    pub picked: Option<i64>,
    pub edit: super::files_actions::Edit,
    /// The last thing an action reported, such as "Location copied".
    pub said: Option<String>,
}

pub(super) fn size(bytes: i64) -> String {
    match bytes {
        ..1024 => format!("{bytes} B"),
        ..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

pub(super) fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default()
}

/// 0 documents, 1 images, 2 spreadsheets, 3 anything else.
fn kind(file: &FileAsset) -> usize {
    match extension(&file.name).as_str() {
        "md" | "markdown" | "txt" | "log" | "json" | "pdf" => 0,
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" => 1,
        "csv" | "xls" | "xlsx" => 2,
        _ if file.mime_type.contains("pdf") => 0,
        _ => 3,
    }
}

/// The glyph and colour a file's name earns, shared with the Notch.
pub(super) fn kind_mark(name: &str) -> (&'static Icon, u32) {
    match extension(name).as_str() {
        "pdf" => (&ui::NOTES, 0xe5636b),
        "csv" | "xls" | "xlsx" | "ods" => (&ui::SHEET, 0x3fa66a),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "ico" | "heic" => {
            (&ui::IMAGE, 0x8f78e6)
        }
        "zip" | "rar" | "7z" | "tar" | "gz" => (&ui::ARCHIVE, 0xdfa02c),
        "mp3" | "wav" | "m4a" | "ogg" | "flac" | "aac" => (&ui::MUSIC, 0x22a5bb),
        "mp4" | "mov" | "mkv" | "avi" | "webm" => (&ui::PLAY, 0xe2566b),
        _ => (&ui::NOTES, 0x4a86ea),
    }
}

/// The glyph, colour and drawing of a file.
fn mark(file: &FileAsset) -> (&'static Icon, u32, Shape) {
    let (glyph, tone) = kind_mark(&file.name);
    let shape = match extension(&file.name).as_str() {
        "csv" | "xls" | "xlsx" | "ods" => Shape::Bars,
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" => Shape::Card,
        "zip" | "rar" | "7z" | "tar" | "gz" => Shape::Drawer,
        "mp3" | "wav" | "m4a" | "ogg" | "flac" => Shape::Steps,
        _ => Shape::Sheets,
    };
    (glyph, tone, shape)
}

fn page_mark(page: &vestra_core::Note) -> El {
    let (glyph, tone) = ui::folder_mark(&page.folder);
    ui::tile(glyph, tone, 20.0)
}

fn file_tile(file: &FileAsset, size: f32) -> El {
    let (glyph, tone, _) = mark(file);
    ui::tile(glyph, tone, size)
}

fn inside(file: &FileAsset, folder: &str) -> bool {
    file.folder == folder
        || file
            .folder
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub(super) fn open_file(s: &mut App, relative: &str, parent: bool) {
    let Some(root) = s.store.root.clone() else { return };
    let opened = s
        .store
        .files
        .iter()
        .find(|file| file.relative_path == relative)
        .map(|file| file.disk_path(&root))
        .unwrap_or_else(|| vestra_core::file_asset_path(&root, relative))
        .and_then(|path| {
            if parent {
                vestra_core::reveal_in_os(&path)
            } else {
                vestra_core::open_in_os(&path)
            }
        });
    if let Err(error) = opened {
        s.store.error = Some(error);
    }
}

fn open_folder(s: &mut App, name: &str) {
    let Some(root) = &s.store.root else { return };
    if let Err(error) = vestra_core::open_in_os(&root.join(name)) {
        s.store.error = Some(error);
    }
}

fn visible(s: &App) -> Vec<&FileAsset> {
    let needle = s.fv.term.text.trim().to_lowercase();
    let mut files: Vec<&FileAsset> = s
        .store
        .files
        .iter()
        .filter(|file| {
            s.fv.folder
                .as_deref()
                .is_none_or(|folder| inside(file, folder))
        })
        .filter(|file| s.fv.kind.is_none_or(|wanted| kind(file) == wanted))
        .filter(|file| s.fv.project.is_none() || file.project_id == s.fv.project)
        .filter(|file| {
            needle.is_empty()
                || format!("{} {}", file.name, file.mime_type)
                    .to_lowercase()
                    .contains(&needle)
        })
        .collect();
    match s.fv.sort {
        1 => files.sort_by_key(|file| file.name.to_lowercase()),
        2 => files.sort_by_key(|file| std::cmp::Reverse(file.size_bytes)),
        _ => files.sort_by_key(|file| std::cmp::Reverse(file.updated_at)),
    }
    files
}

fn nav_item(mark: El, name: String, count: Option<usize>, on: bool, k: &Kit) -> El {
    let ink = if on { k.c.text_base } else { k.c.text_muted };
    let mut item = row()
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(name.clone())
        .focusable(true)
        .press_on_return()
        .child(mark)
        .child(
            text(name)
                .font(face(13.0, 500.0))
                .color(ink)
                .truncate()
                .grow(1.0)
                .w(0.0),
        );
    if on {
        item = item.fill(k.c.layer_02);
    }
    if let Some(count) = count {
        item = item.child(
            text(count.to_string())
                .font(face(12.0, 500.0))
                .color(k.c.text_faint),
        );
    }
    item
}

fn nav(s: &App, k: &Kit) -> El {
    let files = &s.store.files;
    let glyph = |glyph: &'static Icon, on: bool| {
        icon(glyph, 15.0).color(if on { k.c.text_base } else { k.c.text_faint })
    };
    let every = s.fv.folder.is_none() && s.fv.kind.is_none() && s.fv.project.is_none();
    let mut side = col()
        .w(196.0)
        .h_full()
        .px(10.0)
        .py(14.0)
        .gap(1.0)
        .scroll(rune::ScrollSpec::default())
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted)
        .child(el().px(8.0).pb(6.0).child(ui::eyebrow(t("Folders"), k)))
        .child(
            nav_item(
                glyph(&ui::FOLDER, every),
                t("All files").to_owned(),
                Some(files.len()),
                every,
                k,
            )
            .key("files-all")
            .on_press(|s: &mut App| {
                (s.fv.folder, s.fv.kind, s.fv.project) = (None, None, None);
            }),
        );
    let mut names: Vec<String> = FOLDERS.iter().map(|name| (*name).to_owned()).collect();
    let known = s.store.folders.iter();
    for folder in known.chain(files.iter().map(|file| &file.folder)) {
        if !folder.is_empty() && !names.contains(folder) {
            names.push(folder.clone());
        }
    }
    names.sort();
    for name in names {
        if let Some(field) = act::folder_rename_field(s, &name, k) {
            side = side.child(field);
            continue;
        }
        let count = files.iter().filter(|file| inside(file, &name)).count();
        let on = s.fv.folder.as_deref() == Some(&name);
        let pick = name.clone();
        let editing = name.clone();
        side = side.child(
            row()
                .w_full()
                .center_y()
                .hover_group()
                .child(
                    nav_item(glyph(&ui::FOLDER, on), name.clone(), Some(count), on, k)
                        .key(format!("files-folder-{name}"))
                        .grow(1.0)
                        .w(0.0)
                        .on_press(move |s: &mut App| s.fv.folder = Some(pick.clone())),
                )
                .child(
                    el().size(24.0, 24.0)
                        .center()
                        .radius(5.0)
                        .hover_fill(k.c.hover)
                        .role("button")
                        .label(format!("{} {}", t("Rename"), name))
                        .focusable(true)
                        .press_on_return()
                        .group_opacity(0.0, 1.0)
                        .key(format!("files-folder-edit-{name}"))
                        .child(icon(&ui::PENCIL, 11.0).color(k.c.text_muted))
                        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                            // The field starts on the folder's own name, not the whole
                            // path — that is the part a rename changes.
                            let leaf = editing
                                .rsplit_once('/')
                                .map_or(editing.clone(), |(_, leaf)| leaf.to_owned());
                            s.fv.edit = super::files_actions::Edit::FolderRename(
                                editing.clone(),
                                TextEdit::new(leaf),
                            );
                            tx.focus("files-folder-rename", false);
                        }),
                ),
        );
    }
    side = side.child(act::new_folder(s, k));
    let projects: Vec<_> = s
        .store
        .projects
        .iter()
        .map(|project| {
            let count = files
                .iter()
                .filter(|file| file.project_id == Some(project.id))
                .count();
            (project, count)
        })
        .filter(|(_, count)| *count > 0)
        .collect();
    let heading = |words| {
        el().px(8.0)
            .pt(16.0)
            .pb(6.0)
            .child(ui::eyebrow(words, k))
    };
    if !projects.is_empty() {
        side = side.child(heading(t("By project")));
    }
    for (project, count) in projects {
        let id = project.id;
        let on = s.fv.project == Some(id);
        side = side.child(
            nav_item(
                ui::project_tile(project, 18.0),
                project.name.clone(),
                Some(count),
                on,
                k,
            )
            .key(format!("files-project-{id}"))
            .on_press(move |s: &mut App| s.fv.project = if on { None } else { Some(id) }),
        );
    }
    side = side.child(heading(t("Type")));
    for (index, (name, mark)) in TYPES.into_iter().enumerate() {
        let on = s.fv.kind == Some(index);
        side = side.child(
            nav_item(glyph(mark, on), t(name).to_owned(), None, on, k)
                .key(format!("files-type-{index}"))
                .on_press(move |s: &mut App| {
                    s.fv.kind = if on { None } else { Some(index) };
                }),
        );
    }
    // What fills the workspace, by kind of file, largest first.
    let mut kinds: Vec<(u32, i64)> = Vec::new();
    for file in files {
        let tone = mark(file).1;
        match kinds.iter_mut().find(|(known, _)| *known == tone) {
            Some((_, bytes)) => *bytes += file.size_bytes,
            None => kinds.push((tone, file.size_bytes)),
        }
    }
    kinds.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    let total: i64 = files.iter().map(|file| file.size_bytes).sum();
    let mut share = row().w_full().h(6.0).gap(2.0);
    if total == 0 {
        share = share.child(el().w_full().h(6.0).radius(2.0).fill(k.c.layer_02));
    }
    for (tone, bytes) in kinds.into_iter().filter(|_| total > 0) {
        share = share.child(
            el().grow((bytes as f32 / total as f32).max(0.02))
                .w(0.0)
                .h(6.0)
                .radius(2.0)
                .fill(ui::solid(tone)),
        );
    }
    side.child(spacer()).child(
        col()
            .w_full()
            .px(8.0)
            .pt(16.0)
            .gap(7.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .child(
                        text(t("By type"))
                            .font(face(12.0, 400.0))
                            .color(k.c.text_muted),
                    )
                    .child(spacer())
                    .child(
                        text(size(total))
                            .font(face(12.0, 500.0))
                            .color(k.c.text_faint),
                    ),
            )
            .child(share),
    )
}

fn list(s: &App, files: &[&FileAsset], current: Option<i64>, k: &Kit) -> El {
    let mut table = ui::bezel(k).w_full().child(
        ui::table_head(k)
            .w_full()
            .child(th(t("Name"), 0.0, false, k).min_w(102.0))
            .child(th(t("Type"), 64.0, false, k))
            .child(th(t("Size"), 78.0, false, k))
            .child(th(t("Modified"), 89.0, false, k))
            .child(th("Folder", 84.0, false, k))
            .child(th("", 84.0, true, k)),
    );
    for (index, file) in files.iter().enumerate() {
        let id = file.id;
        let missing = file.availability != "available";
        let (first, second, third) = (
            file.relative_path.clone(),
            file.relative_path.clone(),
            file.relative_path.clone(),
        );
        let ext = extension(&file.name).to_uppercase();
        let mut line = row()
            .key(format!("file-{id}"))
            .w_full()
            .hover_fill(k.c.hover);
        if index > 0 {
            line = line.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted);
        }
        if current == Some(id) {
            line = line.fill(k.c.text_base.alpha(0.04));
        }
        let act = |glyph: &'static Icon, label: &'static str| {
            let item = tool(glyph, t(label), false, k);
            if missing { item.opacity(0.4) } else { item }
        };
        let (mut open, mut reveal) = (
            act(&ui::EXTERNAL, "Open").key(format!("file-open-{id}")),
            act(&ui::FOLDER_SEARCH, "Show in folder").key(format!("file-reveal-{id}")),
        );
        if !missing {
            open = open.on_press(move |s: &mut App| open_file(s, &second, false));
            reveal = reveal.on_press(move |s: &mut App| open_file(s, &third, true));
        }
        table = table.child(
            line.child(
                cell(0.0, 40.0, false, k)
                    .min_w(102.0)
                    .key(format!("file-name-{id}"))
                    .role("button")
                    .label(file.name.clone())
                    .on_press(move |s: &mut App| s.fv.picked = Some(id))
                    .on_double_press(move |s: &mut App| open_file(s, &first, false))
                    .child(file_tile(file, 24.0))
                    .child(strong(file.name.clone(), k)),
            )
            .child(cell(64.0, 40.0, false, k).child(dim(
                if ext.is_empty() {
                    "–".to_owned()
                } else {
                    ext
                },
                k,
            )))
            .child(cell(78.0, 40.0, false, k).child(dim(size(file.size_bytes), k)))
            .child(cell(89.0, 40.0, false, k).child(dim(ago(file.updated_at), k)))
            .child(cell(84.0, 40.0, false, k).child(dim(
                if file.folder.is_empty() {
                    "Files".to_owned()
                } else {
                    file.folder.clone()
                },
                k,
            )))
            .child(cell(84.0, 40.0, true, k).gap(2.0).child(open).child(reveal)),
        );
    }
    let _ = s;
    table
}

fn cards(s: &App, files: &[&FileAsset], current: Option<i64>, k: &Kit) -> El {
    let mut grid = col().w_full().gap(12.0);
    for chunk in files.chunks(3) {
        let mut line = row().w_full().gap(12.0);
        for index in 0..3 {
            let Some(file) = chunk.get(index) else {
                line = line.child(el().grow(1.0).w(0.0).padding(4.0));
                continue;
            };
            let id = file.id;
            let relative = file.relative_path.clone();
            let (_, tone, shape) = mark(file);
            let project = s
                .store
                .projects
                .iter()
                .find(|project| Some(project.id) == file.project_id);
            let mut picture = illus::stage(shape, tone, 126.0, k)
                .child(file_tile(file, 24.0).absolute(8.0, 8.0));
            if let Some(project) = project {
                picture = picture.child(
                    row()
                        .w_full()
                        .px(8.0)
                        .absolute(0.0, 8.0)
                        .child(spacer())
                        .child(ui::project_tile(project, 20.0)),
                );
            }
            let missing = file.availability != "available";
            let mut item = col()
                .key(format!("file-card-{id}"))
                .grow(1.0)
                .w(0.0)
                .padding(4.0)
                .radius(14.0)
                .surface(k)
                .role("button")
                .label(file.name.clone())
                .on_press(move |s: &mut App| s.fv.picked = Some(id))
                .on_double_press(move |s: &mut App| open_file(s, &relative, false))
                .child(picture)
                .child(
                    col()
                        .w_full()
                        .px(8.0)
                        .pt(8.0)
                        .pb(4.0)
                        .child(strong(file.name.clone(), k).w_full())
                        .child(
                            text(format!(
                                "{}, {}",
                                size(file.size_bytes),
                                ago(file.updated_at)
                            ))
                            .font(face(12.0, 400.0))
                            .color(if missing {
                                k.c.danger.fg
                            } else {
                                k.c.text_faint
                            }),
                        ),
                );
            if current == Some(id) {
                item = item.border(1.0, k.c.text_base);
            }
            line = line.child(item);
        }
        grid = grid.child(line);
    }
    grid
}

/// The first lines of a text file, or why there is nothing to show.
fn preview(s: &App, file: &FileAsset) -> Result<String, String> {
    let root = s.store.root.as_ref().ok_or_else(String::new)?;
    let path = file.disk_path(root)?;
    if !matches!(
        extension(&file.name).as_str(),
        "md" | "markdown" | "txt" | "log" | "json" | "csv"
    ) {
        std::fs::metadata(&path).map_err(|error| error.to_string())?;
        return Err(t("Preview not available.").to_owned());
    }
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    preview_text(file).map_err(|error| error.to_string())
}

fn preview_text(reader: impl std::io::Read) -> std::io::Result<String> {
    use std::io::Read;

    let mut bytes = Vec::new();
    reader
        .take((PREVIEW_CHARS * 4) as u64)
        .read_to_end(&mut bytes)?;
    let words = match std::str::from_utf8(&bytes) {
        Ok(words) => words,
        Err(error) if error.error_len().is_none() && bytes.len() == PREVIEW_CHARS * 4 => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap()
        }
        Err(error) => return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, error)),
    };
    Ok(words.chars().take(PREVIEW_CHARS).collect())
}

#[test]
fn text_preview_bounds_reads_and_keeps_whole_characters() {
    let text = format!("a{}", "📁".repeat(PREVIEW_CHARS * 2));
    let mut reader = std::io::Cursor::new(text.as_bytes());
    let preview = preview_text(&mut reader).unwrap();
    assert_eq!(
        preview,
        text.chars().take(PREVIEW_CHARS).collect::<String>()
    );
    assert_eq!(reader.position(), (PREVIEW_CHARS * 4) as u64);
    assert!(preview_text(&b"\xff"[..]).is_err());
}

fn property(name: &str, value: String, k: &Kit) -> El {
    row()
        .w_full()
        .h(32.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(
            el().w(96.0).child(
                text(name.to_owned())
                    .font(face(13.0, 400.0))
                    .color(k.c.text_faint),
            ),
        )
        .child(
            text(value)
                .font(face(13.0, 500.0))
                .color(k.c.text_base)
                .truncate()
                .grow(1.0)
                .w(0.0),
        )
}

pub(super) fn animated_preview(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "gif" => true,
        "webp" => {
            bytes.get(12..16) == Some(b"VP8X") && bytes.get(20).is_some_and(|flags| flags & 2 != 0)
        }
        "png" => {
            let Some(mut chunks) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
                return false;
            };
            while let Some(header) = chunks.first_chunk::<8>() {
                match &header[4..] {
                    b"acTL" => return true,
                    b"IDAT" | b"IEND" => break,
                    _ => {}
                }
                let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
                let Some(rest) = chunks.get(len.saturating_add(12)..) else {
                    break;
                };
                chunks = rest;
            }
            false
        }
        _ => false,
    }
}

#[test]
fn animated_previews_keep_their_frames() {
    assert!(animated_preview("gif", b"GIF89a"));
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\x04tEXtacTL....";
    assert!(!animated_preview("png", png));
    let animated = [png.as_slice(), b"\0\0\0\x08acTL............"].concat();
    assert!(animated_preview("png", &animated));
    assert!(animated_preview("webp", b"RIFF....WEBPVP8X....\x02"));
    assert!(!animated_preview("webp", b"RIFF....WEBPVP8X....\x10"));
    assert!(!animated_preview("webp", b"RIFF"));
}

fn details(s: &App, file: &FileAsset, k: &Kit) -> El {
    let c = &k.c;
    let missing = file.availability != "available";
    let note = |words: String| {
        text(words)
            .font(face(12.0, 400.0).lh(16.0))
            .color(c.text_faint)
            .w_full()
            .wrap()
    };
    let shown = preview(s, file);
    let paper = el()
        .w_full()
        .h(176.0)
        .padding(14.0)
        .radius(10.0)
        .fill(rune::Color::WHITE)
        .border(1.0, c.border_muted);
    // Pictures never read as text: their preview is the image itself, decoded once by the
    // shared cache.
    let ext = extension(&file.name);
    let picture = if matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
    ) {
        s.store.root.as_ref().and_then(|root| {
            file.disk_path(root)
                .ok()
                .and_then(|path| std::fs::read(path).ok())
        })
    } else {
        None
    };
    let (_, tone, shape) = mark(file);
    let paper = if !missing && ext == "pdf" {
        let relative = file.relative_path.clone();
        let external = file.external_path.clone();
        col()
            .w_full()
            .gap(10.0)
            .child(illus::stage(shape, tone, 126.0, k))
            .child(
                btn(
                    Some(&ui::LAYERS),
                    t("Preview in PDF tools"),
                    Look::Outline,
                    false,
                    k,
                )
                .key("file-pdf-tools")
                .on_press(move |s: &mut App| {
                    let Some(root) = &s.store.root else { return };
                    let found = if external.is_empty() {
                        vestra_core::file_asset_path(root, &relative)
                    } else {
                        Ok(std::path::PathBuf::from(&external))
                    };
                    match found {
                        Ok(path) => s.fv.pdf.show(Some(path)),
                        Err(error) => s.store.error = Some(error),
                    }
                }),
            )
    } else if let Some(bytes) = picture {
        let cache = super::notes_images::cache();
        let image = if animated_preview(&ext, &bytes) {
            cache.load(bytes)
        } else {
            cache.load_scaled(bytes, 280., 2.)
        };
        // The pixels element sizes from its width; without a width driver it collapses to
        // nothing, so it fills the paper up to a cap and keeps the picture's aspect.
        paper.clip_rounded(10.0).center().child(
            el().w_full()
                .max_w(280.0)
                .max_h(166.0)
                .pixels(image.pixels()),
        )
    } else {
        match shown {
            Ok(words) => paper.clip_rounded(10.0).child(
                text(words)
                    .font(face(11.0, 400.0).lh(14.5))
                    .color(rune::Color::BLACK.alpha(0.82))
                    .w_full()
                    .wrap(),
            ),
            Err(why) => col()
                .w_full()
                .gap(8.0)
                .child(illus::stage(shape, tone, 140.0, k))
                .child(note(why)),
        }
    };
    let ext = ext.to_uppercase();
    let mut side = col()
        .w(300.0)
        .h_full()
        .padding(16.0)
        .fill(ui::side())
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_muted)
        .child(paper)
        .child(act::name(s, file, k))
        .child(note(format!(
            "{} · {}",
            if ext.is_empty() {
                "File".to_owned()
            } else {
                ext
            },
            size(file.size_bytes)
        )))
        .child(el().h(10.0))
        .child(property(
            t("Folder"),
            if file.folder.is_empty() {
                "Files".to_owned()
            } else {
                file.folder.clone()
            },
            k,
        ))
        .child(property(t("Imported"), ago(file.updated_at), k));
    if let Some(project) = s.store.project_name(file.project_id) {
        side = side.child(property("Project", project.to_owned(), k));
    }
    for &(task_id, file_id) in &s.store.attachments {
        if file_id == file.id
            && let Some(task) = s.store.task(task_id)
        {
            side = side.child(
                property(t("Attached to"), task.title.clone(), k)
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .label(task.title.clone())
                    .on_press(move |s: &mut App| s.edit_task(task_id))
                    .key(format!("file-task-{task_id}")),
            );
        }
    }
    side = side.child(
        el().pt(14.0)
            .pb(6.0)
            .child(ui::eyebrow(t("Location on this computer"), k)),
    );
    if missing {
        side = side.child(
            row()
                .w_full()
                .gap(6.0)
                .pb(6.0)
                .center_y()
                .child(icon(&ui::WARN, 13.0).color(c.danger.fg))
                .child(
                    text(t("This file was moved or deleted outside Vestra."))
                        .font(face(12.0, 400.0))
                        .color(c.danger.fg),
                ),
        );
    }
    let place = if file.location.is_empty() {
        file.relative_path.clone()
    } else {
        file.location.clone()
    };
    side = side
        .child(
            el().w_full()
                .px(10.0)
                .py(8.0)
                .radius(8.0)
                .fill(ui::sunk(k))
                .border(1.0, c.border_muted)
                .child(
                    text(place.clone())
                        .font(TextStyle {
                            family: rune::Family::Mono,
                            ..face(12.0, 400.0).lh(16.0)
                        })
                        .color(c.text_base)
                        .w_full()
                        .wrap_anywhere(),
                ),
        )
        .child(
            row()
                .w_full()
                .pt(6.0)
                .gap(8.0)
                .center_y()
                .child({
                    let place = place.clone();
                    btn(None, t("Copy location"), Look::Outline, true, k)
                        .key("file-copy-location")
                        .on_press_tx(move |s: &mut App, tx: &mut rune::Tx| {
                            act::copy_location(s, tx, place.clone());
                        })
                })
                .children(
                    s.fv.said
                        .clone()
                        .map(|said| text(said).font(face(12.0, 400.0)).color(c.text_faint)),
                ),
        )
        .child(el().pt(14.0).pb(6.0).child(ui::eyebrow(t("Used in"), k)));
    let used: Vec<_> = s
        .store
        .notes
        .iter()
        .filter(|note| note.body.contains(&file.relative_path) || note.body.contains(&file.name))
        .collect();
    if used.is_empty() {
        side = side.child(note(t("Not mentioned on any page yet.").to_owned()));
    }
    for page in used {
        let id = page.id;
        side = side.child(
            row()
                .w_full()
                .min_h(30.0)
                .px(4.0)
                .gap(10.0)
                .center_y()
                .radius(8.0)
                .hover_fill(c.hover)
                .key(format!("file-used-{id}"))
                .on_press(move |s: &mut App| {
                    super::open_note(s, id);
                    s.page = Page::Notes;
                })
                .child(page_mark(page))
                .child(strong(page.title.clone(), k).grow(1.0).w(0.0)),
        );
    }
    let (first, second) = (file.relative_path.clone(), file.relative_path.clone());
    let mut open = btn(Some(&ui::EXTERNAL), t("Open file"), Look::Primary, false, k)
        .key("file-open")
        .grow(1.0)
        .w(0.0);
    let mut reveal = btn(
        Some(&ui::FOLDER_SEARCH),
        t("Show in folder"),
        Look::Outline,
        false,
        k,
    )
    .key("file-reveal");
    if missing {
        (open, reveal) = (open.opacity(0.5), reveal.opacity(0.5));
    } else {
        open = open.on_press(move |s: &mut App| open_file(s, &first, false));
        reveal = reveal.on_press(move |s: &mut App| open_file(s, &second, true));
    }
    side.child(spacer())
        .child(row().w_full().gap(8.0).pt(12.0).child(open).child(reveal))
        .child(act::actions(s, file, k))
        .child(el().pt(8.0).child(note(
            t("Tip: double-click a file in the list to open it.").to_owned(),
        )))
}

pub fn files(s: &App, k: &Kit) -> El {
    if s.fv.pdf.open {
        return super::pdf_tools::draw(s, k);
    }
    let c = &k.c;
    let shown = visible(s);
    let current = shown
        .iter()
        .find(|file| Some(file.id) == s.fv.picked)
        .or(shown.first())
        .copied();
    let target = s.fv.folder.clone().unwrap_or_else(|| "Files".to_owned());
    let folder = target.clone();
    let sort = [t("Newest"), t("Name"), t("Size")][usize::from(s.fv.sort % 3)];
    let bar = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .center_y()
        .child(
            search(
                k,
                156.0,
                TextInput::new(&s.fv.term)
                    .plain()
                    .placeholder(t("Search file names"))
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.fv.term)
                    .build(k)
                    .key("files-search"),
            )
            .grow(1.0),
        )
        .child(
            btn(Some(&ui::SORT), sort, Look::Outline, true, k)
                .key("files-sort")
                .on_press(|s: &mut App| s.fv.sort = (s.fv.sort + 1) % 3),
        )
        .child(
            tool(&ui::GRID, t("Card view"), !s.fv.rows, k)
                .key("files-grid")
                .on_press(|s: &mut App| s.fv.rows = false),
        )
        .child(
            tool(&ui::LIST, t("List view"), s.fv.rows, k)
                .key("files-list")
                .on_press(|s: &mut App| s.fv.rows = true),
        );
    let actions = row()
        .w_full()
        .center_y()
        .px(22.)
        .py(15.)
        .gap(10.)
        .flex_wrap()
        .border_sides([0., 0., 1., 0.], c.border_muted)
        .child(
            text(t("Files"))
                .font(ui::display(22., 500.0))
                .color(c.text_base),
        )
        .child(
            text(format!(
                "{} {} · {}",
                s.store.files.len(),
                if s.store.files.len() == 1 { t("file") } else { t("files") },
                size(s.store.files.iter().map(|file| file.size_bytes).sum())
            ))
            .font(face(13.0, 400.0))
            .color(c.text_muted),
        )
        .child(spacer())
        .child(
            btn(Some(&ui::LAYERS), t("PDF tools"), Look::Outline, false, k)
                .h(32.)
                .key("files-pdf-tools")
                .on_press(|s: &mut App| s.fv.pdf.show(None)),
        )
        .child(
            btn(Some(&ui::FILES), t("Open folder"), Look::Outline, false, k)
                .h(32.)
                .key("files-open-folder")
                .on_press(move |s: &mut App| open_folder(s, &folder)),
        )
        .child(
            btn(Some(&ui::FOLDER), t("Add folder"), Look::Outline, false, k)
                .h(32.)
                .key("files-add-folder")
                .on_press_tx(act::add_folder),
        )
        .child(
            btn(Some(&ui::PLUS), t("Add files"), Look::Primary, false, k)
                .h(32.)
                .key("files-add")
                .on_press_tx(act::add_files),
        );
    let drop = row()
        .key("files-drop")
        .focusable(true)
        .press_on_return()
        .w_full()
        .h(50.0)
        .gap(8.0)
        .center()
        .radius(11.0)
        .fill(ui::sunk(k))
        .border(1.0, c.border_base)
        .border_dash(4.0, 3.0)
        .role("button")
        .label(t("Add files"))
        .on_press_tx(act::add_files)
        .on_drop_files(
            |s: &mut App, paths: &[std::path::PathBuf], _: &mut rune::Tx| {
                act::add_paths(s, paths);
            },
        )
        .child(icon(&ui::UPLOAD_CLOUD, 15.0).color(c.text_faint))
        .child(
            text(format!(
                "{} {target}",
                t("Drop files here or click · goes to folder")
            ))
            .font(face(13.0, 400.0))
            .color(c.text_muted)
            .truncate(),
        );
    let body = if shown.is_empty() {
        el().padding(14.0).child(
            text(t("No files match this filter."))
                .font(face(13.0, 400.0))
                .color(c.text_muted),
        )
    } else if !s.fv.rows {
        cards(s, &shown, current.map(|file| file.id), k)
    } else {
        list(s, &shown, current.map(|file| file.id), k)
    };
    let mut main = col().grow(1.0).w(0.0).h_full().px(20.0).py(16.0).gap(12.0);
    if let Some(error) = &s.store.error {
        main = main.child(
            text(error.clone())
                .font(face(13.0, 400.0))
                .color(c.danger.fg)
                .wrap(),
        );
    }
    main = main
        .child(bar)
        .child(drop)
        .child(el().w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(body));
    let mut content = row()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(nav(s, k))
        .child(main);
    if let Some(file) = current {
        content = content.child(details(s, file, k).scroll(rune::ScrollSpec::default()));
    }
    col()
        .key("page")
        .w_full()
        .h_full()
        .child(actions)
        .child(content)
}
