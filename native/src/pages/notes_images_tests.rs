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
