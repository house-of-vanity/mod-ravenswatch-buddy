use super::{GOLD, Panel, Renderer, Row, WHITE};
use crate::{combat, heroes};
use image::{Rgba, RgbaImage, imageops};

pub(super) const ROW: u32 = 35;
const HEADER: u32 = 30;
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
    total: u64,
    sources: Vec<Source>,
}

impl Breakdown {
    pub(super) fn read(row: &Row) -> Option<Self> {
        Self::build(row, false, false)
    }

    fn build(row: &Row, final_screen: bool, checkpoint_verified: bool) -> Option<Self> {
        let totals = combat::damage_totals(row);
        let saved = totals
            .saved
            .filter(|_| checkpoint_verified || totals.verified.is_some());
        let sum = if saved.is_some() {
            totals.combined
        } else {
            totals.observed
        };
        if !sum.is_finite() || (!final_screen && sum < 1.) {
            return None;
        }
        let total = totals.verified.unwrap_or(sum) as u64;
        let mut sources = Vec::new();
        for (kind, session) in combat::KINDS
            .into_iter()
            .zip(totals.amounts)
            .chain([("unclassified", 0.)])
        {
            let read = |r: &Row, key: &str| r.get(key).and_then(|v| v.as_f64()).unwrap_or_default();
            let mut amount = session + saved.map_or(0., |s| read(s, kind));
            if final_screen && kind == "other" {
                amount += saved.map_or(0., |s| read(s, "unclassified"));
            }
            if !amount.is_finite()
                || (final_screen && kind == "unclassified")
                || (!final_screen && amount < 1.)
            {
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
                    .or_else(|| row.get("display_ultimate")?.as_str())
                    .or_else(|| {
                        (amount == 0. && matches!(row.get("level")?.as_u64()?, 1..=4))
                            .then_some("@Locked")
                    })
                    .unwrap_or("")
                    .to_owned()
            } else {
                format!("@{name}")
            };
            sources.push(Source {
                label: name,
                icon,
                amount: amount as u64,
                tenths: if sum > 0. {
                    (1000. * amount / sum).min(1000.) as u32
                } else {
                    0
                },
            });
        }
        sources.sort_by_key(|s| std::cmp::Reverse(s.amount));
        if !final_screen {
            sources.truncate(3);
        }
        (!sources.is_empty()).then_some(Self { total, sources })
    }

    fn visible(&self, panel: &Panel) -> &[Source] {
        if panel.banner || panel.title.is_empty() {
            &self.sources
        } else {
            &self.sources[..1]
        }
    }

    pub(super) fn height(&self, panel: &Panel) -> u32 {
        HEADER + ROW * self.visible(panel).len() as u32 + 9
    }
}

// Only the HUD retains the enriched gameplay row. Recordings keep the terminal marker separate.
#[cfg(any(target_os = "linux", windows, test))]
#[derive(Default)]
pub(super) struct EndScreen {
    last: Option<Row>,
    menu_since: Option<std::time::Instant>,
    light_feet: Option<(u64, u64)>,
}

#[cfg(any(target_os = "linux", windows, test))]
impl EndScreen {
    // A discarded form can report neutral stats while Light Feet remains active.
    // Carry only the confirmed modifier, never transient bonuses or raw telemetry.
    fn keep_light_feet(&mut self, row: &Row, panel: &mut Panel) {
        let session = row
            .get("combat_run")
            .and_then(|v| v.as_u64())
            .zip(row.get("chapter").and_then(|v| v.as_u64()));
        if panel.hero != "Sun Wukong"
            || session.is_none()
            || crate::coach::party(row)
            || !crate::modifiers::Modifiers::read(row).light_feet
        {
            self.light_feet = None;
            return;
        }
        let dash = row.get("cooldown_reduction_dash").and_then(|v| v.as_f64());
        if !row.contains_key("transformed_hero") && !row.contains_key("wukong_form") {
            self.light_feet = session.filter(|_| dash == Some(0.2));
        } else if self.light_feet == session
            && matches!(dash, None | Some(1.0))
            && panel.bonuses.len() < 2
        {
            panel.bonuses.push(("Dash cooldown".into(), "-80%".into()));
        }
    }

