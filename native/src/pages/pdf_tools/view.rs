use super::{View, browse, message, save_as};
use crate::pages::parts::{Look, btn, dim, face, strong, tool};
use crate::ui::Finish;
use crate::{
    App,
    i18n::t,
    pdf::{Error, Plan, Quality, Request, Tool},
    ui,
};
use rune::{Drag, El, Icon, Phase, ScrollSpec, SurfaceFit, Tx, col, el, icon, row, spacer, text};
use rune_kit::Kit;
use std::path::{Path, PathBuf};

const TOOLS: [Tool; 6] = [
    Tool::Merge,
    Tool::Compress,
    Tool::Word,
    Tool::Split,
    Tool::Organize,
    Tool::Images,
];

pub(super) fn name(tool: Tool) -> &'static str {
    match tool {
        Tool::Merge => t("Merge PDF"),
        Tool::Compress => t("Compress PDF"),
        Tool::Word => t("PDF to Word"),
        Tool::Organize => t("Organize pages"),
        Tool::Split => t("Split PDF"),
        Tool::Images => t("Images to PDF"),
    }
}

fn description(tool: Tool) -> (&'static Icon, &'static str) {
    match tool {
        Tool::Merge => (&ui::LAYERS, t("Combine files into one document.")),
        Tool::Compress => (&ui::FIT, t("Shrink a file and compare quality.")),
        Tool::Word => (&ui::TYPE, t("Convert text into an editable .docx file.")),
        Tool::Organize => (&ui::GRID, t("Reorder, rotate or remove pages.")),
        Tool::Split => (&ui::ROWS, t("Extract pages into a new PDF.")),
        Tool::Images => (&ui::IMAGE, t("Turn photos and scans into a PDF.")),
    }
}

fn label(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(15.0, 500.0))
        .color(k.c.text_base)
        .wrap()
}
fn note(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(13.0, 400.0).lh(19.))
        .color(k.c.text_muted)
        .wrap()
}
fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn bytes(value: u64) -> String {
    if value < 1000 {
        format!("{value} B")
    } else if value < 1_000_000 {
        format!("{:.1} KB", value as f64 / 1000.)
    } else {
        format!("{:.2} MB", value as f64 / 1000000.)
    }
}
fn count(value: u32) -> String {
    format!(
        "{} {}",
        value,
        if value == 1 { t("page") } else { t("pages") }
    )
}

fn primary(glyph: &'static Icon, title: &str, k: &Kit) -> El {
    let ink = k.c.text_contrast;
    row()
        .center()
        .gap(9.)
        .px(18.)
        .h(42.)
        .radius(8.)
        .fill(k.c.bg_contrast)
        .hover_fill(k.c.contrast_hover)
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 17.).color(ink))
        .child(text(title.to_owned()).font(face(14.0, 500.0)).color(ink))
}

fn paper_stack() -> El {
    let paper = |x, y, angle| {
        col()
            .absolute(x, y)
            .size(104., 140.)
            .radius(7.)
            .fill(rune::Color::WHITE)
            .rotate(angle)
            .shadow(5., 16., rune::Color::BLACK.alpha(0.13))
    };
    let line = |w| el().size(w, 4.).radius(2.).fill(ui::rgb("#d9d7d6"));
    let graph = row()
        .gap(6.)
        .children([14., 22., 19., 34., 40.].map(|height| {
            col()
                .w(10.)
                .h(40.)
                .child(spacer())
                .child(el().size(10., height).radius(2.).fill(ui::rgb("#94b8a5")))
        }));
    let sun = el()
        .size(18., 18.)
        .radius(9.)
        .fill(ui::rgb("#ffd697"))
        .absolute(52., 10.);
    let hill = |x, y, c: &str| {
        el().size(80., 80.)
            .radius(40.)
            .absolute(x, y)
            .fill(ui::rgb(c))
    };
    let picture = el()
        .size(82., 61.)
        .radius(3.)
        .clip_rounded(3.)
        .fill(ui::rgb("#fde6d9"))
        .child(sun)
        .child(hill(25., 27., "#ef916d"))
        .child(hill(-14., 20., "#575c63"));
    el().size(232., 180.)
        .child(
            paper(18., 23., -0.22)
                .padding(12.)
                .gap(8.)
                .child(line(50.))
                .child(line(72.))
                .child(graph)
                .child(line(72.))
                .child(line(42.)),
        )
        .child(
            paper(110., 23., 0.22)
                .padding(12.)
                .gap(9.)
                .child(line(75.))
                .child(line(60.))
                .child(line(75.))
                .child(line(70.))
                .child(line(58.))
                .child(line(75.))
                .child(line(45.)),
        )
        .child(
            paper(64., 8., 0.)
                .padding(11.)
                .gap(8.)
                .child(
                    text("PDF")
                        .font(ui::display(17., 500.0))
                        .color(ui::rgb("#34383e")),
                )
                .child(picture)
                .child(line(76.))
                .child(line(46.)),
        )
}

