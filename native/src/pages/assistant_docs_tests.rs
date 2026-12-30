use std::io::Write;

use super::assistant_docs::{
    XLSX_COMPLETE, XLSX_INCOMPLETE, XLSX_MAX_CHARS, XLSX_MAX_ROWS, XLSX_MAX_SHEETS, docx, text,
    xlsx,
};

fn packed(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn std_rels() -> &'static str {
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
      <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
    </Relationships>"#
}

#[test]
fn docx_paragraphs_become_lines() {
    let bytes = packed(&[(
        "word/document.xml",
        r#"<w:document><w:body><w:p><w:r><w:t>Laporan  Q3</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Laba &amp; rugi</w:t></w:r><w:r><w:t> naik</w:t></w:r></w:p></w:body></w:document>"#,
    )]);
    assert_eq!(docx(bytes).unwrap(), "Laporan Q3
Laba & rugi naik");
}

#[test]
fn xlsx_rows_read_shared_strings_numbers_and_inline_text() {
    let bytes = packed(&[
        (
            "xl/workbook.xml",
            r#"<workbook><sheets><sheet name="Stok" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        ("xl/_rels/workbook.xml.rels", std_rels()),
        (
            "xl/sharedStrings.xml",
            r#"<sst><si><t>Barang</t></si><si><r><t>Jum</t></r><r><t>lah</t></r></si><si><t>Kopi</t></si></sst>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><cols><col min="1"/></cols><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>12</v></c><c r="C2" t="inlineStr"><is><t>ok</t></is></c></row></sheetData></worksheet>"#,
        ),
    ]);
    let out = xlsx(bytes).unwrap();
    assert!(out.starts_with(XLSX_COMPLETE), "got: {out}");
    assert!(out.contains("# Stok
Row 1	Barang	Jumlah
Row 2	Kopi	12	ok"), "got: {out}");
}

#[test]
fn xlsx_preserves_sparse_coordinates_and_marks_formula_results_unverified() {
    let bytes = packed(&[
        (
            "xl/workbook.xml",
            r#"<workbook><sheets><sheet name="Kas" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        ("xl/_rels/workbook.xml.rels", std_rels()),
        ("xl/sharedStrings.xml", r#"<sst><si><t>Total</t></si></sst>"#),
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><sheetData><row r="5"><c r="A5" t="s"><v>0</v></c><c r="D5"><f>SUM(D2:D4)</f><v>999999</v></c></row></sheetData></worksheet>"#,
        ),
    ]);
    let out = xlsx(bytes).unwrap();
    assert!(out.contains("Row 5	Total			[D5 FORMULA =SUM(D2:D4); result NOT VERIFIED]"), "got: {out}");
    assert!(!out.contains("999999"), "cached formula value must not be emitted: {out}");
}

#[test]
fn xlsx_rejects_external_or_escaping_relationships() {
    let external = packed(&[
        ("xl/workbook.xml", r#"<workbook><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml" TargetMode="External"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml", r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#),
    ]);
    assert!(xlsx(external).unwrap_err().contains(XLSX_INCOMPLETE));

    let traversal = packed(&[
        ("xl/workbook.xml", r#"<workbook><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="../../etc/passwd"/></Relationships>"#),
    ]);
    assert!(xlsx(traversal).unwrap_err().contains(XLSX_INCOMPLETE));
}

#[test]
fn xlsx_reads_more_than_400_rows_and_more_than_24k_chars_without_truncation() {
    assert!(XLSX_MAX_ROWS > 500, "raised row limit must exceed 500");
    assert!(XLSX_MAX_CHARS > 100_000, "raised char limit must exceed 100k");
    assert!(XLSX_MAX_SHEETS > 8, "raised sheet limit must exceed 8");

    let mut rows_xml = String::new();
    for r in 1..=550 {
        rows_xml.push_str(&format!(
            r#"<row r="{r}"><c r="A{r}" t="inlineStr"><is><t>Transaksi-Jurnal-Kas-Nomor-{r:04}-Keterangan-Lengkap</t></is></c><c r="B{r}"><v>{}</v></c></row>"#,
            r * 1000
        ));
    }
    let sheet_xml = format!(r#"<worksheet><sheetData>{rows_xml}</sheetData></worksheet>"#);
    let bytes = packed(&[
        ("xl/workbook.xml", r#"<workbook><sheets><sheet name="Besar" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml", &sheet_xml),
    ]);
    let out = xlsx(bytes).unwrap();
    assert!(out.chars().count() > 24_000, "fixture must exceed old 24k limit, got {}", out.chars().count());
    assert!(out.contains("Row 1	Transaksi-Jurnal-Kas-Nomor-0001-Keterangan-Lengkap"));
    assert!(out.contains("Row 550	Transaksi-Jurnal-Kas-Nomor-0550-Keterangan-Lengkap	550000"));
}

#[test]
fn xlsx_rejects_workbooks_past_raised_sheet_limit() {
    let mut sheets = String::new();
    let mut rels = String::from("<Relationships>");
    for i in 1..=(XLSX_MAX_SHEETS + 1) {
        sheets.push_str(&format!(r#"<sheet name="S{i}" sheetId="{i}" r:id="rId{i}"/>"#));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#
        ));
    }
    rels.push_str("</Relationships>");
    let wb = format!("<workbook><sheets>{sheets}</sheets></workbook>");
    let bytes = packed(&[
        ("xl/workbook.xml", &wb),
        ("xl/_rels/workbook.xml.rels", &rels),
    ]);
    let err = xlsx(bytes).unwrap_err();
    assert!(err.contains(XLSX_INCOMPLETE), "got: {err}");
}

#[test]
fn other_files_must_be_text() {
    assert_eq!(text("a.CSV", b"x,y".to_vec()).unwrap(), "x,y");
    assert!(text("a.bin", vec![0xff, 0xfe]).is_err());
    assert!(text("a.xlsx", b"not a zip".to_vec()).is_err());
}
