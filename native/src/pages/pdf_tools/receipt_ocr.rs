//! Read-only local receipt image preview. No workspace write, Bot, or provider handoff.
use super::receipt_ocr_worker::{Failure, Job, ResultData};
use crate::{
    App, Page,
    i18n::t,
    pages::parts::{face, tool},
    ui,
};
use rune::{El, FileDialogOptions, ScrollSpec, Tx, col, row, text};
use rune_kit::Kit;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static OPEN_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(super) struct View {
    pub(super) open: bool,
    root: Option<PathBuf>,
    sequence: u64,
    path: Option<PathBuf>,
    job: Option<Job>,
    result: Option<ResultData>,
    error: Option<Failure>,
}
impl View {
    pub fn show(&mut self, root: Option<PathBuf>) {
        *self = Self {
            open: true,
            root,
            sequence: OPEN_SEQUENCE.fetch_add(1, Ordering::Relaxed),
            ..Default::default()
        };
    }
}
fn browse(s: &mut App, tx: &mut Tx) {
    let root = s.store.root.clone();
    let sequence = s.fv.pdf.receipt_ocr.sequence;
    tx.open_file(
        FileDialogOptions::new()
            .add_to_recent(false)
            .filter(t("Images"), &["png", "jpg", "jpeg"]),
        move |s: &mut App, picked, _| {
            if s.page != Page::Files
                || s.store.root != root
                || !s.fv.pdf.receipt_ocr.open
                || s.fv.pdf.receipt_ocr.sequence != sequence
            {
                return;
            }
            let v = &mut s.fv.pdf.receipt_ocr;
            match picked {
                Ok(Some(path)) => {
                    v.path = Some(path);
                    v.job = None;
                    v.result = None;
                    v.error = None;
                }
                Err(_) => v.error = Some(Failure::Image),
                _ => {}
            }
        },
    );
}
fn start(s: &mut App) {
    let v = &mut s.fv.pdf.receipt_ocr;
    if !v.open || v.root != s.store.root || s.page != Page::Files || v.job.is_some() {
        return;
    }
    if let Some(path) = v.path.clone() {
        v.result = None;
        v.error = None;
        v.job = Some(Job::start(path));
    }
}
fn button(title: &str, key: &str, k: &Kit) -> El {
    row()
        .h(40.)
        .px(16.)
        .center()
        .radius(8.)
        .fill(k.c.bg_contrast)
        .hover_fill(k.c.contrast_hover)
        .role("button")
        .label(title.to_owned())
        .key(key.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            text(title.to_owned())
                .font(face(14., 500.))
                .color(k.c.text_contrast),
        )
}
fn line(value: impl Into<String>, k: &Kit) -> El {
    text(value.into())
        .font(face(14., 400.))
        .color(k.c.text_base)
        .wrap()
}
fn failure(f: Failure) -> &'static str {
    match f {
        Failure::Unavailable => t("Verified local OCR bundle is unavailable."),
        Failure::Image => t("Choose a local PNG or JPG up to 512 KiB and 1024 pixels per side."),
        Failure::Stopped => t("OCR stopped or exceeded its time limit. Nothing was saved."),
        Failure::Invalid => t("No valid OCR result. Nothing was saved."),
    }
}
pub(super) fn draw(s: &App, k: &Kit) -> El {
    let v = &s.fv.pdf.receipt_ocr;
    let mut body=col().key("page").w_full().h_full().px(32.).py(24.).gap(14.)
        .child(row().w_full().center_y().gap(12.).child(tool(&ui::ARROW_LEFT,t("Go back"),false,k).key("receipt-ocr-back").on_press(|s:&mut App|s.fv.pdf.receipt_ocr=View::default())).child(text(t("Receipt OCR")).font(ui::display(27.,500.)).color(k.c.text_base)))
        .child(line(t("Offline preview only. No photo, text, or result is saved or sent."),k))
        .child(line(t("Supported layout: merchant, TANGGAL DD/MM/YYYY, item quantity X unit price line total, and one TOTAL. Integers only."),k));
    let mut controls = row().gap(8.).center_y();
    if v.job.is_some() {
        controls = controls.child(button(t("Cancel"), "receipt-ocr-cancel", k).on_press(
            |s: &mut App| {
                if let Some(job) = &s.fv.pdf.receipt_ocr.job {
                    job.cancel();
                }
                s.fv.pdf.receipt_ocr.error = Some(Failure::Stopped);
            },
        ));
    } else {
        controls =
            controls.child(button(t("Choose image"), "receipt-ocr-pick", k).on_press_tx(browse));
        if v.path.is_some() {
            controls = controls
                .child(button(t("Recognize locally"), "receipt-ocr-start", k).on_press(start));
        }
    }
    body = body.child(controls);
    if let Some(path) = &v.path {
        body = body.child(line(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            k,
        ));
    }
    if v.job.is_some() {
        body = body.child(line(t("Recognizing locally..."), k));
    }
    if let Some(error) = v.error {
        body = body.child(line(failure(error), k).key("receipt-ocr-error"));
    }
    if let Some(result) = &v.result {
        let mut preview = col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(8.)
            .scroll(ScrollSpec::default());
        if let Some(receipt) = &result.preview.receipt {
            preview=preview.child(line(t("Check this OCR preview against the original before use. Nothing was saved."),k).key("receipt-ocr-ready"))
                .child(line(receipt.merchant.clone(),k))
                .child(line(format!("{}: {}",t("Date"),receipt.date.format("%d/%m/%Y")),k));
            preview = preview.child(
                row()
                    .w_full()
                    .gap(14.)
                    .child(line(t("Item"), k).grow(1.))
                    .child(line(t("Quantity"), k).w(80.))
                    .child(line(t("Unit price"), k).w(120.))
                    .child(line(t("Line total"), k).w(120.)),
            );
            for item in &receipt.items {
                preview = preview.child(
                    row()
                        .w_full()
                        .gap(14.)
                        .child(line(item.name.clone(), k).grow(1.))
                        .child(line(item.quantity.to_string(), k).w(80.))
                        .child(line(item.unit.to_string(), k).w(120.))
                        .child(line(item.total.to_string(), k).w(120.)),
                );
            }
            preview = preview.child(
                line(format!("{}: {}", t("Total"), receipt.total), k).key("receipt-ocr-total"),
            );
        } else {
            preview=preview.child(line(t("Manual review required. No reliable complete receipt total was extracted. Nothing was saved."),k).key("receipt-ocr-hold"));
        }
        preview = preview.child(line(t("Recognized text (unverified)"), k));
        for raw in &result.preview.raw {
            preview = preview.child(line(raw.clone(), k));
        }
        preview = preview.child(line(format!("SHA-256: {}", result.source_sha), k));
        body = body.child(preview);
    }
    body
}
pub(super) fn tick(s: &mut App, tx: &mut Tx) -> bool {
    let v = &mut s.fv.pdf.receipt_ocr;
    if !v.open {
        return false;
    }
    if s.page != Page::Files || s.store.root != v.root {
        *v = View::default();
        return true;
    }
    if let Some(job) = &mut v.job {
        if let Some(out) = job.poll() {
            v.job = None;
            if !matches!(v.error, Some(Failure::Stopped)) {
                match out {
                    Ok(r) => v.result = Some(r),
                    Err(e) => v.error = Some(e),
                }
            }
            return true;
        }
        tx.wake_after(Duration::from_millis(70));
    }
    false
}
