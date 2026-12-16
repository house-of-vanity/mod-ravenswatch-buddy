use super::{GOLD, Panel, Renderer, Row, WHITE};
use crate::{combat, heroes};
use image::{Rgba, RgbaImage, imageops};

pub(super) const ROW: u32 = 35;
const HEADER: u32 = 30;
#[cfg(any(test, target_os = "linux"))]
pub(super) const MAX_HEIGHT: u32 = HEADER + ROW * 3 + 9;

#[derive(Debug, PartialEq)]
struct Source {
    label: &'static str,
    icon: String,
    amount: u64,
    tenths: u32,
}

#[derive(Debug, PartialEq)]
pub(super) struct Breakdown {
    label: &'static str,
    total: u64,
    sources: Vec<Source>,
}

impl Breakdown {
    pub(super) fn read(row: &Row) -> Option<Self> {
        let totals = combat::damage_totals(row);
        let resumed = row.get("grant_history").and_then(|v| v.as_str()) == Some("resumed");
        let saved = totals.saved.filter(|_| totals.verified.is_some());
        let sum = if saved.is_some() {
            totals.combined
        } else {
            totals.observed
        };
        if !sum.is_finite() || sum < 1. {
            return None;
        }
        let label = if resumed && saved.is_none() {
            "Since resume"
        } else {
            "Run damage"
        };
        let total = totals.verified.unwrap_or(sum) as u64;
        let mut sources = Vec::new();
        for (kind, session) in combat::KINDS
            .into_iter()
            .zip(totals.amounts)
            .chain([("unclassified", 0.)])
        {
            let read = |r: &Row, key: &str| r.get(key).and_then(|v| v.as_f64()).unwrap_or_default();
            let amount = session + saved.map_or(0., |s| read(s, kind));
            if !amount.is_finite() || amount < 1. {
                continue;
            }
            let name = match kind {
                "attack" => "Attack",
                "power" => "Power",
                "defense" => "Defense",
                "special" => "Special",
                "ultimate" => "Ultimate",
                "trait" => "Trait",
                "dash" => "Dash",
                "unclassified" => "Unknown",
                _ => "Other",
            };
            let icon = if kind == "ultimate" {
                heroes::identify(row)
                    .and_then(|h| h.held_ultimate(row))
                    .unwrap_or("")
                    .to_owned()
            } else {
                format!("@{name}")
            };
            sources.push(Source {
                label: name,
                icon,
                amount: amount as u64,
                tenths: (1000. * amount / sum).round().min(1000.) as u32,
            });
        }
        sources.sort_by_key(|s| std::cmp::Reverse(s.amount));
        sources.truncate(3);
        (!sources.is_empty()).then_some(Self {
            label,
            total,
            sources,
        })
    }

    fn visible(&self, panel: &Panel) -> &[Source] {
        if panel.title.is_empty() {
            &self.sources
        } else {
            &self.sources[..1]
        }
    }

    pub(super) fn height(&self, panel: &Panel) -> u32 {
        HEADER + ROW * self.visible(panel).len() as u32 + 9
    }
}

fn count(value: u64) -> String {
    match value {
        0..1000 => value.to_string(),
        1000..1_000_000 => format!("{},{:03}", value / 1000, value % 1000),
        _ => format!("{:.2}M", value as f64 / 1e6),
    }
}

fn tint_symbol(icon: &mut RgbaImage, key: &str) {
    if !matches!(key, "@Dash" | "@Other") {
        return;
    }
    // Dash is black on white. The results sword already has an alpha mask.
    let [r, g, b] = GOLD;
    for pixel in icon.pixels_mut() {
        let mask = if key == "@Dash" {
            255 - pixel[0]
        } else {
            pixel[3]
        };
        *pixel = Rgba([r, g, b, mask]);
    }
}

