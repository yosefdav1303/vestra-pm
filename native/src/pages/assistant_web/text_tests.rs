use super::*;

#[test]
fn a_page_becomes_its_sentences_and_rows_without_the_furniture() {
    let page = read(
        r#"<html><head><title> Harga  Emas </title><meta name="description" content="Harga emas Antam hari ini."></head>
        <body><nav><a href="/">Beranda</a></nav><div class="cookie-banner">Kami memakai cookie untuk situs ini.</div>
        <main><h1>Harga emas</h1><p>Harga emas Rp. 2.500 per gram. Naik Rp 10.000 dari No. 5 kemarin.</p>
        <table><tr><th>Berat</th><th>Harga</th></tr><tr><td><p>1 gram</p></td><td>Rp 2.650.000</td></tr></table>
        <p style="display: none">Harga palsu Rp 1.</p><script>var harga = 1;</script></main>
        <footer>Hak cipta</footer></body></html>"#,
    )
    .unwrap();
    assert_eq!(page.title, "Harga Emas");
    assert_eq!(page.summary, "Harga emas Antam hari ini.");
    assert_eq!(
        page.lines,
        [
            "Harga emas",
            "Harga emas Rp. 2.500 per gram.",
            "Naik Rp 10.000 dari No. 5 kemarin.",
            "Berat | Harga",
            "1 gram | Rp 2.650.000",
        ]
    );
}

#[test]
fn a_page_keeps_its_own_dates_and_the_facts_it_states_for_machines() {
    let page = read(
        r#"<title>Museum</title><meta property="article:published_time" content="2026-01-02T08:00:00+07:00">
        <script type="application/ld+json">{"@graph":[{"dateModified":"2026-12-20","offers":{"price":"25000","priceCurrency":"IDR"}}]}</script>
        <p>Museum buka setiap hari.</p>"#,
    )
    .unwrap();
    assert_eq!(page.published.as_deref(), Some("2026-01-02"));
    assert_eq!(page.date(), Some("2026-12-20"));
    let facts = page.lines.last().unwrap();
    assert!(facts.contains("price: 25000") && facts.contains("priceCurrency: IDR"), "{facts}");
}

#[test]
fn a_sign_in_page_is_locked_but_an_article_beside_a_sign_in_box_is_not() {
    let box_only = "<title>Berita</title><p>Sign in to continue</p>";
    assert_eq!(read(box_only).unwrap_err(), Issue::Locked);
    let article = format!("{box_only}<article><p>{}</p></article>", "Harga emas naik hari ini. ".repeat(40));
    assert!(read(&article).is_ok());
    assert_eq!(read("<title>Just a moment...</title><p>x</p>").unwrap_err(), Issue::Locked);
}

#[test]
fn a_page_that_nests_without_end_is_still_read() {
    let deep = format!("{}<p>Harga emas Rp 10.</p>", "<div>".repeat(20_000));
    let lines = std::thread::spawn(move || read(&deep).unwrap().lines).join().unwrap();
    assert!(lines.iter().any(|line| line.contains("Rp 10")));
}

#[test]
fn a_model_gets_the_lines_about_the_question_within_its_share() {
    let mut lines = vec!["Berita ekonomi hari ini.".to_owned()];
    lines.extend((0..400).map(|n| format!("Baris pengisi nomor {n} tanpa hubungan apa pun.")));
    lines.push("Harga emas Antam".to_owned());
    lines.push("1 gram | Rp 2.650.000 [9]".to_owned());
    let page = Text { lines, ..Default::default() };
    let shown = focus(&page, &["harga", "emas"], 900);
    assert!(shown.len() <= 900, "{}", shown.len());
    assert!(shown.starts_with("Berita ekonomi"));
    assert!(shown.contains("Harga emas Antam\n1 gram | Rp 2.650.000 (9)"), "{shown}");
}

#[test]
fn reference_marks_do_not_look_like_citations() {
    let page = read("<p>Monas setinggi 132 meter[12][a] di Jakarta [Pusat].</p>").unwrap();
    assert_eq!(page.lines, ["Monas setinggi 132 meter di Jakarta [Pusat]."]);
}
