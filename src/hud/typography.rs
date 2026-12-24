use super::{Color, Result};
use fontdue::Font;
use image::RgbaImage;
use std::path::Path;

pub(super) struct Fonts {
    heading: Font,
    body: Option<Font>,
    fallback: Font,
}

pub(super) struct Face<'a> {
    primary: &'a Font,
    fallback: &'a Font,
    scale: f32,
}

fn read(path: &Path) -> Result<Font> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Cannot read font {}: {e}", path.display()))?;
    Ok(Font::from_bytes(bytes, Default::default())?)
}

impl Fonts {
    #[cfg(feature = "desktop")]
    pub fn preview() -> Result<Self> {
        Self::load(None).or_else(|_| {
            let heading = Self::heading_font()?;
            Ok(Self {
                fallback: heading.clone(),
                heading,
                body: None,
            })
        })
    }

    fn heading_font() -> Result<Font> {
        Ok(Font::from_bytes(
            include_bytes!("../../data/germania-one/GermaniaOne-Regular.ttf") as &[u8],
            Default::default(),
        )?)
    }
    pub fn load(explicit: Option<&Path>) -> Result<Self> {
        let heading = Self::heading_font()?;
        #[cfg(windows)]
        let system = std::env::var_os("WINDIR").and_then(|root| {
            let fonts = Path::new(&root).join("Fonts");
            ["DejaVuSans.ttf", "segoeui.ttf"]
                .map(|name| fonts.join(name))
                .into_iter()
                .find(|p| p.is_file())
        });
        #[cfg(not(windows))]
        let system = [
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
        .into_iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file());
        let optional = std::env::var_os("RW_BUDDY_FONT");
        let mut body = if let Some(path) = explicit {
            Some(read(path)?)
        } else {
            optional.as_deref().and_then(|path| {
                read(Path::new(path))
                    .map_err(|e| eprintln!("Ignoring RW_BUDDY_FONT: {e}"))
                    .ok()
            })
        };
        let fallback = match system.as_deref() {
            Some(p) => read(p)?,
            None => body.take().ok_or("Install DejaVu Sans or specify --font")?,
        };
        Ok(Self {
            heading,
            body,
            fallback,
        })
    }
    pub fn body(&self, scale: f32) -> Face<'_> {
        Face {
            primary: self.body.as_ref().unwrap_or(&self.fallback),
            fallback: &self.fallback,
            scale,
        }
    }
    pub fn heading(&self, scale: f32) -> Face<'_> {
        Face {
            primary: &self.heading,
            fallback: &self.fallback,
            scale,
        }
    }
}

impl Face<'_> {
    fn px(&self, n: u32) -> u32 {
        (self.scale * n as f32).round() as u32
    }
    fn font(&self, c: char) -> &Font {
        if self.primary.lookup_glyph_index(c) == 0 {
            self.fallback
        } else {
            self.primary
        }
    }
    pub(super) fn measure(&self, text: &str, size: f32) -> f32 {
        text.chars()
            .map(|c| self.font(c).metrics(c, size).advance_width)
            .sum()
    }

    // Prefer a complete clause on each line. Otherwise balance the measured widths.
    pub(super) fn split_hint<'a>(&self, text: &'a str, width: u32) -> Option<(&'a str, &'a str)> {
        if self.measure(text, 13.) <= width as f32 {
            return None;
        }
        let candidates = |separator: &'static str| {
            text.match_indices(separator)
                .map(move |(i, _)| {
                    (
                        text[..i].trim_end(),
                        text[i + separator.len()..].trim_start(),
                    )
                })
                .filter(|(a, b)| {
                    !a.is_empty() && !b.is_empty() && !a.ends_with('·') && !b.starts_with('·')
                })
        };
        let longest = |&(a, b): &(&str, &str)| self.measure(a, 13.).max(self.measure(b, 13.));
        let best = |sep| candidates(sep).min_by(|a, b| longest(a).total_cmp(&longest(b)));
        best(" · ")
            .filter(|pair| longest(pair) <= width as f32)
            .or_else(|| best(" "))
    }

    pub(super) fn centered(
        &self,
        img: &mut RgbaImage,
        center: (u32, u32),
        size: f32,
        color: Color,
        text: &str,
    ) {
        self.centered_in(img, center, 174, size, color, text);
    }

    pub(super) fn centered_in(
        &self,
        img: &mut RgbaImage,
        center: (u32, u32),
        limit: u32,
        size: f32,
        color: Color,
        text: &str,
    ) {
        let width = (self.measure(text, size).ceil() as u32).min(limit);
        self.text(
            img,
            (center.0.saturating_sub(width / 2), center.1),
            width,
            size,
            color,
            text,
        );
    }

    pub(super) fn text(
        &self,
        canvas: &mut RgbaImage,
        origin: (u32, u32),
        width: u32,
        size: f32,
        color: Color,
        text: &str,
    ) {
        let max = self.px(width) as f32;
        let desired = size * self.scale;
        let total = self.measure(text, desired);
        let size = if total > max {
            (desired * max / total).max(11.5 * self.scale)
        } else {
            desired
        };
        let mut x = self.px(origin.0) as f32;
        let end = x + max;
        let ellipsis = self.font('…').metrics('…', size).advance_width;
        let clip = total * size / desired > max + 0.1;
        for c in text.chars() {
            let cut = clip && x + self.font(c).metrics(c, size).advance_width + ellipsis > end;
            let c = if cut { '…' } else { c };
            let (m, alpha) = self.font(c).rasterize(c, size);
            let top = self.px(origin.1) as i32 - m.height as i32 - m.ymin;
            for (i, &a) in alpha.iter().enumerate() {
                if a == 0 {
                    continue;
                }
                let xx = x.round() as i32 + m.xmin + (i % m.width) as i32;
                let yy = top + (i / m.width) as i32;
                if let Some(p) = canvas.get_pixel_mut_checked(xx as u32, yy as u32) {
                    let [r, g, b] = color;
                    image::Pixel::blend(p, &image::Rgba([r, g, b, a]));
                }
            }
            if cut {
                break;
            }
            x += m.advance_width;
        }
    }
}
