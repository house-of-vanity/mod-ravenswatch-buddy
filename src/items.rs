use crate::inventory::{Catalog, Item};
use crate::{
    Result,
    coach::{Row, owned},
};
use std::collections::HashSet;
use std::sync::LazyLock;

static CATALOG: LazyLock<Vec<Item>> = LazyLock::new(|| {
    let data: Catalog =
        serde_json::from_str(include_str!("../data/items.json")).expect("embedded item catalog");
    let mut items: Vec<_> = data.into_values().collect();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    items
});

// Base rewards by difficulty, https://ravenswatch.wiki.gg/wiki/Grimoire
fn grimoire(id: &str) -> Option<(&'static str, u8, &'static str)> {
    let (kind, tier) = id.strip_prefix("Power_Up_Grimoire_")?.rsplit_once('_')?;
    let units = match tier {
        "Low" => 2,
        "Medium" => 3,
        "High" => 4,
        _ => return None,
    };
    Some(match kind {
        "Armor" => ("Chapter on Protection", units * 8, " Armor"),
        "Vitality" => ("Chapter on Health", units * 8, " Vitality"),
        "Damage" => ("Chapter on War", units * 3, " DMG"),
        "Dream_Shard" => ("Chapter of Dreams", units * 60, " Dream Shards"),
        "Crit_Chance" => ("Chapter on Luck", units * 3, "% Crit Chance"),
        "Crit_Damage" => ("Chapter on Anatomy", units * 10, "% Crit Damage"),
        "Reroll" => ("Chapter on Astronomy", units, " Stars of Fate"),
        _ => return None,
    })
}

// https://ravenswatch.wiki.gg/wiki/Astral_Shrine
fn shrine_upgrades(id: &str) -> Option<u8> {
    match id.rsplit_once('_')?.1 {
        "Low" => Some(1),
        "Medium" => Some(2),
        "High" => Some(3),
        _ => None,
    }
}

pub fn reward_amount(id: &str) -> Option<String> {
    if let Some(card) = id.strip_prefix("Power_Up_Astral_") {
        let n = shrine_upgrades(id)?;
        return Some(match card.rsplit_once('_')?.0 {
            "Reroll" => format!("+{} Stars of Fate", n + 1),
            "Upgrade_Talents" if n == 1 => "Upgrade 1 random talent".into(),
            "Upgrade_Talents" => format!("Upgrade {n} random talents"),
            "Relearn_Talents" if n == 1 => "Relearn at same quality".into(),
            "Relearn_Talents" => format!("Relearn · {}% chance of higher quality", 25 * (n - 1)),
            _ => return None,
        });
    }
    let (_, amount, unit) = grimoire(id)?;
    Some(format!("+{amount}{unit}"))
}

pub fn reward_name(id: &str) -> Option<&'static str> {
    if let Some((title, _, _)) = grimoire(id) {
        return Some(title);
    }
    let (kind, tier) = id.rsplit_once('_')?;
    if !matches!(tier, "Low" | "Medium" | "High") {
        return None;
    }
    Some(match kind {
        "Power_Up_Astral_Reroll" => "Vision of Fate",
        "Power_Up_Astral_Relearn_Talents" => "Vision of Renewal",
        "Power_Up_Astral_Upgrade_Talents" => "Vision of Enlightenment",
        _ => return None,
    })
}

pub fn catalog_item(id: &str) -> Option<&'static Item> {
    CATALOG.iter().find(|x| x.id == id)
}

pub fn name(id: &str) -> &str {
    if let Some(title) = reward_name(id) {
        return title;
    }
    catalog_item(id)
        .and_then(|x| x.name.as_deref())
        .unwrap_or(id)
}

// Base prices only. Shop pools may contain hidden entries.
// https://ravenswatch.wiki.gg/wiki/Sandman
pub fn shop_price(id: &str) -> Option<u16> {
    if let Some(kind) = id.strip_prefix("Power_Up_Sandman_") {
        return Some(match kind {
            "Minor_Reroll" | "Minor_Heal" => 50,
            "Minor_Shield" | "Minor_Strength" => 75,
            "Medium_Duplicate_Common_Object" => 100,
            "Medium_Duplicate_Object" => 150,
            "Medium_Upgrade_2_Talent" | "Medium_Duplicate_Rare_Object" => 200,
            "Major_Upgrade_Talent_To_Legendary" | "Major_Duplicate_Epic_Object" => 250,
            _ => return None,
        });
    }
    match CATALOG.iter().find(|x| x.id == id)?.rarity.as_str() {
        "Common" => Some(100),
        "Rare" => Some(150),
        "Epic" => Some(250),
        "Legendary" | "Cursed" => Some(350),
        _ => None,
    }
}

