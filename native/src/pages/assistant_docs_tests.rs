use std::io::Write;

use super::assistant_docs::{docx, text, xlsx};

fn packed(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn docx_paragraphs_become_lines() {
    let bytes = packed(&[(
        "word/document.xml",
        r#"<w:document><w:body><w:p><w:r><w:t>Laporan  Q3</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Laba &amp; rugi</w:t></w:r><w:r><w:t> naik</w:t></w:r></w:p></w:body></w:document>"#,
    )]);
    assert_eq!(docx(bytes).unwrap(), "Laporan Q3\nLaba & rugi naik");
}

#[test]
fn xlsx_rows_read_shared_strings_numbers_and_inline_text() {
    let bytes = packed(&[
        (
            "xl/workbook.xml",
            r#"<workbook><sheets><sheet name="Stok" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/sharedStrings.xml",
            r#"<sst><si><t>Barang</t></si><si><r><t>Jum</t></r><r><t>lah</t></r></si><si><t>Kopi</t></si></sst>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><cols><col min="1"/></cols><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>12</v></c><c r="C2" t="inlineStr"><is><t>ok</t></is></c></row></sheetData></worksheet>"#,
        ),
    ]);
    assert_eq!(xlsx(bytes).unwrap(), "# Stok\nBarang\tJumlah\nKopi\t12\tok");
}

#[test]
fn other_files_must_be_text() {
    assert_eq!(text("a.CSV", b"x,y".to_vec()).unwrap(), "x,y");
    assert!(text("a.bin", vec![0xff, 0xfe]).is_err());
    assert!(text("a.xlsx", b"not a zip".to_vec()).is_err());
}
