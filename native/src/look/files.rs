//! Folders and documents on this computer, as short text for the model.

use super::{blocked, reader, secret_name, shown, without_secrets};
use crate::i18n::t;
use chrono::{DateTime, Local};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Entries of a folder that are listed, files a search opens, and files it names.
const LISTED: usize = 150;
const NAMED: usize = 20;
/// Letters of one document that go to the model.
const TEXT: usize = 14_000;
const DEEPEST: usize = 8;
const MOST: usize = 80_000;
/// How long the walk and the reading may take.
const WALK: Duration = Duration::from_secs(8);
const OPEN: Duration = Duration::from_secs(12);
/// Folders of programs and caches, which hold thousands of files and nothing of the user's.
const HEAVY: [&str; 6] = ["node_modules", "venv", "__pycache__", "program files", "program files (x86)", "onedrivetemp"];
/// The same beside the files of a program. Anywhere else the user gave a folder this name.
const BUILT: [&str; 4] = ["target", "dist", "build", "vendor"];
const PROGRAM: [&str; 9] = [
    "package.json", "cargo.toml", "composer.json", "go.mod", "pom.xml", "build.gradle", "cmakelists.txt", "makefile", "pyproject.toml",
];

struct Entry {
    path: PathBuf,
    folder: bool,
    size: u64,
    changed: Option<SystemTime>,
}

impl Entry {
    fn name(&self) -> String {
        self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn date(&self) -> String {
        let at = self.changed.map(DateTime::<Local>::from);
        at.map(|at| at.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
    }

    fn line(&self, name: &str) -> String {
        match self.folder {
            true => format!("[folder] {name} | {}", self.date()),
            false => format!("{name} | {} | {}", size(self.size), self.date()),
        }
    }
}

pub(super) fn size(bytes: u64) -> String {
    match bytes {
        0..1_024 => format!("{bytes} B"),
        1_024..1_048_576 => format!("{} KB", bytes / 1_024),
        1_048_576..1_073_741_824 => format!("{:.1} MB", bytes as f64 / 1_048_576.),
        _ => format!("{:.1} GB", bytes as f64 / 1_073_741_824.),
    }
}

/// What the system hides from the user stays hidden from the bot.
#[cfg(windows)]
fn hidden(info: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    info.file_attributes() & 0x6 != 0
}

#[cfg(not(windows))]
fn hidden(_: &std::fs::Metadata) -> bool {
    false
}

/// A file that only lives in the cloud would be downloaded just by opening it.
#[cfg(windows)]
fn away(info: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    info.file_attributes() & 0x0040_1000 != 0
}

#[cfg(not(windows))]
fn away(_: &std::fs::Metadata) -> bool {
    false
}

/// What stands directly in a folder. Links are left out, so nothing leads outside of it. The
/// second value counts what was kept back.
fn inside(folder: &Path) -> Result<(Vec<Entry>, usize), String> {
    let mut kept_back = 0;
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|error| error.to_string())?.flatten() {
        let Ok(info) = entry.metadata() else { continue };
        if secret_name(&entry.file_name().to_string_lossy()) {
            kept_back += usize::from(!entry.file_name().to_string_lossy().starts_with('.'));
            continue;
        }
        if info.is_symlink() || hidden(&info) {
            continue;
        }
        found.push(Entry { path: entry.path(), folder: info.is_dir(), size: info.len(), changed: info.modified().ok() });
    }
    Ok((found, kept_back))
}

pub(super) fn list(folder: &Path) -> Result<String, String> {
    let (mut found, kept_back) = inside(folder)?;
    found.sort_by(|a, b| b.changed.cmp(&a.changed));
    let folders = found.iter().filter(|entry| entry.folder).count();
    let total: u64 = found.iter().filter(|entry| !entry.folder).map(|entry| entry.size).sum();
    let mut lines = vec![format!(
        "Folder {}: {folders} folders, {} files, {} in files directly inside. Newest first.",
        shown(folder),
        found.len() - folders,
        size(total)
    )];
    lines.extend(found.iter().take(LISTED).map(|entry| entry.line(&entry.name())));
    if found.len() > LISTED {
        lines.push(format!("… and {} more, not listed", found.len() - LISTED));
    }
    if kept_back > 0 {
        lines.push(format!("{kept_back} items are not shown, because their names stand for passwords or keys."));
    }
    Ok(lines.join("\n"))
}

fn terms(words: &str) -> Vec<String> {
    const SMALL: [&str; 22] = [
        "file", "files", "berkas", "dokumen", "document", "yang", "dan", "atau", "the", "and", "for", "untuk", "dari", "di", "of",
        "in", "a", "my", "saya", "gue", "tentang", "about",
    ];
    let lower = words.to_lowercase();
    let all: Vec<String> = lower.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_owned).collect();
    let kept: Vec<String> = all.iter().filter(|word| word.len() > 1 && !SMALL.contains(&word.as_str())).cloned().collect();
    if kept.is_empty() { all } else { kept }
}

