//! Behaviour tests for PPTX export and data charts (#369).
//! The deck is opened as a zip and its slide XML / media are checked; every number
//! is compared with the local calculation engine (#371).

use super::bot_documents::word_output;
use super::bot_pptx::*;
use super::calc_engine::{Table, column, exact_totals, growth_yoy, holt_winters, sum};
use std::io::{Cursor, Read};
use std::path::Path;

const SALES: &[u8] = include_bytes!("fixtures/company_sales_30m_forecast.xlsx");
const HORIZON: usize = 6;

fn sales() -> Table {
    read_sales(SALES).expect("fixture penjualan 30 bulan terbaca")
}

fn omzet() -> Vec<f64> {
    column(&sales(), "Omzet_IDR", None).unwrap()
}

fn forecast() -> Vec<f64> {
    holt_winters(&omzet(), 12, HORIZON).values
}

fn deck() -> Deck {
    build_deck(&sales(), "Penjualan 30 Bulan", &Brand::vestra()).expect("deck dibuat")
}

fn unzip(bytes: &[u8]) -> zip::ZipArchive<Cursor<Vec<u8>>> {
    let zip = zip::ZipArchive::new(Cursor::new(bytes.to_vec()));
    assert!(zip.is_ok(), "file adalah zip OOXML");
    zip.unwrap()
}

fn part(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut zip = unzip(bytes);
    let mut out = Vec::new();
    zip.by_name(name)
        .unwrap_or_else(|_| panic!("bagian {name} tidak ada"))
        .read_to_end(&mut out)
        .unwrap();
    out
}

fn text(bytes: &[u8], name: &str) -> String {
    String::from_utf8(part(bytes, name)).unwrap()
}

fn names(bytes: &[u8]) -> Vec<String> {
    unzip(bytes).file_names().map(str::to_owned).collect()
}

fn slide_count(bytes: &[u8]) -> usize {
    names(bytes)
        .iter()
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .count()
}

/// Visible text of a slide: the contents of every <a:t>.
fn slide_text(bytes: &[u8], n: usize) -> String {
    let xml = text(bytes, &format!("ppt/slides/slide{n}.xml"));
    let mut out = String::new();
    for piece in xml.split("<a:t>").skip(1) {
        out.push_str(piece.split("</a:t>").next().unwrap_or(""));
        out.push(' ');
    }
    out.replace("&amp;", "&")
}

fn all_slide_text(bytes: &[u8]) -> String {
    (1..=slide_count(bytes))
        .map(|n| slide_text(bytes, n))
        .collect::<Vec<_>>()
        .join("\n")
}

fn media(bytes: &[u8]) -> Vec<Vec<u8>> {
    names(bytes)
        .iter()
        .filter(|n| n.starts_with("ppt/media/"))
        .map(|n| part(bytes, n))
        .collect()
}

fn png_size(png: &[u8]) -> (u32, u32) {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "bukan PNG");
    let u = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
    (u(16), u(20))
}

fn is_rp(s: &str) -> bool {
    // "Rp 1.234.567" or "Rp 1.234.567,50": dot thousands, comma decimals.
    let Some(rest) = s.strip_prefix("Rp ") else {
        return false;
    };
    let (int, frac) = rest.split_once(',').unwrap_or((rest, ""));
    let groups: Vec<&str> = int.split('.').collect();
    !groups[0].is_empty()
        && groups[0].len() <= 3
        && groups.iter().all(|g| g.chars().all(|c| c.is_ascii_digit()))
        && groups[1..].iter().all(|g| g.len() == 3)
        && (frac.is_empty() || frac.len() == 2 && frac.chars().all(|c| c.is_ascii_digit()))
}

#[test]
fn indonesian_number_format() {
    assert_eq!(format_rp(184_000_000.0), "Rp 184.000.000");
    assert_eq!(format_rp(1_234.5), "Rp 1.234,50");
    assert_eq!(format_rp(950.0), "Rp 950");
    assert_eq!(format_pct(0.1234), "12,3%");
}

