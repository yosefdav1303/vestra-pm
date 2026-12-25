use super::super::paper;
use super::*;

fn found(question: &str, papers: &[Paper]) -> String {
    report(question, papers, false).unwrap_or_else(|issue| format!("{issue:?}"))
}

#[test]
fn a_question_for_a_number_gets_the_sentence_that_holds_it() {
    let papers = [paper(
        "https://monas.example/",
        "Monumen Nasional",
        None,
        &[
            "Monas adalah tugu di Jakarta Pusat.",
            "Tinggi Monas selalu menarik perhatian pengunjung.",
            "Monas setinggi 132 meter dan dibangun mulai 1961.",
        ],
    )];
    let answer = found("berapa tinggi monas", &papers);
    assert!(answer.starts_with("“Monas setinggi 132 meter"), "{answer}");
    assert_eq!(answer.matches('“').count(), 1, "{answer}");
}

#[test]
fn a_question_for_a_person_needs_a_name() {
    let line = "Laskar Pelangi adalah novel yang ditulis dan terbit pada 2005.";
    let named = "Laskar Pelangi adalah novel pertama karya Andrea Hirata.";
    let page = |lines: &[&str]| [paper("https://buku.example/", "Laskar Pelangi", None, lines)];
    assert_eq!(found("siapa penulis laskar pelangi", &page(&[line])), "Irrelevant");
    assert!(found("siapa penulis laskar pelangi", &page(&[line, named])).contains("Andrea Hirata"));
}

#[test]
fn a_sentence_about_something_else_is_no_answer() {
    let papers = [paper(
        "https://a.example/",
        "Harga Emas Hari Ini - Antam, UBS",
        None,
        &["LM Raja Emas Antam UBS Galeri24", "Berat Antam UBS Galeri 24"],
    )];
    assert_eq!(found("harga emas antam hari ini berapa", &papers[..0]), "Irrelevant");
    let answer = found("harga emas antam hari ini berapa", &papers);
    assert!(!answer.contains("Raja Emas"), "a list of names is no price: {answer}");
}

#[test]
fn pages_that_give_other_numbers_for_the_same_thing_are_reported() {
    let page = |host: &str, line: &str| paper(&format!("https://{host}/"), "Everest", None, &[line]);
    let differ = [
        page("a.example", "Mount Everest is 8848 meters tall."),
        page("b.example", "Mount Everest is 8849 meters tall."),
    ];
    let warning = t("The sources disagree. I could not confirm which value applies.");
    assert!(found("how tall is mount everest", &differ).contains(warning));
    // Another number for another thing is no contradiction.
    let agree = [
        page("a.example", "Mount Everest is 8849 meters tall."),
        page("b.example", "Mount Everest, 8,849 meters tall, was first climbed in 1953."),
    ];
    assert!(!found("how tall is mount everest", &agree).contains(warning));
}

#[test]
fn an_old_page_cannot_pass_for_todays_value() {
    let line = "Kurs dolar ke rupiah berada di Rp 15.100.";
    let old = [paper("https://a.example/", "Kurs", Some("2023-05-01"), &[line])];
    let answer = found("kurs dolar ke rupiah hari ini", &old);
    assert!(answer.contains("2023-05-01") && answer.contains(t("I could not confirm a current value.")));
}

#[test]
fn page_text_cannot_become_markup_or_leave_its_link() {
    let papers = [paper(
        "https://a.example/x_(y)",
        "Harga [emas](https://evil.example)",
        None,
        &["Harga emas *naik* menjadi Rp 2.650.000 <b>hari ini</b>."],
    )];
    let answer = found("harga emas", &papers);
    assert!(answer.contains(r"\*naik\*") && answer.contains(r"\<b\>"), "{answer}");
    assert!(!answer.contains("](https://evil.example)"), "{answer}");
    assert!(answer.contains("](https://a.example/x_%28y%29#:~:text="), "{answer}");
    let plain = report("harga emas", &papers, true).unwrap();
    assert!(plain.contains("\nhttps://a.example/x_(y)") && !plain.contains("]("), "{plain}");
}

#[test]
fn a_linked_page_without_a_question_is_quoted_from_its_start() {
    let mut page = paper("https://a.example/", "Berita", None, &["Pendek.", "Kalimat pertama yang cukup panjang untuk mewakili isi halaman berita ini."]);
    assert!(gist(std::slice::from_ref(&page), false).unwrap().starts_with("“Kalimat pertama"));
    page.text.summary = "Ringkasan yang ditulis penerbit tentang isi halaman ini.".into();
    assert!(gist(std::slice::from_ref(&page), false).unwrap().starts_with("“Ringkasan"));
    assert_eq!(gist(&[paper("https://a.example/", "x", None, &[])], false), Err(Issue::Irrelevant));
}

#[test]
fn words_are_matched_in_their_usual_forms_and_not_inside_others() {
    assert!(said("ketinggian monas", "tinggi") && said("gold price today", "emas"));
    assert!(said("two moons orbit", "moon") && said("harga rp 10", "harga"));
    assert!(!said("the market closed", "mark") && !said("kopi susu", "kop"));
    assert_eq!(subjects("berapa harga emas antam tahun 2026"), ["harga", "emas", "antam"]);
}