// Limit estimates to a single observed multiplier until stacking is verified.
pub fn estimated_price(row: &Row, base: u16) -> Option<u16> {
    let factor = |key| row.get(key).and_then(|v| v.as_f64());
    let all = factor("reduce_all_dream_shard_prices")?;
    let shop = factor("reduce_sandman_dream_shard_prices")?;
    if factor("dream_shard_costs_modifier")? != 0.0 || (all != 1.0 && shop != 1.0) {
        return None;
    }
    let multiplier = all * shop;
    if !(0.0 < multiplier && multiplier <= 1.0) {
        return None;
    }
    Some((f64::from(base) * multiplier).round() as u16)
}

pub fn purchase_base(id: &str, quality: Option<&str>) -> Option<u16> {
    if !id.starts_with("SkillController") {
        return shop_price(id);
    }
    // Sandman records the resulting quality.
    match quality? {
        "Rare" => Some(70),
        "Epic" => Some(120),
        "Legendary" => Some(160),
        _ => None,
    }
}

fn resolve(label: &str) -> Option<&'static str> {
    let s = label.trim().replace('’', "'");
    CATALOG
        .iter()
        .find(|x| {
            x.id.eq_ignore_ascii_case(&s)
                || x.name
                    .as_ref()
                    .is_some_and(|n| n.replace('’', "'").eq_ignore_ascii_case(&s))
        })
        .map(|x| x.id.as_str())
}

#[derive(Debug)]
pub struct Pick {
    pub id: &'static str,
    pub reason: &'static str,
    score: u8,
}

// Collection effects from buildmaker.ravenswatch.com. Show the count after picking.
fn collection_bonus(id: &str) -> Option<&'static str> {
    Some(match id {
        "Copy_Card" => "Set 3/3 · +25% crit DMG per other card type",
        "Damage_Per_Vitality" => "Set 5/5 · +20% crit chance",
        "Reduce_Primary_CD" => "Set 3/3 · +40% Power damage",
        "Reduce_Dash_CD" => "Set 3/3 · +15% move speed",
        "Gain_Armor_From_Talents_Rarity" => "Set 4/4 · Gain 40% of armor as DMG",
        "Gain_Shield_From_Orbs" => "Set 5/5 · +30 DMG while shielded",
        "Primary_Gain_Charge" => "Set 3/3 · +15% Power DMG per enemy debuff",
        "Defensive_Gain_Charge" => "Set 3/3 · Defense gives fading +40% speed",
        "Secondary_Gain_Charge" => "Set 3/3 · Special shocks up to 3 nearby foes",
        "Dash_Deal_Damage" => "Set 4/4 · Lightning strikes at Dash start",
        "Defense_To_Damage" => "Set 5/5 · +50% Defense damage",
        "Damage_Special" => "Set 4/4 · +40% Special crit chance",
        "Dash_Crit_Chance" => "Set 5/5 · +50% crit damage",
        "Collection_To_Damage" => "Set 4/4 · Epic sets also grant DMG",
        "Reduce_Defensive_CD" => "Set 3/3 · +40 armor",
        "Damage_Power" => "Set 4/4 · +40% Power crit chance",
        "Gain_Regeneration_On_Low_Life" => "Set 4/4 · +50 DMG while regenerating",
        "Reroll_To_Dream_Shards" => "Set 5/5 · First reroll is free",
        "Spawn_Consumables" => "Set 5/5 · +10 DMG, +20 Vitality, +20 armor",
        "Armor_Per_Object" => "Set 5/5 · Rare items also grant armor",
        "Reduce_CD_And_Buff_Ultimate" => "Set 3/3 · +40% Ultimate damage",
        "Reduce_All_DS_Price" => "Set 5/5 · Free Sandman purchase each chapter",
        "Increase_Shield" => "Set 4/4 · +50% shields given and received",
        "Increase_Damage_To_Boss_And_Ignore_Resistance" => "Set 5/5 · 30% of damage bypasses armor",
        "AP_For_Dream_Shards_Stack" => "Set 4/4 · +30% Dream Shard gains",
        "Dash_Gain_Charge" => "Set 3/3 · Dash gives 10 shield for 6s",
        "Damage_Attack" => "Set 4/4 · +15% Attack speed",
        "Healing_Effect" => "Set 5/5 · +30 Vitality",
        "Gain_Passive_Heal" => "Set 4/4 · +30 DMG at full health",
        "Reduce_Secondary_CD" => "Set 3/3 · +40% Special damage",
        _ => return None,
    })
}