#[test]
fn deck_from_30_month_fixture_has_required_slides() {
    let d = deck();
    assert!(d.slides.len() >= 6, "minimal 6 slide, dapat {}", d.slides.len());
    assert_eq!(slide_count(&d.pptx), d.slides.len(), "jumlah slide di pptx sama dengan deck");
    let kinds: Vec<SlideKind> = d.slides.iter().map(|s| s.kind).collect();
    assert_eq!(kinds.first(), Some(&SlideKind::Cover), "slide pertama cover");
    assert!(kinds.contains(&SlideKind::Summary), "ada ringkasan eksekutif");
    assert!(
        kinds.iter().any(|k| matches!(k, SlideKind::Chart(_))),
        "ada slide grafik"
    );
    assert!(kinds.contains(&SlideKind::Table), "ada tabel ringkasan angka");
    assert_eq!(kinds.last(), Some(&SlideKind::Recommendations), "slide terakhir rekomendasi");
    assert_eq!(d.outline.len(), d.slides.len(), "outline satu baris per slide");

    // Forecast chart: history + projection, both from the engine.
    let history = omzet();
    let fc = forecast();
    let chart = d
        .charts
        .iter()
        .find(|c| c.series.iter().any(|s| s.forecast))
        .expect("ada grafik forecast");
    let hist: Vec<f64> = chart.series[0].values.iter().flatten().copied().collect();
    assert_eq!(hist, history, "grafik memakai data historis engine");
    let proj: Vec<f64> = chart
        .series
        .iter()
        .filter(|s| s.forecast)
        .flat_map(|s| s.values.iter().flatten().copied())
        .collect();
    assert_eq!(proj, fc, "proyeksi di grafik = Holt-Winters engine");
    assert_eq!(chart.labels.len(), history.len() + fc.len());

    // Summary table in Indonesian format, numbers from the engine.
    let table_at = kinds.iter().position(|k| *k == SlideKind::Table).unwrap() + 1;
    let table = slide_text(&d.pptx, table_at);
    let total = exact_totals(&sales(), "Omzet_IDR", None, None).unwrap().grand as f64;
    assert!(
        table.contains(&format_rp(total)),
        "tabel memuat total omzet {}: {table}",
        format_rp(total)
    );
    assert!(table.contains("Rp "), "tabel pakai Rp: {table}");
    let rp_tokens: Vec<&str> = table
        .match_indices("Rp ")
        .map(|(i, _)| {
            let rest = &table[i..];
            let end = rest[3..]
                .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
                .map(|e| e + 3)
                .unwrap_or(rest.len());
            rest[..end].trim_end_matches([',', '.'])
        })
        .collect();
    assert!(!rp_tokens.is_empty());
    for token in rp_tokens {
        assert!(is_rp(token), "format Indonesia salah: {token}");
    }
    assert!(!table.contains("184,000,000"), "tidak pakai format Inggris");

    // Summary quotes engine numbers too.
    let summary_at = kinds.iter().position(|k| *k == SlideKind::Summary).unwrap() + 1;
    let summary = slide_text(&d.pptx, summary_at);
    let avg = sum(&history).values[0] / history.len() as f64;
    assert!(
        summary.contains(&format_rp(total)) || summary.contains(&format_rp(avg.round())),
        "ringkasan memuat angka engine: {summary}"
    );
    let _ = growth_yoy(&history, 12);
}

