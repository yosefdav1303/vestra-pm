use super::*;
use crate::pages::notes_inline::{BOLD, ITALIC};

/// A note with its caret at `¦`, or its selection between two of them.
fn note(marked: &str) -> TextEdit {
    let spots: Vec<usize> = marked.match_indices('¦').map(|(at, _)| at).collect();
    let mut edit = TextEdit::new(marked.replace('¦', ""));
    match spots[..] {
        [one] => edit.set_caret(one),
        [one, two] => edit.set_selection(one, two - '¦'.len_utf8()),
        _ => panic!("one caret or one selection"),
    }
    edit
}

fn seen(edit: &TextEdit) -> String {
    let (from, to) = edit.range();
    let mut text = edit.text.clone();
    if from != to {
        text.insert(to, '¦');
    }
    text.insert(from, '¦');
    text
}

/// The field's own Backspace, after ours let it through.
fn press_backspace(edit: &mut TextEdit) {
    if !backspace(edit) {
        delete_letter(edit, true);
    }
}

fn press_delete(edit: &mut TextEdit) {
    if !delete(edit) {
        delete_letter(edit, false);
    }
}

fn type_in(edit: &mut TextEdit, words: &str) {
    for letter in words.chars() {
        before_typing(edit);
        edit.insert(&letter.to_string());
        after_typing(edit);
    }
}

fn after(marked: &str, act: impl Fn(&mut TextEdit)) -> String {
    let mut edit = note(marked);
    let before = edit.text.clone();
    act(&mut edit);
    let result = seen(&edit);
    // Every act is one step to undo.
    if edit.text != before {
        edit.undo();
        assert_eq!(edit.text, before, "one undo from {marked}");
    }
    result
}

const EVERYTHING: &str = "Intro **tebal** dan [[Plan]]\n# Satu\n## Dua\n### Tiga\n- [ ] buka\n- [x] tutup\n- butir\n  - anak\n1. satu\n7. dua\n> 💡 ingat\n> kutipan\n``` let a = 1;\n```rust fn x() {}\n```sql\nSELECT 1\n\n```\n---\n| a | b |\n| --- | --- |\n| 1 | c \\| d |\n![foto.png](vestra-file:3)\n[spec [1].pdf](vestra-file:4)\n[Halaman](vestra-note:5)\nSELECT id,\n  name\nFROM t;\n```sql SELECT 1\n``` \n```sql FROM t;\n\n\t\r\n😀 akhir ";

#[test]
fn a_note_is_read_block_by_block() {
    let kinds: Vec<What> = parts(EVERYTHING)
        .into_iter()
        .map(|part| part.what)
        .collect();
    use What::*;
    assert_eq!(
        kinds,
        [
            Text,
            Head(1),
            Head(2),
            Head(3),
            Todo(false),
            Todo(true),
            Bullet,
            Text,
            Number(1),
            Number(2),
            Callout,
            Quote,
            Code,
            Code,
            Fence,
            Divider,
            Table,
            Picture(3),
            File(4),
            Page(5),
            Query,
            Code,
            Code,
            Code,
            Text,
            Text,
            Text
        ]
    );
}

#[test]
fn the_blocks_joined_are_the_text_byte_for_byte() {
    for body in [
        EVERYTHING,
        "",
        "\n",
        "\n\n\n",
        "```",
        "```\n```",
        "```sql\n```",
        "|",
        "| a",
        "a\r\nb\r\n",
        "```\nx",
        "> ",
        ">",
        "-",
        "- ",
        "[](vestra-note:1)",
        "![](vestra-file:9)",
        "```a b\n```",
    ] {
        let all = parts(body);
        let joined: Vec<&str> = all.iter().map(|part| &body[part.range.clone()]).collect();
        assert_eq!(joined.join("\n"), body);
        for part in all {
            let words = part.words();
            assert!(
                words.start <= words.end && words.end <= part.range.end,
                "{body:?}"
            );
            assert!(body.is_char_boundary(words.start) && body.is_char_boundary(words.end));
        }
    }
}