impl Renderer {
    pub(super) fn draw_damage(
        &mut self,
        img: &mut RgbaImage,
        panel: &Panel,
        d: &Breakdown,
        width: u32,
    ) {
        let left = super::cards::INSET;
        let right = width - left;
        let mut y = panel.base_height();
        self.divider(img, y);
        let align = |img: &mut RgbaImage,
                     face: super::typography::Face<'_>,
                     end: u32,
                     baseline: u32,
                     size: f32,
                     color,
                     text: &str| {
            let w = (face.measure(text, size).ceil() as u32).min(63);
            face.text(img, (end - w, baseline), w, size, color, text);
        };
        self.heading()
            .text(img, (left, y + 20), 122, 15., GOLD, d.label);
        align(
            img,
            self.heading(),
            right,
            y + 20,
            15.,
            WHITE,
            &count(d.total),
        );
        y += HEADER;
        for s in d.visible(panel) {
            let side = self.px(26);
            let (ix, iy) = (self.px(left), self.px(y + 4));
            for dy in 0..side + 2 {
                for dx in 0..side + 2 {
                    img.put_pixel(
                        ix + dx - 1,
                        iy + dy - 1,
                        if dx == 0 || dy == 0 || dx == side + 1 || dy == side + 1 {
                            Rgba([189, 152, 91, 255])
                        } else {
                            Rgba([36, 30, 24, 255])
                        },
                    );
                }
            }
            if let Some((art, _)) = self.icons.get(&panel.hero, &s.icon) {
                let mut icon = imageops::resize(art, side, side, imageops::FilterType::Triangle);
                tint_symbol(&mut icon, &s.icon);
                imageops::overlay(img, &icon, ix.into(), iy.into());
            } else {
                self.heading()
                    .centered(img, (left + 13, y + 23), 17., GOLD, &s.label[..1]);
            }
            let start = left + 34;
            self.heading()
                .text(img, (start, y + 17), 54, 14., WHITE, s.label);
            align(
                img,
                self.heading(),
                right - 46,
                y + 17,
                14.,
                WHITE,
                &count(s.amount),
            );
            align(
                img,
                self.heading(),
                right,
                y + 17,
                14.,
                GOLD,
                &format!("{}.{:01}%", s.tenths / 10, s.tenths % 10),
            );
            let x0 = self.px(start);
            let end = self.px(right);
            let fill = (end - x0) * s.tenths / 1000;
            for x in x0..end {
                let c = if x - x0 < fill {
                    [230, 188, 112, 255]
                } else {
                    [98, 84, 65, 255]
                };
                for py in self.px(y + 24)..self.px(y + 27) {
                    img.put_pixel(x, py, Rgba(c));
                }
            }
            y += ROW;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Snapshot;
    use serde_json::json;

    #[test]
    fn symbols_use_distinct_masks_and_leave_ability_art_untouched() {
        let mut icon = RgbaImage::from_pixel(1, 1, Rgba([255, 255, 255, 137]));
        tint_symbol(&mut icon, "@Power");
        assert_eq!(icon[(0, 0)].0, [255, 255, 255, 137]);
        tint_symbol(&mut icon, "@Other");
        assert_eq!(&icon[(0, 0)].0[..3], &GOLD);
        assert_eq!(icon[(0, 0)][3], 137);
        icon[(0, 0)] = Rgba([255, 255, 255, 255]);
        tint_symbol(&mut icon, "@Dash");
        assert_eq!(icon[(0, 0)][3], 0);
        icon[(0, 0)] = Rgba([0, 0, 0, 255]);
        tint_symbol(&mut icon, "@Dash");
        assert_eq!(icon[(0, 0)][3], 255);
    }

    #[test]
    fn shares_include_lower_sources_and_shrink_with_choices() {
        let row = json!({"hero_name":"Merlin","chapter":1,"dealt_attack":15440,"dealt_special":7720,
            "dealt_power":23160,"dealt_other":1930});
        let mut panel = Panel::from(&Snapshot::Fresh(row.as_object().unwrap().clone())).unwrap();
        let d = panel.damage.as_ref().unwrap();
        assert_eq!(d.total, 48250);
        assert_eq!(
            d.visible(&panel)
                .iter()
                .map(|s| (s.label, s.tenths))
                .collect::<Vec<_>>(),
            [("Power", 480), ("Attack", 320), ("Special", 160)]
        );
        let full = panel.info_height();
        panel.title = "Suggested".into();
        assert_eq!(d.visible(&panel).len(), 1);
        assert_eq!(panel.info_height() + 2 * ROW, full);
    }

    #[test]
    fn scenery_is_excluded_from_both_amounts_and_shares() {
        let row = json!({"grant_history":"resumed","checkpoint_damage":{"total":1000,"attack":1000},
            "dealt_attack":1360,"enemy_damage_attack":1000,"dealt_dash":1,"scenery_damage":361,
            "dealt_power":2000,"enemy_damage_power":2000,"damage":4000f32.to_bits()});
        let d = Breakdown::read(row.as_object().unwrap()).unwrap();
        assert_eq!(d.total, 4000);
        assert_eq!(d.sources.len(), 2);
        assert!(
            d.sources
                .iter()
                .all(|s| s.amount == 2000 && s.tenths == 500)
        );
    }

    #[test]
    fn only_restore_verified_totals() {
        let mut r = json!({"grant_history":"resumed","checkpoint_damage":{"total":900,"power":900},
            "damage":1000f32.to_bits(),"dealt_attack":100})
        .as_object()
        .unwrap()
        .clone();
        let full = Breakdown::read(&r).unwrap();
        assert_eq!((full.total, full.sources[0].tenths), (1000, 900));
        r.insert("damage".into(), json!(100));
        let partial = Breakdown::read(&r).unwrap();
        assert_eq!((partial.label, partial.total), ("Since resume", 100));
        r.remove("dealt_attack");
        assert!(Breakdown::read(&r).is_none());
    }
}
