use super::notes_images::{Zoom, cache, image_line, page_picture, reference};

#[test]
fn image_line_round_trips_through_reference() {
    let line = image_line("shot [1].png", 42);
    assert_eq!(line, "![shot  1 .png](vestra-file:42)");
    assert_eq!(reference(&line), Some(("shot  1 .png", 42)));
}

#[test]
fn reference_ignores_other_lines() {
    assert_eq!(reference("![x](https://example.com/x.png)"), None);
    assert_eq!(reference("plain text"), None);
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(width, height)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// A note full of screenshots once held each at full size, about 20 MiB apiece.
#[test]
fn page_pictures_hold_only_the_pixels_the_page_shows() {
    let wide = page_picture("shot.png", png(2560, 1440));
    assert_eq!(wide.wait(), Ok([1120, 630]));
    assert!(wide.decoded_bytes() < 4 * 1024 * 1024);
    // The page fits the width, so a tall picture keeps a sharp width instead of a short side.
    let tall = page_picture("phone.png", png(1440, 3200));
    assert_eq!(tall.wait(), Ok([1120, 2489]));
    let small = page_picture("icon.png", png(300, 900));
    assert_eq!(small.wait(), Ok([300, 900]));
}

/// The preview shows the page's copy first, so the window must hear when the full one lands.
#[test]
fn zoom_asks_for_one_redraw_when_the_full_picture_lands() {
    let full = cache().load(png(2000, 1000));
    let mut zoom = Zoom::new(7, Some(full.clone()));
    assert!(zoom.full().is_none());
    assert_eq!(full.wait(), Ok([2000, 1000]));
    assert!(zoom.tick());
    assert!(zoom.full().is_some());
    assert!(!zoom.tick());
    assert!(!Zoom::new(7, None).tick());
}

/// A real Notes window: paste a synthetic picture, click its rendered block, zoom and pan the
/// existing preview, copy the original, close it and continue editing the same note.
#[test]
fn notes_picture_viewer_zooms_pans_and_copies_without_editing_the_note() {
    use crate::{App, Page};
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    fn frames(rt: &mut Runtime<App>) {
        for _ in 0..5 {
            super::notes_images::tick_zoom(&mut rt.state);
            rt.frame(1.0 / 60.0);
        }
    }
    fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
        rt.elements()
            .iter()
            .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect
    }
    fn click(rt: &mut Runtime<App>, key: &str) {
        let [x, y, w, h] = rect(rt, key);
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(x, y);
        frames(rt);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(rt);
    }
    fn wait(rt: &mut Runtime<App>, predicate: impl Fn(&App) -> bool) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !predicate(&rt.state) {
            assert!(std::time::Instant::now() < until, "picture did not decode");
            frames(rt);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        frames(rt);
    }

    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    app.store
        .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
        .unwrap();
    assert!(crate::pages::new_note(
        &mut app,
        "Picture QA",
        "",
        "",
        "Before\n\nAfter"
    ));
    app.page = Page::Notes;
    let note_id = app.note.unwrap();
    let mut rt = Runtime::new(app, crate::view, (1280.0, 850.0), Env::new(true, 1.0));
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    frames(&mut rt);
    // Paste a picture through Rune's actual clipboard entry point, not a fabricated image block.
    let [x, y, _, h] = rt
        .text_line(crate::pages::notes_live::FIELD, 7)
        .unwrap()
        .rect;
    rt.pointer_move(x + 8.0, y + h / 2.0);
    rt.pointer_down(x + 8.0, y + h / 2.0);
    rt.pointer_up(x + 8.0, y + h / 2.0);
    frames(&mut rt);
    let mut rgb = image::RgbImage::from_pixel(1600, 1000, image::Rgb([40, 100, 180]));
    rgb.put_pixel(0, 0, image::Rgb([255, 0, 0]));
    rgb.put_pixel(1599, 999, image::Rgb([0, 255, 0]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    rgb.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let bytes = bytes.into_inner();
    let content = rune::ClipboardContent::new("")
        .with_image(rune::ClipboardImage::from_png(bytes.clone()).unwrap());
    rt.paste_content(content);
    frames(&mut rt);
    crate::pages::flush_note(&mut rt.state);
    let (id, original_path) = {
        let file = rt
            .state
            .store
            .files
            .iter()
            .find(|file| file.mime_type == "image/png")
            .expect("pasted image");
        (file.id, file.disk_path(root.path()).unwrap())
    };
    let body = rt.state.note_body.text.clone();
    assert!(body.contains(&format!("vestra-file:{id}")));
    assert_eq!(std::fs::read(&original_path).unwrap(), bytes);
    assert_eq!(rt.state.store.note(note_id).unwrap().body, body);
    wait(&mut rt, |s| {
        s.nv.tools
            .pictures
            .get(id)
            .is_some_and(rune::Image::is_ready)
    });

    click(&mut rt, &format!("note-picture-{id}"));
    assert_eq!(rt.state.nv.zoom.as_ref().unwrap().id, id);
    wait(&mut rt, |s| {
        s.nv.zoom.as_ref().and_then(Zoom::full).is_some()
    });
    assert_eq!(
        rt.state.nv.zoom.as_ref().unwrap().full().unwrap().size(),
        Some([1600, 1000])
    );
    // The dialog remains fitted to a smaller available window; all controls stay on-screen.
    rt.set_viewport((640., 520.), 1.0);
    frames(&mut rt);
    for key in [
        "note-image-viewport",
        "note-image-zoom-out",
        "note-image-zoom-in",
        "note-image-fit",
        "note-image-copy",
        "note-image-delete",
        "note-image-zoom-level",
    ] {
        let [x, y, w, h] = rect(&rt, key);
        assert!(
            w > 0. && h > 0. && x >= 0. && y >= 0. && x + w <= 641. && y + h <= 521.,
            "{key} out of window: {x} {y} {w} {h}"
        );
    }
    let fitted = rt.state.nv.zoom.as_ref().unwrap().view.scale();
    assert!(rt.state.nv.zoom.as_ref().unwrap().view.fitted());
    // A button press updates only the camera, not the picture's stored dimensions.
    for _ in 0..4 {
        click(&mut rt, "note-image-zoom-in");
    }
    let magnified = rt.state.nv.zoom.as_ref().unwrap().view.scale();
    assert!(magnified > fitted);
    let [x, y, w, h] = rect(&rt, "note-image-viewport");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 50.0, y + 35.0);
    frames(&mut rt);
    rt.pointer_up(x + 50.0, y + 35.0);
    frames(&mut rt);
    assert_ne!(
        rt.state.nv.zoom.as_ref().unwrap().view.resolved().1,
        [0.0, 0.0],
        "dragging a magnified picture should pan it"
    );

    // Copy the whole original at its full resolution, never the zoomed/cropped viewport.
    click(&mut rt, "note-image-copy");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let copied = loop {
        if let Some(content) = board.content() {
            if let Some(image) = content.image() {
                break image.png().to_vec();
            }
        }
        assert!(
            std::time::Instant::now() < until,
            "copy did not reach clipboard"
        );
        frames(&mut rt);
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let copied = image::load_from_memory(&copied).unwrap().to_rgb8();
    assert_eq!(copied.dimensions(), rgb.dimensions());
    assert!(
        copied.as_raw() == rgb.as_raw(),
        "the original pixels must survive copying from a zoomed view"
    );
    click(&mut rt, "note-image-zoom-out");
    assert!(rt.state.nv.zoom.as_ref().unwrap().view.scale() < magnified);
    click(&mut rt, "note-image-fit");
    let view = &rt.state.nv.zoom.as_ref().unwrap().view;
    assert!(view.fitted());
    assert_eq!(view.resolved().1, [0.0, 0.0]);
    assert!((view.scale() - fitted).abs() < 0.001);
    rt.paste("hidden note must not be edited");
    frames(&mut rt);
    assert_eq!(rt.state.note_body.text, body);

    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    frames(&mut rt);
    assert!(rt.state.nv.zoom.is_none());
    assert_eq!(rt.state.note_body.text, body);
    assert!(rt.state.note_dirty.is_none());
    assert_eq!(rt.state.store.note(note_id).unwrap().body, body);
    assert_eq!(std::fs::read(&original_path).unwrap(), bytes);
    assert_eq!(rt.state.store.files.len(), 1);
    // Opening again starts fitted; the header close (rather than Escape) also closes the viewer.
    rt.set_viewport((1280., 850.), 1.0);
    frames(&mut rt);
    click(&mut rt, &format!("note-picture-{id}"));
    assert!(rt.state.nv.zoom.as_ref().unwrap().view.fitted());
    click(&mut rt, "close");
    assert!(rt.state.nv.zoom.is_none());

    // A normal text paste still edits the visible note after the modal is dismissed.
    let [x, y, _, h] = rt
        .text_line(crate::pages::notes_live::FIELD, 0)
        .unwrap()
        .rect;
    rt.pointer_move(x + 12.0, y + h / 2.0);
    rt.pointer_down(x + 12.0, y + h / 2.0);
    rt.pointer_up(x + 12.0, y + h / 2.0);
    frames(&mut rt);
    rt.paste("EDIT");
    frames(&mut rt);
    assert!(rt.state.note_body.text.contains("EDIT"));
    assert!(
        rt.state
            .note_body
            .text
            .contains(&format!("vestra-file:{id}"))
    );
    assert_eq!(std::fs::read(&original_path).unwrap(), bytes);
}