struct Build<'a> {
    stacks: Option<&'a serde_json::Value>,
    early: bool,
    balance: Option<i64>,
    extra_charges: bool,
    legendary_talents: Option<usize>,
    other_cards: Option<usize>,
    attack: bool,
    dash: bool,
    power: bool,
    special: bool,
    fragile: bool,
    stars: Option<u64>,
    power_reduced: bool,
    special_reduced: bool,
    defense: bool,
    crit: bool,
    talents: Option<u64>,
    upgradeable: Option<u64>,
}
impl<'a> Build<'a> {
    fn from(row: &'a Row) -> Self {
        let affinity = crate::heroes::identify(row)
            .filter(|hero| hero.name != "Pied Piper")
            .map(|hero| hero.affinities(row))
            .unwrap_or_default();
        let skills = owned(row);
        let has = |names: &[&str]| names.iter().any(|n| skills.contains(n));
        let n = |s: &str| row.get(s).and_then(|v| v.as_f64());
        let low = matches!((n("hp"),n("max_hp")),(Some(h),Some(m)) if m>0. && h/m<0.4);
        let talents = row
            .get("talent_count")
            .and_then(|v| v.as_u64())
            .or_else(|| {
                row.get("held_talents")?
                    .as_str()
                    .map(|names| names.split('|').filter(|s| !s.trim().is_empty()).count() as u64)
            });
        let tiers = row
            .get("talent_tiers")
            .and_then(|v| v.as_str())
            .and_then(|raw| {
                let tiers = raw
                    .split('|')
                    .map(|pair| {
                        pair.rsplit_once('=')?
                            .1
                            .trim()
                            .parse::<u8>()
                            .ok()
                            .filter(|n| *n <= 4)
                    })
                    .collect::<Option<Vec<_>>>()?;
                (Some(tiers.len() as u64) == talents).then_some(tiers)
            });
        Self {
            stacks: row
                .get("item_stacks")
                .filter(|_| row.get("melody_seen").is_none()),
            talents,
            upgradeable: tiers
                .as_ref()
                .map(|ts| ts.iter().filter(|&&t| t < 3).count() as u64),
            legendary_talents: tiers
                .as_ref()
                .map(|ts| ts.iter().filter(|&&t| t == 3).count()),
            early: n("chapter") == Some(0.0),
            balance: row.get("active_items").and_then(|v| v.as_str()).map(|ids| {
                ids.split('|')
                    .filter_map(catalog_item)
                    .map(|i| match i.rarity.as_str() {
                        "Legendary" => -1,
                        "Cursed" => 1,
                        _ => 0,
                    })
                    .sum()
            }),
            extra_charges: [
                "Primary_Gain_Charge",
                "Secondary_Gain_Charge",
                "All_Abilities_Gain_Charge",
            ]
            .iter()
            .any(|id| crate::coach::item(row, id)),
            other_cards: row
                .get("active_items")
                .and_then(serde_json::Value::as_str)
                .map(|_| {
                    [
                        "Damage_Attack",
                        "Damage_Power",
                        "Damage_Special",
                        "Gain_Passive_Heal",
                    ]
                    .iter()
                    .filter(|id| crate::coach::item(row, id))
                    .count()
                }),
            attack: affinity.contains("Attack") || has(&["Ghost Notes", "Chorus", "Low Notes"]),
            dash: affinity.contains("Dash") || has(&["Spinning Solo", "Music of the Spheres"]),
            power: affinity.contains("Power")
                || has(&["Virtuoso", "Quintuplets", "Extra Measure", "Spinning Solo"]),
            special: affinity.contains("Special")
                || has(&["Chorus", "Grand Finale", "Acoustic Pulses"]),
            fragile: low || n("revives").is_some_and(|v| v <= 1.),
            power_reduced: n("power_cooldown_multiplier").is_some_and(|v| v > 0. && v < 1.),
            special_reduced: n("special_cooldown_multiplier").is_some_and(|v| v > 0. && v < 1.),
            defense: affinity.contains("Defense")
                || has(&[
                    "Perfect Harmony",
                    "Extra Measure",
                    "Explosive Blast",
                    "Invasive Blast",
                ]),
            crit: affinity.contains("Crit")
                || has(&["Spinning Solo"])
                || n("crit_chance").is_some_and(|v| v > 0.25),
            stars: row.get("rerolls").and_then(|v| v.as_u64()),
        }
    }

