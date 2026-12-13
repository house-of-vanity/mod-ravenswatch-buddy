use crate::{
    Result,
    coach::{self, Row},
    telemetry::Snapshot,
};
use fontdue::Font;
use image::{Rgb, RgbImage};
use std::path::Path;

#[cfg(target_os = "linux")]
mod x11;

#[derive(Debug, PartialEq)]
struct Panel {
    stats: [String; 5],
    title: String,
    detail: String,
    highlight: bool,
}

fn stat(row: &Row, key: &str) -> String {
    row.get(key)
        .and_then(|v| v.as_f64())
        .map_or_else(|| "–".into(), |x| format!("{x:.0}"))
}

impl Panel {
    fn from(snapshot: &Snapshot) -> Option<Self> {
        let Snapshot::Fresh(row) = snapshot else {
            return None;
        };
        let stats = [
            stat(row, "level"),
            format!("{}/{}", stat(row, "hp"), stat(row, "max_hp")),
            stat(row, "shards"),
            stat(row, "rerolls"),
            stat(row, "revives"),
        ];
        let screen = crate::screens::classify(row);
        let blocked = matches!(screen, crate::screens::Screen::Blocked);
        let recommendation = match screen {
            crate::screens::Screen::Hint(a) => Some(a),
            crate::screens::Screen::Blocked => None,
            crate::screens::Screen::Normal => {
                coach::recommend(row).or_else(|| crate::item_coach::recommend(row))
            }
        };
        if let Some(advice) = recommendation {
            return Some(Self {
                stats,
                title: advice.title,
                detail: advice.detail,
                highlight: true,
            });
        }
        let skills = coach::owned(row);
        let talent = !blocked
            && (row.get("skill_menu").and_then(|v| v.as_u64()) == Some(1)
                || row.get("selection_kind").and_then(|v| v.as_str()) == Some("talent"));
        if skills.contains(&"Virtuoso") && talent {
            let mut targets: Vec<_> = [
                "Sniper",
                "Spinning Solo",
                "Quintuplets",
                "Extra Measure",
                "Music of the Spheres",
                "Ghost Notes",
                "Chorus",
                "Grand Finale",
                "Perfect Harmony",
            ]
            .into_iter()
            .filter(|n| !skills.contains(n))
            .collect();
            targets.sort_by_key(|n| std::cmp::Reverse(coach::priority(n, &skills).0));
            if !targets.is_empty() {
                return Some(Self {
                    stats,
                    title: "Virtuoso  ·  Look for".into(),
                    detail: targets[..targets.len().min(3)].join("  /  "),
                    highlight: true,
                });
            }
        }
        let count = row
            .get("active_items")
            .and_then(|s| s.as_str())
            .map(|s| s.split('|').filter(|v| !v.is_empty()).count());
        let title = if talent {
            "Talent selection  ·  No verified pick"
        } else if !blocked && row.get("shop").and_then(|v| v.as_u64()) == Some(1) {
            "Sandman’s shop"
        } else if skills.contains(&"Virtuoso") {
            "Pied Piper  ·  Virtuoso"
        } else {
            "Ravenswatch Buddy"
        };
        let mut detail = format!("{} talents", stat(row, "talent_count"));
        if let Some(n) = count {
            detail.push_str(&format!("   ·   {n} distinct items"))
        }
        if let Some(armor) = row.get("armor").and_then(|v| v.as_f64()) {
            detail.push_str(&format!("   ·   {armor:.0} armor"))
        }
        Some(Self {
            stats,
            title: title.into(),
            detail,
            highlight: false,
        })
    }
}

pub struct Renderer {
    font: Font,
    scale: f32,
}

type Color = [u8; 3];
const WHITE: Color = [246, 245, 239];
const MUTED: Color = [183, 193, 206];
const GOLD: Color = [255, 207, 122];
const MINT: Color = [116, 230, 193];

impl Renderer {
    pub fn new(width: u16, font: Option<&Path>) -> Result<Self> {
        let path = font.unwrap_or_else(|| Path::new("/usr/share/fonts/TTF/DejaVuSans.ttf"));
        let bytes =
            std::fs::read(path).map_err(|e| format!("Cannot read font {}: {e}", path.display()))?;
        Ok(Self {
            font: Font::from_bytes(bytes, Default::default())?,
            scale: (width as f32 / 1920.).clamp(0.85, 2.5),
        })
    }

    fn px(&self, n: u32) -> u32 {
        (n as f32 * self.scale).round() as u32
    }

    fn text(
        &self,
        canvas: &mut RgbImage,
        origin: (u32, u32),
        width: u32,
        size: f32,
        color: Color,
        text: &str,
    ) {
        let max = self.px(width) as f32;
        let mut size = size * self.scale;
        let total: f32 = text
            .chars()
            .map(|c| self.font.metrics(c, size).advance_width)
            .sum();
        if total > max {
            size *= max / total;
        }
        let mut x = self.px(origin.0) as f32;
        for c in text.chars() {
            let (m, alpha) = self.font.rasterize(c, size);
            let top = self.px(origin.1) as i32 - m.height as i32 - m.ymin;
            for (i, &a) in alpha.iter().enumerate() {
                if a == 0 {
                    continue;
                }
                let xx = x.round() as i32 + m.xmin + (i % m.width) as i32;
                let yy = top + (i / m.width) as i32;
                if let Some(p) = canvas.get_pixel_mut_checked(xx as u32, yy as u32) {
                    for (dst, src) in p.0.iter_mut().zip(color) {
                        *dst = ((u16::from(*dst) * u16::from(255 - a)
                            + u16::from(src) * u16::from(a))
                            / 255) as u8;
                    }
                }
            }
            x += m.advance_width;
        }
    }

    fn draw(&self, panel: &Panel) -> RgbImage {
        let accent = if panel.highlight { GOLD } else { MINT };
        let mut img = RgbImage::from_fn(self.px(436), self.px(120), |x, y| {
            Rgb(if x < self.px(4) {
                accent
            } else if y < self.px(53) {
                [26, 33, 45]
            } else {
                [15, 20, 30]
            })
        });
        let columns = [
            ("LEVEL", 18, 46),
            ("HEALTH", 76, 92),
            ("SHARDS", 181, 70),
            ("REROLLS", 264, 68),
            ("FEATHERS", 346, 78),
        ];
        for ((key, x, w), value) in columns.into_iter().zip(&panel.stats) {
            self.text(&mut img, (x, 18), w, 11., MUTED, key);
            self.text(
                &mut img,
                (x, 42),
                w,
                19.,
                if key == "HEALTH" { MINT } else { WHITE },
                value,
            );
        }
        self.text(&mut img, (18, 81), 402, 21., accent, &panel.title);
        self.text(&mut img, (18, 106), 402, 15., WHITE, &panel.detail);
        img
    }

    pub fn preview(&self, snapshot: &Snapshot, path: &Path) -> Result<()> {
        let panel = Panel::from(snapshot).ok_or("Preview requires a fresh snapshot")?;
        let mut out = std::fs::File::create_new(path)?;
        self.draw(&panel)
            .write_to(&mut out, image::ImageFormat::Png)?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use x11::run;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hide_inactive_and_stale() {
        for s in [
            Snapshot::Stale,
            Snapshot::Inactive,
            Snapshot::Missing,
            Snapshot::Invalid,
            Snapshot::Future,
        ] {
            assert!(Panel::from(&s).is_none());
        }
    }
}