#[test]
fn old_pastes_of_sql_still_read_as_code() {
    let words = |body: &str| -> Vec<(What, String)> {
        parts(body)
            .iter()
            .map(|part| (part.what, body[part.words()].to_owned()))
            .collect()
    };
    // Every line had its own marker once, sometimes twice.
    assert_eq!(
        words("a\n```sql SELECT id,\n```sql ```sql   name\n``` \n```SQL FROM t;\nb"),
        [
            (What::Text, "a".into()),
            (What::Code, "SELECT id,".into()),
            (What::Code, "  name".into()),
            (What::Code, "".into()),
            (What::Code, "FROM t;".into()),
            (What::Text, "b".into()),
        ]
    );
    assert_eq!(
        words("SELECT id,\n  name\nFROM tasks;\nb")[0],
        (What::Query, "SELECT id,\n  name\nFROM tasks;".into())
    );
    // A query that holds a fence sits between longer ones.
    let sql = "-- report\nselect id,  \n\tname\n\nfrom t\n```\n";
    let stored = crate::pages::notes_code::sql_block(sql);
    assert_eq!(words(&stored), [(What::Fence, sql.to_owned())]);
}

#[test]
fn enter_carries_a_list_on_and_an_empty_item_ends_it() {
    assert_eq!(after("- a¦b", enter), "- a\n- ¦b");
    assert_eq!(after("- [x] a¦", enter), "- [x] a\n- [ ] ¦");
    assert_eq!(after("9. a¦", enter), "9. a\n10. ¦");
    assert_eq!(after("``` a¦", enter), "``` a\n``` ¦");
    for item in ["- ¦", "- [ ] ¦", "3. ¦", "``` ¦", "> ¦", "> 💡 ¦", "## ¦"] {
        assert_eq!(after(item, enter), "¦", "{item}");
    }
}

#[test]
fn enter_after_a_heading_or_a_quote_goes_back_to_text() {
    assert_eq!(after("## Judul¦", enter), "## Judul\n¦");
    assert_eq!(after("## Ju¦dul", enter), "## Ju\n¦dul");
    assert_eq!(after("## ¦Judul", enter), "\n## ¦Judul");
    assert_eq!(after("> 💡 ingat¦", enter), "> 💡 ingat\n¦");
}

#[test]
fn enter_inside_bold_words_keeps_both_halves_bold() {
    assert_eq!(after("a **sa¦tu** b", enter), "a **sa**\n¦**tu** b");
    assert_eq!(after("- **sa¦tu**", enter), "- **sa**\n- ¦**tu**");
}

#[test]
fn enter_works_around_what_has_no_words() {
    assert_eq!(after("---¦", enter), "---\n¦");
    assert_eq!(
        after("![a](vestra-file:1)¦\nb", enter),
        "![a](vestra-file:1)\n¦\nb"
    );
    assert_eq!(
        after("[Hal¦aman](vestra-note:1)", enter),
        "[Halaman](vestra-note:1)\n¦"
    );
}

#[test]
fn a_code_block_opens_and_is_left_with_enter() {
    assert_eq!(after("```sql¦", enter), "```sql\n¦\n```");
    assert_eq!(
        after("```sql\nSELECT 1¦\n```", enter),
        "```sql\nSELECT 1\n¦\n```"
    );
    assert_eq!(
        after("```sql\nSELECT 1\n¦\n```", enter),
        "```sql\nSELECT 1\n```\n¦"
    );
    assert_eq!(after("```\na\n¦\nb\n```", enter), "```\na\n\n¦\nb\n```");
}

#[test]
fn backspace_at_a_line_start_makes_it_text_then_joins_it() {
    assert_eq!(after("a\n- ¦b", press_backspace), "a\n¦b");
    assert_eq!(after("a\n¦b", press_backspace), "a¦b");
    assert_eq!(after("- [x] ¦b", press_backspace), "¦b");
    assert_eq!(after("> 💡 ¦b", press_backspace), "¦b");
    assert_eq!(after("¦b", press_backspace), "¦b");
    assert_eq!(
        after("[Hal](vestra-note:1)\n¦", press_backspace),
        "[Hal¦](vestra-note:1)"
    );
}

#[test]
fn backspace_takes_an_object_whole_and_only_when_it_is_chosen() {
    assert_eq!(after("---\n¦", press_backspace), "---¦");
    assert_eq!(after("---\n¦kata", press_backspace), "---¦\nkata");
    assert_eq!(
        after("a\n![x](vestra-file:1)¦\nb", press_backspace),
        "a\n¦\nb"
    );
    assert_eq!(after("| a |\n| --- |¦\nb", press_backspace), "¦\nb");
    assert_eq!(after("```\n¦\n```", press_backspace), "¦");
    assert_eq!(after("```\n¦x\n```", press_backspace), "```\n¦x\n```");
}

