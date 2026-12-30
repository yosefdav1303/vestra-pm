use super::assistant_attach::{Doc, image_bytes, outgoing, pasted_image, shown};
use std::path::PathBuf;

fn doc(name: &str, text: &str) -> Doc {
    Doc {
        name: name.to_owned(),
        text: text.to_owned(),
        image: None,
        source: None,
    }
}

#[test]
fn a_first_question_without_documents_is_sent_as_typed() {
    assert_eq!(outgoing(&[], &[], "hello"), "hello");
    assert_eq!(shown("hello", &[]), "hello");
}

#[test]
fn clipboard_png_bytes_become_a_provider_image_attachment() {
    use base64::Engine;

    let png = [137, 80, 78, 71, 13, 10, 26, 10];
    let doc = image_bytes("pasted.png", "image/png", &png, None).expect("image attachment");

    assert_eq!(doc.name, "pasted.png");
    assert!(doc.text.is_empty());
    assert!(doc.source.is_none());
    let image = doc.image.expect("provider image");
    assert_eq!(image.mime_type, "image/png");
    assert_eq!(
        image.data,
        base64::engine::general_purpose::STANDARD.encode(png)
    );
}

#[test]
fn oversized_clipboard_bitmaps_are_resized_to_provider_jpegs() {
    let mut pixels = image::ImageBuffer::new(1400, 1200);
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        let mut noise = x.wrapping_mul(1_664_525).wrapping_add(y.wrapping_mul(1_013_904_223));
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        *pixel = image::Rgba([
            noise as u8,
            (noise >> 8) as u8,
            (noise >> 16) as u8,
            255,
        ]);
    }
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(pixels)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .expect("png encoding");
    let png = encoded.into_inner();
    assert!(png.len() > 5 * 1024 * 1024);

    let (ext, mime, jpeg) = pasted_image(&png).expect("compressed clipboard image");

    assert_eq!(ext, "jpg");
    assert_eq!(mime, "image/jpeg");
    assert!(jpeg.len() <= 5 * 1024 * 1024);
    assert!(jpeg.starts_with(&[255, 216]));
}

#[test]
fn earlier_turns_and_documents_come_before_the_question() {
    let earlier = vec![(true, "who?".to_owned()), (false, "Ana".to_owned())];
    let sent = outgoing(&earlier, &[doc("plan.md", "ship friday")], "when?");
    let turns = sent.find("User: who?\nAssistant: Ana").unwrap();
    let file = sent.find("[plan.md]\nship friday").unwrap();
    let question = sent.find("Question:\nwhen?").unwrap();
    assert!(turns < file && file < question);
    assert!(shown("when?", &[doc("plan.md", "")]).ends_with("plan.md"));
}

#[test]
fn long_documents_are_cut_to_the_shared_budget() {
    let long = "x".repeat(40_000);
    let sent = outgoing(&[], &[doc("a.txt", &long), doc("b.txt", &long)], "sum");
    assert!(sent.len() < 25_000);
    assert!(sent.contains("[b.txt]"));
}

#[test]
fn spreadsheet_attachment_metadata_round_trips_through_saved_chats() {
    let saved = serde_json::json!({
        "chats": [{
            "id": 7,
            "title": "Excel",
            "folder": "",
            "turns": [],
            "acts": [],
            "attachments": [{ "name": "budget.xlsx", "path": "/tmp/budget.xlsx" }]
        }]
    });
    let chats = super::assistant::read_chats(&saved);
    assert_eq!(chats[0].attachments.len(), 1);
    assert_eq!(chats[0].attachments[0].name, "budget.xlsx");
    assert_eq!(
        chats[0].attachments[0].path,
        PathBuf::from("/tmp/budget.xlsx")
    );
}

#[test]
fn multiple_finance_attachments_are_refused_before_clipping() {
    let prefix = super::assistant_docs::XLSX_COMPLETE;
    let docs = [doc("a.xlsx", &format!("{prefix}\n{}", "a".repeat(20_000))), doc("b.xlsx", &format!("{prefix}\n{}", "b".repeat(10_000)))];
    let error = super::assistant_attach::workbook_budget_error(&docs).unwrap();
    assert!(error.contains("a.xlsx") && error.contains(&(prefix.chars().count()+1+20_000).to_string()) && error.contains("12000"));
    let sent = super::assistant_attach::documents(&docs);
    assert!(sent.starts_with(super::assistant_docs::XLSX_INCOMPLETE));
    assert!(!sent.contains(&"a".repeat(100)));
    assert!(super::assistant_attach::workbook_budget_error(&[doc("small.xlsx", &format!("{prefix}\ncomplete"))]).is_none());
}

#[test]
fn failed_workbook_chip_blocks_send_even_after_another_attachment() {
    let root = tempfile::tempdir().unwrap();
    let invalid = root.path().join("failed.xlsx");
    std::fs::write(&invalid, b"not an XLSX").unwrap();
    let other = root.path().join("other.txt");
    std::fs::write(&other, b"reference").unwrap();
    let mut app = crate::test_app(root.path());
    super::assistant_attach::add_paths(&mut app, &[invalid]);
    assert_eq!(app.chat.docs.len(), 1);
    assert!(super::assistant_attach::workbook_budget_error(&app.chat.docs).is_some());
    super::assistant_attach::add_paths(&mut app, &[other]);
    assert_eq!(app.chat.docs.len(), 2);
    let saved = serde_json::to_string(&app.chat.docs).unwrap();
    app.chat.docs = serde_json::from_str(&saved).unwrap();
    assert!(super::assistant_attach::workbook_budget_error(&app.chat.docs).is_some());
    app.chat.prompt.text = "Analyze all the attachments".into();
    let before = app.chat.thread.len();
    super::assistant::ask(&mut app, false);
    assert_eq!(app.chat.thread.len(), before);
    assert!(!app.chat.busy());
    assert_eq!(app.chat.docs.len(), 2);
    // Explicitly removing the failed chip allows the remaining complete reference.
    app.chat.docs.remove(0);
    assert!(super::assistant_attach::workbook_budget_error(&app.chat.docs).is_none());
}

#[test]
fn legacy_excel_snapshot_needs_reattach_not_silent_replay() {
    let old = doc("old.xlsx", "# Old\nINV-04-02\t31200");
    let saved = serde_json::to_string(&vec![old]).unwrap();
    let docs: Vec<Doc> = serde_json::from_str(&saved).unwrap();
    let error = super::assistant_attach::workbook_budget_error(&docs).unwrap();
    assert!(error.contains("reattach") && error.contains("old.xlsx"));
    assert!(!super::assistant_attach::documents(&docs).contains("31200"));
}
