use serde_json::{Map, Value};

pub const TARGETS: [&str; 9] = [
    "Sniper",
    "Spinning Solo",
    "Quintuplets",
    "Extra Measure",
    "Music of the Spheres",
    "Ghost Notes",
    "Chorus",
    "Grand Finale",
    "Perfect Harmony",
];

pub type Row = Map<String, Value>;

pub fn talent(id: &str) -> Option<&'static str> {
    let compact = id.trim().replace(' ', "");
    let key = compact.strip_prefix("SkillController").unwrap_or(&compact);
    Some(match key {
        "AttackMoveSpeed" => "Virtuoso",
        "PrimaryEvasion" => "Spinning Solo",
        "PrimaryWideSpread" => "Quintuplets",
        "BasicPrimaryLongShots" => "Sniper",
        "DashTrap" => "Music of the Spheres",
        "DefensiveHealOnHit" => "Perfect Harmony",
        "SecondaryExplosiveZone" => "Grand Finale",
        "DefensiveDealsDamage" => "Explosive Blast",
        "BasicBigShots" => "Low Notes",
        "TraitPetsWithinSpecial" => "Stimulant Vibes",
        "PrimaryMoreWavesAfterDefense" => "Extra Measure",
        "SecondaryDOT" => "Acoustic Pulses",
        "SpecialSendsAttacks" => "Chorus",
        "SpecialImplosive" => "Sforzando",
        "DefenseSpawnPets" => "Invasive Blast",
        "TraitPetsHeal" => "Leeching Charm",
        "TraitBigPets" => "Giant Rats",
        "AttackGhostNotes" => "Ghost Notes",
        "TraitExplosivePets" => "Explosive Rats",
        "Ultimate1Dash" => "Jig",
        _ => return None,
    })
}

// Hero rank is persistent. Run level and rolled slots never prove an unlock.
fn unlock_rank(name: &str) -> Option<u64> {
    Some(match name {
        "Sniper" | "Grand Finale" | "Quintuplets" | "Extra Measure" | "Explosive Blast"
        | "Sforzando" | "Giant Rats" | "Explosive Rats" | "Kiss the Bride" | "Panache" => 1,
        "Perfect Harmony" | "Secret Weapon" => 2,
        "Low Notes" | "Acoustic Pulses" => 3,
        "Spinning Solo" | "Stimulant Vibes" => 4,
        "Virtuoso" | "Music of the Spheres" | "Ice Rose" => 5,
        "Chorus" | "Invasive Blast" => 7,
        "Ghost Notes" | "Leeching Charm" => 8,
        _ => return None,
    })
}

pub fn eligible(name: &str, owned: &[&str], rank: Option<u64>) -> bool {
    let minimum = rank.unwrap_or_else(|| {
        owned
            .iter()
            .filter_map(|n| unlock_rank(n))
            .max()
            .unwrap_or(1)
    });
    !owned.contains(&name) && unlock_rank(name).is_some_and(|r| r <= minimum)
}

pub fn hero_rank(row: &Row, hero: &str) -> Option<u64> {
    row.get("hero_rank")
        .and_then(Value::as_u64)
        .or_else(|| {
            std::env::var(format!("RW_BUDDY_{hero}_RANK"))
                .ok()?
                .parse()
                .ok()
        })
        .filter(|r| (1..=10).contains(r))
        .or_else(|| row.get(&format!("profile_rank_{hero}"))?.as_u64())
}

fn romeo_start(row: &Row) -> Option<Advice> {
    let mut slots = Vec::new();
    for i in 1..=4 {
        let id = row
            .get(&format!("candidate_{i}"))?
            .as_str()?
            .replace(' ', "");
        slots.push(match id.strip_prefix("SkillController")? {
            "SpecialQuestDreamShard" => "Kiss the Bride",
            "AttackPanache" => "Panache",
            "DefenseQuest" => "Secret Weapon",
            "PowerChilled" => "Ice Rose",
            _ => return None,
        });
    }
    slots.sort_unstable();
    slots.dedup();
    if slots.len() != 4 {
        return None;
    }
    let rank = hero_rank(row, "ROMEO");
    let pick = ["Kiss the Bride", "Panache", "Secret Weapon", "Ice Rose"]
        .into_iter()
        .find(|n| slots.contains(n) && eligible(n, &[], rank))?;
    Some(Advice {
        title: format!("Romeo · {pick}"),
        detail: "Hit with Special to build crit chance and earn shards".into(),
    })
}