#[test]
fn a_marker_pair_goes_with_its_last_letter() {
    assert_eq!(after("a **b**¦", press_backspace), "a ¦");
    assert_eq!(after("a **b¦**", press_backspace), "a ¦");
    assert_eq!(after("a **bc**¦", press_backspace), "a **b¦**");
    assert_eq!(after("a¦ **b**", press_backspace), "¦ **b**");
    assert_eq!(after("ab **¦c**", press_backspace), "ab¦**c**");
    assert_eq!(after("- **¦c**", press_backspace), "¦**c**");
    assert_eq!(after("a ¦**b**", press_delete), "a ¦");
    assert_eq!(after("a **b¦**c", press_delete), "a **b**¦");
}

#[test]
fn delete_at_a_line_end_pulls_the_next_line_up_without_its_marker() {
    assert_eq!(after("a¦\n## b", press_delete), "a¦b");
    assert_eq!(after("a¦\nb", press_delete), "a¦b");
    assert_eq!(after("¦\n- b", press_delete), "- ¦b");
    assert_eq!(after("a¦\n---\nb", press_delete), "a\n---¦\nb");
    assert_eq!(after("a¦", press_delete), "a¦");
}

#[test]
fn a_selection_across_lines_is_deleted_cleanly() {
    assert_eq!(after("## sa¦tu\n- du¦a", press_backspace), "## sa¦a");
    assert_eq!(after("**sa¦tu** x\ny *du¦a*", press_backspace), "**sa¦**a");
    assert_eq!(after("a¦a\n---\nb¦b", press_backspace), "a¦b");
    assert_eq!(
        after("a¦a\n```sql\nSEL¦ECT\n```", press_backspace),
        "a¦\n```sql\nECT\n```"
    );
    assert_eq!(
        after("```sql\nSEL¦ECT\n```\nb¦b", press_backspace),
        "```sql\nSEL¦\n```\nb"
    );
    assert_eq!(after("¦a\n```sql\nx\n```¦", press_backspace), "¦");
}

#[test]
fn the_whole_note_goes_when_all_of_it_is_selected() {
    let clear = |edit: &mut TextEdit| {
        settle(edit);
        press_backspace(edit);
    };
    assert_eq!(after("¦## a\n- b¦", clear), "¦");
    assert_eq!(after("## ¦a\n- b¦", clear), "## ¦");
    assert_eq!(after("¦```sql\nx\n```\n---¦", clear), "¦");
}

#[test]
fn typing_turns_markers_into_blocks() {
    let typed = |words: &str| {
        let mut edit = TextEdit::new("");
        type_in(&mut edit, words);
        (parts(&edit.text)[0].what, seen(&edit))
    };
    assert_eq!(typed("# Judul"), (What::Head(1), "# Judul¦".into()));
    assert_eq!(typed("- satu"), (What::Bullet, "- satu¦".into()));
    assert_eq!(typed("* satu"), (What::Bullet, "- satu¦".into()));
    assert_eq!(typed("[] satu"), (What::Todo(false), "- [ ] satu¦".into()));
    assert_eq!(
        typed("- [ ] satu"),
        (What::Todo(false), "- [ ] satu¦".into())
    );
    assert_eq!(typed("1. satu"), (What::Number(1), "1. satu¦".into()));
    assert_eq!(typed("> satu"), (What::Quote, "> satu¦".into()));
    assert_eq!(typed("``` satu"), (What::Code, "``` satu¦".into()));
    assert_eq!(typed("---satu"), (What::Divider, "---\nsatu¦".into()));
    assert_eq!(
        typed("SQL / data | 2 * 3"),
        (What::Text, "SQL / data | 2 * 3¦".into())
    );
}

#[test]
fn typing_on_an_object_goes_under_it() {
    let mut edit = note("a\n![x](vestra-file:1)¦\nb");
    type_in(&mut edit, "hai");
    assert_eq!(seen(&edit), "a\n![x](vestra-file:1)\nhai¦\nb");
    // An input method puts its letters straight in.
    let mut edit = note("![x](vestra-file:1)hai¦");
    after_typing(&mut edit);
    assert_eq!(seen(&edit), "![x](vestra-file:1)\nhai¦");
}

#[test]
fn the_caret_never_rests_inside_a_marker() {
    for (from, to) in [
        ("¦## a", "## ¦a"),
        ("-¦ a", "- ¦a"),
        ("| a |\n|¦ --- |", "| a |\n| --- |¦"),
        ("``¦`\nx\n```", "```\n¦x\n```"),
        ("[a](vestra-¦note:1)", "[a¦](vestra-note:1)"),
    ] {
        let mut edit = note(from);
        settle(&mut edit);
        assert_eq!(seen(&edit), to);
    }
}

