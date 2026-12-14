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
            let rank = coach::hero_rank(row, "PIPER");
            let mut targets: Vec<_> = coach::TARGETS
                .into_iter()
                .filter(|n| coach::eligible(n, &skills, rank))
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
        if talent && let Some(detail) = crate::heroes::tied_pair(row) {
            return Some(Self {
                stats,
                title: "Talent selection  ·  Equal scores".into(),
                detail,
                highlight: false,
            });
        }
        if !blocked
            && !talent
            && let Some(detail) = crate::item_coach::reward_names(row)
        {
            return Some(Self {
                stats,
                title: "Items  ·  No ranking available".into(),
                detail,
                highlight: false,
            });
        }
        let count = row
            .get("active_items")
            .and_then(|s| s.as_str())
            .map(|s| s.split('|').filter(|v| !v.is_empty()).count());
        let hero = crate::heroes::identify(row);
        let title = if talent {
            "Talent selection  ·  No verified pick"
        } else if !blocked && row.get("shop").and_then(|v| v.as_u64()) == Some(1) {
            "Sandman’s shop"
        } else if skills.contains(&"Virtuoso") {
            "Pied Piper  ·  Virtuoso"
        } else if let Some(hero) = hero {
            &hero.name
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

pub(crate) fn advice(snapshot: &Snapshot) -> Option<(String, String)> {
    let panel = Panel::from(snapshot)?;
    panel.highlight.then_some((panel.title, panel.detail))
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
        let path = font.unwrap_or_else(|| {
            let default = Path::new("/usr/share/fonts/TTF/DejaVuSans.ttf");
            if default.is_file() {
                default
            } else {
                Path::new("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")
            }
        });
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

    pub fn preview(&self, snapshot: &Snapshot, path: &Path, choices: &[String]) -> Result<()> {
        let mut panel = Panel::from(snapshot).ok_or("Preview requires a fresh snapshot")?;
        if !choices.is_empty()
            && let Snapshot::Fresh(row) = snapshot
        {
            let picks = crate::items::rank(row, choices)?;
            panel.highlight = true;
            if let Some(best) = crate::items::winner(&picks) {
                panel.title = format!("Preview  ·  {}", crate::items::name(best.id));
                panel.detail =
                    crate::items::reward_amount(best.id).unwrap_or_else(|| best.reason.into());
            } else {
                panel.title = "Preview  ·  Top choices tied".into();
                panel.detail = "No clear preference for this build".into();
            }
        }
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
    fn only_rank_verified_open_chests() {
        let mut row = serde_json::json!({
            "selection_screen":"SelectionMenu","item_menu":1,"selection_kind":"item_or_reward",
            "stock_sources":"owner_resource|owner_resource|owner_resource","rerolls":2,
        });
        let title = |v: &serde_json::Value| {
            Panel::from(&Snapshot::Fresh(v.as_object().unwrap().clone()))
                .unwrap()
                .title
        };
        for (ids, expected) in [
            (
                "Defense_To_Damage|Increase_Damage_To_Boss_And_Ignore_Resistance|Healing_Effect",
                "Pick 2  ·  Voodoo Doll",
            ),
            (
                "Gain_Shield_From_Orbs|Increase_Shield|Spawn_Consumables",
                "Pick 2  ·  Fairy Dust",
            ),
            (
                "Reduce_All_DS_Price|Damage_Per_Vitality|Dash_Crit_Chance",
                "Pick 1  ·  Dreamcatcher",
            ),
            (
                "Healing_Effect|Armor_Per_Object|Collection_To_Damage",
                "Pick 3  ·  Cryptic Prophecy",
            ),
        ] {
            row["stock_probe"] = serde_json::json!(ids);
            assert_eq!(title(&row), expected);
        }
        for (key, value) in [
            (
                "stock_sources",
                serde_json::json!("owner_resource|unknown|owner_resource"),
            ),
            (
                "stock_probe",
                serde_json::json!("Healing_Effect|?|Armor_Per_Object"),
            ),
            (
                "stock_probe",
                serde_json::json!("Healing_Effect|Healing_Effect|Armor_Per_Object"),
            ),
            ("selection_blocked", serde_json::json!(true)),
            ("shop", serde_json::json!(1)),
            ("item_menu", serde_json::json!(0)),
            ("selection_screen", serde_json::json!("SandmanMenu")),
        ] {
            let mut other = row.clone();
            other[key] = value;
            assert!(!title(&other).starts_with("Pick "), "{key}");
        }
    }

    #[test]
    fn recognized_chest_without_a_complete_ranking() {
        let row = serde_json::json!({"selection_screen":"SelectionMenu","item_menu":1,
            "selection_kind":"item_or_reward","stock_sources":"owner_resource|owner_resource|owner_resource",
            "stock_probe":"AP_For_Dream_Shards_Stack|Copy_Card|Reduce_CD_And_Buff_Ultimate"});
        let panel = Panel::from(&Snapshot::Fresh(row.as_object().unwrap().clone())).unwrap();
        assert!(!panel.highlight);
        assert_eq!(panel.detail, "Golden Egg / Joker Card / Raven Eye");
    }

    #[test]
    fn tied_talents_show_names_without_a_pick() {
        let mut row = serde_json::json!({"hero_name":"Juliet","skill_menu":1,"talent_stage":"level_up",
            "held_talents":"Skill Controller Attack Controller Burst","offer_count":2,
            "offer_1":"Skill Controller Passive More Ammo","offer_2":"Skill Controller Defense Ricochet",
            "offer_tier_1":0,"offer_tier_2":0});
        let panel = |r: &serde_json::Value| {
            Panel::from(&Snapshot::Fresh(r.as_object().unwrap().clone())).unwrap()
        };
        let tie = panel(&row);
        assert_eq!(tie.detail, "Large Chambers  /  Bullet Ballet");
        assert!(!tie.highlight);
        row["offer_2"] = serde_json::json!("Unknown");
        assert!(panel(&row).title.contains("No verified pick"));
    }

    #[test]
    fn variable_chests_and_room_rewards() {
        use serde_json::json;
        let title = |ids: &str| {
            let count = ids.split('|').count();
            let row = json!({
                "selection_screen":"SelectionMenu","item_menu":1,"selection_kind":"item_or_reward",
                "stock_sources":vec!["owner_resource";count].join("|"),"stock_probe":ids,
                "hp":90,"max_hp":100,"rerolls":2,
            });
            Panel::from(&Snapshot::Fresh(row.as_object().unwrap().clone()))
                .unwrap()
                .title
        };
        assert_eq!(
            title("Damage_Per_Vitality|Reduce_All_DS_Price"),
            "Pick 2  ·  Dreamcatcher"
        );
        assert_eq!(
            title("Damage_Per_Vitality|Dash_Crit_Chance|Healing_Effect|Reduce_All_DS_Price"),
            "Pick 4  ·  Dreamcatcher"
        );
        assert_eq!(
            title("Power_Up_Grimoire_Armor_Medium|Power_Up_Grimoire_Damage_Medium"),
            "Grimoire · Chapter on War"
        );
        assert_eq!(
            title("Power_Up_Astral_Reroll_Medium|Power_Up_Astral_Upgrade_Talents_Medium"),
            "Astral · Vision of Enlightenment"
        );
        for ids in [
            "Power_Up_Grimoire_Armor_Medium|Power_Up_Grimoire_Damage_Low",
            "Power_Up_Astral_Reroll_Medium|Power_Up_Grimoire_Damage_Medium",
            "Power_Up_Astral_Reroll_Medium|Reduce_All_DS_Price",
            "Healing_Effect|Armor_Per_Object;Reduce_All_DS_Price",
        ] {
            let heading = title(ids);
            assert!(
                ![
                    "Pick ",
                    "Grimoire · Chapter",
                    "Astral · Vision",
                    "Item targets"
                ]
                .iter()
                .any(|label| heading.starts_with(label)),
                "{heading}"
            );
        }
    }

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