#[test]
fn charts_render_to_svg_and_png_and_are_embedded() {
    let d = deck();
    let kinds: Vec<ChartKind> = d.charts.iter().filter_map(|c| c.kind).collect();
    for k in [ChartKind::Line, ChartKind::Bar, ChartKind::Pie] {
        assert!(kinds.contains(&k), "grafik {k:?} ada");
    }
    for c in &d.charts {
        assert!(c.svg.starts_with("<svg"), "grafik berupa SVG");
        assert!(c.svg.contains("Rp "), "label grafik pakai Rp: {}", c.kind.map(|_| "").unwrap_or(""));
        let (w, h) = png_size(&c.png);
        assert!(w >= 1600 && h >= 900, "PNG tajam, dapat {w}x{h}");
    }
    let embedded = media(&d.pptx);
    assert!(!embedded.is_empty(), "pptx memuat gambar grafik");
    for c in &d.charts {
        assert!(embedded.contains(&c.png), "PNG grafik yang sama disematkan di pptx");
    }
    // Every chart slide references a native editable chart, not a flattened picture.
    for (i, s) in d.slides.iter().enumerate() {
        if matches!(s.kind, SlideKind::Chart(_)) {
            let xml = text(&d.pptx, &format!("ppt/slides/slide{}.xml", i + 1));
            assert!(xml.contains("<c:chart"), "slide {} memuat grafik editable", i + 1);
            let rels = text(&d.pptx, &format!("ppt/slides/_rels/slide{}.xml.rels", i + 1));
            assert!(rels.contains("/chart\""), "slide {} terhubung ke grafik native", i + 1);
        }
    }
    assert!(text(&d.pptx, "[Content_Types].xml").contains("image/png"));
}

#[test]
fn pptx_package_is_complete_ooxml() {
    let d = deck();
    let all = names(&d.pptx);
    for required in [
        "[Content_Types].xml",
        "_rels/.rels",
        "ppt/presentation.xml",
        "ppt/_rels/presentation.xml.rels",
        "ppt/slideMasters/slideMaster1.xml",
        "ppt/slideLayouts/slideLayout1.xml",
        "ppt/theme/theme1.xml",
    ] {
        assert!(all.iter().any(|n| n == required), "bagian {required} ada");
    }
    let pres = text(&d.pptx, "ppt/presentation.xml");
    assert_eq!(pres.matches("<p:sldId ").count(), d.slides.len());
    // Every XML part is well-formed.
    for n in all.iter().filter(|n| n.ends_with(".xml") || n.ends_with(".rels")) {
        let xml = text(&d.pptx, n);
        resvg::usvg::roxmltree::Document::parse(&xml)
            .unwrap_or_else(|e| panic!("{n} tidak well-formed: {e}"));
    }
    // Every relationship target exists.
    for n in all.iter().filter(|n| n.ends_with(".rels")) {
        let base = Path::new(n).parent().unwrap().parent().unwrap_or(Path::new(""));
        let rels = text(&d.pptx, n);
        for t in rels.split("Target=\"").skip(1) {
            let target = t.split('"').next().unwrap();
            if target.starts_with("http") {
                continue;
            }
            let mut path = base.to_path_buf();
            for seg in target.split('/') {
                if seg == ".." {
                    path.pop();
                } else {
                    path.push(seg);
                }
            }
            let path = path.to_string_lossy().replace('\\', "/");
            assert!(all.contains(&path), "{n} menunjuk {target} yang tidak ada");
        }
    }
}

#[test]
fn libreoffice_opens_the_deck_without_repair() {
    let d = deck();
    assert!(d.slides.len() >= 6, "minimal 6 slide, dapat {}", d.slides.len());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("deck.pptx");
    std::fs::write(&file, &d.pptx).unwrap();
    let out = std::process::Command::new("soffice")
        .arg(format!("-env:UserInstallation=file://{}", dir.path().join("lo").display()))
        .args(["--headless", "--convert-to", "pdf", "--outdir"])
        .arg(dir.path())
        .arg(&file)
        .output();
    let Ok(out) = out else {
        eprintln!("soffice tidak ada, lewati");
        return;
    };
    let pdf = dir.path().join("deck.pdf");
    assert!(pdf.is_file(), "LibreOffice gagal membuka deck: {}", String::from_utf8_lossy(&out.stderr));
    // LibreOffice writes compressed object streams, so count pages with pdfinfo.
    let info = std::process::Command::new("pdfinfo").arg(&pdf).output().unwrap();
    let pages = String::from_utf8_lossy(&info.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("Pages:"))
        .and_then(|n| n.trim().parse::<usize>().ok())
        .unwrap_or(0);
    assert!(pages >= d.slides.len(), "PDF punya {pages} halaman untuk {} slide", d.slides.len());
}

