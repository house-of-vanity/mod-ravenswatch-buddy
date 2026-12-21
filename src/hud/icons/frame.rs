use super::super::{Color, typography::Fonts};
use image::{
    Rgba, RgbaImage,
    imageops::{FilterType, resize},
};

// Bonus rings are hollow. The Astral frame has a solid center.
pub(super) fn round(art: &RgbaImage, ring: Option<&RgbaImage>, astral: bool) -> RgbaImage {
    use image::imageops::overlay;
    let mut tile = RgbaImage::new(128, 128);
    let border = ring.map(|r| resize(r, 128, 128, FilterType::Lanczos3));
    if astral && let Some(r) = &border {
        overlay(&mut tile, r, 0, 0);
    }
    let mut disc = resize(art, 96, 96, FilterType::Lanczos3);
    for (x, y, p) in disc.enumerate_pixels_mut() {
        let radius = (x as f32 - 47.5).hypot(y as f32 - 47.5);
        let edge = if astral { 42. } else { 48. };
        p[3] = (f32::from(p[3]) * (edge - radius).clamp(0., 1.)) as u8;
    }
    overlay(&mut tile, &disc, 16, 16);
    if !astral && let Some(r) = &border {
        overlay(&mut tile, r, 0, 0);
    }
    tile
}

const INK: Color = [17, 15, 17];
const IVORY: Color = [232, 219, 171];

fn palette(rarity: Option<&str>) -> (Color, Option<&str>) {
    match rarity {
        Some("Common") => (IVORY, Some("COMMON")),
        Some("Rare") => (crate::hud::RARE, Some("RARE")),
        Some("Epic") => ([212, 158, 255], Some("EPIC")),
        Some("Legendary") => ([255, 193, 85], Some("LEGENDARY")),
        Some("Cursed") => ([255, 123, 128], Some("CURSED")),
        Some("Ultimate") => ([134, 231, 222], Some("ULTIMATE")),
        _ => (IVORY, None),
    }
}

// Reflect a single corner into all four quadrants of a 128-unit square.
fn layer(x: f32, y: f32, accent: Color, tab: bool) -> Option<Color> {
    let x = x.min(128. - x);
    let dark = accent.map(|c| (f32::from(c) * 0.63) as u8);
    if tab {
        let dy = (y - 116.).abs();
        let d = (10. - dy).min(x - 24. - dy);
        if d >= -1. {
            return Some(if d < 1. {
                accent
            } else if d < 2. {
                INK
            } else if d < 3. {
                dark
            } else {
                [33, 31, 34]
            });
        }
    }
    let y = y.min(128. - y);
    let edge = x.min(y);
    let diagonal = x + y;
    if edge >= 0.5 && diagonal <= 31. && (edge <= 8. || diagonal <= 22.) {
        return Some(
            if edge < 2.
                || diagonal > 29.
                || (edge > 6. && diagonal > 20.)
                || (edge >= 5. && diagonal <= 16.)
            {
                INK
            } else {
                accent
            },
        );
    }
    let rim = (edge - 4.)
        .min((diagonal - 21.) * std::f32::consts::FRAC_1_SQRT_2)
        .abs();
    if rim < 1.5 {
        Some(dark)
    } else if rim < 3.5 {
        Some(INK)
    } else {
        None
    }
}

pub(in crate::hud) fn paint(
    img: &mut RgbaImage,
    icon: &RgbaImage,
    (x, y): (u32, u32),
    side: u32,
    rarity: Option<&str>,
    fonts: &Fonts,
) {
    let scale = side as f32 / 128.;
    let inset = (4. * scale).round() as u32;
    let size = side - 2 * inset;
    let small = resize(icon, size, size, FilterType::Lanczos3);
    let (accent, badge) = palette(rarity);
    let mut tile = RgbaImage::from_fn(side, side, |dx, dy| {
        let background = *img.get_pixel(x + dx, y + dy);
        let mut base = background;
        if let (Some(u), Some(v)) = (dx.checked_sub(inset), dy.checked_sub(inset))
            && let Some(src) = small.get_pixel_checked(u, v)
        {
            image::Pixel::blend(&mut base, src);
        }
        let mut sum = [0u16; 4];
        for (i, j) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let u = (dx as f32 + i) / scale;
            let v = (dy as f32 + j) / scale;
            let corner = u.min(128. - u) + v.min(128. - v) < 21.;
            let color = layer(u, v, accent, badge.is_some())
                .map(|[r, g, b]| [r, g, b, 255])
                .unwrap_or_else(|| if corner { background.0 } else { base.0 });
            for (total, c) in sum.iter_mut().zip(color) {
                *total += u16::from(c)
            }
        }
        Rgba(sum.map(|total| (total / 4) as u8))
    });
    if let Some(label) = badge {
        let heading = fonts.heading(scale);
        let size = 12.5f32.min(12.5 * 56. / heading.measure(label, 12.5));
        heading.centered(&mut tile, (64, 120), size, [255, 243, 205], label);
    }
    image::imageops::replace(img, &tile, x.into(), y.into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn frame_stays_inside_slot_and_unknown_tiers_have_no_tab() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("data/germania-one/GermaniaOne-Regular.ttf");
        let fonts = Fonts::load(Some(&path)).unwrap();
        let artwork = image::RgbaImage::from_pixel(128, 128, image::Rgba([8, 44, 99, 255]));
        let empty = Rgba([15, 22, 34, crate::hud::BACKGROUND_ALPHA]);
        for side in [109, 128] {
            for rarity in [None, Some("Powerups"), Some("Common"), Some("Legendary")] {
                let mut canvas = RgbaImage::from_pixel(side + 2, side + 2, empty);
                paint(&mut canvas, &artwork, (1, 1), side, rarity, &fonts);
                for (x, y, pixel) in canvas.enumerate_pixels() {
                    if x == 0 || y == 0 || x > side || y > side {
                        assert_eq!(*pixel, empty);
                    }
                }
                let art = Rgba([8, 44, 99, 255]);
                assert_eq!(*canvas.get_pixel(side / 2, side / 2), art);
                let tab = *canvas.get_pixel(side / 2, side * 116 / 128);
                assert_eq!(tab == art, matches!(rarity, None | Some("Powerups")));
            }
        }
    }
}
