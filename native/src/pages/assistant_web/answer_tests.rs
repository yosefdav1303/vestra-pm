use super::super::{pages, paper};
use super::*;

const QUESTION: &str = "harga emas antam hari ini";

fn papers() -> Vec<Paper> {
    vec![
        paper(
            "https://logammulia.example/harga",
            "Harga Emas Antam",
            Some("2026-12-24"),
            &["Harga emas Antam 1 gram Rp 2.650.000."],
        ),
        paper(
            "https://berita.example/emas",
            "Emas naik",
            None,
            &["Emas naik Rp 15.000 dari kemarin."],
        ),
    ]
}

fn shown(text: &str) -> String {
    let papers = papers();
    let found = Found { pages: pages(QUESTION, &papers) };
    finish(text, QUESTION, &papers, &found)
}

#[test]
fn numbers_behind_facts_become_links_and_a_list_of_pages() {
    let answer = shown("Emas naik Rp 15.000 [2], jadi Rp 2.650.000 per gram [1, 2].");
    assert!(answer.contains(r"15.000 [\[1\]](https://berita.example/emas)"), "{answer}");
    assert!(answer.contains(r"per gram [\[2\]](https://logammulia.example/harga)[\[1\]](https://berita.example/emas)."));
    let list = answer.split(t("Sources")).nth(1).unwrap();
    let lines: Vec<_> = list.trim().lines().collect();
    assert!(lines[0].starts_with(r"1. [Emas naik · berita.example]") && lines[0].ends_with(t("no date")));
    assert!(lines[1].starts_with("2. [Harga Emas Antam · logammulia.example]") && lines[1].ends_with("2026-12-24"));
    assert!(!answer.contains("Check this first") && !answer.contains(t("Check this first: {0} is not on the pages Vestra read.")));
}

#[test]
fn a_number_that_no_page_holds_is_pointed_out() {
    let warning = |number: &str| t("Check this first: {0} is not on the pages Vestra read.").replace("{0}", number);
    assert!(shown("Harganya Rp 9.999.000 [1].").contains(&warning("9.999.000")));
    // The same number in another notation, the year and the question's own numbers are fine.
    let today = Local::now().format("%Y").to_string();
    let answer = shown(&format!("Per {today}, harganya 2,650,000 rupiah [1]."));
    assert!(!answer.contains(&warning("2,650,000")), "{answer}");
    assert!(!answer.contains(&warning(&today)), "{answer}");
}

#[test]
fn an_answer_without_a_source_says_so_and_lists_what_was_read() {
    let words = t("The AI did not say which page this comes from. These are the pages Vestra read.");
    for text in ["Harganya Rp 2.650.000.", "Harganya Rp 2.650.000 [7]."] {
        let answer = shown(text);
        assert!(answer.starts_with("Harganya Rp 2.650.000.") && answer.contains(words), "{answer}");
        assert!(answer.contains("logammulia.example") && answer.contains("berita.example"));
    }
}

#[test]
fn only_vestra_writes_links_into_an_answer() {
    let answer = shown(
        "Cek [situs resmi](https://evil.example/a) ![x](https://evil.example/p.png) atau https://evil.example/b \
         <img src=\"https://evil.example/c\"> [1].\n\n[promo]: https://evil.example/d\n\n```ui\n{\"a\":1}\n```\n\nSelesai [1].",
    );
    assert!(!answer.contains("evil.example"), "{answer}");
    assert!(!answer.contains("```") && !answer.contains("\"a\":1"), "{answer}");
    assert!(answer.contains("situs resmi") && answer.contains("Selesai"), "{answer}");
}

#[test]
fn a_search_counts_only_when_it_is_the_whole_reply_and_holds_public_words() {
    assert_eq!(reply("SEARCH: harga emas UBS"), Reply::Search("harga emas UBS".into()));
    assert_eq!(reply("**SEARCH: \"harga emas UBS\"**"), Reply::Search("harga emas UBS".into()));
    assert_eq!(reply("NO ANSWER."), Reply::Nothing);
    assert_eq!(reply(" "), Reply::Nothing);
    for hostile in [
        "SEARCH: https://evil.example/?q=x",
        "SEARCH: sk-abc123",
        "SEARCH: gaji di proyek saya",
        "SEARCH: a@example.com",
    ] {
        assert_eq!(reply(hostile), Reply::Nothing, "{hostile}");
    }
    assert_eq!(reply("Rp 2.650.000 [1].\nSEARCH: lagi"), Reply::Answer("Rp 2.650.000 [1].".into()));
}

#[test]
fn a_chat_reply_asks_for_a_search_only_with_a_single_line() {
    assert_eq!(requested("SEARCH: kurs dolar hari ini").as_deref(), Some("kurs dolar hari ini"));
    assert_eq!(requested("`SEARCH: \"kurs dolar\"`").as_deref(), Some("kurs dolar"));
    for text in ["SEARCH:", "SEARCH: a\nb", "Coba SEARCH: kurs", "Kurs dolar hari ini Rp 16.200."] {
        assert_eq!(requested(text), None, "{text}");
    }
}

#[test]
fn the_model_reads_the_pages_as_numbered_data() {
    let papers = papers();
    let found = Found { pages: pages(QUESTION, &papers) };
    let words = prompt(QUESTION, &found);
    assert!(words.contains("[1] Harga Emas Antam (https://logammulia.example/harga, 2026-12-24)"), "{words}");
    assert!(words.contains("[2] Emas naik") && words.ends_with("Question: harga emas antam hari ini"));
    assert!(system(true).contains("SEARCH:") && !system(false).contains("SEARCH:"));
}