    fn score(&self, id: &'static str) -> Option<Pick> {
        let (score, reason) = match id {
            "Extra_MO_Choice" => (
                if self.early || self.stars == Some(0) {
                    94
                } else {
                    72
                },
                "+2 Stars and an extra item choice",
            ),
            "Dash_Apply_Vulnerable" => (
                if self.dash { 91 } else { 73 },
                "Dash through enemies to apply Vulnerable",
            ),
            "Damage_Per_Cursed_Over_Legendary" => (
                match self.balance {
                    Some(n) if n < 0 || self.fragile => 19,
                    Some(2..) => 95,
                    Some(1) => 80,
                    _ => 41,
                },
                "+15 DMG per Cursed, -10 armor per Legendary",
            ),
            "Avoid_Death_Once_Per_Chapter" => (
                if self.fragile { 99 } else { 81 },
                "Prevent death once per chapter",
            ),
            "Vitality_Per_Health_Globe" => (
                if self.early { 84 } else { 53 },
                "Healing Orbs build permanent Vitality",
            ),
            "Clamp_High_Damage" => (
                if self.fragile { 97 } else { 78 },
                "Cap burst damage at half your max HP",
            ),
            "Reduce_All_Abilities_CD" => (
                if self.power || self.special || self.defense {
                    93
                } else {
                    82
                },
                "Cut Power, Special and Defense cooldowns",
            ),
            "Temp_Dmg_Per_Health_Globe" => (
                if self.fragile { 54 } else { 75 },
                "Orbs add DMG until Death’s Door",
            ),
            "Dash_Heal_For_Damage_Taken" => (
                if self.fragile || self.dash { 95 } else { 79 },
                "Dash after hits to recover half the damage",
            ),
            "All_Abilities_Gain_Charge" => (
                if self.power || self.special { 90 } else { 71 },
                "Extra Power and Special charges",
            ),
            "Kill_Low_Life_Enemies" => (
                if self.early { 82 } else { 68 },
                "Finish low-health enemies and elites",
            ),
            "Defense_Heal" => (
                if self.defense || self.fragile { 88 } else { 65 },
                "Defense heals nearby heroes in combat",
            ),
            "Curse_Increase_Power_Damage_And_Cooldown" => (
                if self.power { 83 } else { 36 },
                "Double Power damage, +50% cooldown",
            ),
            "Curse_Increase_Special_Damage_And_Cooldown" => (
                if self.special { 83 } else { 36 },
                "Double Special damage, +50% cooldown",
            ),
            "Charge_To_Damage" => (
                if self.extra_charges { 78 } else { 32 },
                "Trade extra Power/Special charges for DMG",
            ),
            "Curse_Stack_Shard_Quest" => (
                if self.early { 66 } else { 22 },
                "Divert 400 shards for +50% crit chance",
            ),
            "Curse_Lose_Life_Gain_Damage" => (
                if self.fragile { 5 } else { 38 },
                "+70 DMG, lose half max HP each minute",
            ),
            "Curse_Life_On_Hit" => (
                if self.attack { 80 } else { 20 },
                "Attack lifesteal replaces orb healing",
            ),
            "Damage_Per_Legendary_Skill" => (
                match self.legendary_talents {
                    Some(3..) => 92,
                    Some(2) => 78,
                    Some(0) => 32,
                    _ => 55,
                },
                "+10 DMG per Legendary talent",
            ),
            "Increase_Vitality_Reduce_Crit_Chance" => (
                if self.fragile { 73 } else { 57 },
                "+60 Vitality, 25% less healing",
            ),
            "Convert_Vitality_Into_AP" => (
                if self.fragile { 17 } else { 55 },
                "Vitality adds DMG but grants half the HP",
            ),
            "Destroy_Legendary_To_Damage" => (15, "Sacrifice all current and future Legendaries"),
            "Double_Shard" => (
                if self.fragile {
                    16
                } else if self.early {
                    79
                } else {
                    45
                },
                "+50% shards, lose all at Death’s Door",
            ),
            "Dash_Intangible" => (
                if self.dash && !self.fragile { 76 } else { 31 },
                "Intangible Dash, take 15% more damage",
            ),
            "Power_Up_Armor" => (if self.fragile { 95 } else { 61 }, "Increase armor"),
            "Ultimate_Gain_Charge" => (76, "Save an extra Ultimate charge"),
            "Clear_Dash_Cooldown_On_Defense" => (
                if self.dash { 96 } else { 72 },
                "Reset Dash with Power, Special or Defense",
            ),
            "Upgrade_All_Talents_Once" => (
                if self.upgradeable == Some(0) && self.talents == Some(10) {
                    0
                } else {
                    92
                },
                "Upgrade current and future talents",
            ),
            "Copy_Card" => (
                match self.other_cards? {
                    0 => 20,
                    1 => 72,
                    _ => 96,
                },
                "Copy your other card types",
            ),
            "Damage_Attack" if self.attack => (94, "Boost Attack damage for your build"),
            "Damage_Attack" => (64, "Increase Attack damage"),
            "Damage_Power" => (if self.power { 92 } else { 62 }, "Strengthen Power hits"),
            "Damage_Special" => (
                if self.special { 90 } else { 60 },
                "Strengthen Special hits",
            ),
            "Reduce_Primary_CD" => (
                if self.power_reduced {
                    69
                } else if self.power {
                    95
                } else {
                    70
                },
                "Use Power more often",
            ),
            "Primary_Gain_Charge" => (
                if self.power { 89 } else { 68 },
                "Store an extra Power charge",
            ),
            "Reduce_Secondary_CD" => (
                if self.special_reduced {
                    67
                } else if self.special {
                    90
                } else {
                    68
                },
                "Use Special more often",
            ),
            "Secondary_Gain_Charge" => (
                if self.special { 88 } else { 65 },
                "Store an extra Special charge",
            ),
            "Reduce_Dash_CD" => (if self.dash { 90 } else { 62 }, "Dash more frequently"),
            "Dash_Gain_Charge" => (if self.dash { 91 } else { 65 }, "Keep a spare Dash charge"),
            "Dash_Crit_Chance" => (
                if self.dash { 86 } else { 59 },
                "Boost critical chance after Dash",
            ),
            "Dash_Deal_Damage" => (
                if self.dash { 74 } else { 48 },
                "Deal damage while dashing through enemies",
            ),
            "Defensive_Gain_Charge" => (
                if self.fragile { 94 } else { 65 },
                "Store an extra Defense charge",
            ),
            "Reduce_Defensive_CD" => (if self.fragile { 93 } else { 61 }, "Use Defense more often"),
            "Increase_Shield" => (if self.fragile { 99 } else { 56 }, "Gain a shield when hit"),
            "Gain_Passive_Heal" => (
                if self.fragile { 98 } else { 58 },
                "Recover health over time",
            ),
            "Gain_Armor_From_Talents_Rarity" => (
                if self.fragile { 96 } else { 60 },
                "Gain armor from your talents",
            ),
            "Gain_Shield_From_Orbs" => (
                if self.fragile { 89 } else { 49 },
                "Gain shields from healing orbs",
            ),
            "Healing_Effect" => (
                if self.fragile { 88 } else { 52 },
                "Improve healing received",
            ),
            "Gain_Regeneration_On_Low_Life" => (
                if self.fragile { 87 } else { 47 },
                "Regenerate at critical health",
            ),
            "Reroll_To_Dream_Shards" => (
                if self.stars.unwrap_or(0) > 0 { 80 } else { 35 },
                "Gain shards when spending rerolls",
            ),
            "Reduce_All_DS_Price" => (70, "Lower Dream Shard prices"),
            "AP_For_Dream_Shards_Stack" => (66, "Gain damage from shard spending"),
            "Collection_To_Damage" => (77, "Gain a reroll and benefit from completed sets"),
            "Increase_Damage_To_Boss_And_Ignore_Resistance" => (68, "Increase boss damage"),
            "Spawn_Consumables" => (
                if self.fragile { 57 } else { 40 },
                "Get consumables immediately",
            ),
            "Armor_Per_Object" => (
                if self.fragile { 78 } else { 47 },
                "Gain armor for Common items",
            ),
            "Damage_Per_Vitality" => (57, "Gain damage from Vitality"),
            "Reduce_CD_And_Buff_Ultimate" => (62, "Use Ultimate more often"),
            "Defense_To_Damage" => (
                if self.defense { 79 } else { 45 },
                "Gain damage from Defense synergies",
            ),
            "Move_Speed_Reduced_Armor" => (
                if self.fragile { 18 } else { 54 },
                "Trade armor for movement speed",
            ),
            "Power_Up_Critical_Chance" => (78, "Increase critical chance"),
            "Power_Up_Critical_Damage" => {
                (if self.crit { 86 } else { 58 }, "Increase critical damage")
            }
            "Power_Up_Vitality" => (if self.fragile { 98 } else { 60 }, "Increase Vitality"),
            "Power_Up_Damage" => (76, "Increase damage"),
            "Power_Up_Sandman_Minor_Reroll" => (
                if self.stars.unwrap_or(0) > 0 { 62 } else { 92 },
                "Gain a reroll",
            ),
            _ if id.starts_with("Power_Up_Astral_Relearn_Talents_") => (
                match self.talents {
                    Some(0 | 1) => 0,
                    Some(4..) => 20,
                    _ => 54,
                },
                "Rebuild around your starting talent",
            ),
            _ if id.starts_with("Power_Up_Astral_Upgrade_Talents_") => {
                let upgrades = u64::from(shrine_upgrades(id)?);
                let available = self.upgradeable.or(self.talents);
                match available {
                    Some(0) => (0, "No upgradeable talents"),
                    Some(n) if n < upgrades => (45, "Pick talents before upgrading"),
                    _ if self.talents.is_some_and(|n| n >= 4) => (88, "Upgrade existing talents"),
                    _ => (71, "Upgrade existing talents"),
                }
            }
            _ if id.starts_with("Power_Up_Astral_Reroll_") => {
                if self.stars == Some(0) {
                    (93, "Replenish rerolls")
                } else if self.talents.is_some_and(|n| n < 4) {
                    (85, "Find core talents")
                } else {
                    (65, "Save rerolls for later choices")
                }
            }
            _ if id.starts_with("Power_Up_Grimoire_Reroll_") => {
                let (_, gain, _) = grimoire(id)?;
                let score = match self.stars {
                    Some(0) => 93,
                    Some(1) if gain >= 3 => 80,
                    Some(1) => 72,
                    _ => 65,
                };
                (score, "Replenish rerolls")
            }
            _ if id.starts_with("Power_Up_Grimoire_Armor_") => {
                (if self.fragile { 97 } else { 65 }, "Reduce incoming damage")
            }
            _ if id.starts_with("Power_Up_Grimoire_Vitality_") => {
                (if self.fragile { 96 } else { 63 }, "Increase Vitality")
            }
            _ if id.starts_with("Power_Up_Grimoire_Crit_Chance_") => {
                (78, "Increase critical chance")
            }
            _ if id.starts_with("Power_Up_Grimoire_Crit_Damage_") => {
                (if self.crit { 86 } else { 58 }, "Increase critical damage")
            }
            _ if id.starts_with("Power_Up_Grimoire_Damage_") => (76, "Increase damage"),
            _ if id.starts_with("Power_Up_Grimoire_Dream_Shard_") => {
                (61, "Gain shards for purchases")
            }
            _ => return None,
        };
        // Standard collection sizes. A melody can change the requirement.
        // https://ravenswatch.wiki.gg/wiki/Magical_Objects
        if let Some(count) = self.stacks.and_then(|s| s.get(id)).and_then(|v| v.as_u64())
            && let Some(item) = catalog_item(id)
            && matches!(
                (item.rarity.as_str(), count),
                ("Common", 4) | ("Rare", 3) | ("Epic", 2)
            )
        {
            return Some(Pick {
                id,
                score: (score + 24).min(99),
                reason: collection_bonus(id).unwrap_or(reason),
            });
        }
        Some(Pick { id, score, reason })
    }
}