fn picker(plan: Option<&Plan>, k: &Kit) -> El {
    let action = match plan.map(|p| p.tool) {
        None => t("Choose files"),
        Some(Tool::Merge) => t("Select PDF files"),
        Some(Tool::Images) => t("Select images"),
        _ => t("Select a PDF"),
    };
    let formats = match plan.map(|p| p.tool) {
        None => t("PDF, JPG or PNG"),
        Some(Tool::Images) => t("JPG or PNG"),
        Some(Tool::Merge) => t("Two or more PDFs"),
        _ => t("One PDF"),
    };
    col()
        .grow(1.)
        .h_full()
        .center()
        .gap(10.)
        .radius(13.)
        .fill(k.c.layer_01)
        .border(1., k.c.border_base)
        .border_dash(6., 5.)
        .on_drop_files(|s: &mut App, paths: &[PathBuf], _: &mut Tx| s.fv.pdf.add(paths))
        .child(paper_stack())
        .child(
            text(t("Drop files here"))
                .font(ui::display(21., 500.0))
                .color(k.c.text_base),
        )
        .child(note(formats, k))
        .child(
            el().pt(14.).child(
                primary(&ui::FOLDER, action, k)
                    .key("pdf-select")
                    .on_press_tx(browse),
            ),
        )
        .child(
            btn(
                Some(&ui::FILES),
                t("Choose from Files"),
                Look::Ghost,
                false,
                k,
            )
            .h(36.)
            .key("pdf-library")
            .on_press(|s: &mut App| s.fv.pdf.library = true),
        )
}

fn gallery(v: &View, k: &Kit) -> El {
    let mut list = col()
        .grow(1.)
        .w(0.)
        .h_full()
        .px(8.)
        .radius(14.)
        .surface(k)
        .scroll(ScrollSpec::default());
    list = list.child(
        row()
            .w_full()
            .min_h(78.)
            .grow(1.)
            .center_y()
            .px(10.)
            .gap(15.)
            .hover_fill(k.c.hover)
            .role("button")
            .label(t("Receipt OCR"))
            .key("pdf-receipt-ocr")
            .focusable(true)
            .press_on_return()
            .border_sides([0., 0., 1., 0.], k.c.border_muted)
            .on_press(|s: &mut App| {
                s.fv.pdf.job = None;
                s.fv.pdf.receipt_ocr.show(s.store.root.clone());
            })
            .child(ui::tile(&ui::TYPE, ui::tone(0), 34.))
            .child(
                col()
                    .w(0.)
                    .grow(1.)
                    .gap(4.)
                    .child(label(t("Receipt OCR"), k))
                    .child(note(t("Preview supported receipt photos offline."), k)),
            )
            .child(icon(&ui::CHEVRON_RIGHT, 15.).color(k.c.text_faint)),
    );
    for (index, kind) in TOOLS.into_iter().enumerate() {
        let (glyph, about) = description(kind);
        let mut item = row()
            .w_full()
            .min_h(78.)
            .grow(1.)
            .center_y()
            .px(10.)
            .gap(15.)
            .hover_fill(k.c.hover)
            .role("button")
            .label(name(kind))
            .key(format!("pdf-{kind:?}"))
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App| s.fv.pdf.select(kind));
        if kind != Tool::Images {
            item = item.border_sides([0., 0., 1., 0.], k.c.border_muted);
        }
        list = list.child(
            item.child(ui::tile(glyph, ui::tone(index), 34.))
                .child(
                    col()
                        .w(0.)
                        .grow(1.)
                        .gap(4.)
                        .child(label(name(kind), k))
                        .child(note(about, k)),
                )
                .child(icon(&ui::CHEVRON_RIGHT, 15.).color(k.c.text_faint)),
        );
    }
    let left = if let Some(path) = &v.picked {
        let mut frame = col()
            .grow(1.)
            .w(0.)
            .h_full()
            .gap(16.)
            .padding(18.)
            .fill(k.c.layer_01)
            .border(1., k.c.border_muted)
            .radius(11.)
            .child(
                row()
                    .w_full()
                    .gap(8.)
                    .center_y()
                    .child(icon(&ui::FILES, 16.).color(k.c.text_muted))
                    .child(strong(filename(path), k).w(0.).grow(1.))
                    .child(
                        tool(&ui::CLOSE, t("Clear selection"), false, k)
                            .key("pdf-clear")
                            .on_press(|s: &mut App| s.fv.pdf.show(None)),
                    ),
            );
        frame = frame.child(if let Some(pixels) = &v.pixels {
            el().min_h(0.)
                .grow(1.)
                .w_full()
                .pixels_fit(pixels, SurfaceFit::Fit)
        } else {
            el().grow(1.).w_full().center().child(note(
                if v.job.is_some() {
                    t("Loading preview…")
                } else {
                    message(Error::Preview)
                },
                k,
            ))
        });
        frame
    } else {
        picker(None, k).w(0.)
    };
    row()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .gap(32.)
        .child(left)
        .child(list)
}

