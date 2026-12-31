//! Synthetic CI diagnostic only. Compile the actual current geometry and parser modules.
//! Four predeclared global visual variants; no selecting an amount/result by arithmetic.
#[path = "../../../native/src/pages/pdf_tools/receipt_ocr_image.rs"]
mod receipt_ocr_image;
#[path = "../../../native/src/pages/pdf_tools/receipt_ocr_parse.rs"]
mod receipt_ocr_parse;
use image::{DynamicImage, GrayImage, Luma, imageops::FilterType};
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

fn grayscale(path: &Path) -> GrayImage {
    let rgba = image::open(path).expect("synthetic PNG").into_rgba8();
    let (w, h) = rgba.dimensions();
    assert!(w <= 1024 && h <= 1024);
    let mut gray = GrayImage::new(w, h);
    // Matches the currently pinned product's visible alpha compositing and luma conversion.
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let [r, g, b, a] = pixel.0.map(u32::from);
        let lum = (299 * r + 587 * g + 114 * b + 500) / 1000;
        gray.put_pixel(
            x,
            y,
            Luma([((lum * a + 255 * (255 - a) + 127) / 255) as u8]),
        );
    }
    receipt_ocr_image::deskew(gray)
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 3);
    let bundle = Path::new(&args[1]);
    let out = Path::new(&args[2]);
    let fixtures = fs::read_to_string(out.join("fixtures.tsv")).unwrap();
    let mut summary = String::from("fixture\tvariant\tpositive\tstatus\tmin_confidence\tmillis\n");
    for line in fixtures.lines() {
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 3);
        let (name, positive, truth) = (
            f[0],
            f[1] == "1",
            f[2].split('|').map(str::to_owned).collect::<Vec<_>>(),
        );
        let original = out.join(format!("{name}.png"));
        let gray = grayscale(&original);
        // Compare original GDI bytes, current recipe, a fixed DPI alone, a fixed up-to-2x Lanczos3
        // resize (cap 1600 pixels), and their combination on every fixture equally.
        for (variant, scale, dpi, raw) in [
            ("original-raw", false, false, true),
            ("current", false, false, false),
            ("dpi300", false, true, false),
            ("upscale2", true, false, false),
            ("upscale2-dpi300", true, true, false),
        ] {
            let (w, h) = gray.dimensions();
            let enlarged = if scale {
                let ratio = (1600.0 / f64::from(w.max(h))).min(2.0);
                image::imageops::resize(
                    &gray,
                    (f64::from(w) * ratio).round() as u32,
                    (f64::from(h) * ratio).round() as u32,
                    FilterType::Lanczos3,
                )
            } else {
                gray.clone()
            };
            let (w, h) = enlarged.dimensions();
            let mut cursor = Cursor::new(Vec::new());
            DynamicImage::ImageLuma8(enlarged)
                .write_to(&mut cursor, image::ImageFormat::Png)
                .unwrap();
            let png = if raw {
                fs::read(&original).unwrap()
            } else {
                cursor.into_inner()
            };
            assert!(png.len() <= 2 * 1024 * 1024);
            let mut cmd = Command::new(bundle.join("tesseract.exe"));
            cmd.args(["stdin", "stdout", "--tessdata-dir"])
                .arg(bundle.join("tessdata"))
                .args([
                    "-l",
                    "ind+eng",
                    "--oem",
                    "1",
                    "--psm",
                    "6",
                    "-c",
                    "tessedit_create_tsv=1",
                ]);
            if dpi {
                cmd.args(["--dpi", "300"]);
            }
            cmd.env_clear();
            for k in ["SystemRoot", "WINDIR"] {
                if let Some(v) = std::env::var_os(k) {
                    cmd.env(k, v);
                }
            }
            let start = Instant::now();
            let mut child = cmd
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            let input = std::thread::spawn(move || stdin.write_all(&png));
            let result = child.wait_with_output().unwrap();
            input.join().unwrap().unwrap();
            assert!(
                result.status.success() && result.stdout.len() <= receipt_ocr_parse::MAX_OUTPUT
            );
            fs::write(out.join(format!("{name}-{variant}.tsv")), &result.stdout).unwrap();
            let ms = start.elapsed().as_millis();
            let t = String::from_utf8_lossy(&result.stdout);
            let min = t
                .lines()
                .filter(|l| l.starts_with("5\t"))
                .filter_map(|l| l.split('\t').nth(10)?.parse::<f32>().ok())
                .fold(f32::INFINITY, f32::min);
            let parsed = receipt_ocr_parse::parse(&result.stdout, w, h);
            let (status, raw) = match parsed {
                Ok(p) => {
                    let status = if positive {
                        if p.receipt.is_some() && p.raw == truth {
                            "EXACT"
                        } else {
                            "MISMATCH_OR_HOLD"
                        }
                    } else if p.receipt.is_none() {
                        "HOLD"
                    } else {
                        "FALSE_POSITIVE"
                    };
                    (status, p.raw.join(" | "))
                }
                Err(_) => ("INVALID_TSV", String::new()),
            };
            println!("{name} {variant}: {status}, min confidence {min:.2}, {ms}ms, {raw}");
            summary.push_str(&format!(
                "{name}\t{variant}\t{positive}\t{status}\t{min:.2}\t{ms}\n"
            ));
        }
    }
    fs::write(out.join("comparison.tsv"), summary).unwrap();
    // Diagnostic completion means comparisons were recorded, never that accuracy is accepted.
}