pub fn single(row: &Row, id: &str) -> Option<(&'static str, &'static str)> {
    let item = catalog_item(id)?;
    if item.rarity == "Powerups" {
        return None;
    }
    let build = Build::from(row);
    let pick = build.score(&item.id)?;
    let action = if pick.score >= 50 {
        "Take"
    } else if build.stars.is_some_and(|stars| stars > 0) {
        "Consider reroll"
    } else if item.rarity == "Cursed" {
        "Skip"
    } else {
        "Take"
    };
    Some((action, pick.reason))
}

pub fn coverage() {
    let empty = Row::new();
    let base = Build::from(&empty);
    let mut row = Row::new();
    row.insert("active_items".into(), "".into());
    let known = Build::from(&row);
    for rarity in ["Common", "Rare", "Epic", "Legendary", "Cursed", "Powerups"] {
        let mut missing = vec![];
        let mut conditional = vec![];
        let mut total = 0;
        for item in CATALOG.iter().filter(|x| x.rarity == rarity) {
            total += 1;
            if known.score(&item.id).is_none() {
                missing.push(item.id.as_str());
            } else if base.score(&item.id).is_none() {
                conditional.push(name(&item.id));
            }
        }
        println!("{rarity}: {}/{total} rules", total - missing.len());
        if !conditional.is_empty() {
            println!("  Requires inventory: {}", conditional.join(", "));
        }
        if !missing.is_empty() {
            println!("  Unranked: {}", missing.join(", "));
        }
    }
}