fn readable(name: &str) -> bool {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase()).unwrap_or_default();
    ["txt", "md", "markdown", "csv", "tsv", "json", "html", "htm", "xml", "log", "ini", "yml", "yaml", "pdf", "docx", "xlsx"]
        .contains(&kind.as_str())
}

/// Every file below the folders, as far as time allows. The second value says whether all of
/// them were seen.
fn walk(folders: &[PathBuf], stopped: &dyn Fn() -> bool) -> (Vec<Entry>, bool) {
    let until = Instant::now() + WALK;
    let mut open: VecDeque<(PathBuf, usize)> = folders.iter().map(|folder| (folder.clone(), 0)).collect();
    let mut files = Vec::new();
    while let Some((folder, depth)) = open.pop_front() {
        if stopped() || Instant::now() > until || files.len() > MOST {
            return (files, false);
        }
        let Ok((found, _)) = inside(&folder) else { continue };
        let named = |entry: &Entry, names: &[&str]| names.contains(&entry.name().to_lowercase().as_str());
        let program = found.iter().any(|entry| !entry.folder && named(entry, &PROGRAM));
        for entry in found {
            if !entry.folder {
                files.push(entry);
            } else if depth < DEEPEST && !named(&entry, &HEAVY) && !(program && named(&entry, &BUILT)) {
                open.push_back((entry.path, depth + 1));
            }
        }
    }
    (files, true)
}

/// Files whose name or text holds the words, the best first, with the lines that match. The
/// second value says whether there are any.
pub(super) fn find(folders: &[PathBuf], words: &str, stopped: &dyn Fn() -> bool) -> Result<(String, bool), String> {
    let terms = terms(words);
    if terms.is_empty() || folders.is_empty() {
        return Err(t("Say which words the file holds.").to_owned());
    }
    let (files, whole) = walk(folders, stopped);
    let named = |entry: &Entry| {
        let name = entry.name().to_lowercase();
        let place = entry.path.parent().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
        terms.iter().map(|term| if name.contains(term) { 3 } else { usize::from(place.contains(term)) }).sum::<usize>()
    };
    let mut ranked: Vec<(usize, &Entry)> = files.iter().map(|entry| (named(entry), entry)).collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.changed.cmp(&a.1.changed)));
    // Names first. What is left of the time goes to the text of the newest documents.
    let until = Instant::now() + OPEN;
    let mut reader = reader::Reader::default();
    let mut hits: Vec<(usize, &Entry, String)> = Vec::new();
    let (mut opened, mut all) = (0, true);
    for (points, entry) in &ranked {
        if stopped() {
            return Err(t("Stopped").to_owned());
        }
        let good = *points >= terms.len() * 3;
        if Instant::now() > until || opened >= 400 {
            all = false;
            if *points == 0 {
                break;
            }
        }
        let small = entry.size <= reader::LARGEST / if *points == 0 { 4 } else { 1 };
        let here = std::fs::metadata(&entry.path).is_ok_and(|info| !away(&info));
        let text = if readable(&entry.name()) && small && here && Instant::now() < until {
            opened += 1;
            reader.text(&entry.path).unwrap_or_default()
        } else {
            String::new()
        };
        let (held, lines) = matching(&text, &terms);
        if good || held == terms.len() || points + held * 2 >= terms.len() * 2 && *points > 0 {
            hits.push((points + held * 2, *entry, lines));
        }
        if hits.len() >= NAMED * 2 {
            all = false;
            break;
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.changed.cmp(&a.1.changed)));
    let places: Vec<_> = folders.iter().map(|folder| shown(folder)).collect();
    let mut lines = vec![format!(
        "Files in {} that fit: {} found among {} files.",
        places.join(", "),
        hits.len(),
        files.len()
    )];
    for (_, entry, text) in hits.iter().take(NAMED) {
        lines.push(entry.line(&shown(&entry.path)));
        lines.extend(text.lines().map(|line| format!("    {line}")));
    }
    if !whole || !all {
        lines.push("Not every file could be checked in time. A smaller folder gives a complete answer.".to_owned());
    }
    Ok((lines.join("\n"), !hits.is_empty()))
}

