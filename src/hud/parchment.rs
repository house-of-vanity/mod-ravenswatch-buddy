use super::{BACKGROUND_ALPHA, Renderer};
use image::{Rgba, RgbaImage};

// A shallow bow with two asymmetric worn spots. Keep the profile
// deterministic so changing counters never animates the edge.
fn edge(pos: f32, length: f32, first: f32, second: f32) -> f32 {
    let t = pos / length;
    let dip = |at: f32, radius: f32| {
        let delta = pos - at * length;
        let width = if delta < 0. { radius } else { radius * 1.45 };
        let u = (delta / width).clamp(-1., 1.);
        (1. - u * u).powi(2)
    };
    let bow = (t * 2. - 1.).powi(2);
    0.35 + 1.5 * bow
        + 0.35 * (t * 12. + first * 10.).sin()
        + 2.9 * dip(first, 4.2)
        + 1.4 * dip(second, 7.5)
}

impl Renderer {
    pub(super) fn background(&self, width: u32, height: u32) -> RgbaImage {
        let (w, h) = (self.px(width), self.px(height));
        let profile = |size: u32, a, b, c, d| {
            let length = size as f32 / self.scale;
            (0..size)
                .map(|i| {
                    let p = (i as f32 + 0.5) / self.scale;
                    (
                        edge(p, length, a, b) * self.scale,
                        edge(length - p, length, c, d) * self.scale,
                    )
                })
                .collect::<Vec<_>>()
        };
        let vertical = profile(w, 0.24, 0.81, 0.34, 0.88);
        let horizontal = profile(h, 0.69, 0.18, 0.63, 0.14);
        RgbaImage::from_fn(w, h, |x, y| {
            let (top, bottom) = vertical[x as usize];
            let (left, right) = horizontal[y as usize];
            let coverage = (x as f32 + 1. - left)
                .min((w - x) as f32 - right)
                .min(y as f32 + 1. - top)
                .min((h - y) as f32 - bottom)
                .clamp(0., 1.);
            let shade = (x.abs_diff(w * 3 / 5) * 26 / w) as u8;
            Rgba([
                33 + shade,
                27 + shade * 2 / 3,
                23 + shade / 3,
                (coverage * f32::from(BACKGROUND_ALPHA)).round() as u8,
            ])
        })
    }
}

// X11 shapes need separate runs where the top or bottom edge dips.
#[cfg(any(test, target_os = "linux"))]
pub(super) fn mask(image: &RgbaImage) -> Vec<(u16, u16, u16)> {
    let mut runs = Vec::new();
    for (y, row) in image.rows().enumerate() {
        let mut start = None;
        for (x, pixel) in row.enumerate() {
            if pixel[3] >= BACKGROUND_ALPHA / 2 {
                start.get_or_insert(x as u16);
            } else if let Some(left) = start.take() {
                runs.push((y as u16, left, x as u16));
            }
        }
        if let Some(left) = start {
            runs.push((y as u16, left, image.width() as u16));
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_are_stable_and_translucent_at_each_scale() {
        let font = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/germania-one/GermaniaOne-Regular.ttf");
        for width in [1280, 1920, 3840] {
            let renderer = Renderer::new(width, Some(&font)).unwrap();
            let img = renderer.background(224, 212);
            assert_eq!(img, renderer.background(224, 212));
            assert!(img.pixels().any(|p| p[3] > 0 && p[3] < BACKGROUND_ALPHA));
            let runs = mask(&img);
            for (y, left, right) in runs {
                assert!(left < right);
                assert!(img[(left.into(), y.into())][3] >= BACKGROUND_ALPHA / 2);
                assert!(img[((right - 1).into(), y.into())][3] >= BACKGROUND_ALPHA / 2);
            }
            assert_eq!(
                img[(img.width() / 2, img.height() / 2)][3],
                BACKGROUND_ALPHA
            );
        }
    }
}
