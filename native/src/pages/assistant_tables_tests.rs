use rune::Runtime;

use super::assistant_tables::{reply_pieces, tables_tsv, Piece};
use crate::i18n::t;

const WIDE: &str = "| Task | Owner | Department | Region | Priority | Status | Due date | Notes |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n| Prepare the quarterly treasury report | Ana | Treasury Operations | Jakarta HQ | High | In progress | 2026-12-30 | Waiting on the bank statement from custodian |\n| Review settlement reconciliation | Budi | Market Risk | Singapore | Medium | Done | 2026-12-20 | Signed off by operations lead |";

type Board = rune::clipboard::MemoryClipboard;

fn frames(rt: &mut Runtime<crate::App>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

fn chat_runtime(reply: &str) -> (tempfile::TempDir, Runtime<crate::App>, Board) {
    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    super::bot_view::load(&mut app);
    // A workspace with a task is past the welcome card.
    app.store
        .write(|db| vestra_core::create_task(db, "Task".into(), String::new(), "medium".into(), None, None))
        .unwrap();
    app.page = crate::Page::Assistant;
    app.chat.thread = vec![(true, "buat tabel".into()), (false, reply.to_owned())];
    let mut rt = Runtime::new(app, crate::view, (1280., 850.), rune::Env::new(true, 1.0));
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    frames(&mut rt, 4);
    (root, rt, board)
}

fn chat_elements(reply: &str) -> Vec<rune::ElementInfo> {
    let (_root, rt, _board) = chat_runtime(reply);
    rt.elements()
}

fn clip(board: &Board) -> Option<String> {
    board.text().map(|t| t.to_string()).filter(|t| !t.is_empty())
}

fn click(rt: &mut Runtime<crate::App>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt, 3);
}