fn library(s: &App, plan: Option<&Plan>, k: &Kit) -> El {
    let mut list = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
        .gap(6.)
        .child(label(t("Choose from Files"), k));
    let mut found = false;
    for asset in &s.store.files {
        if !plan.map_or_else(
            || {
                Tool::Images.accepts(Path::new(&asset.name))
                    || Tool::Merge.accepts(Path::new(&asset.name))
            },
            |p| p.tool.accepts(Path::new(&asset.name)),
        ) || asset.availability != "available"
        {
            continue;
        }
        found = true;
        let relative = asset.relative_path.clone();
        let external = asset.external_path.clone();
        list = list.child(
            row()
                .w_full()
                .h(48.)
                .px(12.)
                .gap(12.)
                .center_y()
                .radius(7.)
                .hover_fill(k.c.hover)
                .key(format!("pdf-pick-{}", asset.id))
                .role("button")
                .label(asset.name.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    let Some(root) = &s.store.root else { return };
                    let found = if external.is_empty() {
                        vestra_core::file_asset_path(root, &relative)
                    } else {
                        Ok(std::path::PathBuf::from(&external))
                    };
                    match found {
                        Ok(path) => s.fv.pdf.add(&[path]),
                        Err(_) => s.fv.pdf.error = Some(message(Error::Read).into()),
                    }
                })
                .child(icon(&ui::FILES, 17.).color(k.c.text_muted))
                .child(strong(asset.name.clone(), k).w(0.).grow(1.))
                .child(dim(asset.folder.clone(), k))
                .child(icon(&ui::PLUS, 16.).color(k.c.text_muted)),
        );
    }
    if !found {
        list = list.child(note(
            t("No matching files here. Select a file from your computer."),
            k,
        ));
    }
    list.child(
        btn(
            Some(&ui::FOLDER),
            t("From computer"),
            Look::Outline,
            false,
            k,
        )
        .key("pdf-browse")
        .on_press_tx(browse),
    )
}

fn progress(v: &View, plan: &Plan, k: &Kit) -> El {
    let (title, total) = match v.job.as_ref().map(|j| &j.request) {
        Some(Request::Inspect(_, paths)) => (t("Reading files…"), paths.len()),
        Some(Request::Process(_)) if plan.tool == Tool::Word => {
            (t("Converting pages to Word…"), plan.count() as usize)
        }
        Some(Request::Process(_)) => (t("Preparing your copy…"), plan.files.len()),
        _ => (t("Saving a copy…"), 1),
    };
    let mut pane = col()
        .w_full()
        .grow(1.)
        .center()
        .gap(14.)
        .child(icon(description(plan.tool).0, 33.).color(k.c.bg_contrast))
        .child(label(title, k));
    if total > 1 {
        pane = pane.child(dim(format!("{} / {total}", v.progress), k));
    }
    if v.saving.is_none() && v.job.is_some() {
        pane = pane.child(
            btn(None, t("Cancel processing"), Look::Outline, false, k)
                .key("pdf-cancel")
                .on_press(|s: &mut App| s.fv.pdf.back()),
        );
    }
    pane
}