#[test]
fn same_chart_embeds_in_docx_without_cropping() {
    let d = deck();
    assert!(!d.charts.is_empty(), "ada grafik");
    let chart = &d.charts[0];
    let docx = docx_with_chart("Laporan", "Grafik penjualan.", chart).unwrap();
    let all = names(&docx);
    let image = all
        .iter()
        .find(|n| n.starts_with("word/media/"))
        .expect("docx memuat gambar");
    assert_eq!(&part(&docx, image), &chart.png, "gambar di docx = PNG grafik yang sama");
    let doc = text(&docx, "word/document.xml");
    assert!(doc.contains("<w:drawing>"), "docx memuat drawing");
    let rels = text(&docx, "word/_rels/document.xml.rels");
    assert!(rels.contains("/image\""));
    // Extent fits the A4 text area (11906 - 2*1440 twips wide) and keeps the aspect ratio.
    let ext = doc.split("<wp:extent ").nth(1).expect("ukuran gambar");
    let attr = |s: &str, k: &str| -> f64 {
        s.split(&format!("{k}=\"")).nth(1).unwrap().split('"').next().unwrap().parse().unwrap()
    };
    let (cx, cy) = (attr(ext, "cx"), attr(ext, "cy"));
    let max_w = (11906.0 - 2880.0) * 635.0;
    assert!(cx <= max_w, "gambar tidak lebih lebar dari area teks: {cx} > {max_w}");
    let (w, h) = png_size(&chart.png);
    let ratio = (cx / cy) / (w as f64 / h as f64);
    assert!((ratio - 1.0).abs() < 0.01, "rasio gambar terjaga, tidak gepeng/terpotong: {ratio}");
    resvg::usvg::roxmltree::Document::parse(&doc).expect("document.xml well-formed");
}

#[test]
fn brand_theme_default_and_custom() {
    let default = deck();
    let theme = text(&default.pptx, "ppt/theme/theme1.xml");
    let custom = Brand {
        accent: "C2185B".into(),
        palette: vec!["C2185B".into(), "00897B".into(), "F9A825".into()],
        logo_png: Some(default.charts[0].png.clone()),
    };
    let d = build_deck(&sales(), "Penjualan 30 Bulan", &custom).unwrap();
    let custom_theme = text(&d.pptx, "ppt/theme/theme1.xml");
    assert_ne!(theme, custom_theme, "tema custom mengubah theme");
    assert!(custom_theme.contains("C2185B"), "warna aksen custom dipakai");
    assert!(d.charts.iter().any(|c| c.svg.contains("#C2185B") || c.svg.contains("#c2185b")), "grafik pakai palet custom");
    assert!(
        media(&d.pptx).contains(custom.logo_png.as_ref().unwrap()),
        "logo custom disematkan"
    );
    let cover = text(&d.pptx, "ppt/slides/slide1.xml");
    assert!(cover.contains("<p:pic>"), "logo di cover");
}

#[test]
fn saved_only_after_accept_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Exports");
    let d = deck();
    let mut pending = propose(&folder, "Penjualan 30 Bulan", &d);
    assert!(!folder.exists() || std::fs::read_dir(&folder).unwrap().next().is_none(), "belum Accept: tidak ada file");
    assert_eq!(pending.slides, d.slides.len());
    assert_eq!(pending.outline, d.outline);
    assert!(pending.name.ends_with(".pptx"));

    let first = accept(&folder, &mut pending, false).expect("Accept menyimpan");
    assert_eq!(std::fs::read(&first).unwrap(), d.pptx);
    let saved = std::fs::read(&first).unwrap();

    // Same title again: a different file name, the old presentation stays.
    let mut again = propose(&folder, "Penjualan 30 Bulan", &d);
    let second = accept(&folder, &mut again, false).unwrap();
    assert_ne!(first, second, "nama file berbeda");
    assert_eq!(std::fs::read(&first).unwrap(), saved, "presentasi lama tidak ditimpa");

    // Reject writes nothing.
    let before = std::fs::read_dir(&folder).unwrap().count();
    let mut rejected = propose(&folder, "Penjualan 30 Bulan", &d);
    reject(&mut rejected);
    assert!(accept(&folder, &mut rejected, false).is_err(), "setelah Reject tidak bisa disimpan");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), before);
}