fn reply_texts(elements: &[rune::ElementInfo]) -> Vec<String> {
    let turn = elements
        .iter()
        .find(|el| el.key.as_deref() == Some("chat-turn-1"))
        .expect("bot reply turn drawn");
    elements
        .iter()
        .filter(|el| el.path.starts_with(&turn.path))
        .filter_map(|el| el.text.as_deref())
        .map(|s| s.replace(['\u{2066}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn tables_in_a_reply_become_tab_separated_rows() {
    let reply = format!("Here is the plan:\n\n{WIDE}\n\nAnd a second one:\n\n| A | B |\n|---|---|\n| `x\\|y` | **bold** [link](https://a.b) |\n\nDone.");
    assert_eq!(
        tables_tsv(&reply),
        vec![
            "Task\tOwner\tDepartment\tRegion\tPriority\tStatus\tDue date\tNotes\nPrepare the quarterly treasury report\tAna\tTreasury Operations\tJakarta HQ\tHigh\tIn progress\t2026-12-30\tWaiting on the bank statement from custodian\nReview settlement reconciliation\tBudi\tMarket Risk\tSingapore\tMedium\tDone\t2026-12-20\tSigned off by operations lead".to_owned(),
            "A\tB\nx|y\tbold link".to_owned(),
        ]
    );
    assert!(tables_tsv("No table here.\n\n```\n| a | b |\n|---|---|\n```").is_empty());
}

#[test]
fn tsv_turns_br_into_space_and_guards_excel_formulas() {
    let table = concat!(
        "| Case | Value |\n",
        "|---|---|\n",
        "| br | line1<br>line2 |\n",
        "| br_slash | a<br/>b |\n",
        "| br_space | c<br />d |\n",
        "| br_upper | e<BR>f |\n",
        "| eq | =SUM(A1:A2) |\n",
        "| at | @SUM(A1:A2) |\n",
        "| plus_cmd | +cmd |\n",
        "| minus_cmd | -cmd |\n",
        "| bare_minus | - |\n",
        "| neg_int | -42 |\n",
        "| neg_dec | -0.5 |\n",
        "| pos_pct | +12.5% |\n",
        "| tab | a\tb |",
    );
    assert_eq!(
        tables_tsv(table),
        vec![concat!(
            "Case\tValue\n",
            "br\tline1 line2\n",
            "br_slash\ta b\n",
            "br_space\tc d\n",
            "br_upper\te f\n",
            "eq\t'=SUM(A1:A2)\n",
            "at\t'@SUM(A1:A2)\n",
            "plus_cmd\t'+cmd\n",
            "minus_cmd\t'-cmd\n",
            "bare_minus\t'-\n",
            "neg_int\t-42\n",
            "neg_dec\t-0.5\n",
            "pos_pct\t+12.5%\n",
            "tab\ta b",
        )
        .to_owned()]
    );
}

#[test]
fn a_reply_is_split_into_text_and_tables_in_order() {
    let reply = format!("Here is the plan:\n\n{WIDE}\n\nDone.");
    let pieces = reply_pieces(&reply);
    assert_eq!(pieces.len(), 3, "{pieces:?}");
    assert!(matches!(&pieces[0], Piece::Text(t) if t.trim() == "Here is the plan:"));
    assert!(matches!(&pieces[1], Piece::Table { source, tsv } if source.contains("| Review settlement reconciliation |") && tsv.starts_with("Task\tOwner")));
    assert!(matches!(&pieces[2], Piece::Text(t) if t.trim() == "Done."));
    // Without a table the reply stays one piece, drawn as before.
    assert_eq!(reply_pieces("Just words."), vec![Piece::Text("Just words.".to_owned())]);
}

#[test]
fn reference_links_and_footnotes_resolve_across_split_pieces() {
    // 1. Definition after table, used before table.
    let after = "See [the docs][d] here.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n[d]: https://example.com/docs";
    let els = chat_elements(after);
    let texts = reply_texts(&els);
    assert!(
        !texts.iter().any(|s| s.contains("[the docs][d]")),
        "ref link before table should resolve, not render raw: {texts:?}"
    );
    assert!(
        texts.iter().any(|s| s.contains("the docs")),
        "resolved link text missing: {texts:?}"
    );

    // 2. Definition before table, used after table.
    let before = "[d]: https://example.com/docs\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\nSee [the docs][d] later.";
    let els = chat_elements(before);
    let texts = reply_texts(&els);
    assert!(
        !texts.iter().any(|s| s.contains("[the docs][d]")),
        "ref link after table should resolve, not render raw: {texts:?}"
    );
    assert!(
        texts.iter().any(|s| s.contains("the docs")),
        "resolved link text missing after table: {texts:?}"
    );

    // 3. Refs used inside table cells (defs both before and after table).
    let in_cell = "[a]: https://example.com/a\n\n| Item | Before | After |\n|---|---|---|\n| One | [alpha][a] | [beta][b] |\n\n[b]: https://example.com/b";
    let els = chat_elements(in_cell);
    let texts = reply_texts(&els);
    assert!(
        !texts.iter().any(|s| s.contains("[alpha][a]") || s.contains("[beta][b]")),
        "ref links inside table cells should resolve: {texts:?}"
    );
    assert!(texts.iter().any(|s| s.contains("alpha")), "alpha missing: {texts:?}");
    assert!(texts.iter().any(|s| s.contains("beta")), "beta missing: {texts:?}");
    assert_eq!(tables_tsv(in_cell), vec!["Item\tBefore\tAfter\nOne\talpha\tbeta".to_owned()]);

    // 4. Footnote reference before table with definition after table.
    let footnote = "Text[^1]\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n[^1]: https://example.com/note";
    let els = chat_elements(footnote);
    let texts = reply_texts(&els);
    assert!(
        !texts.iter().any(|s| s.contains("[^1]")),
        "footnote reference before table should resolve, not render raw: {texts:?}"
    );
    assert!(
        texts.iter().any(|s| s.contains("^1")),
        "resolved footnote text missing: {texts:?}"
    );
}

#[test]
fn a_wide_table_in_a_chat_reply_scrolls_sideways() {
    let elements = chat_elements(WIDE);
    let vp = elements
        .iter()
        .find(|el| el.scroll_axes[0])
        .expect("wide table should sit in a horizontal scroll viewport");
    let content_right = elements
        .iter()
        .filter(|el| el.path.starts_with(&vp.path) && el.path != vp.path)
        .map(|el| el.rect[0] + el.rect[2])
        .fold(vp.rect[0], f32::max);
    let content_width = content_right - vp.rect[0];
    assert!(
        content_width > vp.rect[2],
        "WIDE fixture must overflow its viewport: content_width={content_width}, viewport_width={}",
        vp.rect[2]
    );
}

#[test]
fn each_table_in_a_chat_reply_has_its_own_copy_button() {
    let reply = format!("{WIDE}\n\nBetween.\n\n| A | B |\n|---|---|\n| 1 | 2 |");
    let elements = chat_elements(&reply);
    for key in ["chat-table-copy-1-0", "chat-table-copy-1-1"] {
        let button = elements.iter().find(|el| el.key.as_deref() == Some(key));
        assert!(button.is_some(), "missing {key}");
    }
    assert!(!elements.iter().any(|el| el.key.as_deref() == Some("chat-table-copy-1-2")));
}

#[test]
fn nested_tables_in_blockquotes_and_lists_get_no_copy_button() {
    let reply = concat!(
        "> | Q1 | Q2 |\n",
        "> |---|---|\n",
        "> | a | b |\n\n",
        "- Item\n\n",
        "  | L1 | L2 |\n",
        "  |---|---|\n",
        "  | c | d |",
    );
    assert!(
        tables_tsv(reply).is_empty(),
        "nested tables should not be split out as standalone copyable tables"
    );
    let elements = chat_elements(reply);
    assert!(
        !elements
            .iter()
            .any(|el| el.key.as_deref().is_some_and(|k| k.starts_with("chat-table-copy-"))),
        "nested tables in blockquotes or lists must not get a Copy button"
    );
}

#[test]
fn clicking_copy_button_in_ui_copies_sanitized_tsv_and_shows_status() {
    let reply = concat!(
        "| Col | Val |\n",
        "|---|---|\n",
        "| tab | a\tb |\n",
        "| br | hi<br>there |\n",
        "| formula | =SUM(A1:A2) |\n",
        "| num | -42 |\n",
        "| ref | [docs][d] |\n\n",
        "Second table:\n\n",
        "| X | Y |\n",
        "|---|---|\n",
        "| 1 | 2 |\n\n",
        "[d]: https://example.com/docs",
    );
    let (_root, mut rt, board) = chat_runtime(reply);

    let btn0 = rt
        .elements()
        .into_iter()
        .find(|el| el.key.as_deref() == Some("chat-table-copy-1-0") && !el.exiting)
        .expect("first Copy button drawn");
    click(&mut rt, btn0.rect[0] + btn0.rect[2] / 2.0, btn0.rect[1] + btn0.rect[3] / 2.0);

    let copied = clip(&board).unwrap_or_default();
    assert_eq!(
        copied,
        concat!(
            "Col\tVal\n",
            "tab\ta b\n",
            "br\thi there\n",
            "formula\t'=SUM(A1:A2)\n",
            "num\t-42\n",
            "ref\tdocs",
        ),
        "Copy button must write sanitized TSV, not markdown or empty"
    );
    assert_eq!(rt.state.chat.said.as_deref(), Some(t("Table copied")));
    assert!(
        rt.elements().iter().any(|el| el.text.as_deref() == Some(t("Table copied"))),
        "Table copied status should be rendered in the UI"
    );

    let btn1 = rt
        .elements()
        .into_iter()
        .find(|el| el.key.as_deref() == Some("chat-table-copy-1-1") && !el.exiting)
        .expect("second Copy button drawn");
    click(&mut rt, btn1.rect[0] + btn1.rect[2] / 2.0, btn1.rect[1] + btn1.rect[3] / 2.0);
    assert_eq!(clip(&board).as_deref(), Some("X\tY\n1\t2"));
}

#[test]
fn a_long_code_line_in_a_chat_reply_still_wraps() {
    let long = "x".repeat(400);
    let elements = chat_elements(&format!("```\n{long}\n```"));
    let code = elements.iter().find(|el| el.text.as_deref() == Some(long.as_str())).expect("code text");
    assert!(code.rect[3] > 30.0, "code line should wrap onto several lines: {:?}", code.rect);
    assert!(!elements.iter().any(|el| el.scroll_axes[0]), "code block should not scroll sideways");
}

#[test]
fn selecting_chat_words_and_cells_copies_only_visible_text_and_pastes_into_composer() {
    use rune::{Key, KeyEvent, Mods};
    let reply = "Lead **Treasury** analyst.\n\n- Alpha bullet\n\n> Quoted sentence\n\n| Field | Value |\n|---|---|\n| Account | Settlement |";
    let (_root, mut rt, board) = chat_runtime(reply);
    let original = rt.state.chat.thread.clone();
    let spot = |rt: &Runtime<crate::App>, content: &str| {
        let item = rt.elements().into_iter().find(|el| {
            el.text.as_deref().is_some_and(|s| s.replace(['\u{2066}', '\u{2069}'], "").contains(content))
                && el.path.split('/').any(|part| part == "chat-turn-1") && !el.exiting
        }).unwrap_or_else(|| panic!("visible {content}"));
        let mut glyphs: Vec<_> = rt.instances.iter()
            .filter(|i| i.params[1] == rune::render::KIND_GLYPH)
            .map(|i| (i.rect[0] + i.rect[2] / 2.0, i.rect[1] + i.rect[3] / 2.0))
            .filter(|&(x,y)| x >= item.rect[0] && x <= item.rect[0]+item.rect[2] && y >= item.rect[1] && y <= item.rect[1]+item.rect[3])
            .collect();
        glyphs.sort_by(|a,b| a.0.total_cmp(&b.0));
        assert!(!glyphs.is_empty(), "glyphs for {content}");
        glyphs
    };
    let copy = |rt: &mut Runtime<crate::App>| {
        rt.key(KeyEvent { key: Key::Command('c'), mods: Mods { cmd: true, ..Mods::default() } });
        frames(rt, 3);
    };
    // Select the second word of formatted prose by a real drag, not Markdown source.
    let glyphs = spot(&rt, "Lead Treasury analyst.");
    let from = (glyphs[4].0-3.,glyphs[4].1);
    let to = (glyphs[11].0+3.,glyphs[11].1);
    rt.pointer_move(from.0,from.1);rt.pointer_down(from.0,from.1);frames(&mut rt,1);
    for n in 1..=6 { let f=n as f32/6.;
        rt.pointer_move(from.0+(to.0-from.0)*f,from.1+(to.1-from.1)*f);frames(&mut rt,1);
    }
    rt.pointer_up(to.0,to.1);frames(&mut rt,2);
    let selected=rt.selected_text().expect("drag selects formatted words");
    assert!(selected.contains("Treasury") && !selected.contains("**"), "{selected:?}");
    copy(&mut rt);assert_eq!(clip(&board).as_deref(),Some(selected.as_str()));
    for (line,word) in [("Alpha bullet","Alpha"),("Quoted sentence","Quoted"),("Settlement","Settlement")] {
        rt.frame(1.0);
        let g=spot(&rt,line);let (x,y)=g[1];
        click(&mut rt,x,y);click(&mut rt,x,y);
        let selection=rt.selected_text().expect("double click selects a word");
        assert_eq!(selection.trim(),word);
        copy(&mut rt);
        assert_eq!(clip(&board).as_deref(),Some(selection.as_str()));
    }
    // Right-click after a selection: Copy copies the selected cell word, not the table/reply.
    let (x,y)=spot(&rt,"Settlement")[1];
    rt.secondary_down(x,y);rt.secondary_up(x,y);frames(&mut rt,3);
    let menu=rt.elements().into_iter().find(|el|el.key.as_deref()==Some("chat-msg-copy")).expect("Copy menu");
    click(&mut rt,menu.rect[0]+menu.rect[2]/2.,menu.rect[1]+menu.rect[3]/2.);
    assert_eq!(clip(&board).unwrap().trim(),"Settlement");
    let input=rt.elements().into_iter().find(|el|el.key.as_deref()==Some("chat-input")).unwrap();
    click(&mut rt,input.rect[0]+12.,input.rect[1]+input.rect[3]/2.);
    rt.key(KeyEvent { key: Key::Command('v'), mods: Mods { cmd: true, ..Mods::default() } });frames(&mut rt,3);
    assert_eq!(rt.state.chat.prompt.text.trim(),"Settlement");
    assert_eq!(rt.state.chat.thread,original,"selection must not edit messages");
}
