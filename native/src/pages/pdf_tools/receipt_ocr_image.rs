//! Geometry only: bounded small-angle deskew before OCR, never a numeric/text correction.
use image::{GrayImage, Luma};

fn rotate(image: &GrayImage, angle: f64) -> GrayImage {
    let (w, h) = image.dimensions();
    let (cx, cy) = ((f64::from(w) - 1.) / 2., (f64::from(h) - 1.) / 2.);
    let (sin, cos) = angle.to_radians().sin_cos();
    let at = |x: i32, y: i32| -> f64 {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            255.
        } else {
            f64::from(image.get_pixel(x as u32, y as u32).0[0])
        }
    };
    GrayImage::from_fn(w, h, |x, y| {
        let (x, y) = (f64::from(x) - cx, f64::from(y) - cy);
        let sx = x * cos + y * sin + cx;
        let sy = -x * sin + y * cos + cy;
        let (ix, iy) = (sx.floor() as i32, sy.floor() as i32);
        let (fx, fy) = (sx - f64::from(ix), sy - f64::from(iy));
        let top = at(ix, iy) * (1. - fx) + at(ix + 1, iy) * fx;
        let bottom = at(ix, iy + 1) * (1. - fx) + at(ix + 1, iy + 1) * fx;
        Luma([((top * (1. - fy) + bottom * fy).round().clamp(0., 255.)) as u8])
    })
}

/// Projection-profile deskew searches only ±5 degrees in half-degree steps.
/// Require a meaningful horizontal alignment gain, adequate sparse ink, and no clipping.
/// The search never examines recognized text; dimensions are unchanged. Other skew stays as-is.
pub(super) fn deskew(image: GrayImage) -> GrayImage {
    let (w, h) = image.dimensions();
    if w < 32 || h < 32 || w > 1024 || h > 1024 {
        return image;
    }
    let (cx, cy) = ((f64::from(w) - 1.) / 2., (f64::from(h) - 1.) / 2.);
    let mut points = Vec::new();
    let (mut minx, mut miny, mut maxx, mut maxy) = (w, h, 0, 0);
    let mut ink = 0u32;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel.0[0] < 160 {
            ink += 1;
            minx = minx.min(x);
            maxx = maxx.max(x);
            miny = miny.min(y);
            maxy = maxy.max(y);
            if x % 2 == 0 {
                points.push((f64::from(x) - cx, f64::from(y) - cy));
            }
        }
    }
    if points.len() < 200 || ink > (w * h * 35 / 100) {
        return image;
    }
    let score = |angle: f64| -> u64 {
        let (sin, cos) = angle.to_radians().sin_cos();
        let mut bins = vec![0u64; h as usize + 128];
        for &(x, y) in &points {
            let index = (x * sin + y * cos + cy).round() as i32 + 64;
            if let Some(bin) = bins.get_mut(index as usize) {
                *bin += 1;
            }
        }
        bins.iter().map(|n| n * n).sum()
    };
    let initial = score(0.);
    let (mut best_score, mut best_angle) = (initial, 0.);
    for steps in 1..=10 {
        for sign in [-1., 1.] {
            let angle = f64::from(steps) * 0.5 * sign;
            let value = score(angle);
            if value > best_score {
                best_score = value;
                best_angle = angle;
            }
        }
    }
    if best_angle == 0. || best_score * 100 < initial * 108 {
        return image;
    }
    let (sin, cos) = best_angle.to_radians().sin_cos();
    for (x, y) in [(minx, miny), (minx, maxy), (maxx, miny), (maxx, maxy)] {
        let (x, y) = (f64::from(x) - cx, f64::from(y) - cy);
        let (ox, oy) = (x * cos - y * sin + cx, x * sin + y * cos + cy);
        if ox < 2. || oy < 2. || ox > f64::from(w) - 3. || oy > f64::from(h) - 3. {
            return image;
        }
    }
    rotate(&image, best_angle)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_and_unsupported_dense_images_stay_identical() {
        let mut page = GrayImage::from_pixel(300, 200, Luma([255]));
        for y in [40, 85, 130] {
            for yy in y..y + 6 {
                for x in 25..250 {
                    page.put_pixel(x, yy, Luma([0]));
                }
            }
        }
        assert_eq!(deskew(page.clone()), page);
        let dark = GrayImage::from_pixel(200, 200, Luma([12]));
        assert_eq!(deskew(dark.clone()), dark);
        let blank = GrayImage::from_pixel(200, 200, Luma([255]));
        assert_eq!(deskew(blank.clone()), blank);
    }
    #[test]
    fn opposite_small_skews_align_without_text_or_clipping() {
        let mut page = GrayImage::from_pixel(400, 300, Luma([255]));
        for y in [50, 110, 170, 230] {
            for yy in y..y + 5 {
                for x in 40..350 {
                    if x % 23 < 17 {
                        page.put_pixel(x, yy, Luma([0]));
                    }
                }
            }
        }
        let err = |a: &GrayImage| -> u64 {
            a.pixels()
                .zip(page.pixels())
                .map(|(p, q)| u64::from(p[0].abs_diff(q[0])))
                .sum()
        };
        for angle in [-4.0, 1.5, 3.0] {
            let tilted = rotate(&page, angle);
            let fixed = deskew(tilted.clone());
            assert_eq!(fixed.dimensions(), page.dimensions());
            assert!(err(&fixed) < err(&tilted), "angle {angle}");
        }
    }
}