fn preview(v: &View, plan: &Plan, k: &Kit) -> El {
    let source = &plan.files[v.file];
    let total = if v.output.is_some() {
        plan.count()
    } else {
        source.pages
    };
    let mut pane = col()
        .grow(1.)
        .w(0.)
        .h_full()
        .gap(10.)
        .padding(14.)
        .fill(k.c.layer_01)
        .border(1., k.c.border_muted)
        .radius(10.);
    let title = if v.output.is_none() || v.show_original || plan.tool == Tool::Word {
        filename(&source.path)
    } else {
        t("Result preview").to_owned()
    };
    pane = pane.child(
        row()
            .w_full()
            .gap(10.)
            .center_y()
            .child(strong(title, k).w(0.).grow(1.))
            .child(dim(
                bytes(
                    v.output
                        .as_ref()
                        .filter(|_| plan.tool != Tool::Word && !v.show_original)
                        .map_or(source.bytes, |o| o.report.bytes),
                ),
                k,
            )),
    );
    if v.output.is_some() && plan.tool == Tool::Compress {
        pane = pane.child(row().w_full().gap(8.).center().children([true, false].map(
            |original| {
                let title = if original { t("Original") } else { t("Result") };
                btn(
                    None,
                    title,
                    if original == v.show_original {
                        Look::Outline
                    } else {
                        Look::Ghost
                    },
                    false,
                    k,
                )
                .key(format!("pdf-compare-{original}"))
                .on_press(move |s: &mut App| {
                    let v = &mut s.fv.pdf;
                    if v.show_original != original {
                        v.show_original = original;
                        v.refresh();
                    }
                })
            },
        )));
    }
    let frame = el().grow(1.).min_h(0.).w_full().center();
    let frame = if v.job.is_some() {
        frame.child(note(t("Loading preview…"), k))
    } else if let Some(pixels) = &v.pixels {
        frame.child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fit))
    } else {
        frame.child(note(message(Error::Preview), k))
    };
    pane = pane.child(frame);
    if total > 1 && !(v.output.is_some() && plan.tool == Tool::Word) {
        let arrow = |prev: bool| {
            let (glyph, words) = if prev {
                (&ui::CHEVRON_LEFT, t("Previous page"))
            } else {
                (&ui::CHEVRON_RIGHT, t("Next page"))
            };
            let control = tool(glyph, words, false, k).key(format!("pdf-nav-{prev}"));
            if v.job.is_some() || (prev && v.page == 1) || (!prev && v.page == total) {
                return control.opacity(0.35);
            }
            control.on_press(move |s: &mut App| {
                let v = &mut s.fv.pdf;
                if prev {
                    v.page -= 1;
                } else {
                    v.page += 1;
                }
                v.refresh();
            })
        };
        pane = pane.child(
            row()
                .w_full()
                .gap(12.)
                .center()
                .child(arrow(true))
                .child(dim(format!("{} / {total}", v.page), k))
                .child(arrow(false)),
        );
    }
    pane
}

fn choice(title: &str, detail: &str, selected: bool, k: &Kit) -> El {
    let ink = if selected {
        k.c.bg_contrast
    } else {
        k.c.text_muted
    };
    row()
        .w_full()
        .center_y()
        .gap(11.)
        .padding(12.)
        .border(1., if selected { ink } else { k.c.border_muted })
        .radius(8.)
        .fill(ink.alpha(if selected { 0.06 } else { 0. }))
        .hover_fill(k.c.hover)
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            icon(
                if selected {
                    &ui::SQUARE_CHECK
                } else {
                    &ui::MAXIMIZE
                },
                16.,
            )
            .color(ink),
        )
        .child(
            col()
                .grow(1.)
                .w(0.)
                .gap(3.)
                .child(label(title, k))
                .child(note(detail, k)),
        )
}

fn configure(plan: &Plan, k: &Kit) -> El {
    let mut options = col().w_full().gap(9.);
    match plan.tool {
        Tool::Compress => {
            for (quality, title, detail) in [
                (
                    Quality::Lossless,
                    t("Keep quality"),
                    t("Keep the original images."),
                ),
                (
                    Quality::Balanced,
                    t("Balanced"),
                    t("Reduce photo size for reading on screen."),
                ),
                (
                    Quality::Small,
                    t("Smaller file"),
                    t("Photo details may be less clear."),
                ),
            ] {
                options = options.child(
                    choice(title, detail, plan.quality == quality, k)
                        .key(format!("pdf-{quality:?}"))
                        .on_press(move |s: &mut App| {
                            if let Some(plan) = &mut s.fv.pdf.plan {
                                plan.quality = quality;
                            }
                        }),
                );
            }
        }
        Tool::Word => {
            let pages = &plan.files[0].scanned;
            options = options.child(label(t("Editable text"), k)).child(note(
                t("Includes text and page breaks. Images and table layouts are omitted."),
                k,
            ));
            if !pages.is_empty() {
                options = options
                    .child(note(
                        &format!("{} {}", t("Pages without selectable text:"), numbers(pages)),
                        k,
                    ))
                    .child(
                        choice(
                            t("Read scans with local OCR"),
                            t("Uses installed languages. Unreadable pages stay blank."),
                            plan.ocr,
                            k,
                        )
                        .key("pdf-ocr")
                        .on_press(|s: &mut App| {
                            if let Some(plan) = &mut s.fv.pdf.plan {
                                plan.ocr = !plan.ocr;
                            }
                        }),
                    );
            }
        }
        _ => {}
    }
    options
}

