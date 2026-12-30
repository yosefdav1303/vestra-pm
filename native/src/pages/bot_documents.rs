use super::parts::{Look, btn, face, tool};
use crate::{App, i18n::t, ui};
use rune::{El, ScrollSpec, col, row, spacer, text};
use rune_kit::Kit;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) type Documents = std::collections::BTreeMap<usize, String>;

pub(super) fn word_output(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    let mut other = false;
    for word in lower.split(|c: char| !c.is_alphanumeric()) {
        match word {
            "word" | "docx" => return true,
            "pdf" | "excel" | "xlsx" | "spreadsheet" | "csv" | "pptx" => other = true,
            _ => {}
        }
    }
    !other
}

pub(super) fn source(s: &App, turn: usize) -> Option<String> {
    if let Some(review) = super::bot_do::reviewed_document(s, turn) { return review.ok(); }
    let (mine, words) = s.chat.thread.get(turn)?;
    (!mine && !words.trim().is_empty()).then(|| words.trim().to_owned())
}

fn path(s: &App, turn: usize) -> Option<PathBuf> {
    let name = s.chat.documents.get(&turn)?;
    if !name.ends_with(".docx") || name.contains(['/', '\\', ':', '"']) {
        return None;
    }
    Some(s.store.root.as_ref()?.join("Exports").join(name))
}

fn write(root: &Path, words: &str) -> Result<String, String> {
    let (title, body) = words
        .strip_prefix("# ")
        .and_then(|rest| rest.split_once('\n'))
        .filter(|(name, body)| !name.trim().is_empty() && !body.trim().is_empty())
        .unwrap_or((t("Word document"), words));
    let bytes = vestra_core::docx_bytes(title.trim(), body.trim())?;
    let folder = root.join("Exports");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(&folder).map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    let stem = vestra_core::file_name(title);
    for n in 1.. {
        let name = if n == 1 {
            format!("{stem}.docx")
        } else {
            format!("{stem} ({n}).docx")
        };
        match file.persist_noclobber(folder.join(&name)) {
            Ok(_) => return Ok(name),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error.to_string()),
        }
    }
    unreachable!()
}

pub(super) fn deliver(s: &mut App, turn: usize) -> bool {
    if super::bot_do::chart_document_turn(s, turn) { s.chat.error=Some(t("Use the reviewed Word chart card; no plain Word copy made.").into()); return false; }
    if super::bot_do::presentation_turn(s,turn){s.chat.error=Some("This is a PowerPoint review. Use the exact approval or saved presentation card; no Word copy made.".into());return false;}
    if let Some(Err(error)) = super::bot_do::reviewed_document(s, turn) {
        s.chat.said = Some(error);
        return false;
    }
    let Some(words) = source(s, turn) else {
        return false;
    };
    if !path(s, turn).is_some_and(|file| file.is_file()) {
        let Some(root) = s.store.root.as_deref() else {
            s.chat.error = Some(t("Not saved").into());
            return false;
        };
        match write(root, &words) {
            Ok(name) => {
                s.chat.documents.insert(turn, name);
            }
            Err(error) => {
                s.chat.said = Some(error);
                return false;
            }
        }
    }
    s.chat.preview = Some(turn);
    true
}

pub(super) fn follow_up(s: &mut App, prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    let words: Vec<_> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let formats = [
        "dokumen",
        "dokumennya",
        "docs",
        "docx",
        "word",
        "document",
        "documents",
    ];
    let actions = [
        "mana", "dimana", "where", "download", "unduh", "kirim", "kirimkan", "send", "export",
        "ekspor", "jadikan", "convert",
    ];
    let filler = [
        "oke", "ok", "please", "tolong", "saya", "aku", "ke", "dalam", "bentuk", "format", "file",
        "filenya", "yang", "tadi", "ini", "itu", "nya", "ya", "dong", "bro", "di", "is", "my",
        "the", "me", "it", "as", "a", "this", "that", "to",
    ];
    let mentions = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|w| formats.contains(&w))
    };
    if !words.iter().any(|w| actions.contains(w))
        || words
            .iter()
            .any(|w| !formats.contains(w) && !actions.contains(w) && !filler.contains(w))
        || !(mentions(&lower)
            || words.contains(&"mana")
                && s.chat
                    .thread
                    .iter()
                    .rev()
                    .find(|(mine, _)| *mine)
                    .is_some_and(|(_, q)| mentions(&q.to_lowercase())))
    {
        return false;
    }
    let prior = s
        .chat
        .thread
        .iter()
        .enumerate()
        .rev()
        .find(|(i, (mine, body))| {
            if *mine || body.trim().is_empty() || s.chat.documents.values().any(|name| name == body)
            {
                return false;
            }
            if super::bot_do::reviewed_document(s, *i).is_some() { return true; }
            let start = body.chars().take(240).collect::<String>().to_lowercase();
            ![
                "belum tersedia",
                "tidak bisa mengirim",
                "cannot send",
                "not available",
                "ekspor sendiri",
            ]
            .iter()
            .any(|phrase| start.contains(phrase))
                && (s.chat.documents.contains_key(i)
                    || body.contains('\n')
                    || body.chars().count() >= 100)
        })
        .map(|(i, _)| i);
    let Some(turn) = prior.or_else(|| s.chat.documents.keys().next_back().copied()) else {
        return false;
    };
    if deliver(s, turn) {
        s.chat.halt = None;
        s.chat.thread.push((true, prompt.to_owned()));
        s.chat.thread.push((false, s.chat.documents[&turn].clone()));
        s.chat.prompt = super::assistant::cleared_prompt();
        super::assistant::save_chats(s);
    } else if let Some(Err(error)) = super::bot_do::reviewed_document(s, turn) {
        s.chat.thread.push((true, prompt.to_owned()));
        s.chat.thread.push((false, error));
        s.chat.prompt = super::assistant::cleared_prompt();
        super::assistant::save_chats(s);
    }
    true
}