#[test]
fn pptx_requests_are_no_longer_refused() {
    for p in ["buat PPT hasil forecasting", "buatkan presentasi PowerPoint penjualan", "export proposal .pptx"] {
        assert!(presentation_output(p), "{p}");
    }
    assert!(!presentation_output("buat laporan Word"));
    assert!(!presentation_output("bagaimana cara buat PPT?"));
    assert!(word_output("buat laporan Word"), "Word tetap seperti sebelumnya");
    assert!(!word_output("buat spreadsheet Excel"));
    assert_eq!(progress(6), "Menyusun presentasi 6 slide...");
}

#[test]
fn chart_png_draws_text_labels() {
    let d = deck();
    for c in &d.charts {
        let img = image::load_from_memory(&c.png).expect("PNG grafik terbaca").to_luma8();
        let (w, h) = img.dimensions();
        let dark = |x0: u32, y0: u32, x1: u32, y1: u32| {
            let mut n = 0;
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    if img.get_pixel(x, y)[0] < 200 {
                        n += 1;
                    }
                }
            }
            n
        };
        // Title at the top left (SVG y 64, 2x scale).
        let title = dark(100, 40, w * 3 / 4, 150);
        assert!(title > 200, "{:?}: judul tidak tergambar di PNG ({title} piksel gelap)", c.kind);
        if c.kind != Some(ChartKind::Pie) {
            // Y axis labels on the left, e.g. "Rp 194,7 jt".
            let axis = dark(0, 200, 370, h - 320);
            assert!(axis > 200, "{:?}: label sumbu tidak tergambar di PNG ({axis} piksel gelap)", c.kind);
            // Legend names at the bottom.
            let legend = dark(440, h - 140, w / 2, h - 40);
            assert!(legend > 100, "{:?}: legenda tidak tergambar di PNG ({legend} piksel gelap)", c.kind);
        } else {
            // Pie legend on the right with year, Rp amount and percent.
            let legend = dark(2100, 380, w, 900);
            assert!(legend > 200, "Pie: legenda tidak tergambar di PNG ({legend} piksel gelap)");
        }
    }
}