fn numbers(pages: &[u32]) -> String {
    let mut result = pages
        .iter()
        .take(12)
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    if pages.len() > 12 {
        result.push_str("…");
    }
    result
}

fn move_buttons(i: usize, len: usize, k: &Kit) -> El {
    let mut buttons = row().center_y();
    for (to, glyph, words) in [
        (i.saturating_sub(1), &ui::CHEVRON_UP, t("Move earlier")),
        ((i + 1).min(len - 1), &ui::CHEVRON_DOWN, t("Move later")),
    ] {
        let control = tool(glyph, words, false, k).key(format!("pdf-move-{i}-{words}"));
        buttons = buttons.child(if i == to {
            control.opacity(0.3)
        } else {
            control.on_press(move |s: &mut App| s.fv.pdf.reorder(i, to))
        });
    }
    buttons
}

const ROW: f32 = 74.;
fn handle(i: usize, len: usize, k: &Kit) -> El {
    el().w(21.)
        .h(40.)
        .center()
        .key(format!("pdf-drag-{i}"))
        .child(icon(&ui::GRIP, 16.).color(k.c.text_muted))
        .on_drag(move |s: &mut App, drag: &mut Drag, tx: &mut Tx| {
            let v = &mut s.fv.pdf;
            let dest = (i as f32 + drag.dy / ROW)
                .round()
                .clamp(0., (len - 1) as f32) as usize;
            match drag.phase {
                Phase::Move => {
                    v.drag_target = Some(dest);
                    tx.instant();
                }
                Phase::Up => {
                    v.drag_target = None;
                    if !drag.cancelled() && dest != i {
                        v.reorder(i, dest);
                    }
                }
                Phase::Down => {}
            }
        })
}

fn ordered(plan: &Plan, k: &Kit) -> El {
    let files = plan.tool.multiple();
    let len = if files {
        plan.files.len()
    } else {
        plan.pages.len()
    };
    let mut list = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
        .key("pdf-order");
    if !files {
        list = list.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .pb(8.)
                .children([true, false].map(|include| {
                    btn(
                        None,
                        if include {
                            t("Select all")
                        } else {
                            t("Clear selection")
                        },
                        Look::Outline,
                        true,
                        k,
                    )
                    .key(format!("pdf-include-{include}"))
                    .on_press(move |s: &mut App| {
                        if let Some(plan) = &mut s.fv.pdf.plan {
                            for p in &mut plan.pages {
                                p.selected = include;
                            }
                        }
                    })
                })),
        );
    }
    let kit = k.clone();
    list.child(
        col()
            .w_full()
            .key("pdf-visible")
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                len,
                ROW,
                |_: &App, i| format!("pdf-item-{i}").into(),
                move |s: &App, i| {
                    let v = &s.fv.pdf;
                    let Some(plan) = v.plan.as_ref() else {
                        return el();
                    };
                    if (files && i >= plan.files.len()) || (!files && i >= plan.pages.len()) {
                        return el();
                    }
                    order_item(v, plan, i, len, &kit)
                },
            ),
    )
}