pub fn top_choices(ranked: &[Pick]) -> &[Pick] {
    let Some(first) = ranked.first() else {
        return ranked;
    };
    &ranked[..ranked.iter().take_while(|p| p.score == first.score).count()]
}

pub fn unranked<'a>(row: &Row, ids: &'a [String]) -> Vec<&'a str> {
    let build = Build::from(row);
    ids.iter()
        .map(String::as_str)
        .filter(|id| resolve(id).and_then(|id| build.score(id)).is_none())
        .collect()
}

pub fn rank(row: &Row, choices: &[String]) -> Result<Vec<Pick>> {
    if !(2..=6).contains(&choices.len()) {
        return Err("Expected two to six choices".into());
    }
    let build = Build::from(row);
    let mut seen = HashSet::new();
    let mut picks = Vec::new();
    for label in choices {
        let id = resolve(label).ok_or_else(|| format!("Unknown item: {label}"))?;
        if !seen.insert(id) {
            return Err(format!("Duplicate item: {label}").into());
        }
        picks.push(
            build
                .score(id)
                .ok_or_else(|| format!("No rule for {}", name(id)))?,
        );
    }
    picks.sort_by_key(|p| std::cmp::Reverse(p.score));
    Ok(picks)
}

pub fn winner(picks: &[Pick]) -> Option<&Pick> {
    let best = picks.first()?;
    (picks.get(1)?.score < best.score).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn catalog_has_rules_for_every_object() {
        let row = json!({"active_items":""});
        let build = Build::from(row.as_object().unwrap());
        let objects: Vec<_> = CATALOG
            .iter()
            .filter(|item| item.rarity != "Powerups")
            .collect();
        assert_eq!(objects.len(), 58);
        for item in objects {
            assert!(build.score(&item.id).is_some(), "{}", item.id);
        }
    }

    #[test]
    fn all_collection_reasons_match_their_rarity() {
        for item in CATALOG.iter() {
            let prefix = match item.rarity.as_str() {
                "Common" => "Set 5/5 · ",
                "Rare" => "Set 4/4 · ",
                "Epic" => "Set 3/3 · ",
                _ => continue,
            };
            assert!(
                collection_bonus(&item.id).unwrap().starts_with(prefix),
                "{}",
                item.id
            );
        }
    }

    #[test]
    fn only_the_last_copy_gets_a_collection_bonus() {
        for (id, needed) in [
            ("Reduce_All_DS_Price", 5),
            ("Damage_Attack", 4),
            ("Reduce_Primary_CD", 3),
        ] {
            let score = |copies, melody| {
                let mut row = json!({"item_stacks":{(id):copies}});
                if melody {
                    row["melody_seen"] = json!(true);
                }
                Build::from(row.as_object().unwrap())
                    .score(id)
                    .unwrap()
                    .score
            };
            let base = score(needed - 2, false);
            assert!(score(needed - 1, false) > base);
            assert_eq!(score(needed, false), base);
            assert_eq!(score(needed - 1, true), base);
        }
    }

    #[test]
    fn ultimate_does_not_hide_legendary_talents_or_count_as_one() {
        let row = json!({"talent_count":4,"talent_tiers":"A=3 | B=3 | C=1 | Ultimate=4"});
        let build = Build::from(row.as_object().unwrap());
        assert_eq!(build.legendary_talents, Some(2));
        assert_eq!(build.upgradeable, Some(1));
    }

    #[test]
    fn joker_requires_inventory_and_counts_distinct_card_types() {
        let mut r = json!({});
        let cards = [
            "Copy_Card".to_owned(),
            "AP_For_Dream_Shards_Stack".to_owned(),
        ];
        let compare = |v: &serde_json::Value| rank(v.as_object().unwrap(), &cards);
        assert!(compare(&r).is_err());
        r["active_items"] = json!("Copy_Card");
        assert_eq!(compare(&r).unwrap()[0].id, "AP_For_Dream_Shards_Stack");
        r["active_items"] = json!("Damage_Power|Damage_Power");
        let one = compare(&r).unwrap()[0].score;
        r["active_items"] = json!("Damage_Power|Damage_Special");
        assert!(compare(&r).unwrap()[0].score > one);
    }

    #[test]
    fn price_estimates_require_known_modifiers() {
        let mut r = json!({"reduce_all_dream_shard_prices":0.729,
            "reduce_sandman_dream_shard_prices":1,"dream_shard_costs_modifier":0});
        for (base, actual) in [
            (50, 36),
            (70, 51),
            (100, 73),
            (120, 87),
            (150, 109),
            (160, 117),
            (250, 182),
        ] {
            assert_eq!(estimated_price(r.as_object().unwrap(), base), Some(actual));
        }
        r["reduce_sandman_dream_shard_prices"] = json!(0.9);
        assert!(estimated_price(r.as_object().unwrap(), 150).is_none());
        r["reduce_all_dream_shard_prices"] = json!(1);
        assert_eq!(estimated_price(r.as_object().unwrap(), 150), Some(135));
        r["dream_shard_costs_modifier"] = json!(1);
        assert!(estimated_price(r.as_object().unwrap(), 150).is_none());
        assert!(estimated_price(&Row::new(), 150).is_none());
    }

    #[test]
    fn prices_cover_the_shop_catalog_only() {
        for item in CATALOG.iter() {
            assert_eq!(
                shop_price(&item.id).is_some(),
                item.rarity != "Powerups" || item.id.starts_with("Power_Up_Sandman_"),
                "{}",
                item.id
            );
        }
        for (label, cost) in [
            ("Power_Up_Sandman_Minor_Heal", 50),
            ("Dream of Invulnerability", 75),
            ("Major Shaping", 200),
            ("Golden Egg", 150),
            ("Grandiose Shaping", 250),
            ("Sand of Enlightenment", 250),
        ] {
            assert_eq!(shop_price(resolve(label).unwrap()), Some(cost));
        }
        assert_eq!(shop_price("Power_Up_Heal"), None);
        assert_eq!(shop_price("?"), None);
    }

    #[test]
    fn shrine_tiers_and_build_stage() {
        for (tier, n) in [("Low", 1), ("Medium", 2), ("High", 3)] {
            let cards = ["Relearn_Talents", "Upgrade_Talents", "Reroll"]
                .map(|kind| format!("Power_Up_Astral_{kind}_{tier}"));
            assert!(
                reward_amount(&cards[0])
                    .unwrap()
                    .contains(["same quality", "25%", "50%"][n - 1])
            );
            assert!(reward_amount(&cards[1]).unwrap().contains(&n.to_string()));
            assert_eq!(
                reward_amount(&cards[2]).unwrap(),
                format!("+{} Stars of Fate", n + 1)
            );
            for (count, tiers, stars, expected) in [
                (1, "A=0", 3, 2),
                (4, "A=0 | B=1 | C=2 | D=3", 3, 1),
                (4, "A=3 | B=3 | C=3 | D=3", 3, 2),
                (5, "", 0, 2),
            ] {
                let row = json!({"talent_count":count,"talent_tiers":tiers,"rerolls":stars});
                let picks = rank(row.as_object().unwrap(), &cards).unwrap();
                assert_eq!(winner(&picks).unwrap().id, cards[expected]);
            }
        }
        assert!(reward_amount("Power_Up_Astral_Reroll_Unknown").is_none());
    }

    #[test]
    fn grimoire_amounts_and_low_star_priority() {
        for (tier, gain) in [("Low", 2), ("Medium", 3), ("High", 4)] {
            let cards = ["Damage", "Reroll", "Armor"]
                .map(|kind| format!("Power_Up_Grimoire_{kind}_{tier}"));
            assert_eq!(
                reward_amount(&cards[1]).unwrap(),
                format!("+{gain} Stars of Fate")
            );
            for (stars, winner_slot) in [(0, 1), (1, usize::from(gain >= 3)), (3, 0)] {
                let row = json!({"rerolls":stars,"hp":99,"max_hp":99,"revives":6});
                let picks = rank(row.as_object().unwrap(), &cards).unwrap();
                assert_eq!(winner(&picks).unwrap().id, cards[winner_slot]);
            }
        }
        assert_eq!(
            reward_amount("Power_Up_Grimoire_Dream_Shard_High").unwrap(),
            "+240 Dream Shards"
        );
        assert!(reward_amount("Power_Up_Grimoire_Reroll_Unknown").is_none());
    }

    #[test]
    fn rewards_change_with_survival_and_rerolls() {
        let mut r = json!({"hp":90,"max_hp":100,"rerolls":2});
        let rank_ids = |v: &serde_json::Value, ids: [&str; 2]| {
            let picks = rank(v.as_object().unwrap(), &ids.map(String::from)).unwrap();
            winner(&picks).unwrap().id
        };
        let books = [
            "Power_Up_Grimoire_Armor_Medium",
            "Power_Up_Grimoire_Damage_Medium",
        ];
        assert_eq!(rank_ids(&r, books), books[1]);
        r["hp"] = json!(15);
        assert_eq!(rank_ids(&r, books), books[0]);
        let shrine = [
            "Power_Up_Astral_Reroll_Medium",
            "Power_Up_Astral_Upgrade_Talents_Medium",
        ];
        assert_eq!(rank_ids(&r, shrine), shrine[1]);
        r["rerolls"] = json!(0);
        assert_eq!(rank_ids(&r, shrine), shrine[0]);
    }

    #[test]
    fn priorities_and_validation() {
        let mut r = json!({"held_talents":"Skill Controller Attack Move Speed","rerolls":3});
        let top = |r: &serde_json::Value, pair: &[&str]| {
            let v = pair.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            rank(r.as_object().unwrap(), &v)
                .ok()
                .and_then(|p| winner(&p).map(|w| w.id))
        };
        assert_eq!(
            top(
                &r,
                &["Horn of Plenty", "Goldilocks’ Porridge", "Leprechaun Coin"]
            ),
            Some("Reroll_To_Dream_Shards")
        );
        let chest = ["Raven Skull", "Raven Claw", "Charmstone"];
        assert_eq!(top(&r, &chest), Some("Reduce_Primary_CD"));
        assert_eq!(
            top(&r, &["Raven Claw", "Fairy Dust"]),
            Some("Reduce_Primary_CD")
        );
        r["revives"] = json!(0);
        assert_eq!(
            top(&r, &["Raven Claw", "Fairy Dust"]),
            Some("Increase_Shield")
        );
        assert_eq!(top(&r, &["Raven Claw", "Reduce_Primary_CD"]), None);
        assert_eq!(top(&r, &["Raven Claw", "?"]), None);
        assert_eq!(top(&r, &["Raven Claw", "Joker Card"]), None);
    }
}
