//! The page as it runs: keys and clicks through the window, with the note in a real workspace.

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use super::FIELD;
use crate::pages::notes_text::{What, parts};
use crate::{App, Page};

const EVERYTHING: &str = "# Satu\n## Dua\n### Tiga\nBiasa **tebal**, *miring*, `kode` dan [[Lain]]\n- butir\n- [ ] buka\n- [x] tutup\n1. satu\n1. dua\n> 💡 ingat\n> kutipan\n```sql\nSELECT 1\n\nFROM t;\n```\n``` satu\n```rust fn x() {}\n---\n| a | b |\n|:--|---|\n| 1 | c \\| d |\n|2|\n![foto.png](vestra-file:3)\n[spec.pdf](vestra-file:4)\n[Lain](vestra-note:2)\n```sql SELECT 1\n```sql ```sql FROM t\n\n  - anak\n*\n\t\nakhir ";

struct Window {
    rt: Runtime<App>,
    _root: tempfile::TempDir,
    id: i64,
}

impl Window {
    fn open(body: &str) -> Self {
        Self::open_sized(body, (1440.0, 2400.0))
    }

    fn open_sized(body: &str, size: (f32, f32)) -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        assert_eq!(app.store.error, None);
        let mut made = |title: &str, body: &str| {
            let (title, body) = (title.to_owned(), body.to_owned());
            app.store
                .write(|db| {
                    vestra_core::create_note(
                        db,
                        title,
                        String::new(),
                        String::new(),
                        body,
                        None,
                        None,
                    )
                })
                .unwrap()
                .id
        };
        let id = made("Catatan", body);
        made("Lain", "");
        app.page = Page::Notes;
        crate::pages::open_note(&mut app, id);
        let env = Env::new(true, 1.0);
        let rt = Runtime::new(app, crate::view, size, env);
        let mut window = Self {
            rt,
            _root: root,
            id,
        };
        window.settle();
        window
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn body(&self) -> &str {
        &self.rt.state.note_body.text
    }