fn order_item(v: &View, plan: &Plan, i: usize, len: usize, k: &Kit) -> El {
    let files = plan.tool.multiple();
    let mut item = row()
        .w_full()
        .h(ROW)
        .gap(4.)
        .center_y()
        .key(format!("pdf-row-{i}"))
        .border_sides([0., 0., 1., 0.], k.c.border_muted);
    let active = if files {
        v.file == i
    } else {
        v.page == plan.pages[i].number
    };
    if v.drag_target == Some(i) || active {
        item = item.fill(k.c.bg_contrast.alpha(0.08));
    }
    if plan.tool != Tool::Split {
        item = item.child(handle(i, len, k));
    }
    let thumb = if files {
        i
    } else {
        plan.pages[i].number as usize - 1
    };
    let mut cover = el().size(39., 52.).center();
    if let Some(Some(image)) = v.thumbs.get(thumb) {
        cover = cover.pixels_fit(image, SurfaceFit::Fit);
        if !files {
            cover = cover.rotate((plan.pages[i].rotation as f32).to_radians());
        }
    } else {
        cover = cover.child(icon(description(plan.tool).0, 17.).color(k.c.text_muted));
    }
    if files {
        let file = &plan.files[i];
        item = item
            .child(
                row()
                    .w(0.)
                    .grow(1.)
                    .gap(10.)
                    .center_y()
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .label(filename(&file.path))
                    .key(format!("pdf-file-{i}"))
                    .on_press(move |s: &mut App| {
                        let v = &mut s.fv.pdf;
                        v.file = i;
                        v.page = 1;
                        v.refresh();
                    })
                    .child(cover)
                    .child(
                        col()
                            .w(0.)
                            .grow(1.)
                            .gap(4.)
                            .child(strong(filename(&file.path), k))
                            .child(dim(
                                format!("{} · {}", count(file.pages), bytes(file.bytes)),
                                k,
                            )),
                    ),
            )
            .child(move_buttons(i, len, k))
            .child(
                tool(&ui::CLOSE, t("Remove file"), false, k)
                    .key(format!("pdf-remove-{i}"))
                    .on_press(move |s: &mut App| {
                        let v = &mut s.fv.pdf;
                        if let Some(plan) = &mut v.plan
                            && i < plan.files.len()
                        {
                            plan.files.remove(i);
                            v.thumbs.remove(i);
                            v.job = None;
                        }
                        v.file = 0;
                        v.page = 1;
                        v.refresh();
                    }),
            );
    } else {
        let page = plan.pages[i];
        let title = format!("{} {}", t("Page"), page.number);
        item = item
            .child(
                tool(
                    if page.selected {
                        &ui::SQUARE_CHECK
                    } else {
                        &ui::MAXIMIZE
                    },
                    &title,
                    page.selected,
                    k,
                )
                .key(format!("pdf-include-page-{i}"))
                .on_press(move |s: &mut App| {
                    if let Some(current) = s.fv.pdf.plan.as_mut().and_then(|p| p.pages.get_mut(i)) {
                        current.selected = !current.selected;
                    }
                }),
            )
            .child(
                row()
                    .center_y()
                    .gap(10.)
                    .grow(1.)
                    .role("button")
                    .label(title.clone())
                    .focusable(true)
                    .press_on_return()
                    .child(cover)
                    .child(strong(title, k))
                    .key(format!("pdf-show-{i}"))
                    .on_press(move |s: &mut App| {
                        let v = &mut s.fv.pdf;
                        v.page = page.number;
                        v.refresh();
                    }),
            );
        if plan.tool == Tool::Organize {
            item = item.child(move_buttons(i, len, k)).child(
                btn(
                    Some(&ui::REFRESH),
                    &format!("{}°", page.rotation),
                    Look::Outline,
                    true,
                    k,
                )
                .key(format!("pdf-rotate-{i}"))
                .on_press(move |s: &mut App| {
                    let v = &mut s.fv.pdf;
                    if let Some(current) = v.plan.as_mut().and_then(|p| p.pages.get_mut(i)) {
                        current.rotation = (current.rotation + 90) % 360;
                        v.page = current.number;
                        v.refresh();
                    }
                }),
            );
        }
    }
    item
}

fn settings(plan: &Plan, k: &Kit) -> El {
    let mut side = col().w(360.).h_full().gap(12.);
    let mut pick = row().center_y().gap(6.);
    let words = if plan.tool.multiple() {
        t("Add more")
    } else {
        t("Change file")
    };
    pick = pick
        .child(
            btn(Some(&ui::FOLDER), words, Look::Outline, true, k)
                .key("pdf-add")
                .on_press_tx(browse),
        )
        .child(
            tool(&ui::FILES, t("From Files"), false, k)
                .key("pdf-from-files")
                .on_press(|s: &mut App| s.fv.pdf.library = true),
        );
    let section = match plan.tool {
        Tool::Compress => t("Compression level"),
        Tool::Word => t("Word document"),
        Tool::Merge => t("File order"),
        Tool::Images => t("Image order"),
        _ => t("Page selection"),
    };
    side = side.child(
        row()
            .center_y()
            .w_full()
            .child(label(section, k))
            .child(spacer())
            .child(pick),
    );
    let action = match plan.tool {
        Tool::Merge => t("Merge PDF"),
        Tool::Compress => t("Compress PDF"),
        Tool::Word => t("Convert to Word"),
        Tool::Images => t("Create PDF"),
        Tool::Split => t("Extract pages"),
        Tool::Organize => t("Apply changes"),
    };
    let help = match plan.tool {
        Tool::Merge if plan.files.len() < 2 => t("Add at least one more PDF."),
        Tool::Images => t("One image per A4 page. Drag to reorder."),
        Tool::Merge => t("Drag files or use the arrows to change the order."),
        Tool::Organize => {
            t("Uncheck pages to omit them. Drag to reorder or click the angle to rotate.")
        }
        Tool::Split => t("Check the pages you want in the new PDF."),
        Tool::Compress => t("Compare sizes before saving."),
        Tool::Word => t("Review the text before saving."),
    };
    side = side.child(note(help, k));
    if matches!(plan.tool, Tool::Compress | Tool::Word) {
        side = side.child(
            configure(plan, k)
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default()),
        );
    } else {
        side = side.child(ordered(plan, k));
    }
    let control = primary(description(plan.tool).0, action, k)
        .w_full()
        .key("pdf-run");
    let control = if plan.ready() {
        control.on_press(|s: &mut App| {
            let v = &mut s.fv.pdf;
            if let Some(plan) = v.plan.clone() {
                v.start(Request::Process(plan));
            }
        })
    } else {
        control.opacity(0.45)
    };
    side.child(
        row()
            .w_full()
            .pt(13.)
            .border_sides([1., 0., 0., 0.], k.c.border_muted)
            .child(dim(t("Output").into(), k))
            .child(spacer())
            .child(strong(count(plan.count()), k)),
    )
    .child(control)
}

