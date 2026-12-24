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

// A party size can establish shared resources, never a particular teammate.
pub(crate) fn party(row: &Row) -> bool {
    row.get("party_run") == Some(&Value::Bool(true)) || crate::party::size(row).is_some()
}

pub fn talent(id: &str) -> Option<&'static str> {
    let compact = id.trim().replace(' ', "");
    let key = compact.strip_prefix("SkillController").unwrap_or(&compact);
    Some(match key {
        "AttackMoveSpeed" => "Virtuoso",
        "DefensiveArmorQuest" => "Sound Barrier",
        "SecondaryChill" => "Freezing Trap",
        "TraitMoreControllablePets" => "Horde",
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
pub fn eligible(name: &str, owned: &[&str], rank: Option<u64>) -> bool {
    let minimum = rank.unwrap_or_else(|| {
        owned
            .iter()
            .filter_map(|n| crate::heroes::unlock_rank(n))
            .max()
            .unwrap_or(1)
    });
    !owned.contains(&name) && crate::heroes::unlock_rank(name).is_some_and(|r| r <= minimum)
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
        .or_else(|| {
            row.get(&format!("profile_rank_{hero}"))?
                .as_u64()
                .filter(|n| (1..=10).contains(n))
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
pub struct Card {
    pub name: String,
    pub reason: String,
}

impl Card {
    pub fn new(name: &str, reason: &str) -> Self {
        Self {
            name: name.into(),
            reason: reason.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AdviceKind {
    #[default]
    Info,
    Suggested,
    Slot(usize),
    Equal,
    Available,
    OfferedTalent,
    Unlocked,
    Action,
    Reroll,
    Reminder,
    Preview,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub kind: AdviceKind,
    pub pair: Option<[Card; 2]>,
    pub title: String,
    pub detail: String,
}

pub fn owned(row: &Row) -> Vec<&'static str> {
    if row.contains_key("hero_unresolved")
        || crate::heroes::identify(row).is_some_and(|h| h.name != "Pied Piper")
    {
        return Vec::new();
    }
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

fn score(row: &Row, owned: &[&str], name: &str, tier: u64) -> Option<(u16, &'static str, u16)> {
    let (base, mut reason) = priority(name, owned);
    if base == 0 || tier > 3 || owned.contains(&name) {
        return None;
    }
    let mut score = u16::from(base) + tier as u16 * 7;
    let mut strongest = 0;
    let mut adjust = |delta: i16, why: &'static str| {
        score = score.saturating_add_signed(delta);
        if delta.unsigned_abs() > strongest {
            strongest = delta.unsigned_abs();
            reason = why;
        }
    };
    match name {
        "Grand Finale" | "Chorus" | "Acoustic Pulses" if item(row, "Reduce_Secondary_CD") => {
            adjust(12, "Raven Beak lets you use Special more often");
        }
        "Extra Measure" | "Quintuplets" if item(row, "Reduce_Primary_CD") => {
            adjust(9, "Raven Claw lets you use Power more often");
        }
        "Perfect Harmony" | "Leeching Charm" if party(row) => {
            adjust(
                if crate::modifiers::Modifiers::read(row).disease {
                    4
                } else {
                    9
                },
                "Restore health to nearby heroes",
            );
        }
        "Perfect Harmony"
            if row
                .get("revives")
                .and_then(Value::as_u64)
                .is_some_and(|n| n <= 1) =>
        {
            adjust(30, "Low on feathers. Heal with Defense");
        }
        _ => (),
    }
    // Virtuoso uses its own priority list. Cross-ability triggers still matter.
    match name {
        "Extra Measure" | "Explosive Blast" | "Sforzando" | "Invasive Blast"
            if item(row, "Defense_To_Damage") =>
        {
            adjust(10, "Defense synergy with Moonstone");
        }
        "Quintuplets" if owned.contains(&"Extra Measure") => {
            adjust(12, "More notes in each extra Power wave");
        }
        "Chorus" if item(row, "Damage_Attack") => {
            adjust(10, "Ace of Spades boosts Attack notes from Special");
        }
        "Extra Measure" if owned.contains(&"Ghost Notes") && !owned.contains(&"Quintuplets") => {
            adjust(8, "Extra Power waves feed Ghost Notes");
        }
        "Ghost Notes" if owned.contains(&"Quintuplets") => {
            adjust(8, "Five-note waves feed Ghost Notes");
        }
        "Low Notes" if owned.contains(&"Ghost Notes") => {
            adjust(-10, "Area damage trades away note frequency");
        }
        _ => (),
    }
    // The original Virtuoso list already prices Low Notes, Chorus and extra waves.
    if !matches!(
        name,
        "Low Notes" | "Chorus" | "Extra Measure" | "Quintuplets"
    ) && let Some(combo) = owned
        .iter()
        .find_map(|other| crate::heroes::piper_combo(other, name))
        && !(name == "Ghost Notes" && owned.contains(&"Quintuplets"))
        && !(name == "Sforzando" && owned.contains(&"Perfect Harmony"))
    {
        // Four summoned rats still need twenty total attacks to trigger a heal.
        let bonus = if name == "Leeching Charm"
            && owned.contains(&"Invasive Blast")
            && !owned.contains(&"Horde")
        {
            8
        } else {
            18
        };
        adjust(bonus, combo);
    }
    if matches!(name, "Grand Finale" | "Acoustic Pulses")
        && (item(row, "Damage_Special") || item(row, "Curse_Increase_Special_Damage_And_Cooldown"))
    {
        adjust(10, "Special damage boosts this zone hit");
    }
    if let Some((delta, why)) = crate::heroes::piper_fit(row, name) {
        adjust(i16::from(delta), why);
    }
    Some((score, reason, strongest))
}

// Evaluate only the currently open offer. Analytics arrive at confirmation.
pub fn recommend(row: &Row) -> Option<Advice> {
    if row.get("skill_menu")?.as_u64()? != 1 {
        return None;
    }
    let hero = crate::heroes::identify(row);
    if let Some(h) = hero
        && (h.name != "Pied Piper" || !owned(row).contains(&"Virtuoso"))
    {
        return crate::heroes::recommend(h, row);
    }
    let stage = row.get("talent_stage").and_then(Value::as_str);
    if stage == Some("starting")
        || (stage.is_none() && row.contains_key("candidate_1") && !row.contains_key("offer_count"))
    {
        return None;
    }
    let count = row.get("offer_count")?.as_u64()?;
    if !(2..=6).contains(&count) || matches!(stage, Some("ultimate" | "unverified")) {
        return None;
    }
    let owned = owned(row);
    if !owned.contains(&"Virtuoso") {
        return None;
    }
    let rank = hero_rank(row, "PIPER");
    let evidence = crate::combat::evidence(row);
    let focus = evidence.as_ref().and_then(|e| e.focus(row));
    let comparison =
        crate::heroes::projection::Comparison::new(row, "Pied Piper", evidence.as_ref());
    let mut cards = Vec::new();
    for slot in 1..=count {
        let name = talent(row.get(&format!("offer_{slot}"))?.as_str()?)?;
        if cards.iter().any(|&(n, _)| n == name)
            || (rank.is_some() && !eligible(name, &owned, rank))
        {
            return None;
        }
        let tier = row.get(&format!("offer_tier_{slot}"))?.as_u64()?;
        let (points, reason, strongest) = score(row, &owned, name, tier)?;
        let scored = if let Some((bonus, why)) = comparison.bonus(
            name,
            focus.filter(|f| crate::heroes::piper_matches(name, f.ability)),
        ) {
            (
                points + u16::from(bonus),
                if strongest > u16::from(bonus) {
                    reason.to_owned()
                } else {
                    why
                },
            )
        } else {
            (points, reason.to_owned())
        };
        cards.push((name, scored));
    }
    cards.sort_by_key(|(_, (points, _))| std::cmp::Reverse(*points));
    let (best, (points, ref reason)) = cards[0];
    if let Some(advice) = crate::heroes::virtuoso_reroll(row, best, points, |name| {
        let (base, _, _) = score(row, &owned, name, 0)?;
        let bonus = focus
            .filter(|f| crate::heroes::piper_matches(name, f.ability))
            .map_or(0, |f| f.points());
        Some(u64::from(base) + u64::from(bonus))
    }) {
        return Some(advice);
    }
    let better_target = TARGETS.iter().any(|&n| {
        !cards.iter().any(|&(name, _)| n == name)
            && eligible(n, &owned, rank)
            && u16::from(priority(n, &owned).0) > points
    });
    let can_roll = row.get("rerolls").and_then(Value::as_u64).unwrap_or(0) > 0;
    if better_target
        && !party(row)
        && points < 50
        && can_roll
        && !row.contains_key("offer_source")
        && !row.contains_key("talent_stage")
        && row
            .get("talent_count")
            .and_then(Value::as_u64)
            .is_none_or(|n| n < 6)
    {
        return Some(Advice {
            kind: AdviceKind::Reroll,
            pair: None,
            title: format!("Reroll · Or keep {best}"),
            detail: if item(row, "Reroll_To_Dream_Shards") {
                "Leprechaun Coin grants shards when you spend a Star"
            } else {
                "These picks add little to your Power combo"
            }
            .into(),
        });
    }
    if cards[1].1.0 == points {
        return Some(Advice {
            kind: AdviceKind::Equal,
            pair: (cards.get(2).is_none_or(|c| c.1.0 != points)).then(|| {
                [
                    Card::new(best, reason),
                    Card::new(cards[1].0, &cards[1].1.1),
                ]
            }),
            title: "Equal picks".into(),
            detail: cards
                .iter()
                .take_while(|(_, (p, _))| *p == points)
                .map(|(n, _)| *n)
                .collect::<Vec<_>>()
                .join("  /  "),
        });
    }
    Some(Advice {
        kind: AdviceKind::Suggested,
        pair: None,
        title: format!("Suggested · {best}"),
        detail: reason.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn extra_waves_feed_ghost_notes_without_counting_quintuplets_twice() {
        let row = Row::new();
        let points = |held: &[&str], name| score(&row, held, name, 0).unwrap().0;
        for (held, offered) in [
            ("Ghost Notes", "Extra Measure"),
            ("Extra Measure", "Ghost Notes"),
        ] {
            assert!(points(&[held], offered) > points(&[], offered));
            assert_eq!(
                points(&[held, "Quintuplets"], offered),
                points(&["Quintuplets"], offered)
            );
        }
    }
    #[test]
    fn piper_keeps_the_stronger_of_two_item_effects() {
        let row = serde_json::json!({"active_items":"Reduce_Secondary_CD|Damage_Special"});
        let (points, why, _) = score(row.as_object().unwrap(), &[], "Acoustic Pulses", 0).unwrap();
        assert_eq!(points, 75);
        assert!(why.contains("Raven Beak"));
    }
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
    fn three_talent_candidates_are_ranked_without_claiming_slot_order() {
        let mut v = json!({"skill_menu":1,"talent_stage":"level_up","held_talents":"AttackMoveSpeed",
            "candidate_1":"BasicBigShots","offer_count":3,"offer_source":"tier_inference",
            "offer_1":"BasicBigShots","offer_2":"SpecialImplosive","offer_3":"PrimaryWideSpread",
            "offer_tier_1":0,"offer_tier_2":0,"offer_tier_3":1});
        assert_eq!(
            recommend(v.as_object().unwrap()).unwrap().title,
            "Suggested · Quintuplets"
        );
        v["offer_3"] = json!("Unknown");
        assert!(recommend(v.as_object().unwrap()).is_none());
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
        assert_eq!(pick.title, "Suggested · Grand Finale");
        assert!(pick.detail.contains("Raven Beak"));
        row["offer_source"] = json!("tier_inference");
        assert_eq!(read(&row).unwrap().title, "Suggested · Grand Finale");
        row["skill_menu"] = json!(0);
        assert!(read(&row).is_none());
        row["skill_menu"] = json!(1);
        row["offer_2"] = json!("Unknown");
        assert!(read(&row).is_none());
    }
}