#[test]
fn a_block_changes_kind_and_keeps_its_words() {
    let turned = |from: &str, marker: &str| {
        after(from, |edit| {
            let which = chosen(edit, &parts(&edit.text));
            turn(edit, which, marker);
        })
    };
    assert_eq!(turned("sa¦tu", "## "), "## sa¦tu");
    assert_eq!(turned("- [x] sa¦tu", "> 💡 "), "> 💡 sa¦tu");
    assert_eq!(turned("## sa¦tu", ""), "sa¦tu");
    assert_eq!(
        turned("a\n- s¦atu\n---\n## du¦a\nb", "- [ ] "),
        "a\n- [ ] s¦atu\n---\n- [ ] du¦a\nb"
    );
}

#[test]
fn whole_lines_take_an_empty_line_or_go_under_the_block() {
    let put_line = |edit: &mut TextEdit| insert_lines(edit, &["---".to_owned()]);
    assert_eq!(after("a\n¦", put_line), "a\n---\n¦");
    assert_eq!(after("a¦b\nc", put_line), "ab\n---\n¦c");
    assert_eq!(after("- ¦", put_line), "- \n---\n¦");
    assert_eq!(
        after("¦\n![x](vestra-file:1)", put_line),
        "---\n¦\n![x](vestra-file:1)"
    );
}

#[test]
fn blocks_move_copy_and_go() {
    assert_eq!(after("a¦\nb\nc", |e| shift(e, 0, 3)), "b\nc\na¦");
    assert_eq!(after("a\nb\nc¦", |e| shift(e, 2, 0)), "c¦\na\nb");
    assert_eq!(
        after("a¦\n| x |\n| --- |\nc", |e| shift(e, 1, 0)),
        "| x |\n| --- |\na¦\nc"
    );
    assert_eq!(after("- a¦\nb", |e| duplicate(e, 0)), "- a\n- a¦\nb");
    assert_eq!(after("a¦\nb\nc", |e| remove(e, 1)), "a\n¦c");
    assert_eq!(after("a\nb¦", |e| remove(e, 1)), "a¦");
    assert_eq!(after("a¦", |e| remove(e, 0)), "¦");
}

#[test]
fn looks_cover_a_selection_across_lines_and_come_off() {
    let bold = |edit: &mut TextEdit| style(edit, BOLD);
    assert_eq!(after("- sa¦tu\n## du¦a", bold), "- sa**¦tu**\n## **du¦**a");
    assert_eq!(after("- sa**¦tu**\n## **du¦**a", bold), "- sa¦tu\n## du¦a");
    let italic = |edit: &mut TextEdit| style(edit, ITALIC);
    assert_eq!(after("¦a **b** c¦", italic), "*¦a **b** c¦*");
    assert_eq!(after("---¦\n``` a¦", bold), "---¦\n``` a¦");
}

#[test]
fn bold_typed_with_a_shortcut_carries_on_until_it_is_pressed_again() {
    let mut edit = note("a ¦");
    assert!(pend(&mut edit, BOLD));
    type_styled(&mut edit, "b", BOLD);
    assert_eq!(seen(&edit), "a **b¦**");
    type_in(&mut edit, "cd");
    assert_eq!(seen(&edit), "a **bcd¦**");
    assert!(!pend(&mut edit, BOLD));
    type_in(&mut edit, " e");
    assert_eq!(seen(&edit), "a **bcd** e¦");
}

#[test]
fn a_slash_opens_the_menu_at_a_line_start_or_after_a_space() {
    let found = |marked: &str| {
        let edit = note(marked);
        command(&edit).map(|range| edit.text[range].to_owned())
    };
    assert_eq!(found("/¦"), Some("/".into()));
    assert_eq!(found("- [ ] beli /ta¦"), Some("/ta".into()));
    assert_eq!(found("SQL / ¦data"), None);
    assert_eq!(found("a/b¦"), None);
    assert_eq!(found("``` a /¦"), None);
    let link = note("lihat [[Pl¦");
    assert_eq!(linking(&link).map(|range| range.start), Some(6));
    assert_eq!(linking(&note("[[Plan]] ¦")), None);
}