fn open(s: &mut App, turn: usize, folder: bool) {
    if !deliver(s, turn) {
        return;
    }
    super::assistant::save_chats(s);
    if let Some(file) = path(s, turn) {
        let result = if folder {
            vestra_core::reveal_in_os(&file)
        } else {
            vestra_core::open_in_os(&file)
        };
        if let Err(error) = result {
            s.chat.said = Some(error);
        }
    }
}

pub(super) fn close(s: &mut App) {
    s.chat.preview = None;
}

pub(super) fn panel(s: &App, k: &Kit, base: El) -> El {
    let Some(turn) = s.chat.preview else {
        return base;
    };
    let mut list = col()
        .w_full()
        .max_h(144.)
        .gap(3.)
        .px(12.)
        .scroll(ScrollSpec::default())
        .key("document-list");
    for (&at, name) in s.chat.documents.iter().rev() {
        list = list.child(
            row()
                .w_full()
                .h(34.)
                .px(10.)
                .gap(8.)
                .center_y()
                .radius(7.)
                .fill(if at == turn {
                    k.c.layer_02
                } else {
                    k.c.layer_01
                })
                .hover_fill(k.c.hover)
                .role("button")
                .focusable(true)
                .press_on_return()
                .key(format!("document-{at}"))
                .label(name.clone())
                .child(rune::icon(&ui::NOTES, 15.).color(k.c.text_muted))
                .child(
                    text(name.clone())
                        .font(face(13., 550.))
                        .color(k.c.text_base)
                        .truncate(),
                )
                .on_press(move |s: &mut App| s.chat.preview = Some(at)),
        );
    }
    let words = source(s, turn).unwrap_or_else(|| t("Preview unavailable").to_owned());
    base.child(list)
        .child(
            row()
                .w_full()
                .px(16.)
                .py(10.)
                .center_y()
                .gap(6.)
                .child(
                    text(t("Preview"))
                        .font(face(13., 600.))
                        .color(k.c.text_muted),
                )
                .child(spacer())
                .child(
                    tool(&ui::FOLDER, t("Show in folder"), false, k)
                        .key("document-folder")
                        .on_press(move |s: &mut App| open(s, turn, true)),
                )
                .child(
                    btn(None, t("Open file"), Look::Primary, false, k)
                        .key("document-open")
                        .on_press(move |s: &mut App| open(s, turn, false)),
                ),
        )
        .child(
            col()
                .key(format!("document-preview-{turn}"))
                .grow(1.)
                .min_h(0.)
                .w_full()
                .border_sides([1., 0., 0., 0.], k.c.border_muted)
                .px(22.)
                .py(16.)
                .scroll(ScrollSpec::default())
                .child(super::assistant_view::article(&words, k)),
        )
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrieve_and_preview_word_document() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        super::super::bot_view::load(&mut app);
        app.page = crate::Page::Assistant;
        app.store
            .write(|db| {
                vestra_core::create_task(
                    db,
                    "Task".into(),
                    String::new(),
                    "medium".into(),
                    None,
                    None,
                )
            })
            .unwrap();
        app.chat.thread = vec![
            (true, "Buat laporan".into()),
            (false, "# Treasury\n\nReview settlement".into()),
            (true, "Mana dokumennya?".into()),
            (
                false,
                "Dokumen Word belum tersedia.\nEkspor sendiri.".into(),
            ),
        ];
        assert!(!word_output("Buat spreadsheet Excel"));
        assert!(word_output("Buat laporan Word"));
        assert!(!follow_up(&mut app, "kirim dokumen kontrak baru"));
        assert!(follow_up(&mut app, "oke mana dokumen docs nya?"));
        let original = path(&app, 1).unwrap();
        let read =
            || super::super::assistant_docs::docx(std::fs::read(&original).unwrap()).unwrap();
        assert!(read().contains("Review settlement"));
        let id = app.chat.current.unwrap();
        app.chat.close();
        super::super::assistant::load_chats(&mut app);
        super::super::assistant_more::open(&mut app, id);
        assert_eq!(path(&app, 1).unwrap(), original);
        app.chat.thread.push((false, "# Treasury\n\nOther".into()));
        assert!(deliver(&mut app, 6));
        assert_ne!(path(&app, 6).unwrap(), original);
        assert!(read().contains("Review settlement"));
        close(&mut app);
        let mut rt = rune::Runtime::new(app, crate::view, (1536., 820.), rune::Env::new(true, 1.0));
        for preview in [false, true] {
            for _ in 0..4 {
                rt.frame(1. / 60.);
            }
            let elements = rt.elements();
            let rect = |key: &str| {
                elements
                    .iter()
                    .find(|el| el.key.as_deref() == Some(key))
                    .unwrap_or_else(|| panic!("missing {key}"))
                    .rect
            };
            let card = rect("chat-composer-card");
            if !preview {
                assert!(
                    card[2] > 700. && rect("chat-turn-1")[2] > 700.,
                    "{card:?}"
                );
                let [x, y, w, h] = rect("chat-documents");
                let (x, y) = (x + w / 2., y + h / 2.);
                rt.pointer_move(x, y);
                rt.frame(1. / 60.);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
            } else {
                assert_eq!(rt.state.chat.preview, Some(6));
                let panel = rect("document-panel");
                assert!(card[0] + card[2] <= panel[0], "{card:?} {panel:?}");
                assert!(rect("document-list")[3] > 50.);
                assert!(rect("document-preview-6")[3] > 200.);
                assert!(rect("document-open")[2] > 30.);
            }
        }
    }
}