    pub(super) fn panel(&mut self, snapshot: crate::Snapshot) -> Option<Panel> {
        let mut panel = Panel::from(&snapshot)?;
        let crate::Snapshot::Fresh(row) = snapshot else {
            return None;
        };
        if !panel.banner {
            if self.menu_since.take().is_some() {
                self.last = None;
            }
            self.keep_light_feet(&row, &mut panel);
            if row.contains_key("combat_run") {
                self.last = Some(row);
            }
        } else if let Some(run) = row.get("final_run") {
            if self.menu_since.take().is_some_and(|at| {
                at.elapsed() >= combat::RESULT_GRACE
                    || self.last.as_ref().and_then(|r| r.get("combat_run")) != Some(run)
            }) {
                self.last = None;
            }
            let mut last = self
                .last
                .as_ref()
                .filter(|r| r.get("combat_run") == Some(run))
                .cloned()
                .unwrap_or_default();
            panel.hero = heroes::identify(&last)
                .map(|h| h.name.clone())
                .unwrap_or_default();
            // The killing blow can arrive after the last engine sample.
            let prior = combat::damage_totals(&last);
            let verified = prior.verified.is_some() && prior.saved.is_some();
            let previous = prior.amounts;
            for (kind, before) in combat::KINDS.into_iter().zip(previous) {
                let key = format!("enemy_damage_{kind}");
                if let Some(amount) = row.get(&format!("final_damage_{kind}")) {
                    if amount.as_f64() != Some(before) {
                        last.remove("damage");
                    }
                    last.insert(key, amount.clone());
                }
            }
            combat::confirm_result(&mut last, &row);
            panel.damage = Breakdown::build(&last, true, verified);
        } else if self
            .last
            .as_ref()
            .is_some_and(|last| combat::provisional_menu(last, &row))
        {
            // Render the menu normally. Only a matching late result can reuse the hero.
            self.menu_since.get_or_insert_with(std::time::Instant::now);
        } else {
            *self = Self::default();
        }
        Some(panel)
    }
}

fn count(value: u64) -> String {
    match value {
        0..1000 => value.to_string(),
        1000..1_000_000 => format!("{},{:03}", value / 1000, value % 1000),
        _ => format!("{:.2}M", value as f64 / 1e6),
    }
}