#[test]
fn pasted_lines_read_as_markdown_where_they_land() {
    let pasted = |from: &str, words: &str| after(from, |edit| paste(edit, words));
    assert_eq!(pasted("¦", "## a\r\n- b"), "## a\n- b¦");
    assert_eq!(pasted("- ¦", "- a\n- b"), "- a\n- b¦");
    assert_eq!(pasted("sa¦tu", "x\ny"), "sax\ny¦tu");
    assert_eq!(pasted("``` ¦", "a\nb"), "``` a\n``` b¦");
    assert_eq!(pasted("```\n¦\n```", "# a\n- b"), "```\n# a\n- b¦\n```");
    assert_eq!(
        pasted("sa¦tu", "```sql\nSELECT 1\n```"),
        "sa\n```sql\nSELECT 1\n```\n¦tu"
    );
    assert_eq!(pasted("satu¦", "| a |\n| --- |"), "satu\n| a |\n| --- |\n¦");
}

#[test]
fn a_rewrite_touches_only_what_differs() {
    let mut edit = note("satu\ndua¦\ntiga");
    rewrite(&mut edit, "satu\ndua\nempat");
    assert_eq!(seen(&edit), "satu\ndua¦\nempat");
    edit.undo();
    assert_eq!(edit.text, "satu\ndua\ntiga");
    let mut edit = note("é¦");
    rewrite(&mut edit, "è");
    assert_eq!(edit.text, "è");
}

#[test]
fn a_box_is_ticked_without_moving_the_caret() {
    assert_eq!(after("- [ ] a\nb¦", |e| tick(e, 0)), "- [x] a\nb¦");
    assert_eq!(after("- [X] a\nb¦", |e| tick(e, 0)), "- [ ] a\nb¦");
}

/// Any run of keys leaves text that still reads as whole blocks, and can all be undone.
#[test]
fn random_editing_never_breaks_a_note() {
    let mut seed = 7_u64;
    let mut roll = |most: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % most.max(1)
    };
    for _ in 0..60 {
        let mut edit = TextEdit::new(EVERYTHING);
        let whole = |edit: &TextEdit| {
            let objects = parts(&edit.text)
                .iter()
                .filter(|p| p.what.is_object())
                .count();
            objects
        };
        for _ in 0..40 {
            let spot = |at: usize, text: &str| text.floor_char_boundary(at);
            let (a, b) = (roll(edit.text.len() + 1), roll(edit.text.len() + 1));
            let (a, b) = (spot(a, &edit.text), spot(b, &edit.text));
            if roll(3) == 0 {
                edit.set_selection(a, b);
            } else {
                edit.set_caret(a);
            }
            settle(&mut edit);
            match roll(11) {
                0 | 1 => enter(&mut edit),
                2 | 3 => press_backspace(&mut edit),
                4 => press_delete(&mut edit),
                5 => style(&mut edit, BOLD),
                6 => {
                    let count = parts(&edit.text).len();
                    shift(&mut edit, roll(count), roll(count + 1));
                }
                7 => paste(&mut edit, "x\n- y\n| a |\n| --- |"),
                8 => {
                    let which = chosen(&edit, &parts(&edit.text));
                    turn(&mut edit, which, "- [ ] ");
                }
                _ => type_in(&mut edit, "- a /b"),
            }
            settle(&mut edit);
            let all = parts(&edit.text);
            assert_eq!(all.last().unwrap().range.end, edit.text.len());
            let _ = whole(&edit);
        }
        while edit.history_len().0 > 0 {
            edit.undo();
        }
        assert_eq!(edit.text, EVERYTHING);
    }
}

#[test]
fn supported_mermaid_fences_are_flow_objects_and_other_code_stays_code() {
    let first = "flowchart TD\n A[User] --> B[Workspace]\n B --> C{Ready?}\n C -->|Yes| A";
    let second = "flowchart LR\n a[\"Rapat\"] --> b[\"Tugas\"]";
    let invalid = "```mermaid\nzzz ini bukan diagram\n```";
    let sql = "```sql\nSELECT id FROM tasks;\n```";
    let body = format!("## Main flow\n```mermaid\n{first}\n```\nThen\n````MERMAID\n{second}\n````\n{invalid}\n{sql}");
    let all = parts(&body);
    assert_eq!(
        all.iter().map(|part| part.what).collect::<Vec<_>>(),
        [What::Head(2), What::Flow, What::Text, What::Flow, What::Fence, What::Fence],
    );
    assert_eq!(flow_source(&body[all[1].range.clone()]), Some(first));
    assert_eq!(flow_source(&body[all[3].range.clone()]), Some(second));
    assert!(all[1].words().is_empty() && all[3].words().is_empty());
    assert_eq!(
        all.iter().map(|part| &body[part.range.clone()]).collect::<Vec<_>>().join("\n"),
        body,
    );
    assert!(parts("```mermaid\nflowchart TD\nA --> B").iter().all(|part| part.what != What::Flow));
}