    fn click(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.settle();
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        // The next click is a click of its own, not half a double one.
        for _ in 0..40 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    /// Clicks in the middle of the line that holds `byte`, `across` points in.
    fn click_line(&mut self, byte: usize, across: f32) {
        let line = self.rt.text_line(FIELD, byte).unwrap().rect;
        self.click(line[0] + across, line[1] + line[3] / 2.0);
    }

    fn press(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    fn keys(&mut self, keys: &[Key]) {
        for key in keys {
            self.press(key.clone(), Mods::default());
        }
    }

    fn ctrl(&mut self, letter: char) {
        let mods = Mods {
            cmd: true,
            ..Mods::default()
        };
        self.press(Key::Command(letter), mods);
    }

    fn type_in(&mut self, words: &str) {
        for letter in words.chars() {
            self.press(Key::Text(letter.to_string()), Mods::default());
        }
    }

    fn saved(&mut self) -> String {
        crate::pages::flush_note(&mut self.rt.state);
        self.rt.state.store.note(self.id).unwrap().body.clone()
    }
}

#[test]
fn reading_and_walking_through_a_note_never_changes_it() {
    let mut window = Window::open(EVERYTHING);
    let spots: Vec<usize> = parts(EVERYTHING)
        .iter()
        .map(|part| part.range.start)
        .collect();
    for byte in spots {
        window.click_line(byte, 200.0);
        window.rt.state.nv.zoom = None;
        if window.rt.state.note != Some(window.id) {
            // That was the link to the other page.
            let id = window.id;
            crate::pages::open_note(&mut window.rt.state, id);
            window.settle();
        }
        window.keys(&[
            Key::Right,
            Key::Down,
            Key::Left,
            Key::End,
            Key::Home,
            Key::Up,
        ]);
    }
    assert_eq!(window.body(), EVERYTHING);
    assert!(window.rt.state.note_dirty.is_none(), "nothing to save");
    assert_eq!(window.saved(), EVERYTHING);
}

#[test]
fn an_edit_leaves_every_other_byte_as_it_was() {
    let mut window = Window::open(EVERYTHING);
    window.click_line(EVERYTHING.find("butir").unwrap(), 600.0);
    window.type_in("!");
    let edited = EVERYTHING.replace("- butir", "- butir!");
    assert_eq!(window.saved(), edited);
    window.ctrl('z');
    assert_eq!(window.saved(), EVERYTHING);
}

#[test]
fn a_page_is_typed_from_top_to_bottom_without_the_mouse() {
    let mut window = Window::open("");
    window.click(400.0, 1200.0);
    window.type_in("## Rapat");
    window.keys(&[Key::Enter]);
    window.type_in("Bawa *angka* ya");
    window.keys(&[Key::Enter]);
    window.type_in("[] beli kopi");
    window.keys(&[Key::Enter]);
    window.type_in("undang tim");
    window.keys(&[Key::Enter, Key::Enter]);
    window.type_in("---selesai");
    assert_eq!(
        window.saved(),
        "## Rapat\nBawa *angka* ya\n- [ ] beli kopi\n- [ ] undang tim\n---\nselesai"
    );
}

#[test]
fn the_slash_menu_makes_blocks_and_keeps_the_words() {
    let mut window = Window::open("satu");
    window.click_line(0, 600.0);
    window.type_in(" /callout");
    window.keys(&[Key::Enter]);
    assert_eq!(window.body(), "> 💡 satu ");
    window.keys(&[Key::Enter]);
    window.type_in("/tabel");
    window.keys(&[Key::Enter]);
    // The new table is typed in straight away.
    window.type_in("Nama");
    assert!(
        window
            .body()
            .starts_with("> 💡 satu \n| Column 1Nama | Column 2 |\n| --- | --- |\n")
    );
}

#[test]
fn escape_leaves_a_slash_as_text() {
    let mut window = Window::open("");
    window.click(400.0, 1200.0);
    window.type_in("/he");
    assert!(window.rt.find("note-menu").is_some());
    window.keys(&[Key::Escape]);
    assert!(window.rt.find("note-menu").is_none());
    window.type_in("ad");
    assert!(window.rt.find("note-menu").is_none());
    window.keys(&[Key::Enter]);
    assert_eq!(window.body(), "/head\n");
}

#[test]
fn a_box_is_ticked_in_place() {
    let mut window = Window::open("a\n- [ ] b\n- [x] c");
    window.rt.click("block-check-1");
    window.settle();
    window.rt.click("block-check-2");
    window.settle();
    assert_eq!(window.saved(), "a\n- [x] b\n- [ ] c");
}

#[test]
fn typing_over_bold_words_leaves_no_stars() {
    let mut window = Window::open("**satu** dua");
    window.click_line(0, 600.0);
    window.keys(&[Key::Home]);
    for _ in 0..4 {
        window.press(
            Key::Right,
            Mods {
                shift: true,
                ..Mods::default()
            },
        );
    }
    window.type_in("tiga");
    assert_eq!(window.body(), "tiga dua");
}

#[test]
fn a_cell_is_typed_in_and_the_text_goes_on_after() {
    let mut window = Window::open("| a | b |\n| --- | --- |\n| c | d |\nbawah");
    window.rt.click("cell-2-1");
    window.settle();
    window.type_in("!");
    window.click_line(EVERYTHING.len().min(35), 600.0);
    window.type_in("?");
    assert_eq!(
        window.saved(),
        "| a | b |\n| --- | --- |\n| c | d! |\nbawah?"
    );
}

#[test]
fn a_page_link_opens_its_page_with_one_click() {
    let mut window = Window::open("[Lain](vestra-note:2)\nlihat [[Lain]]");
    window.click_line(0, 10.0);
    assert_ne!(window.rt.state.note, Some(window.id));
}

#[test]
fn find_goes_from_match_to_match_and_replaces_them_all() {
    let mut window = Window::open("- satu dua\n## dua\nsatu");
    window.click_line(0, 600.0);
    window.ctrl('f');
    window.type_in("dua");
    window.keys(&[Key::Enter]);
    assert_eq!(window.rt.state.note_body.range(), (14, 17));
    window.rt.click("note-replacement");
    window.settle();
    window.type_in("2");
    window.rt.click("note-replace-all");
    window.settle();
    assert_eq!(window.saved(), "- satu 2\n## 2\nsatu");
}

#[test]
fn a_block_is_dragged_by_its_grip() {
    let mut window = Window::open("- a\n- b\n- c\n- d");
    let from = window.rt.text_line(FIELD, 4).unwrap().rect;
    let to = window.rt.text_line(FIELD, 12).unwrap().rect;
    window.rt.pointer_move(from[0] + 100.0, from[1] + 12.0);
    window.settle();
    let grip = window
        .rt
        .find("block-grip")
        .expect("the grip shows beside the line");
    window.rt.pointer_move(grip.0, grip.1);
    window.rt.pointer_down(grip.0, grip.1);
    for step in 1..=8 {
        let y = grip.1 + (to[1] - from[1]) * step as f32 / 8.0;
        window.rt.pointer_move(grip.0, y);
        window.settle();
    }
    window.rt.pointer_up(grip.0, grip.1 + to[1] - from[1]);
    window.settle();
    assert_eq!(window.saved(), "- a\n- c\n- d\n- b");
}

#[test]
fn everything_an_object_holds_stays_when_words_are_typed_beside_it() {
    let mut window = Window::open("a\n---\nb");
    window.click_line(2, 200.0);
    let all = parts(window.body());
    assert_eq!(all[1].what, What::Divider);
    window.type_in("x");
    assert_eq!(window.body(), "a\n---\nx\nb");
}

#[test]
fn a_long_page_is_drawn_where_it_is_looked_at() {
    let body: Vec<String> = (0..400)
        .map(|at| match at % 8 {
            0 => format!("## Bagian {at}"),
            1 => format!("- [ ] tugas {at}"),
            2 => format!("> 💡 ingat {at}"),
            3 => "---".to_owned(),
            _ => format!("- butir {at}"),
        })
        .collect();
    let body = body.join("\n");
    let starts: Vec<usize> = parts(&body).iter().map(|part| part.range.start).collect();
    let mut window = Window::open(&body);
    let line = |window: &Window, at: usize| window.rt.text_line(FIELD, starts[at]).unwrap().rect;
    assert!(window.rt.find("block-check-1").is_some());
    assert!(
        window.rt.find("block-check-201").is_none(),
        "far away, so not drawn"
    );

    window.rt.wheel(400.0, 1200.0, -5000.0);
    for _ in 0..90 {
        window.rt.frame(1.0 / 60.0);
    }
    let shown: Vec<usize> = (0..starts.len())
        .filter(|at| at % 8 == 1 && (0.0..2400.0).contains(&line(&window, *at)[1]))
        .collect();
    assert!(shown.len() > 5 && shown[0] > 1, "{shown:?}");
    for at in &shown {
        let tick = window
            .rt
            .find(&format!("block-check-{at}"))
            .expect("its box shows");
        let line = line(&window, *at);
        assert!(
            (tick.1 - line[1] - line[3] / 2.0).abs() < 2.0,
            "beside its words"
        );
    }

    // A heading in the contents brings its own part of the page in.
    window.rt.click("toc-392");
    for _ in 0..90 {
        window.rt.frame(1.0 / 60.0);
    }
    assert!((0.0..2400.0).contains(&line(&window, 392)[1]));
    assert!(window.rt.find("block-check-393").is_some());
    window.type_in("!");
    assert!(window.body().contains("## Bagian 392!\n"));
}

#[test]
fn an_input_method_composes_and_commits_in_place() {
    let mut window = Window::open("- satu\n## dua");
    window.click_line(8, 600.0);
    for step in ["n", "ni", "に"] {
        let end = step.len();
        window.rt.ime(rune::Ime::Preedit(
            step.to_owned(),
            Some((end, end)),
            Vec::new(),
        ));
        window.settle();
        assert_eq!(window.body(), "- satu\n## dua", "not part of the note yet");
    }
    window.rt.ime(rune::Ime::Commit("日".to_owned()));
    window.settle();
    window.keys(&[Key::Enter]);
    window.rt.ime(rune::Ime::Commit("[] ".to_owned()));
    window.settle();
    window.rt.ime(rune::Ime::Commit("本".to_owned()));
    window.settle();
    assert_eq!(window.saved(), "- satu\n## dua日\n- [ ] 本");
}

#[test]
fn many_lines_are_pasted_cut_and_put_back() {
    let mut window = Window::open("atas\nbawah");
    window.click_line(0, 600.0);
    window.rt.paste("\r\n## Judul\r\n- a\r\n- b");
    window.settle();
    assert_eq!(window.body(), "atas\n## Judul\n- a\n- b\nbawah");
    window.ctrl('z');
    assert_eq!(window.body(), "atas\nbawah");
    window.ctrl('a');
    window.keys(&[Key::Backspace]);
    assert_eq!(window.saved(), "");
    window.ctrl('z');
    assert_eq!(window.saved(), "atas\nbawah");
}

#[test]
fn a_source_opens_the_page_at_its_line() {
    let body: Vec<String> = (1..=300).map(|at| format!("baris {at}")).collect();
    let mut window = Window::open(&body.join("\n"));
    window.rt.update(|s, _| super::go_to_line(s, 250));
    for _ in 0..90 {
        window.rt.frame(1.0 / 60.0);
    }
    let at = window.body().find("baris 250").unwrap();
    let line = window.rt.text_line(FIELD, at).unwrap().rect;
    assert!((0.0..2400.0).contains(&line[1]), "{line:?}");
    window.type_in("!");
    assert!(window.body().contains("baris 250!\n"));
}

#[test]
fn saved_mermaid_flows_draw_in_notes_without_rewriting_the_document() {
    let body = "Intro\n```mermaid\nflowchart TD\n A[User] --> B[Workspace]\n B --> C{Trigger}\n C -->|Chat| D[Execution]\n D --> A\n```\nNext\n```mermaid\nflowchart LR\n x[\"Input\"] --> y[\"Output\"]\n```\n```mermaid\nzzz not a diagram\n```\nEnd";
    let mut window = Window::open(body);
    for size in [(1440.0, 2400.0), (760.0, 2400.0)] {
        window.rt.set_viewport(size, 1.0);
        window.settle();
        for index in [1, 3] {
            let key = format!("note-flow-{index}");
            let [x, _, w, h] = window.rt.elements().iter()
                .find(|el| el.key.as_deref() == Some(key.as_str()) && !el.exiting)
                .unwrap_or_else(|| panic!("missing {key} at {size:?}")).rect;
            assert!(x >= 0.0 && x + w <= size.0 && h > 20.0, "{key}: {x} {w} {h}");
        }
        assert!(window.rt.find("note-flow-4").is_none());
        assert_eq!(window.body(), body);
        assert!(window.rt.state.note_dirty.is_none());
    }
    assert_eq!(window.saved(), body);
    crate::pages::open_note(&mut window.rt.state, window.id);
    window.settle();
    assert!(window.rt.find("note-flow-1").is_some());
    assert_eq!(window.body(), body);
}

#[test]
fn a_rendered_flow_can_still_be_edited_as_its_original_markdown() {
    let body = "Intro\n```mermaid\nflowchart TD\n A[Before] --> B[After]\n```\nEnd";
    let mut window = Window::open(body);
    let (x, y) = window.rt.find("note-flow-edit-1").unwrap();
    window.click(x, y);
    assert!(window.rt.find("note-flow-source").is_some());
    let edit = window.rt.state.nv.live.flow_edit.as_mut().unwrap();
    assert_eq!(edit.draft.text, "```mermaid\nflowchart TD\n A[Before] --> B[After]\n```");
    let revised = edit.draft.text.replace("After", "Done");
    edit.draft = rune::TextEdit::new(revised);
    window.settle();
    let (x, y) = window.rt.find("note-flow-save").unwrap();
    window.click(x, y);
    assert_eq!(window.saved(), body.replace("After", "Done"));
    assert!(window.rt.find("note-flow-1").is_some());
}

#[test]
fn contents_toggle_stays_at_the_right_edge_open_or_closed_even_in_a_narrow_window() {
    let body = "## First heading\nKeep these bytes intact.\n## Second heading";
    for size in [(1440.0, 860.0), (800.0, 600.0), (640.0, 600.0)] {
        let mut window = Window::open_sized(body, size);
        let rect = |window: &Window, key: &str| {
            window.rt.elements().iter()
                .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
                .map(|el| el.rect)
                .unwrap_or_else(|| panic!("missing {key} at {size:?}"))
        };
        let exists = |window: &Window, key: &str| {
            window.rt.elements().iter().any(|el| el.key.as_deref() == Some(key) && !el.exiting)
        };
        let [px, py, pw, _] = rect(&window, "note-details");
        let [bx, by, bw, bh] = rect(&window, "note-rail");
        assert!(bx >= px && bx + bw <= px + pw + 1.0, "button outside panel: {size:?}");
        assert!(by >= py && by + bh <= py + 42.0, "button belongs in panel header, below window toolbar");
        assert!((px + pw - size.0).abs() < 2.0, "panel stays at window's right edge");
        assert_eq!(window.rt.elements().iter().filter(|el| !el.exiting && el.key.as_deref() == Some("note-rail")).count(), 1);
        let editor_width = rect(&window, "notes-main")[2];

        window.click(bx + bw / 2.0, by + bh / 2.0);
        assert!(window.rt.state.nv.rail_hidden, "click hides Contents");
        assert!(!exists(&window, "note-details"));
        assert!(!exists(&window, "toc-0"), "outline headings are hidden");
        let [cx, cy, cw, _] = rect(&window, "note-details-collapsed");
        let [rx, ry, rw, rh] = rect(&window, "note-rail");
        assert!(cw <= 44.0 + 1.0 && rx >= cx && rx + rw <= cx + cw + 1.0);
        assert!(ry >= cy && (ry - by).abs() < 2.0 && (rx - bx).abs() < 2.0, "reopen at the same edge");
        assert!(rect(&window, "notes-main")[2] > editor_width, "editor regains width");

        window.click(rx + rw / 2.0, ry + rh / 2.0);
        assert!(!window.rt.state.nv.rail_hidden);
        assert!(exists(&window, "note-details") && exists(&window, "toc-0"));
        assert!(!exists(&window, "note-details-collapsed"));
        assert_eq!(rect(&window, "notes-main")[2], editor_width);
        assert_eq!(window.body(), body);
        assert!(window.rt.state.note_dirty.is_none(), "layout toggles do not edit the note");
        assert_eq!(window.saved(), body);
    }
}

#[test]
fn contents_header_does_not_scroll_out_of_sight_with_long_outline() {
    let body = (0..120).map(|i| format!("## Heading {i}\nDetails")).collect::<Vec<_>>().join("\n");
    let mut window = Window::open_sized(&body, (1440.0, 600.0));
    let rect = |window: &Window, key: &str| {
        window.rt.elements().iter()
            .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
            .map(|el| el.rect)
            .unwrap_or_else(|| panic!("missing {key}"))
    };
    let button = rect(&window, "note-rail");
    let first = rect(&window, "toc-0");
    let [x, y, w, h] = rect(&window, "note-contents-scroll");
    assert!(h > 200.0, "the outline has a usable viewport");
    window.rt.wheel(x + w / 2.0, y + h / 2.0, -1800.0);
    for _ in 0..90 {
        window.rt.frame(1.0 / 60.0);
    }
    let shown = window.rt.elements().iter().find(|el| el.key.as_deref() == Some("toc-0") && !el.exiting).map(|el| el.rect);
    assert!(shown.is_none_or(|rect| rect[1] < first[1] - 20.0), "the outline itself scrolled");
    assert_eq!(rect(&window, "note-rail"), button, "header stays fixed when scrolling");
    window.click(button[0] + button[2] / 2.0, button[1] + button[3] / 2.0);
    assert!(window.rt.state.nv.rail_hidden);
    assert_eq!(window.body(), body);
}


#[test]
fn note_table_resize_preserves_markdown_and_survives_reopening_and_edits() {
    let body = "| No. | Functionality |\n| --- | --- |\n| 1 | Create project |\n| 2 | Review budget |\n\n| A | B |\n| --- | --- |\n| X | Y |";
    let mut window = Window::open(body);
    let width = |w: &Window, key: &str| w.rt.elements().iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap().rect[2];
    let before = width(&window, "cell-0-0");
    assert!(before < width(&window, "cell-0-1") / 2.0);
    let other = width(&window, "cell-5-0");
    let (x, y) = window.rt.find("table-resize-0-0").unwrap();
    window.rt.pointer_move(x, y);
    window.rt.pointer_down(x, y);
    window.rt.pointer_move(x + 90.0, y);
    window.settle();
    window.rt.pointer_up(x + 90.0, y);
    window.settle();
    let after = width(&window, "cell-0-0");
    assert!(after > before + 40.0, "expected drag to expand left column: {before} -> {after}");
    assert!((width(&window, "cell-5-0") - other).abs() < 2.0);
    assert_eq!(window.body(), body);
    let id = window.id;
    crate::pages::open_note(&mut window.rt.state, id);
    window.settle();
    assert!((width(&window, "cell-0-0") - after).abs() < 2.0);
    super::super::notes_table::edit_cell(&mut window.rt.state, 2, 1);
    window.rt.state.nv.line.text = "Create a new project".to_owned();
    assert!(super::super::notes_table::typed(&mut window.rt.state));
    window.saved();
    crate::pages::open_note(&mut window.rt.state, id);
    window.settle();
    assert!((width(&window, "cell-0-0") - after).abs() < 2.0);
    super::super::notes_table::add_column(&mut window.rt.state, 0);
    super::super::notes_table::remove_column(&mut window.rt.state, 0);
    window.saved();
    crate::pages::open_note(&mut window.rt.state, id);
    window.settle();
    assert!((width(&window, "cell-0-0") - after).abs() < 3.0);
    assert!((width(&window, "cell-5-0") - other).abs() < 2.0);
}

#[test]
fn note_export_word_saves_live_snapshot_and_never_overwrites() {
    use std::io::Read;
    let mut window = Window::open("Old text in database");
    let body = "## In scope\n**Critical** decision\n- Action one\n| No. | Functionality |\n| --- | --- |\n| 1 | Create project |\n\n```mermaid\nflowchart TD\n A --> B\n```";
    window.rt.state.note_title.text = "BRD v2".into();
    window.rt.state.note_body.text = body.into();
    window.rt.click("note-export-word");
    window.settle();
    let (_, options) = window.rt.file_dialog().expect("native Word save dialog");
    assert_eq!(options.file_name.as_deref(), Some("BRD v2.docx"));
    let path = window._root.path().join("BRD");
    window.rt.resolve_file_dialog(Some(path.clone())).unwrap();
    window.settle();
    let path = path.with_extension("docx");
    let bytes = std::fs::read(&path).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    assert!(xml.contains("BRD v2"));
    assert!(!xml.contains("Old text in database"));
    for expected in ["Heading2", "Critical", "<w:b/>", "<w:tbl>", "<w:tc>", "Create project", "Action one", "flowchart TD", " A --&gt; B"] {
        assert!(xml.contains(expected), "missing {expected}");
    }
    assert_eq!(window.body(), body);
    window.rt.click("note-export-close");
    window.settle();
    window.rt.click("note-export-word");
    window.settle();
    window.rt.resolve_file_dialog(Some(path.clone())).unwrap();
    window.settle();
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