fn results(v: &View, plan: &Plan, k: &Kit) -> El {
    let output = v.output.as_ref().unwrap();
    let mut side = col().w(340.).h_full().gap(16.);
    if let Some(path) = &v.synced {
        let location = path.to_string_lossy();
        return side
            .child(label(t("This folder may sync online"), k))
            .child(note(&location, k))
            .child(note(
                t("Choose a local folder to keep this copy on your computer."),
                k,
            ))
            .child(
                primary(&ui::FOLDER, t("Choose another folder"), k)
                    .key("pdf-repick")
                    .on_press_tx(save_as),
            )
            .child(
                btn(None, t("Save here anyway"), Look::Outline, false, k)
                    .key("pdf-accept")
                    .on_press(|s: &mut App| {
                        let v = &mut s.fv.pdf;
                        if let Some(path) = v.synced.take() {
                            v.save(path);
                        }
                    }),
            );
    }
    let bytes_out = output.report.bytes;
    let bytes_in = plan.files.iter().map(|f| f.bytes).sum::<u64>();
    if plan.tool == Tool::Compress {
        side = side.child(label(t("Compression result"), k));
        if bytes_out >= bytes_in {
            side = side
                .child(label(
                    t("The original is already smaller or the same size."),
                    k,
                ))
                .child(note(
                    t("Keep the original or try another quality setting."),
                    k,
                ));
        } else {
            let percent = 100. - bytes_out as f64 * 100. / bytes_in as f64;
            let amount = if percent < 0.05 {
                "<0.1".to_string()
            } else {
                format!("{percent:.1}")
            };
            side = side.child(
                text(format!("{amount}% {}", t("smaller")))
                    .font(ui::display(34., 500.0))
                    .color(k.c.bg_contrast),
            );
        }
        if bytes_out < bytes_in && bytes_out as f64 > bytes_in as f64 * 0.95 {
            side = side.child(note(
                t("Text and optimized images often leave little room for compression."),
                k,
            ));
        }
        for (name, value, color) in [
            (t("Original"), bytes_in, k.c.text_muted),
            (t("Result"), bytes_out, k.c.bg_contrast),
        ] {
            let fraction = value as f32 / bytes_in.max(bytes_out) as f32;
            side = side
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(note(name, k))
                        .child(spacer())
                        .child(strong(bytes(value), k)),
                )
                .child(
                    row()
                        .w_full()
                        .h(6.)
                        .radius(3.)
                        .fill(k.c.layer_02)
                        .child(el().grow(fraction).h(6.).radius(3.).fill(color))
                        .child(el().grow(1. - fraction).h(6.)),
                );
        }
        side = side.child(
            btn(None, t("Change quality"), Look::Outline, false, k)
                .key("pdf-quality")
                .on_press(|s: &mut App| s.fv.pdf.back()),
        );
    } else if plan.tool == Tool::Word {
        side = side.child(label(t("Text preview"), k));
        if !output.report.blank.is_empty() {
            side = side.child(note(
                &format!(
                    "{} {}",
                    t("No text recognized on pages:"),
                    numbers(&output.report.blank)
                ),
                k,
            ));
        }
        side = side.child(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .child(note(&output.report.text, k)),
        );
    } else {
        side = side.child(label(t("Ready to save"), k)).child(note(
            &format!("{} · {}", count(plan.count()), bytes(bytes_out)),
            k,
        ));
    }
    if plan.tool != Tool::Word {
        side = side.child(spacer());
    }
    side.child(note(
        t("Choose a new name and location. The original stays intact."),
        k,
    ))
    .child(
        primary(&ui::SAVE, t("Save a copy"), k)
            .w_full()
            .key("pdf-save")
            .on_press_tx(save_as),
    )
}

