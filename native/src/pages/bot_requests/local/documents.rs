use super::*;
use crate::pages::{
    assistant_attach::{self, Doc},
    assistant_docs,
};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

const MAX_FILES: usize = 24;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TEXT: usize = 256 * 1024;

pub(in crate::pages) struct Search {
    inbox: mpsc::Receiver<Results>,
    cancelled: Arc<AtomicBool>,
    turn: usize,
    project: Option<i64>,
    root: PathBuf,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub(super) fn read(root: &Path, relative: &str, name: &str) -> Option<String> {
    let path = vestra_core::file_asset_path(root, relative).ok()?;
    let file = std::fs::File::open(path).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let text = assistant_docs::text(name, bytes).ok()?;
    (!text.trim().is_empty() && !text.contains('\0')).then_some(text)
}

fn can_read(file: &vestra_core::FileAsset) -> bool {
    !file.is_linked()
        && (0..=MAX_BYTES as i64).contains(&file.size_bytes)
        && matches!(
            file.name
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "txt" | "md" | "markdown" | "csv" | "json" | "html" | "xml" | "pdf" | "docx" | "xlsx"
        )
}

pub(super) fn start(s: &mut App, prompt: &str, query: Query, results: &mut Results) -> bool {
    if !query.files {
        return false;
    }
    let mut files = Vec::new();
    for f in s.store.files.iter().filter(|f| {
        f.availability == "available" && query.project.is_none_or(|id| f.project_id == Some(id))
    }) {
        if s.store.root.is_some() && files.len() < MAX_FILES && can_read(f) {
            files.push((
                f.id,
                f.name.clone(),
                f.relative_path.clone(),
                f.project_id,
                f.updated_at,
            ));
        } else {
            results.partial = true;
            results.collect(&query, file_record(f, ""));
        }
    }
    if files.is_empty() {
        return false;
    }
    let root = s.store.root.clone().unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let (sender, inbox) = mpsc::channel();
    begin(s, prompt, Outcome::default());
    s.chat.local_search = Some(Search {
        inbox,
        cancelled: cancelled.clone(),
        turn: s.chat.thread.len(),
        project: query.project,
        root: root.clone(),
    });
    let mut results = std::mem::take(results);
    std::thread::spawn(move || {
        for (id, title, relative, project, updated) in files {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let text = read(&root, &relative, &title).unwrap_or_default();
            results.partial |= text.is_empty() || text.len() > MAX_TEXT;
            let body = &text[..text.floor_char_boundary(MAX_TEXT.min(text.len()))];
            results.collect(
                &query,
                Record {
                    source: Source::File(id),
                    title: &title,
                    body,
                    project,
                    updated,
                },
            );
        }
        let _ = sender.send(results);
        crate::pages::wake_windows();
    });
    true
}

pub(in crate::pages) fn poll_search(s: &mut App, tx: &mut Tx) -> bool {
    let Some(search) = &s.chat.local_search else {
        return false;
    };
    let results = match search.inbox.try_recv() {
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(100));
            return false;
        }
        Err(mpsc::TryRecvError::Disconnected) => None,
        Ok(v) => Some(v),
    };
    let success = results.is_some();
    let before = s.chat.thread.len();
    settle(s, results);
    // The worker may be stale even when it succeeded, so require the expected answer turn.
    let landed = s.chat.thread.len() == before + 1;
    crate::pages::assistant_queue::finished(s, success && landed);
    true
}

/// Waits for the file search of the last request, without a window.
#[cfg(test)]
pub(in crate::pages::bot_requests) fn finish_search(s: &mut App) {
    let found = s.chat.local_search.as_ref().unwrap().inbox.recv().ok();
    settle(s, found);
}

fn settle(s: &mut App, mut results: Option<Results>) {
    let Some(search) = s.chat.local_search.take() else {
        return;
    };
    if search.turn != s.chat.thread.len() || s.store.root.as_ref() != Some(&search.root) {
        return;
    }
    let allowed = scope(s);
    let Some(out) = s
        .chat
        .outcomes
        .last_mut()
        .filter(|out| out.turn == search.turn)
    else {
        return;
    };
    let msg = if let Some(ref mut found) = results {
        found.matches.retain(|hit| {
            visible(&s.store, allowed, hit.source).is_some_and(|item| {
                item.updated == hit.evidence.updated
                    && item.project == hit.evidence.project
                    && search.project.is_none_or(|id| item.project == Some(id))
            })
        });
        std::mem::take(found).finish(out)
    } else {
        t("I couldn’t finish the search. Try again.").into()
    };
    s.chat.thread.push((false, msg));
    save_chats(s);
}

pub(in crate::pages::bot_requests) fn comparing(lower: &str, count: usize) -> bool {
    let has = |terms: &[&str]| terms.iter().any(|word| lower.contains(word));
    has(&[
        "compare",
        "comparison",
        "bandingkan",
        "bandingin",
        "perbandingan",
        "cocokkan",
    ]) && (count >= 2
        || has(&[
            "proposal",
            "two files",
            "dua file",
            "dua dokumen",
            "two documents",
        ]))
        && (web::local_only(lower)
            || !has(&[
                "resmi", "official", "web", "internet", "online", "public", "publik",
            ]))
}