#[test]
fn forecast_line_joins_the_history_line() {
    let d = deck();
    let line = d.charts.iter().find(|c| c.kind == Some(ChartKind::Line)).expect("grafik garis");
    let polylines: Vec<(String, Vec<(f64, f64)>)> = line
        .svg
        .split("<polyline ")
        .skip(1)
        .map(|p| {
            let stroke = p.split("stroke=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
            let pts = p
                .split("points=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .split(' ')
                .map(|xy| {
                    let (x, y) = xy.split_once(',').unwrap();
                    (x.parse().unwrap(), y.parse().unwrap())
                })
                .collect();
            (stroke, pts)
        })
        .collect();
    let history = &polylines.iter().find(|(s, _)| s == "#2563EB").expect("garis historis").1;
    let forecast = &polylines.iter().find(|(s, _)| s == "#D97706").expect("garis proyeksi").1;
    let end = history.last().unwrap();
    let start = forecast.first().unwrap();
    assert!(
        (end.0 - start.0).abs() < 0.5 && (end.1 - start.1).abs() < 0.5,
        "garis proyeksi mulai dari titik terakhir historis: historis akhir {end:?}, proyeksi awal {start:?}"
    );
    assert_eq!(forecast.len(), HORIZON + 1, "titik sambung + 6 bulan proyeksi");
}

#[test]
fn repeated_accept_consumes_the_pending_presentation() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Exports");
    let d = deck();
    let mut pending = propose(&folder, "Penjualan 30 Bulan", &d);

    let first = accept(&folder, &mut pending, false).expect("Accept pertama menyimpan");
    let second = accept(&folder, &mut pending, false);

    let files: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 1, "Accept berulang tidak menulis file baru: {files:?}");
    assert!(second.is_err(), "Accept kedua harus error, dapat {second:?}");

    // A repeated Accept with explicit overwrite must not rewrite the saved file either.
    std::fs::write(&first, b"edited by user").unwrap();
    let third = accept(&folder, &mut pending, true);
    assert!(third.is_err(), "Accept setelah tersimpan harus tetap error, dapat {third:?}");
    assert_eq!(std::fs::read(&first).unwrap(), b"edited by user");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn different_pendings_with_the_same_name_keep_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Exports");
    let d = deck();
    let mut other = deck();
    other.pptx = b"different presentation".to_vec();

    let mut p1 = propose(&folder, "Penjualan 30 Bulan", &d);
    let mut p2 = propose(&folder, "Penjualan 30 Bulan", &other);
    let first = accept(&folder, &mut p1, false).unwrap();
    let second = accept(&folder, &mut p2, false).unwrap();

    assert_eq!(first, folder.join("Penjualan 30 Bulan.pptx"));
    assert_eq!(second, folder.join("Penjualan 30 Bulan (2).pptx"));
    assert_eq!(std::fs::read(&first).unwrap(), d.pptx);
    assert_eq!(std::fs::read(&second).unwrap(), other.pptx);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
}

