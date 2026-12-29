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
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="strings/custom.xml"/></Relationships>"#),
        (
            "xl/strings/custom.xml",
            r#"<sst><si><t>Barang</t></si><si><r><t>Jum</t></r><r><t>lah</t></r></si><si><t>Kopi</t></si></sst>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><cols><col min="1"/></cols><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>12</v></c><c r="C2" t="inlineStr"><is><t>ok</t></is></c></row></sheetData></worksheet>"#,
        ),
    ]);
    assert_eq!(xlsx(bytes).unwrap(), format!("{}\n# Stok\nRow 1\tBarang\tJumlah\nRow 2\tKopi\t12\tok", super::assistant_docs::XLSX_COMPLETE));
}

#[test]
fn other_files_must_be_text() {
    assert_eq!(text("a.CSV", b"x,y".to_vec()).unwrap(), "x,y");
    assert!(text("a.bin", vec![0xff, 0xfe]).is_err());
    assert!(text("a.xlsx", b"not a zip".to_vec()).is_err());
}

fn custom_book(sheet: &str) -> Vec<u8> {
    packed(&[
        ("xl/workbook.xml", r#"<workbook><sheets><sheet name="Finance" sheetId="7" r:id="rId19"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId19" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="/xl/worksheets/sheet7.xml"/></Relationships>"#),
        ("xl/worksheets/sheet7.xml", sheet),
    ])
}
#[test]
fn finance_sparse_row_formula_and_reordered_relationship() {
    let bytes = custom_book(r#"<worksheet><sheetData><row r="9"><c r="A9" t="inlineStr"><is><t>INV-04-02</t></is></c><c r="H9"><v>31200</v></c></row><row r="10"><c r="E10"><f>B10-D10</f><v>58000</v></c></row></sheetData></worksheet>"#);
    let text = xlsx(bytes).unwrap();
    assert!(text.contains("Row 9\tINV-04-02\t\t\t\t\t\t\t31200"), "{text}");
    assert!(text.contains("E10 FORMULA =B10-D10; result NOT VERIFIED"));
    assert!(!text.contains("58000"));
}
#[test]
fn finance_large_ranges_fail_closed_with_exact_coverage() {
    let mut xml = "<worksheet><sheetData>".to_owned();
    for row in 1..=5449 { xml.push_str(&format!(r#"<row r="{row}"><c r="A{row}"><v>{row}</v></c></row>"#)); }
    xml.push_str("</sheetData></worksheet>");
    let error = xlsx(custom_book(&xml)).unwrap_err();
    assert!(error.contains("5449 rows") && error.contains("400"));
    let mut book = "<workbook><sheets>".to_owned();
    for n in 1..=9 { book.push_str(&format!(r#"<sheet name="Sheet{n}" r:id="rId{n}"/>"#)); }
    book.push_str("</sheets></workbook>");
    let error = xlsx(packed(&[("xl/workbook.xml", &book), ("xl/_rels/workbook.xml.rels","<Relationships/>")])).unwrap_err();
    assert!(error.contains("9 sheets") && error.contains("8"));
}
#[test]
fn finance_oversize_text_is_not_returned_as_complete() {
    let xml = format!(r#"<worksheet><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{}</t></is></c></row></sheetData></worksheet>"#, "x".repeat(25_000));
    assert!(xlsx(custom_book(&xml)).unwrap_err().contains("24,000"));
}

#[test]
fn finance_exact_400_rows_includes_399_data_rows() {
    let mut xml = "<worksheet><sheetData>".to_owned();
    for row in 1..=400 { xml.push_str(&format!(r#"<row r="{row}"><c r="A{row}"><v>{row}</v></c></row>"#)); }
    xml.push_str("</sheetData></worksheet>");
    let output = xlsx(custom_book(&xml)).unwrap();
    assert_eq!(output.lines().count(), 402);
    assert!(output.ends_with("Row 400\t400"));
}

#[test]
fn finance_duplicate_ids_and_missing_row_are_not_silently_normalized() {
    let data = custom_book(r#"<worksheet><sheetData><row r="11"><c r="A11" t="inlineStr"><is><t>INV-05-02</t></is></c><c r="G11"><v>56000</v></c></row><row r="12"><c r="A12" t="inlineStr"><is><t>INV-05-02</t></is></c><c r="G12"><v>56000</v></c></row><row r="14"><c r="A14" t="inlineStr"><is><t>INV-06-02</t></is></c><c r="G14"><v>60000</v></c></row></sheetData></worksheet>"#);
    let out = xlsx(data).unwrap();
    assert_eq!(out.matches("INV-05-02").count(), 2);
    assert!(out.contains("Row 11\t") && out.contains("Row 12\t") && out.contains("Row 14\t"));
    assert!(!out.contains("Row 13\t"));
}

#[test]
fn finance_450_data_rows_are_not_misrepresented_as_399() {
    let mut xml = "<worksheet><sheetData>".to_owned();
    for row in 1..=451 { xml.push_str(&format!(r#"<row r="{row}"><c r="A{row}"><v>{row}</v></c></row>"#)); }
    xml.push_str("</sheetData></worksheet>");
    let error = xlsx(custom_book(&xml)).unwrap_err();
    assert!(error.contains("451 rows") && error.contains("maximum 400"));
}