pub fn priority(name: &str, owned: &[&str]) -> (u8, &'static str) {
    match name {
        "Sniper" => (95, "Keep distance for stronger Attack and Power"),
        "Spinning Solo" if owned.contains(&"Music of the Spheres") => {
            (100, "Dash then Power for critical hits")
        }
        "Spinning Solo" => (90, "Dash then Power for critical hits"),
        "Quintuplets" => (85, "More notes per Power wave"),
        "Extra Measure" if owned.contains(&"Quintuplets") => {
            (92, "Defense then Power for more five-note waves")
        }
        "Extra Measure" => (75, "Defense then Power for extra waves"),
        "Music of the Spheres" => (80, "Dash for extra Power notes"),
        "Perfect Harmony" => (55, "Defense heals you in crowds"),
        "Ghost Notes" => (82, "More notes trigger more ghost notes"),
        "Grand Finale" => (57, "Group enemies before Special expires"),
        "Explosive Blast" => (45, "Deal damage when using Defense"),
        "Low Notes" if owned.contains(&"Chorus") => (76, "Chorus also fires your larger notes"),
        "Low Notes" => (42, "Larger area hits at a slower Attack rate"),
        "Stimulant Vibes" => (24, "Benefits rats inside Special"),
        "Chorus" if owned.contains(&"Low Notes") => (84, "Special fires your larger Attack notes"),
        "Chorus" => (68, "Special fires extra Attack notes"),
        "Sforzando" if owned.contains(&"Perfect Harmony") => {
            (79, "Pull enemies in and trigger Defense healing")
        }
        "Sforzando" => (61, "Pull enemies into Special"),
        "Acoustic Pulses" => (53, "Keep enemies inside Special for damage"),
        "Giant Rats" => (53, "Weaken enemies with rats"),
        "Invasive Blast" => (39, "Spawn rats with Defense"),
        "Leeching Charm" => (41, "Rat attacks restore health"),
        "Explosive Rats" => (32, "Rats deal damage when they die"),
        _ => (0, ""),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub title: String,
    pub detail: String,
}

pub fn owned(row: &Row) -> Vec<&'static str> {
    row.get("held_talents")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .split('|')
        .filter_map(talent)
        .collect()
}

pub fn item(row: &Row, id: &str) -> bool {
    row.get("active_items")
        .and_then(Value::as_str)
        .is_some_and(|s| s.split('|').any(|i| i == id))
}

fn score(row: &Row, owned: &[&str], name: &str, tier: u64) -> Option<(u16, &'static str)> {
    let (base, mut reason) = priority(name, owned);
    if base == 0 || tier > 3 || owned.contains(&name) {
        return None;
    }
    let mut score = u16::from(base) + tier as u16 * 7;
    match name {
        "Grand Finale" | "Chorus" | "Acoustic Pulses" if item(row, "Reduce_Secondary_CD") => {
            score += 12;
            reason = "Raven Beak lets you use Special more often";
        }
        "Extra Measure" | "Quintuplets" if item(row, "Reduce_Primary_CD") => {
            score += 9;
            reason = "Raven Claw lets you use Power more often";
        }
        "Perfect Harmony"
            if row
                .get("revives")
                .and_then(Value::as_u64)
                .is_some_and(|n| n <= 1) =>
        {
            score += 30;
            reason = "Low on feathers. Heal with Defense";
        }
        _ => (),
    }
    Some((score, reason))
}