/// Expected values were calculated independently with Python from the 30 monthly rows
/// of fixtures/company_sales_30m_forecast.xlsx. They do not come from the calculation engine.
#[test]
fn deck_matches_golden_values_computed_from_the_fixture() {
    let d = deck();
    fn between(xml: &str, open: &str, close: &str) -> Vec<String> {
        xml.split(open)
            .skip(1)
            .map(|piece| piece.split(close).next().unwrap().to_owned())
            .collect()
    }
    fn svg_texts(svg: &str) -> Vec<String> {
        svg.split("<text ")
            .skip(1)
            .map(|piece| piece.split_once('>').unwrap().1.split("</text>").next().unwrap().to_owned())
            .collect()
    }

    assert_eq!(slide_count(&d.pptx), 7);
    assert!(slide_text(&d.pptx, 1).contains("Periode 2024-07 s.d. 2026-12"));

    // 30 months: total 8,118,700,000; average 270,623,333.33.
    // December 2026 / December 2025 = 408,000,000 / 314,200,000 = 1.298536.
    let summary = between(&text(&d.pptx, "ppt/slides/slide2.xml"), "<a:t>", "</a:t>");
    let summary_joined = summary.join("\n");
    for expected in [
        "Total omzet 2024-07 s.d. 2026-12: Rp 8.118.700.000",
        "Rata-rata omzet per bulan: Rp 270.623.333",
        "Pertumbuhan YoY bulan terakhir: 29,9%",
        "Total laba bersih: Rp 1.522.900.000",
        "Proyeksi omzet 6 bulan ke depan: Rp 2.374.665.855",
    ] {
        assert!(summary.iter().any(|s| s.contains(expected)), "ringkasan harus memuat {expected:?}: {summary_joined}");
    }

    // Annual totals: 2024 has 6 months, 2025 and 2026 have 12 each.
    // Forecast: independent additive Holt-Winters (alpha 0.5, beta 0.1, gamma 0.3).
    let table: Vec<Vec<String>> = text(&d.pptx, "ppt/slides/slide6.xml")
        .split("<a:tr ")
        .skip(1)
        .map(|row| between(row.split("</a:tr>").next().unwrap(), "<a:t>", "</a:t>"))
        .collect();
    let expected_table = [
        ["Keterangan", "Nilai"],
        ["Omzet 2024", "Rp 1.239.300.000"],
        ["Omzet 2025", "Rp 2.993.200.000"],
        ["Omzet 2026", "Rp 3.886.200.000"],
        ["Total omzet", "Rp 8.118.700.000"],
        ["Rata-rata per bulan", "Rp 270.623.333"],
        ["Proyeksi 2027-01", "Rp 344.800.523"],
        ["Proyeksi 2027-02", "Rp 353.242.234"],
        ["Proyeksi 2027-03", "Rp 437.200.988"],
        ["Proyeksi 2027-04", "Rp 442.602.441"],
        ["Proyeksi 2027-05", "Rp 394.304.458"],
        ["Proyeksi 2027-06", "Rp 402.515.211"],
        ["Total proyeksi 6 bulan", "Rp 2.374.665.855"],
    ];
    let expected_table: Vec<Vec<String>> = expected_table
        .iter()
        .map(|row| row.iter().map(|c| c.to_string()).collect())
        .collect();
    assert_eq!(table, expected_table, "tabel sesuai hitungan dari data fixture");

    let recommendations = slide_text(&d.pptx, 7);
    for expected in [
        "Omzet tumbuh 29,9% YoY di bulan terakhir",
        "puncak proyeksi 2027-04 (Rp 442.602.441)",
        "Pakai proyeksi 6 bulan (Rp 2.374.665.855)",
    ] {
        assert!(recommendations.contains(expected), "rekomendasi harus memuat {expected:?}: {recommendations}");
    }

    let chart = |kind: ChartKind| d.charts.iter().find(|c| c.kind == Some(kind)).unwrap();
    let line = chart(ChartKind::Line);
    let line_labels = svg_texts(&line.svg);
    // Axis maximum = peak forecast 442,602,441.30 * 1.1, in five equal steps.
    for expected in ["Rp 0", "Rp 97,4 jt", "Rp 194,7 jt", "Rp 292,1 jt", "Rp 389,5 jt", "Rp 486,9 jt", "2024-07", "2027-04"] {
        assert!(line_labels.iter().any(|s| s == expected), "label grafik garis {expected:?} tidak ada: {line_labels:?}");
    }
    assert_eq!(line.labels.len(), 36);
    assert_eq!(line.labels[0], "2024-07");
    assert_eq!(line.labels[29], "2026-12");
    assert_eq!(line.labels[35], "2027-06");
    assert_eq!(line.series[0].values[0], Some(184_000_000.0));
    assert_eq!(line.series[0].values[17], Some(314_200_000.0));
    assert_eq!(line.series[0].values[29], Some(408_000_000.0));

    let bar = chart(ChartKind::Bar);
    assert_eq!(bar.labels, ["2024", "2025", "2026"]);
    assert_eq!(
        bar.series[0].values,
        [Some(1_239_300_000.0), Some(2_993_200_000.0), Some(3_886_200_000.0)]
    );
    let bar_labels = svg_texts(&bar.svg);
    // Axis maximum = 3,886,200,000 * 1.1.
    for expected in ["Rp 0", "Rp 855 jt", "Rp 1,7 M", "Rp 2,6 M", "Rp 3,4 M", "Rp 4,3 M", "2024", "2025", "2026"] {
        assert!(bar_labels.iter().any(|s| s == expected), "label grafik batang {expected:?} tidak ada: {bar_labels:?}");
    }

    // Shares = annual total / 8,118,700,000.
    let pie_labels: Vec<String> = svg_texts(&chart(ChartKind::Pie).svg)
        .into_iter()
        .filter(|s| s.contains(": Rp "))
        .collect();
    assert_eq!(
        pie_labels,
        [
            "2024: Rp 1.239.300.000 (15,3%)",
            "2025: Rp 2.993.200.000 (36,9%)",
            "2026: Rp 3.886.200.000 (47,9%)",
        ]
    );
}