/// How many of the words a text holds, and the lines that hold them.
fn matching(text: &str, terms: &[String]) -> (usize, String) {
    if text.is_empty() {
        return (0, String::new());
    }
    let lower = text.to_lowercase();
    let held = terms.iter().filter(|term| lower.contains(term.as_str())).count();
    if held == 0 {
        return (0, String::new());
    }
    let safe = without_secrets(text);
    let lines = safe.lines().filter(|line| {
        let line = line.to_lowercase();
        terms.iter().any(|term| line.contains(term.as_str()))
    });
    let shown: Vec<String> = lines.take(4).map(|line| line.trim().chars().take(220).collect()).collect();
    (held, shown.join("\n"))
}

/// The text of one document. Of a long one, the start and the parts the question is about.
pub(super) fn text(file: &Path, asked: &str) -> Result<String, String> {
    if blocked(file) {
        return Err(t(super::KEPT).to_owned());
    }
    let info = std::fs::metadata(file).map_err(|error| error.to_string())?;
    let entry = Entry { path: file.to_path_buf(), folder: false, size: info.len(), changed: info.modified().ok() };
    let head = entry.line(&shown(file));
    let text = without_secrets(&reader::open(file)?);
    let long = text.chars().count();
    if long <= TEXT {
        return Ok(format!("File {head}\n\n{text}"));
    }
    Ok(format!("File {head}\nIt has {long} letters. These are the start and the parts closest to the question.\n\n{}", part(&text, &terms(asked), TEXT)))
}

fn part(text: &str, terms: &[String], most: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    let points = |line: &str| {
        let line = line.to_lowercase();
        terms.iter().filter(|term| line.contains(term.as_str())).count()
    };
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|at| (std::cmp::Reverse(points(lines[*at])), *at));
    let mut keep = vec![false; lines.len()];
    let mut left = most;
    let mut take = |at: usize| {
        let Some(line) = lines.get(at).filter(|_| !keep[at]) else { return true };
        let size = line.chars().count() + 1;
        if size > left {
            return false;
        }
        left -= size;
        keep[at] = true;
        true
    };
    // A quarter goes to the start, which says what the document is.
    let mut start = 0;
    for at in 0..lines.len() {
        start += lines[at].chars().count() + 1;
        if start > most / 4 || !take(at) {
            break;
        }
    }
    for at in order {
        // The lines around a hit give it its meaning, such as the head of a table row.
        if ![at, at + 1, at.saturating_sub(1)].into_iter().all(&mut take) {
            break;
        }
    }
    let mut out = String::new();
    let mut gap = false;
    for (line, keep) in lines.iter().zip(keep) {
        if keep {
            out.push_str(if gap { "…\n" } else { "" });
            out.push_str(line);
            out.push('\n');
        }
        gap = !keep;
    }
    if out.is_empty() { text.chars().take(most).collect() } else { out }
}