pub(crate) fn tint_symbol(icon: &mut RgbaImage, key: &str) {
    if !matches!(key, "@Dash" | "@Other" | "@Locked") {
        return;
    }
    // Dash is black on white. The other symbols have alpha masks.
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
            .text(img, (left, y + 20), 122, 15., GOLD, "Damage");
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
                let inset = if s.icon == "@Locked" { side / 7 } else { 0 };
                let extent = side - 2 * inset;
                let mut icon =
                    imageops::resize(art, extent, extent, imageops::FilterType::Triangle);
                tint_symbol(&mut icon, &s.icon);
                imageops::overlay(img, &icon, (ix + inset).into(), (iy + inset).into());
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
                &format!("{}%", s.tenths / 10),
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
    fn discarded_form_keeps_only_the_confirmed_light_feet_modifier() {
        let mut hud = EndScreen::default();
        let mut row = json!({"combat_run":1,"chapter":1,"hero_name":"Sun Wukong",
            "game_session_size":1,"hero_count":1,"level":9,"run_modifiers":"DashLowCooldown|NoBossTimer",
            "cooldown_reduction_dash":0.2,"crit_chance_secondary":0.4});
        let mut stats = |v: &serde_json::Value| {
            hud.panel(Snapshot::Fresh(v.as_object().unwrap().clone()))
                .unwrap()
                .bonuses
        };
        assert_eq!(stats(&row).len(), 2);
        row["transformed_hero"] = json!("Kintaro");
        row["crit_chance_secondary"] = json!(0);
        row["cooldown_reduction_dash"] = json!(1);
        assert_eq!(stats(&row), [("Dash cooldown".into(), "-80%".into())]);
        row["cooldown_reduction_dash"] = json!(0.15);
        assert_eq!(stats(&row)[0].1, "-85%");
        row["cooldown_reduction_dash"] = json!(1);
        row["chapter"] = json!(2);
        assert!(stats(&row).is_empty());
        row["chapter"] = json!(1);
        row["run_modifiers"] = json!("NoBossTimer");
        assert!(stats(&row).is_empty());
    }

    #[test]
    fn solo_projectiles_keep_icons_without_restoring_a_stale_build() {
        let mut player = heroes::Player::default();
        let mut hud = EndScreen::default();
        let mut sample = |delta: serde_json::Value| {
            let mut row = json!({"hero_count":1,"game_session_size":1,"chapter":1,
                "level":8,"combat_run":4,"enemy_damage_power":100,"enemy_damage_ultimate":70})
            .as_object()
            .unwrap()
            .clone();
            row.extend(delta.as_object().unwrap().clone());
            player.observe(&mut row);
            if !row.contains_key("hp") {
                assert!(!row.contains_key("held_talents") && !row.contains_key("shards"));
            }
            let panel = hud.panel(Snapshot::Fresh(row)).unwrap();
            assert_eq!(panel.hero, "Pied Piper");
            assert_eq!(panel.rank, Some(9));
            let sources = panel.damage.unwrap().sources;
            assert_eq!(sources[0].icon, "@Power");
            sources[1].icon.clone()
        };
        sample(json!({"hero_name":"Pied Piper","hero_rank":9,"hp":70,
            "held_talents":"Skill Controller Ultimate Power 1",
            "choice_1_serial":5,"choice_1_event":"gameplay:RESET_SKILLS"}));
        for template in ["Hero_Piper_Projectile", "Hero_Piper_Ghost_Note_Projectile"] {
            assert_eq!(
                sample(
                    json!({"hero_template":template,"held_talents":"","shards":0,
                "choice_1_serial":5,"choice_1_event":"gameplay:RESET_SKILLS"})
                ),
                "Unchained Melody"
            );
        }
        assert_eq!(sample(json!({})), "Unchained Melody");
        assert_eq!(
            sample(json!({"choice_1_serial":6,"choice_1_event":"gameplay:RESET_SKILLS"})),
            ""
        );
        assert_eq!(
            sample(
                json!({"choice_1_serial":7,"choice_1_event":"skill_selected",
            "choice_1_skill_name":"Skill Controller Ultimate Power 2"})
            ),
            "Plague of Rats"
        );
    }

    #[test]
    fn coop_defeat_after_loading_keeps_local_ability_art() {
        let fresh = |v: serde_json::Value| Snapshot::Fresh(v.as_object().unwrap().clone());
        let mut results = EndScreen::default();
        results.panel(fresh(
            json!({"combat_run":2,"chapter":0,"hero_name":"Pied Piper",
            "level":3,"local_confirmed":true,"party_run":true,"roster_status":"uncertain","hero_count":1,
            "enemy_damage_attack":11000}),
        ));
        assert!(results.panel(Snapshot::Inactive).is_none());
        let marker = json!({"buddy_status":"defeat","final_run":2,
            "final_damage_attack":14272,"final_party_1_dealt_attack":7432});
        let icons = crate::hud::icons::catalog();
        for _ in 0..2 {
            let panel = results.panel(fresh(marker.clone())).unwrap();
            assert_eq!(panel.hero, "Pied Piper");
            let damage = panel.damage.unwrap();
            assert_eq!(damage.total, 14272);
            let ultimate = damage
                .sources
                .iter()
                .find(|s| s.label == "Ultimate")
                .unwrap();
            assert_eq!(ultimate.icon, "@Locked");
            assert!(icons.contains_key(&ultimate.icon));
            for name in ["Attack", "Power", "Special", "Defense", "Trait"] {
                let source = damage.sources.iter().find(|s| s.label == name).unwrap();
                assert!(icons.contains_key(&format!("{}/{}", panel.hero, source.icon)));
            }
        }
    }

    #[test]
    fn epilogue_menu_before_scores_keeps_hero_and_verified_damage() {
        let fresh = |v: serde_json::Value| Snapshot::Fresh(v.as_object().unwrap().clone());
        let mut hud = EndScreen::default();
        hud.panel(fresh(
            json!({"combat_run":3,"chapter":3,"hero_name":"The Snow Queen",
            "held_talents":"Skill Controller Ultimate Power 2","grant_history":"resumed",
            "checkpoint_damage":{"total":485725.125,"power":485725.125},
            "enemy_damage_attack":164924.0,"damage":1226758542}),
        ));
        assert!(
            hud.panel(fresh(json!({"buddy_status":"ready"})))
                .unwrap()
                .damage
                .is_none()
        );
        let p = hud
            .panel(fresh(json!({"buddy_status":"victory","final_run":3,
            "final_damage_attack":164924.0})))
            .unwrap();
        assert_eq!(p.hero, "The Snow Queen");
        let d = p.damage.unwrap();
        assert_eq!(d.total, 650648);
        assert_eq!(d.sources.len(), 8);
        assert!(d.sources.iter().all(|s| !s.icon.is_empty()));
        hud.panel(fresh(json!({"buddy_status":"ready"})));
        let other = hud
            .panel(fresh(json!({"buddy_status":"victory","final_run":4,
            "final_damage_attack":20})))
            .unwrap();
        assert!(other.hero.is_empty());
        assert_eq!(other.damage.unwrap().total, 20);
    }

    #[test]
    fn result_keeps_eight_sources_and_includes_last_hit_only_for_same_run() {
        let fresh = |v: serde_json::Value| Snapshot::Fresh(v.as_object().unwrap().clone());
        let mut hud = EndScreen::default();
        hud.panel(fresh(
            json!({"combat_run":2,"chapter":2,"grant_history":"resumed",
            "checkpoint_damage":{"total":900,"power":900},"enemy_damage_attack":100,"damage":1000}),
        ));
        for status in ["victory", "defeat"] {
            let p = hud
                .panel(fresh(
                    json!({"buddy_status":status,"final_run":2,"final_damage_attack":300}),
                ))
                .unwrap();
            let d = p.damage.as_ref().unwrap();
            assert_eq!(d.total, 1200);
            assert_eq!(d.visible(&p).len(), 8);
            assert_eq!(d.sources[0].tenths, 750);
            assert_eq!(d.sources[7].tenths, 0);
            for width in [1280, 1920, 3840] {
                let font = std::path::Path::new("data/germania-one/GermaniaOne-Regular.ttf");
                let mut renderer = Renderer::new(width, Some(font)).unwrap();
                let img = renderer.draw(&p);
                assert!(img.height() <= renderer.px(super::super::cards::MAX_SIZE.1));
                assert_eq!(img.height(), renderer.px(p.info_height()));
            }
        }
        let other = hud
            .panel(fresh(
                json!({"buddy_status":"defeat","final_run":3,"final_damage_power":10}),
            ))
            .unwrap();
        assert_eq!(other.damage.unwrap().total, 10);
        assert!(
            hud.panel(fresh(json!({"buddy_status":"ready"})))
                .unwrap()
                .damage
                .is_none()
        );
        assert!(hud.last.is_none());
    }

    #[test]
    fn matching_score_restores_checkpoint_when_actor_damage_is_stale() {
        let fresh = |v: serde_json::Value| Snapshot::Fresh(v.as_object().unwrap().clone());
        let mut hud = EndScreen::default();
        hud.panel(fresh(json!({"combat_run":2,"chapter":2,"grant_history":"resumed",
            "checkpoint_damage":{"total":37550.17,"power":37550.17},"enemy_damage_attack":404171.31})));
        for (total, players, expected) in [
            (441722, 1, 441722),
            (441722, 2, 404171),
            (440000, 1, 404171),
        ] {
            let p = hud
                .panel(fresh(json!({"buddy_status":"victory","final_run":2,
                "chapter_report_damage_dealt":total,"reported_players":players,
                "final_damage_attack":404171.31})))
                .unwrap();
            assert_eq!(p.damage.unwrap().total, expected);
        }
    }

    #[test]
    fn results_truncate_the_verified_engine_total_unless_a_late_hit_arrives() {
        let fresh = |v: serde_json::Value| Snapshot::Fresh(v.as_object().unwrap().clone());
        let mut hud = EndScreen::default();
        hud.panel(fresh(json!({"combat_run":2,"grant_history":"resumed",
            "checkpoint_damage":{"total":131597.984375,"power":131597.984375},
            "enemy_damage_attack":152314.2079,"damage":283_911.84_f32.to_bits()})));
        for (damage, expected) in [(152314.2079, 283911), (152315.2079, 283913)] {
            let p = hud
                .panel(fresh(json!({"buddy_status":"victory","final_run":2,
                "final_damage_attack":damage,"final_damage_dash":0})))
                .unwrap();
            assert_eq!(p.damage.unwrap().total, expected);
        }
    }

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
    fn damage_labels_truncate_without_rounding_up_at_the_boundary() {
        let row = json!({"enemy_damage_attack":1132.7499,"enemy_damage_power":991.95,"enemy_damage_trait":309.7});
        for final_screen in [false, true] {
            let d = Breakdown::build(row.as_object().unwrap(), final_screen, false).unwrap();
            assert_eq!(
                d.sources
                    .iter()
                    .take(3)
                    .map(|s| s.tenths / 10)
                    .collect::<Vec<_>>(),
                [46, 40, 12]
            );
        }
        let row = json!({"dealt_attack":9999,"dealt_trait":1});
        assert_eq!(
            Breakdown::read(row.as_object().unwrap()).unwrap().sources[0].tenths / 10,
            99
        );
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
        assert_eq!(partial.total, 100);
        r.remove("dealt_attack");
        assert!(Breakdown::read(&r).is_none());
    }
}