// Evaluate only the currently open offer. Analytics arrive at confirmation.
pub fn recommend(row: &Row) -> Option<Advice> {
    if row.get("skill_menu")?.as_u64()? != 1 {
        return None;
    }
    if row.contains_key("candidate_1") {
        return romeo_start(row);
    }
    if row.get("offer_count")?.as_u64()? != 2 {
        return None;
    }
    let owned = owned(row);
    if !owned.contains(&"Virtuoso") {
        return None;
    }
    let a = talent(row.get("offer_1")?.as_str()?)?;
    let b = talent(row.get("offer_2")?.as_str()?)?;
    if a == b {
        return None;
    }
    let rank = hero_rank(row, "PIPER");
    if rank.is_some() && (!eligible(a, &owned, rank) || !eligible(b, &owned, rank)) {
        return None;
    }
    let first = score(row, &owned, a, row.get("offer_tier_1")?.as_u64()?)?;
    let second = score(row, &owned, b, row.get("offer_tier_2")?.as_u64()?)?;
    let (slot, best, (points, reason)) = if first.0 >= second.0 {
        (1, a, first)
    } else {
        (2, b, second)
    };
    let inferred = row.get("offer_source").and_then(Value::as_str) == Some("tier_inference");

    let better_target = TARGETS.iter().any(|&n| {
        n != a && n != b && eligible(n, &owned, rank) && u16::from(priority(n, &owned).0) > points
    });
    if better_target && points < 50 && row.get("rerolls").and_then(Value::as_u64).unwrap_or(0) > 0 {
        return Some(Advice {
            title: if inferred {
                format!("Possible pair · Consider {best}")
            } else {
                format!("Reroll  ·  Or keep {best}")
            },
            detail: if item(row, "Reroll_To_Dream_Shards") {
                "Weak synergy. Leprechaun Coin returns shards"
            } else {
                "Neither pick strengthens your Power combo"
            }
            .into(),
        });
    }
    if first.0 == second.0 {
        return Some(Advice {
            title: if inferred {
                "Possible pair · Even match"
            } else {
                "Even match"
            }
            .into(),
            detail: format!("{a}  /  {b}"),
        });
    }
    Some(Advice {
        title: if inferred {
            format!("If offered · {best}")
        } else {
            format!("Pick {slot}  ·  {best}")
        },
        detail: reason.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn rank_is_independent_of_run_level() {
        let row = json!({"skill_menu":1,"level":9,"candidate_1":"Skill Controller Power Chilled",
            "candidate_2":"Skill Controller Attack Panache","candidate_3":"Skill Controller Defense Quest",
            "candidate_4":"Skill Controller Special Quest Dream Shard"});
        assert!(
            recommend(row.as_object().unwrap())
                .unwrap()
                .title
                .contains("Kiss the Bride")
        );
        assert!(!eligible("Ice Rose", &[], Some(2)));
        assert!(eligible("Secret Weapon", &[], Some(2)));
        assert!(!eligible("Ice Rose", &[], None));
        assert!(eligible("Ice Rose", &[], Some(5)));
        assert!(!eligible("Ghost Notes", &["Virtuoso"], None));
        assert!(eligible("Ghost Notes", &["Virtuoso"], Some(9)));
    }
    #[test]
    fn reroll_replaces_and_close_clears() {
        let mut row = json!({"skill_menu":1,"offer_count":2,"held_talents":"Skill Controller Primary Evasion | Skill Controller Attack Move Speed","active_items":"Reduce_Secondary_CD|Reroll_To_Dream_Shards","offer_1":"Skill Controller Basic Big Shots","offer_2":"Skill Controller Trait Pets Within Special","offer_tier_1":0,"offer_tier_2":0,"rerolls":1});
        let read = |s: &Value| recommend(s.as_object().unwrap());
        assert!(read(&row).unwrap().title.starts_with("Reroll"));
        row["rerolls"] = json!(0);
        assert!(read(&row).unwrap().title.contains("Low Notes"));
        row["offer_1"] = json!("SkillControllerSecondaryExplosiveZone");
        row["offer_2"] = json!("Defensive Deals Damage");
        let pick = read(&row).unwrap();
        assert_eq!(pick.title, "Pick 1  ·  Grand Finale");
        assert!(pick.detail.contains("Raven Beak"));
        row["offer_source"] = json!("tier_inference");
        assert_eq!(read(&row).unwrap().title, "If offered · Grand Finale");
        row["skill_menu"] = json!(0);
        assert!(read(&row).is_none());
        row["skill_menu"] = json!(1);
        row["offer_2"] = json!("Unknown");
        assert!(read(&row).is_none());
    }
}
