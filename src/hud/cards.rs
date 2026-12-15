use super::{GOLD, MINT, MUTED, Panel, Renderer, icons};
use image::{Rgba, RgbaImage};

pub(super) const COLUMN: u32 = 204;
const ICON: u32 = 128;
pub(super) const HEADER: u32 = 28;
const HERO_PADDING: u32 = 3;
pub(super) const HERO_HEIGHT: u32 = HEADER + 2 * HERO_PADDING;
const ROW: u32 = 20;
const PADDING: u32 = 10;
impl Panel {
    pub(super) fn chapter_height(&self) -> u32 {
        if self.chapter.is_some() { HEADER } else { 0 }
    }
    pub(super) fn info_height(&self) -> u32 {
        self.chapter_height()
            + HERO_HEIGHT
            + if self.bonuses.is_empty() {
                0
            } else {
                PADDING + ROW * self.bonuses.len() as u32
            }
    }
}

#[cfg(any(test, target_os = "linux"))]
pub(super) const CARD_HEIGHT: u32 = ICON + 118;
#[cfg(any(test, target_os = "linux"))]
pub(super) const INFO_HEIGHT: u32 = HERO_HEIGHT + PADDING + ROW * 2;
#[cfg(any(test, target_os = "linux"))]
pub(super) const MAX_SIZE: (u32, u32) = (2 * COLUMN, CARD_HEIGHT + 2 + HEADER + INFO_HEIGHT);
const RULE: Rgba<u8> = Rgba([104, 89, 68, 255]);

impl Renderer {
    pub(super) fn info(&self, img: &mut RgbaImage, panel: &Panel, width: u32) {
        if let Some(chapter) = panel.chapter {
            self.heading().centered(
                img,
                (width / 2, 21),
                19.,
                GOLD,
                &format!("Chapter {chapter}"),
            );
        }
        let mut y = panel.chapter_height();
        let hero = self.fonts.bold(self.scale);
        let baseline = y + 19 + HERO_PADDING;
        let mut right = width - 12;
        if let Some(rank) = panel.rank {
            let label = format!("Rank {rank}");
            let x = right - hero.measure(&label, 12.5).ceil() as u32;
            hero.text(img, (x, baseline), width - x, 12.5, GOLD, &label);
            right = x - 8;
        }
        hero.text(img, (12, baseline), right - 12, 12.5, MUTED, &panel.hero);
        y += HERO_HEIGHT;
        for (label, value) in &panel.bonuses {
            let x = width - 12 - self.body().measure(value, 13.).ceil() as u32;
            self.body()
                .text(img, (12, y + 19), x - 18, 12.5, MUTED, label);
            self.body()
                .text(img, (x, y + 19), width - x, 13., MINT, value);
            y += ROW;
        }
    }

    fn reason_lines<'a>(&self, text: &'a str) -> Vec<&'a str> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut rest = text.trim();
        while lines.len() < 2 && self.body().measure(rest, 13.) > 174. {
            let Some((at, _)) = rest
                .match_indices(' ')
                .take_while(|(i, _)| self.body().measure(&rest[..*i], 13.) <= 174.)
                .last()
            else {
                break;
            };
            lines.push(&rest[..at]);
            rest = rest[at..].trim_start();
        }
        lines.push(rest);
        lines
    }

    pub(super) fn cards(&mut self, panel: &Panel) -> Option<RgbaImage> {
        let (tag, title) = panel
            .title
            .split_once('·')
            .map_or(("", panel.title.as_str()), |(a, b)| (a.trim(), b.trim()));
        let single_label = match title {
            crate::heroes::ULTIMATE_CANDIDATES => Some("Ultimate candidate"),
            crate::heroes::UNLOCKED_UPGRADES => Some("Unlocked upgrade"),
            _ => None,
        };
        let mut entries = Vec::new();
        let label = if let Some(pair) = &panel.pair {
            for card in pair {
                entries.push((card.name.as_str(), card.reason.as_str()));
            }
            if single_label.is_some() {
                title
            } else if tag == "Preview" {
                "PREVIEW"
            } else {
                "EQUAL PICKS"
            }
        } else if let Some(label) = single_label {
            self.icons.get(&panel.hero, &panel.detail)?;
            entries.push((panel.detail.as_str(), ""));
            label
        } else {
            if !panel.highlight {
                return None;
            }
            self.icons.get(&panel.hero, title)?;
            entries.push((title, panel.detail.as_str()));
            if tag == panel.hero || tag.is_empty() {
                "SUGGESTED"
            } else {
                tag
            }
        };
        // Keep both sides equally prominent, even if a texture is unavailable.
        let side = entries
            .iter()
            .map(|(name, _)| {
                self.icons
                    .get(&panel.hero, name)
                    .map_or(0, |(i, _)| i.width().min(i.height()))
            })
            .min()?
            .min(self.px(ICON));
        let icon_height = if side == 0 {
            0
        } else {
            (side as f32 / self.scale).round() as u32 + 10
        };
        let top = panel.info_height();
        let name_y = top + 46 + icon_height;
        let width = COLUMN * entries.len() as u32;
        let lines: Vec<_> = entries
            .iter()
            .map(|(_, reason)| self.reason_lines(reason))
            .collect();
        let bottom = name_y + 16 + 15 * lines.iter().map(Vec::len).max()? as u32;
        let mut img = self.frame(panel, width, bottom - top);
        let label = label.to_uppercase();
        self.heading()
            .centered(&mut img, (width / 2, top + 18), 13., GOLD, &label);
        let gap = (self.heading().measure(&label, 13.) / 2.).ceil() as u32 + 12;
        for x in self.px(16)..self.px((width / 2).saturating_sub(gap)) {
            let opposite = img.width() - x - 1;
            for x in [x, opposite] {
                img.put_pixel(x, self.px(top + 14), RULE);
            }
        }
        if entries.len() == 2 {
            for y in self.px(top + 30)..self.px(bottom - 10) {
                if y.abs_diff(self.px(name_y - 5)) > self.px(14) {
                    img.put_pixel(self.px(COLUMN), y, Rgba([48, 60, 78, 255]));
                }
            }
            self.body()
                .centered(&mut img, (COLUMN, name_y), 19., GOLD, "↔");
        }
        for (i, (name, _)) in entries.into_iter().enumerate() {
            let center = COLUMN * i as u32 + COLUMN / 2;
            if side > 0 {
                let x = self.px(center) - side / 2;
                let y = self.px(top + 29);
                let (icon, round) = self.icons.get(&panel.hero, name)?;
                let mut matches = panel
                    .rarities
                    .iter()
                    .filter(|(label, _)| *label == icons::icon_name(name));
                let rarity = matches
                    .next()
                    .filter(|_| matches.next().is_none())
                    .map(|r| r.1);
                if round {
                    use image::imageops::{FilterType, overlay, resize};
                    overlay(
                        &mut img,
                        &resize(icon, side, side, FilterType::Lanczos3),
                        x.into(),
                        y.into(),
                    );
                } else {
                    icons::paint(&mut img, icon, (x, y), side, rarity, &self.fonts);
                }
            }
            self.heading()
                .centered(&mut img, (center, name_y), 20., [244, 234, 195], name);
            for (j, line) in lines[i].iter().enumerate() {
                self.body().centered(
                    &mut img,
                    (center, name_y + 19 + j as u32 * 15),
                    13.,
                    MUTED,
                    line,
                );
            }
        }
        Some(img)
    }
}
