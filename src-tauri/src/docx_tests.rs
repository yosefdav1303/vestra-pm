use super::*;
use std::io::Read;

#[test]
fn headings_lists_and_formatting_become_word_paragraphs() {
    let xml = document_xml(
        "Rencana <A&B>",
        "## Latar\nTeks **tebal** dan *miring* dan `kode`.\n- satu\n  - dua\n1. a\n1. b\n- [x] beres",
    );
    assert!(xml.contains(r#"<w:pStyle w:val="Title"/>"#));
    assert!(xml.contains("Rencana &lt;A&amp;B&gt;"));
    assert!(xml.contains(r#"<w:pStyle w:val="Heading2"/>"#));
    assert!(xml.contains(r#"<w:rPr><w:b/></w:rPr><w:t xml:space="preserve">tebal</w:t>"#));
    assert!(xml.contains(r#"<w:rPr><w:i/></w:rPr><w:t xml:space="preserve">miring</w:t>"#));
    assert!(xml.contains("•\tsatu"));
    assert!(xml.contains(r#"<w:ind w:left="720" w:hanging="360"/>"#));
    assert!(xml.contains("1.\ta") && xml.contains("2.\tb"));
    assert!(xml.contains("☑\tberes"));
}

#[test]
fn unpaired_markers_stay_as_text() {
    let xml = document_xml("", "2 * 3 dan **belum tutup");
    assert!(xml.contains("2 * 3 dan **belum tutup"));
}

#[test]
fn a_markdown_table_becomes_a_word_table_without_its_separator() {
    let xml = document_xml(
        "",
        "| Nama | Kota |\n| --- | --- |\n| Ana | a \\| b |\n| - | - |",
    );
    assert_eq!(xml.matches("<w:tr>").count(), 3);
    assert_eq!(xml.matches("<w:tc>").count(), 6);
    assert!(xml.contains("a | b"));
    assert!(!xml.contains("---"));
}

#[test]
fn the_file_is_a_zip_with_the_parts_word_needs() {
    let bytes = docx_bytes("Judul", "Isi").unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    for name in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/_rels/document.xml.rels",
        "word/styles.xml",
        "word/document.xml",
    ] {
        assert!(archive.by_name(name).is_ok(), "{name}");
    }
    let mut document = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    assert!(document.contains("Judul") && document.contains("Isi"));
}

#[test]
fn file_names_drop_characters_windows_rejects() {
    assert_eq!(file_name("Rencana: Q3/Q4?"), "Rencana Q3 Q4");
    assert_eq!(file_name("  ...  "), "Document");
    assert_eq!(file_name("Laporan."), "Laporan");
}

#[test]
fn a_year_at_the_start_of_a_paragraph_is_not_a_list_number() {
    let xml = document_xml(
        "",
        "2026. Tahun anggaran baru\n1. satu\n2. dua\n7. bukan lanjutan",
    );
    assert!(xml.contains("2026. Tahun anggaran baru"));
    assert!(xml.contains("1.\tsatu") || xml.contains("1.</w:t>"));
    assert!(xml.contains("7. bukan lanjutan"));
}

#[test]
fn blank_lines_and_nested_lists_keep_the_numbering() {
    let xml = document_xml(
        "",
        "1. satu\n\n2. dua\n  1. anak\n  2. anak dua\n  - butir\n3. tiga\n\nParagraf\n2. bukan daftar",
    );
    for item in [
        "1.\tsatu",
        "2.\tdua",
        "1.\tanak",
        "2.\tanak dua",
        "3.\ttiga",
    ] {
        assert!(xml.contains(item), "{item}");
    }
    assert!(xml.contains("2. bukan daftar"));
}