pub(in crate::pages::bot_requests) fn attachments(s: &mut App, prompt: &str) -> bool {
    if !comparing(&prompt.to_lowercase(), s.chat.docs.len()) {
        return false;
    }
    read_selected(s, prompt, true);
    true
}

fn literal(value: &str) -> String {
    value.replace(['[', ']', '<', '>', '\u{60}', '*', '\\', '\r', '\n'], " ")
}

fn fields(text: &str, compare: bool, terms: &[String]) -> (String, String) {
    let mut output = Vec::new();
    let mut sections = Vec::new();
    let fields = if compare {
        vec![
            (
                t("Deadline"),
                &[
                    "deadline",
                    "tenggat",
                    "jatuh tempo",
                    "due date",
                    "batas waktu",
                    "delivery date",
                ][..],
            ),
            (
                t("Cost"),
                &[
                    "cost", "price", "budget", "total", "biaya", "harga", "anggaran", "rp ",
                    "idr ", "usd ", "$", "€",
                ][..],
            ),
        ]
    } else {
        vec![("", &[][..])]
    };
    for (label, words) in fields {
        let mut found = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let lower = line.to_lowercase();
            if line.trim().is_empty() || query::secret(&lower) {
                continue;
            }
            let at = if compare {
                let Some(at) = words.iter().filter_map(|w| lower.find(w)).min() else {
                    continue;
                };
                if !line.chars().any(|c| c.is_ascii_digit()) {
                    continue;
                }
                at
            } else if terms.iter().all(|term| lower.contains(term)) {
                terms
                    .iter()
                    .filter_map(|term| lower.find(term))
                    .min()
                    .unwrap_or(0)
            } else {
                continue;
            };
            let pos = format!("{} {}", t("Line"), i + 1);
            let snippet = query::excerpt(line, at);
            found.push(format!("{pos} · “{}”", literal(&snippet)));
            if !sections
                .iter()
                .any(|s: &String| s.starts_with(&format!("{pos} ·")))
            {
                sections.push(format!(
                    "{pos} · {}",
                    line.chars().take(500).collect::<String>()
                ));
            }
            if found.len() == 3 {
                break;
            }
        }
        if found.is_empty() {
            found.push(t("Not found").to_owned());
        }
        if !label.is_empty() {
            output.push(format!("{label} · {}", found.join("\n\n")));
        } else {
            output.extend(found);
        }
    }
    (output.join("\n\n"), sections.join("\n"))
}

pub(super) fn selected(
    docs: &[Doc],
    prompt: &str,
    compare: bool,
    turn: usize,
) -> (String, Outcome) {
    let mut out = Outcome::default();
    let terms = query::keywords(&query::words(prompt));
    let mut body = vec![
        if compare {
            t("Proposal comparison")
        } else {
            t("Attached files")
        }
        .to_owned(),
    ];
    let mut unread = Vec::new();
    for doc in docs {
        body.push(literal(&doc.name));
        let text = &doc.text[..doc.text.floor_char_boundary(MAX_TEXT.min(doc.text.len()))];
        if doc.image.is_some() || text.trim().is_empty() {
            let failed = t("I couldn’t read this file. Attach a copy with selectable text.");
            unread.extend([literal(&doc.name), failed.to_owned()]);
            body.push(failed.into());
            continue;
        }
        let (report, excerpt) = fields(text, compare, &terms);
        body.push(report);
        if doc.text.len() > MAX_TEXT {
            body.push(t("I checked only the beginning of this document.").into());
        }
        if !excerpt.is_empty() {
            out.sources
                .push(Source::Attachment(turn, out.evidence.len()));
            out.evidence.push(Evidence {
                attachment: Some(doc.name.clone()),
                excerpt,
                ..Default::default()
            });
        }
    }
    out.comparison = compare && !out.sources.is_empty();
    // "Not found" under a file name reads as if the file were missing.
    if !compare && out.sources.is_empty() && unread.len() < docs.len() * 2 {
        let none = t("No line in the attached files matches “{0}”.");
        body = vec![none.replace("{0}", &literal(&terms.join(" ")))];
        body.append(&mut unread);
    }
    (body.join("\n\n"), out)
}

pub(super) fn read_selected(s: &mut App, prompt: &str, compare: bool) {
    let docs = std::mem::take(&mut s.chat.docs);
    let shown = assistant_attach::shown(prompt, &docs);
    if compare && docs.len() != 2 {
        return answer(
            s,
            &shown,
            t("Attach the two proposals you want to compare."),
            Outcome::default(),
        );
    }
    let (body, out) = selected(&docs, prompt, compare, s.chat.thread.len() + 1);
    answer(s, &shown, body, out);
}