fn done(path: &Path, k: &Kit) -> El {
    let mut actions = row().w_full().flex_wrap().gap(10.).center();
    for folder in [false, true] {
        let target = path.to_owned();
        let (words, look) = if folder {
            (t("Show in folder"), Look::Outline)
        } else {
            (t("Open result"), Look::Primary)
        };
        actions = actions.child(
            btn(None, words, look, false, k)
                .h(36.)
                .key(format!("pdf-open-{folder}"))
                .on_press(move |s: &mut App| {
                    let path = if folder {
                        target.parent().unwrap_or(&target)
                    } else {
                        &target
                    };
                    if vestra_core::open_in_os(path).is_err() {
                        s.fv.pdf.error = Some(message(Error::Read).into());
                    }
                }),
        );
    }
    let file = path.to_owned();
    col()
        .w_full()
        .grow(1.)
        .center()
        .gap(16.)
        .child(icon(&ui::CHECK, 32.).color(k.c.text_base))
        .child(label(t("Copy saved"), k))
        .child(note(&path.to_string_lossy(), k))
        .child(actions)
        .child(
            btn(
                Some(&ui::PLUS),
                t("Add a copy to Files"),
                Look::Outline,
                false,
                k,
            )
            .key("pdf-import")
            .on_press(move |s: &mut App| {
                super::super::files_actions::add_paths(s, std::slice::from_ref(&file));
                if let Some(error) = &s.store.error {
                    s.fv.pdf.error = Some(error.clone());
                } else {
                    s.fv.pdf = View::default();
                }
            }),
        )
        .child(
            btn(None, t("Use another tool"), Look::Ghost, false, k)
                .key("pdf-again")
                .on_press(|s: &mut App| s.fv.pdf.show(None)),
        )
}

pub fn draw(s: &App, k: &Kit) -> El {
    let v = &s.fv.pdf;
    if v.receipt_ocr.open {
        return super::receipt_ocr::draw(s, k);
    }
    let title = v
        .plan
        .as_ref()
        .map_or(t("PDF tools"), |plan| name(plan.tool));
    let mut head = row().w_full().center_y().gap(12.);
    if v.saving.is_none() {
        head = head.child(
            tool(&ui::ARROW_LEFT, t("Go back"), false, k)
                .key("pdf-back")
                .on_press(|s: &mut App| s.fv.pdf.back()),
        );
    }
    head = head
        .child(
            text(title)
                .font(ui::display(27., 500.0))
                .color(k.c.text_base),
        )
        .child(spacer())
        .child(icon(&ui::MONITOR, 16.).color(k.c.text_muted))
        .child(dim(t("Free · Works offline").into(), k));
    let mut body = col()
        .key("page")
        .w_full()
        .h_full()
        .px(32.)
        .py(24.)
        .gap(22.)
        .child(head);
    if let Some(error) = &v.error {
        body = body.child(
            text(error.clone())
                .font(face(13.0, 500.0))
                .color(k.c.danger.fg)
                .wrap(),
        );
    }
    if v.library {
        return body.child(library(s, v.plan.as_ref(), k));
    }
    let Some(plan) = &v.plan else {
        return body.child(gallery(v, k));
    };
    if let Some(path) = &v.saved {
        return body.child(done(path, k));
    }
    if v.saving.is_some()
        || v.job
            .as_ref()
            .is_some_and(|j| !matches!(j.request, Request::Preview(..)))
    {
        return body.child(progress(v, plan, k));
    }

    if plan.files.is_empty() {
        return body.child(picker(Some(plan), k).w_full().h(0.));
    }
    let mut work = row()
        .w_full()
        .min_h(0.)
        .grow(1.)
        .gap(30.)
        .child(preview(v, plan, k));
    work = if v.output.is_some() {
        work.child(results(v, plan, k))
    } else {
        work.on_drop_files(|s: &mut App, paths: &[PathBuf], _: &mut Tx| s.fv.pdf.add(paths))
            .child(settings(plan, k))
    };
    body.child(work)
}
