use super::{Error, Quality, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, codecs::jpeg::JpegEncoder};
use lopdf::{Document, Object, ObjectId, Stream, dictionary};
use std::io::{Cursor, Read};

pub fn read(bytes: &[u8]) -> Result<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| Error::Image)?;
    let mut decoder = reader.into_decoder().map_err(|_| Error::Image)?;
    let orientation = decoder.orientation().map_err(|_| Error::Image)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| Error::Image)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn jpeg(image: &RgbImage, quality: u8) -> Result<Vec<u8>> {
    let mut encoded = Vec::new();
    JpegEncoder::new_with_quality(&mut encoded, quality)
        .encode_image(image)
        .map_err(|_| Error::Image)?;
    Ok(encoded)
}

pub fn add(doc: &mut Document, root: ObjectId, data: &[u8]) -> Result<ObjectId> {
    let image = read(data)?;
    let rgb = if image.color().has_alpha() {
        let mut white = RgbImage::from_pixel(image.width(), image.height(), image::Rgb([255; 3]));
        for (to, from) in white.pixels_mut().zip(image.into_rgba8().pixels()) {
            let alpha = u16::from(from[3]);
            for c in 0..3 {
                to[c] = (u16::from(from[c]) * alpha / 255 + 255 - alpha) as u8;
            }
        }
        white
    } else {
        image.into_rgb8()
    };
    let (w, h) = rgb.dimensions();
    let image = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => w, "Height" => h,
            "BitsPerComponent" => 8, "ColorSpace" => "DeviceRGB", "Filter" => "DCTDecode"
        },
        jpeg(&rgb, 94)?,
    ));
    let (pw, ph) = if w > h { (842., 595.) } else { (595., 842.) };
    let scale = ((pw - 56.) / w as f64).min((ph - 56.) / h as f64);
    let (width, height) = (w as f64 * scale, h as f64 * scale);
    let (x, y) = ((pw - width) / 2., (ph - height) / 2.);
    let paint = format!("q {width:.4} 0 0 {height:.4} {x:.4} {y:.4} cm /Photo Do Q");
    let contents = doc.add_object(Stream::new(dictionary! {}, paint.into_bytes()));
    Ok(doc.add_object(dictionary!{
        "Type" => "Page", "Parent" => root, "MediaBox" => vec![0.into(),0.into(),pw.into(),ph.into()],
        "Resources" => dictionary!{ "XObject" => dictionary!{"Photo" => image} },
        "Contents" => contents
    }))
}

// Restrict lossy recompression to simple RGB images. Keep masks, ICC profiles,
// predictors, indexed palettes and custom decode arrays intact.
fn recompress(stream: &Stream, quality: u8, edge: u32) -> Option<(Vec<u8>, u32, u32)> {
    let dict = &stream.dict;
    let name = |key| dict.get(key).and_then(Object::as_name).ok();
    if name(b"Subtype")? != b"Image"
        || name(b"ColorSpace")? != b"DeviceRGB"
        || dict.get(b"BitsPerComponent").ok()?.as_i64().ok()? != 8
        || dict
            .get(b"DecodeParms")
            .is_ok_and(|value| !matches!(value, Object::Dictionary(d) if d.is_empty()))
        || ["SMask", "Mask", "Decode", "ImageMask", "F"]
            .iter()
            .any(|key| dict.has(key.as_bytes()))
    {
        return None;
    }
    let dimension = |key| u32::try_from(dict.get(key).ok()?.as_i64().ok()?).ok();
    let (w, h) = (dimension(b"Width")?, dimension(b"Height")?);
    let size = w.checked_mul(h)?.checked_mul(3)?;
    if !(120_000..=96_000_000).contains(&size) {
        return None;
    }
    let image = match name(b"Filter") {
        Some(b"DCTDecode") => {
            let image =
                image::load_from_memory_with_format(&stream.content, image::ImageFormat::Jpeg)
                    .ok()?;
            if image.width() != w || image.height() != h {
                return None;
            }
            image.into_rgb8()
        }
        Some(b"FlateDecode") => {
            let mut data = Vec::new();
            flate2::read::ZlibDecoder::new(stream.content.as_slice())
                .take(u64::from(size) + 1)
                .read_to_end(&mut data)
                .ok()?;
            if data.len() != size as usize {
                return None;
            }
            RgbImage::from_raw(w, h, data)?
        }
        None if !dict.has(b"Filter") => RgbImage::from_raw(w, h, stream.content.clone())?,
        _ => return None,
    };
    let image = if w.max(h) > edge {
        DynamicImage::ImageRgb8(image)
            .resize(edge, edge, image::imageops::FilterType::Triangle)
            .into_rgb8()
    } else {
        image
    };
    let smaller = jpeg(&image, quality).ok()?;
    (smaller.len() < stream.content.len()).then_some((smaller, image.width(), image.height()))
}

pub fn compress(doc: &mut Document, quality: Quality) {
    let (value, edge) = match quality {
        Quality::Lossless => return,
        Quality::Balanced => (80, 2400),
        Quality::Small => (48, 1280),
    };
    for object in doc.objects.values_mut() {
        if let Object::Stream(stream) = object
            && let Some((smaller, width, height)) = recompress(stream, value, edge)
        {
            stream.set_content(smaller);
            stream.dict.set("Width", width);
            stream.dict.set("Height", height);
            stream.dict.remove(b"DecodeParms");
            stream.dict.set("Filter", "DCTDecode");
        }
    }
}
