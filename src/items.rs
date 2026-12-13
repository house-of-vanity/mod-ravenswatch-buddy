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

pub fn name(id: &str) -> &str {
    CATALOG
        .iter()
        .find(|x| x.id == id)
        .and_then(|x| x.name.as_deref())
        .unwrap_or(id)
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

struct Build {
    attack: bool,
    dash: bool,
    power: bool,
    special: bool,
    fragile: bool,
    rolls: bool,
    power_reduced: bool,
    special_reduced: bool,
    defense: bool,
    crit: bool,
    invested: bool,
}
impl Build {
    fn from(row: &Row) -> Self {
        let skills = owned(row);
        let has = |names: &[&str]| names.iter().any(|n| skills.contains(n));
        let n = |s: &str| row.get(s).and_then(|v| v.as_f64());
        let low = matches!((n("hp"),n("max_hp")),(Some(h),Some(m)) if m>0. && h/m<0.4);
        Self {
            attack: has(&["Ghost Notes", "Chorus", "Low Notes"]),
            dash: has(&["Spinning Solo", "Music of the Spheres"]),
            power: has(&["Virtuoso", "Quintuplets", "Extra Measure", "Spinning Solo"]),
            special: has(&["Chorus", "Grand Finale", "Acoustic Pulses"]),
            fragile: low || n("revives").is_some_and(|v| v <= 1.),
            power_reduced: n("power_cooldown_multiplier").is_some_and(|v| v > 0. && v < 1.),
            special_reduced: n("special_cooldown_multiplier").is_some_and(|v| v > 0. && v < 1.),
            defense: has(&[
                "Perfect Harmony",
                "Extra Measure",
                "Explosive Blast",
                "Invasive Blast",
            ]),
            crit: has(&["Spinning Solo"]) || n("crit_chance").is_some_and(|v| v > 0.25),
            invested: skills.len() >= 4,
            rolls: n("rerolls").is_some_and(|v| v > 0.),
        }
    }

    fn score(&self, id: &'static str) -> Option<Pick> {
        let (score, reason) = match id {
            "Damage_Attack" if self.attack => (94, "Boost Attack damage for your note build"),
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
                if self.rolls { 80 } else { 35 },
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
            "Power_Up_Sandman_Minor_Reroll" => (if self.rolls { 62 } else { 92 }, "Gain a reroll"),
            _ if id.starts_with("Power_Up_Astral_Relearn_Talents_") => (
                if self.invested { 20 } else { 54 },
                "Rebuild around your starting talent",
            ),
            _ if id.starts_with("Power_Up_Astral_Upgrade_Talents_") => (
                if self.invested { 88 } else { 71 },
                "Upgrade existing talents",
            ),
            _ if id.starts_with("Power_Up_Astral_Reroll_")
                || id.starts_with("Power_Up_Grimoire_Reroll_") =>
            {
                (if self.rolls { 65 } else { 93 }, "Replenish rerolls")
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
        Some(Pick { id, score, reason })
    }
}

pub fn targets(row: &Row) -> Option<[&'static str; 3]> {
    let build = Build::from(row);
    let best = |rarity: &str| {
        CATALOG
            .iter()
            .filter(|x| x.rarity == rarity)
            .filter_map(|x| build.score(&x.id))
            .max_by_key(|pick| pick.score)
            .map(|p| name(p.id))
    };
    Some([best("Common")?, best("Rare")?, best("Epic")?])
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