#[test]
fn every_native_chart_has_exact_editable_workbook_data(){
 let d=deck();
 for (i,chart) in d.charts.iter().enumerate(){
  let n=i+1;
  let xml=text(&d.pptx,&format!("ppt/charts/chart{n}.xml"));
  assert!(xml.contains("<c:externalData"));
  let bytes=part(&d.pptx,&format!("ppt/embeddings/data{n}.xlsx"));
  let book=umya_spreadsheet::reader::xlsx::read_reader(Cursor::new(bytes),true).unwrap();
  let sheet=book.sheet_by_name("Data").unwrap();
  for (r,label) in chart.labels.iter().enumerate(){
   assert_eq!(sheet.value((1,r as u32+2)),*label);
   for (c,series) in chart.series.iter().enumerate(){
    let raw=sheet.value((c as u32+2,r as u32+2));
    match series.values[r]{Some(v)=>assert!((raw.parse::<f64>().unwrap()-v).abs()<=v.abs().max(1.0)*1e-12),None=>assert!(raw.is_empty())}
   }
  }
 }
}
#[test]
fn strict_forecast_refuses_missing_periods_values_and_formulas(){
 let data=sales();
 for bad in ["","[FORMULA RESULT NOT VERIFIED]","26.5","not known"]{
   let mut t=data.clone();let col=t.headers.iter().position(|h|h=="Omzet_IDR").unwrap();t.rows[3][col]=bad.into();
   assert!(build_deck(&t,"Sales",&Brand::vestra()).is_err(),"{bad}");
 }
 let mut t=data.clone();t.rows[3][0]=t.rows[2][0].clone();assert!(build_deck(&t,"Sales",&Brand::vestra()).is_err());
 let mut t=data.clone();t.rows[3][0]="éabcdef".into();assert!(build_deck(&t,"Sales",&Brand::vestra()).is_err());
 let mut book=umya_spreadsheet::reader::xlsx::read_reader(Cursor::new(SALES.to_vec()),true).unwrap();
 let ws=book.active_sheet_mut();let col=data.headers.iter().position(|h|h=="Omzet_IDR").unwrap() as u32+1;
 ws.cell_mut((col,3)).set_formula("1+1");
 let temp=tempfile::NamedTempFile::new().unwrap();
 umya_spreadsheet::writer::xlsx::write(&book,temp.path()).unwrap();
 assert!(read_sales(&std::fs::read(temp.path()).unwrap()).is_err());
 let mut book=umya_spreadsheet::reader::xlsx::read_reader(Cursor::new(SALES.to_vec()),true).unwrap();
 book.active_sheet_mut().cell_mut((col,3)).set_value_number(1.234);
 umya_spreadsheet::writer::xlsx::write(&book,temp.path()).unwrap();
 assert!(read_sales(&std::fs::read(temp.path()).unwrap()).is_err(),"typed decimal must not be reinterpreted as a locale thousands string");
}
#[test]
fn presentation_draft_and_sales_review_are_integrity_bound(){
 let dir=tempfile::tempdir().unwrap();
 let source=dir.path().join("sales.xlsx");std::fs::write(&source,SALES).unwrap();
 let (review,order)=prepare_sales(&source).unwrap();assert!(review.contains("30 complete monthly records"));assert!(review.contains("Forecast")||review.contains("Proyeksi"));assert!(!dir.path().join("Exports").exists());
 std::fs::write(&source,b"changed").unwrap();
 assert!(accept_order(dir.path(),&order).unwrap_err().contains("changed since review"));
 assert!(!dir.path().join("Exports").exists());
 let (review,order)=prepare_draft("# Proposal\n## Scope\n- Draft scope",false).unwrap();assert!(review.contains("not independently verified"));
 assert!(!dir.path().join("Exports").exists());
 let out=accept_order(dir.path(),&order).unwrap();assert!(out.is_file());assert!(all_slide_text(&std::fs::read(out).unwrap()).contains("not independently verified"));
 assert!(prepare_draft("# Proposal\n## Scope\n- No chart",true).is_err());
}
