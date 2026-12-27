use super::assistant_make::{Want, parse, wanted};

#[test]
fn a_request_names_what_to_make() {
    assert_eq!(
        wanted("buatkan diagram alur order pelanggan").0,
        Want::Diagram
    );
    assert_eq!(wanted("Draw a flowchart of onboarding").0, Want::Diagram);
    assert_eq!(
        wanted("/diagram proses retur"),
        (Want::Diagram, "proses retur")
    );
    assert_eq!(wanted("tulis proposal kerja sama vendor").0, Want::Document);
    assert_eq!(
        wanted("/dokumen SOP gudang"),
        (Want::Document, "SOP gudang")
    );
    assert_eq!(wanted("apa isi laporan kemarin?").0, Want::Chat);
    assert_eq!(wanted("Make it shorter. The report is fine").0, Want::Chat);
    assert_eq!(wanted("/ringkas catatan ini").0, Want::Chat);
}

#[test]
fn a_design_request_draws_a_screen() {
    assert_eq!(wanted("design di canvas dong").0, Want::Design);
    assert_eq!(wanted("buatkan mockup halaman login").0, Want::Design);
    assert_eq!(wanted("Draw a dashboard wireframe").0, Want::Design);
    assert_eq!(wanted("design flow outgoing rtgs").0, Want::Diagram);
}

#[test]
fn a_spoken_flow_request_goes_to_the_canvas() {
    for words in [
        "bikin flow",
        "bikinin flow",
        "buatkan alur",
        "gambar flowchartnya",
        "buat flow-nya",
        "jadikan flowchart",
        "tolong gambarkan alur login",
        "make a flowchart of checkout",
    ] {
        assert_eq!(wanted(words).0, Want::Diagram, "{words}");
    }
    assert_eq!(wanted("/flow"), (Want::Diagram, ""));
    assert_eq!(wanted("/flowchart login"), (Want::Diagram, "login"));
}

/// The words of a real request, which used to open the design mode or only got an explanation.
#[test]
fn asking_to_see_a_flow_draws_it_in_the_answer() {
    use super::assistant_flow::asked;
    for words in [
        "kasih mockup yang menggambarkan flownya",
        "coba kasih flow pendaftaran pasien",
        "tunjukkan diagram arsitekturnya",
        "show me the flow of a refund",
        "bikinin flow kerja gudang",
        "/flow login",
    ] {
        assert!(asked(words), "{words}");
    }
    for words in [
        "buatkan flowchart retur di canvas",
        "buatkan mockup halaman login",
        "show me the cash flow report",
        "kasih saran buat jualan",
        "apa itu flowchart?",
    ] {
        assert!(!asked(words), "{words}");
    }
}

#[test]
fn talk_about_a_flow_stays_a_conversation() {
    for words in [
        "jelaskan flow login",
        "apa itu flowchart?",
        "gimana cara bikin flowchart?",
        "kenapa flow-nya error?",
        "bagaimana alur buat akun?",
        "buatkan alur cerita novel",
        "bikin task: review alur checkout",
        "jadikan tampilan lebih rapi",
    ] {
        assert_eq!(wanted(words).0, Want::Chat, "{words}");
    }
    assert_eq!(wanted("buat laporan alur kas").0, Want::Document);
    assert_eq!(wanted("buatkan mockup halaman login").0, Want::Design);
}

#[test]
fn a_mistyped_slash_still_reads_as_language() {
    assert_eq!(
        wanted("/diagrma buatkan dong diagram flownya").0,
        Want::Diagram
    );
    assert_eq!(wanted("/unknown buatkan proposal vendor").0, Want::Document);
    assert_eq!(wanted("/").0, Want::Chat);
}

#[test]
fn a_diagram_answer_becomes_nodes_and_edges_in_columns() {
    let answer = r#"Here: ```json
{"title":"Order","nodes":[{"id":"a","label":"Mulai","shape":"ellipse","color":"blue"},
{"id":"b","label":"Cek stok","shape":"diamond","color":"pink"},{"id":"a","label":"dup"},
{"id":3,"shape":"rounded"}],
"edges":[{"from":"a","to":"b","label":"lanjut"},{"from":"b","to":3},{"from":"b","to":"x"},{"from":"a","to":"a"}]}
```"#;
    let diagram = parse(answer, "Diagram").unwrap();
    assert_eq!(diagram.title, "Order");
    let shapes: Vec<_> = diagram
        .nodes
        .iter()
        .map(|node| (node.label.as_str(), node.shape, node.color.as_str()))
        .collect();
    assert_eq!(
        shapes,
        [
            ("Mulai", "ellipse", "blue"),
            ("Cek stok", "diamond", "zinc"),
            ("3", "rect", "zinc")
        ]
    );
    assert_eq!(
        diagram.edges,
        [(0, 1, "lanjut".to_owned()), (1, 2, String::new())]
    );
    assert!(diagram.nodes[0].x < diagram.nodes[1].x && diagram.nodes[1].x < diagram.nodes[2].x);
}

#[test]
fn positions_from_the_model_are_kept_only_when_complete() {
    let answer = r#"{"nodes":[{"id":"a","x":"40","y":10},{"id":"b","x":300,"y":200}]}"#;
    let diagram = parse(answer, "Diagram").unwrap();
    assert_eq!(diagram.title, "Diagram");
    assert_eq!((diagram.nodes[1].x, diagram.nodes[1].y), (300.0, 200.0));
    assert_eq!(diagram.nodes[0].x, 40.0);
    assert!(parse("no diagram here", "Diagram").is_none());
}

#[test]
fn arrows_open_a_canvas_with_connected_shapes() {
    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    app.page = crate::Page::Assistant;
    let original = app.store.canvas;
    super::assistant_make::draw(&mut app, "Mulai → Cek saldo → Selesai").unwrap();
    assert!(app.page == crate::Page::Canvas);
    assert_ne!(original, app.store.canvas);
    assert_eq!(app.store.canvas_items.len(), 5);
    let diagram = parse(
        "graph TD\nA[Mulai] --> B{Valid?}\nB -->|Ya| C[Selesai]",
        "Flow",
    )
    .unwrap();
    assert_eq!(diagram.nodes[1].shape, "diamond");
    assert_eq!(diagram.edges[1], (1, 2, "Ya".into()));
    let linked = parse(
        r#"{"nodes":[{"id":"a"},{"id":"b"}],"links":[{"source":"a","target":"b"}]}"#,
        "Flow",
    )
    .unwrap();
    assert_eq!(linked.edges.len(), 1);
}
