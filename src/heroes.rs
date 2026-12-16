// Talent names and ability tags from buildmaker.ravenswatch.com.
// Stages and unlocks checked against each hero's /Talents page on ravenswatch.wiki.gg.
use crate::coach::{self, Advice, Row};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    sync::LazyLock,
};

#[derive(Deserialize)]
struct Talent {
    key: String,
    name: String,
    stage: u8,
    rank: u64,
    partner: Option<String>,
    tags: Vec<String>,
}

pub struct Hero {
    pub name: String,
    talents: Vec<Talent>,
}

static HEROES: LazyLock<Vec<Hero>> = LazyLock::new(|| {
    let catalog: BTreeMap<String, Vec<Talent>> =
        serde_json::from_str(include_str!("../data/talents.json")).expect("hero talent catalog");
    catalog
        .into_iter()
        .map(|(name, mut talents)| {
            for t in &mut talents {
                t.key = key(&t.key);
            }
            Hero { name, talents }
        })
        .collect()
});

fn key(raw: &str) -> String {
    let raw = raw.strip_prefix("Skill_").unwrap_or(raw);
    let compact: String = raw.chars().filter(char::is_ascii_alphanumeric).collect();
    let raw = compact.strip_prefix("SkillController").unwrap_or(&compact);
    // Juliet’s live controller is singular, while the asset name is plural.
    if raw.eq_ignore_ascii_case("DefenseMoreShot") {
        return "defensemoreshots".into();
    }
    for (prefix, ability) in [
        ("Primary", "Power"),
        ("Secondary", "Special"),
        ("Defensive", "Defense"),
        ("Basic", "Attack"),
        ("AttackController", "Attack"),
    ] {
        if let Some(tail) = raw.strip_prefix(prefix) {
            return format!("{ability}{tail}").to_ascii_lowercase();
        }
    }
    raw.to_ascii_lowercase()
}

fn words<'a>(row: &'a Row, field: &str) -> impl Iterator<Item = &'a str> {
    row.get(field)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn piper_matches(name: &str, ability: &str) -> bool {
    HEROES
        .iter()
        .find(|h| h.name == "Pied Piper")
        .and_then(|h| h.talents.iter().find(|t| t.name == name))
        .is_some_and(|t| t.tags.iter().any(|tag| tag == ability))
}

// https://ravenswatch.wiki.gg/wiki/Attack_Speed
// These can increase cadence. Most require a trigger during combat.
fn grants_attack_speed(name: &str) -> bool {
    matches!(
        name,
        "Virtuoso"
            | "Blademaster"
            | "Adrenaline"
            | "Air Dash"
            | "Wisp Surge"
            | "Family Meeting"
            | "Panache"
            | "Frenzy"
    )
}

impl Hero {
    fn lookup(&self, raw: &str) -> Option<&Talent> {
        if self.name == "Pied Piper"
            && let Some(name) = coach::talent(raw)
        {
            return self.talents.iter().find(|t| t.name == name);
        }
        let k = key(raw);
        let mut matches = self.talents.iter().filter(|t| t.key == k);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    fn rank(&self, row: &Row) -> Option<u64> {
        let key = if self.name == "Pied Piper" {
            "PIPER".into()
        } else {
            self.name.to_uppercase().replace(' ', "_")
        };
        coach::hero_rank(row, &key)
    }

    fn held<'a>(&'a self, row: &Row) -> impl Iterator<Item = &'a Talent> {
        words(row, "held_talents").filter_map(|s| self.lookup(s))
    }

    pub fn held_ultimate(&self, row: &Row) -> Option<&str> {
        self.held(row)
            .find(|t| t.stage == 2)
            .map(|t| t.name.as_str())
    }

    // https://ravenswatch.wiki.gg/wiki/Juliet/Talents
    pub fn volcanic_shots(&self, row: &Row) -> Option<u8> {
        if self.name != "Juliet" || !self.held(row).any(|t| t.name == "Volcanic Shots") {
            return None;
        }
        let mut tiers = words(row, "talent_tiers").filter_map(|entry| {
            let (id, tier) = entry.rsplit_once('=')?;
            (self.lookup(id)?.name == "Volcanic Shots").then_some(tier.trim())
        });
        let tier = tiers.next()?.parse::<u8>().ok()?;
        (tiers.next().is_none() && tier <= 3).then(|| 3 + tier)
    }

    pub fn attack_speed_talent(&self, row: &Row) -> bool {
        self.held(row).any(|t| grants_attack_speed(&t.name))
    }

    pub fn affinities(&self, row: &Row) -> HashSet<&str> {
        self.held(row)
            .flat_map(|t| t.tags.iter().map(String::as_str))
            .collect()
    }
}

pub fn attack_lifesteal(row: &Row) -> bool {
    coach::item(row, "Curse_Life_On_Hit")
        || row
            .get("life_on_hit_basic")
            .and_then(|v| v.as_f64())
            .is_some_and(|v| v > 0.)
}

// Use the whole roster when available. The same controller key can occur on
// multiple heroes, so never break a tie by catalog order.
pub fn identify(row: &Row) -> Option<&'static Hero> {
    if row.get("hero_unresolved").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    if let Some(name) = row.get("hero_name").and_then(|v| v.as_str()) {
        return HEROES.iter().find(|h| h.name.eq_ignore_ascii_case(name));
    }
    let roster: HashSet<_> = words(row, "hero_controllers").map(key).collect();
    if !roster.is_empty() {
        let mut matches: Vec<_> = HEROES
            .iter()
            .map(|h| {
                let hits = h
                    .talents
                    .iter()
                    .filter(|t| t.stage != 2 && roster.contains(&t.key))
                    .count();
                (hits, h)
            })
            .collect();
        matches.sort_by_key(|(hits, _)| std::cmp::Reverse(*hits));
        let (hits, best) = matches[0];
        return (hits >= 5 && hits >= matches[1].0 + 3 && hits * 2 >= roster.len()).then_some(best);
    }
    let starters: HashSet<_> = (1..=4)
        .filter_map(|i| row.get(&format!("candidate_{i}"))?.as_str())
        .collect();
    let full = starters.len() == 4
        && !row.contains_key("offer_count")
        && row
            .get("talent_stage")
            .and_then(|v| v.as_str())
            .is_none_or(|s| s == "starting");
    let mut candidates = HEROES.iter().filter(|h| {
        if full {
            return starters
                .iter()
                .all(|s| h.lookup(s).is_some_and(|t| t.stage == 0));
        }
        h.held(row).any(|t| t.stage == 0)
    });
    let best = candidates.next()?;
    candidates.next().is_none().then_some(best)
}

pub fn unlock_rank(name: &str) -> Option<u64> {
    HEROES
        .iter()
        .filter(|h| matches!(h.name.as_str(), "Pied Piper" | "Romeo"))
        .flat_map(|h| &h.talents)
        .find(|t| t.name == name)
        .map(|t| t.rank)
}

pub fn attach_rank(row: &mut Row, ranks: &crate::inventory::Ranks) {
    if let Some(h) = identify(row)
        && let Some(rank) = h
            .rank(row)
            .or_else(|| ranks.get(&h.name).copied().map(u64::from))
    {
        row.insert("hero_rank".into(), rank.into());
    }
}

pub fn restriction(row: &Row, id: &str) -> Option<String> {
    let hero = identify(row)?;
    let talent = hero.lookup(id)?;
    if hero.rank(row).is_some_and(|rank| rank < talent.rank) {
        return Some(format!("unlocks at rank {}", talent.rank));
    }
    // Current telemetry cannot confirm a partner's identity.
    if let Some(partner) = &talent.partner {
        return Some(format!("requires {partner} in co-op"));
    }
    None
}

pub fn display(row: &Row, id: &str) -> Option<&'static str> {
    if let Some(h) = identify(row) {
        return h.lookup(id).map(|t| t.name.as_str());
    }
    if row.contains_key("hero_unresolved") {
        return None;
    }
    coach::talent(id)
}

pub fn annotate(row: &mut Row) {
    if let Some(h) = identify(row) {
        row.insert("hero_name".into(), h.name.clone().into());
    } else if row.contains_key("hero_controllers") {
        row.insert("hero_unresolved".into(), true.into());
    }
    row.remove("hero_controllers");
}

fn starter(hero: &Hero, row: &Row) -> Option<Advice> {
    let mut offered = HashSet::new();
    if row
        .get("candidate_count")
        .and_then(|v| v.as_u64())
        .is_some_and(|n| n != 4)
    {
        return None;
    }
    for i in 1..=4 {
        let t = hero.lookup(row.get(&format!("candidate_{i}"))?.as_str()?)?;
        if t.stage != 0 || !offered.insert(t.name.as_str()) {
            return None;
        }
    }
    let rank = hero.rank(row).unwrap_or(1);
    let (pick, why) = match hero.name.as_str() {
        "Pied Piper" if rank >= 5 => ("Virtuoso", "Move while attacking and build around Power"),
        "Pied Piper" => ("Horde", "Build around a larger swarm of rats"),
        "Scarlet" => ("Devourer", "Finish enemies with Werewolf Power to gain DMG"),
        "Juliet" => ("Volcanic Shots", "Attack right after Dash for a burst"),
        "Romeo" => (
            "Kiss the Bride",
            "Land Special hits to build critical chance",
        ),
        "Beowulf" => ("Explosive Fire", "Spread Ignite by killing burning enemies"),
        "Aladdin" => (
            "Jinniya's Gift",
            "Extra wish and better talent quality odds",
        ),
        "Carmilla" => ("Life Essence", "Finish with Special bites to gain Vitality"),
        "Geppetto" => ("Dummyball", "Use Special to create another dummy"),
        "Kintaro" => ("Hearty Aura", "Ride Kuma for a movement speed boost"),
        "Melusine" => ("Deep Beat", "Chain Attack hits to trigger area damage"),
        "Merlin" => ("Astrology", "Extra rerolls and better talent quality odds"),
        "Sun Wukong" => ("Stone Monkey", "Use Defense successfully to build Armor"),
        "The Snow Queen" => ("Rupture", "Shatter two enemies together to gain DMG"),
        _ => return None,
    };
    if !offered.contains(pick)
        || !hero
            .talents
            .iter()
            .any(|t| t.name == pick && t.partner.is_none() && t.rank <= rank)
    {
        return None;
    }
    Some(Advice {
        pair: None,
        title: format!("Suggested · {pick}"),
        detail: why.into(),
    })
}

// Specific interactions take precedence over a shared ability keyword.
fn pairing(hero: &str, held: &str, card: &str) -> Option<&'static str> {
    Some(match (hero, held, card) {
        ("Aladdin", "Major Enchantment", "Enchanted Jinn") => {
            "Charge Enchantment between Power strikes"
        }
        ("Beowulf", "Explosive Fire", "Breath of Fire") => {
            "Ignite with Attack finishers to set up explosions"
        }
        ("Beowulf", "Explosive Fire", "Furnace") => {
            "Keep Ignite burning longer for more explosions"
        }
        ("Carmilla", "Life Essence", "Go for the Throat") => {
            "Start bites farther away to secure quest kills"
        }
        ("Geppetto", "Twin Dummies" | "Dummyball", "Large Family") => {
            "Make room for another active dummy"
        }
        ("Juliet", "Volcanic Shots", "Defensive Reload") => "Use Defense to reload your next burst",
        ("Kintaro", "Strong-Willed", "Berserk") => "Turn internal damage into extra DMG",
        ("Melusine", "Deep Beat", "Wisp Surge") => "Use Special to trigger Deep Beat faster",
        ("Merlin", "Freezing Stones" | "Holy Fire", "Elemental Affinity") => {
            "Gain critical chance against affected enemies"
        }
        ("Pied Piper", "Horde", "Giant Rats") => "Your larger swarm can weaken more enemies",
        ("Romeo", "Kiss the Bride", "Burning Kiss") => "A wider Special helps land quest hits",
        ("Scarlet", "Devourer", "Energy") => "Store more combo points for Power finishers",
        ("Scarlet", "Distant Explosions", "Pyromania") => {
            "Ignite enemies with your long-range Special"
        }
        ("Sun Wukong", "Stone Monkey", "One-Inch Punch") => {
            "Follow successful blocks with an Attack"
        }
        ("The Snow Queen", "Rupture", "Shattering Blast") => {
            "Boost Shatter damage after building Chill"
        }
        _ => return None,
    })
}

// A rank-based list is not proof of which cards were displayed.
pub const ULTIMATE_CANDIDATES: &str = "Ultimate candidates";

pub const UNLOCKED_UPGRADES: &str = "Unlocked upgrades";

pub fn ultimate(row: &Row) -> Option<Advice> {
    let h = identify(row)?;
    let rank = h.rank(row);
    let known = |t: &&Talent| rank.is_none_or(|r| t.rank <= r);
    let stage = row.get("talent_stage").and_then(|v| v.as_str());
    let count = row.get("offer_count").and_then(|v| v.as_u64());
    let num = |k: &str| row.get(k).and_then(|v| v.as_u64());
    let (label, names) = if stage == Some("ultimate") || (stage.is_none() && count.is_some()) {
        let n = count.filter(|n| (1..=2).contains(n))?;
        let mut cards = Vec::new();
        for i in 1..=n {
            let t = h.lookup(row.get(&format!("offer_{i}"))?.as_str()?)?;
            if t.stage != 2 || cards.contains(&t.name.as_str()) {
                return None;
            }
            cards.push(t.name.as_str());
        }
        cards.retain(|name| h.talents.iter().filter(known).any(|t| t.name == *name));
        (ULTIMATE_CANDIDATES, cards)
    } else if num("skill_menu") == Some(1)
        && num("talent_count") == Some(4)
        && num("level")? >= 5
        && stage.is_none()
        && count.is_none()
        && !row.contains_key("candidate_count")
        && !h.held(row).any(|t| t.stage == 2)
    {
        rank?;
        let names = ["UltimatePower1", "UltimatePower2"]
            .into_iter()
            .filter_map(|id| h.lookup(id))
            .filter(known)
            .map(|t| t.name.as_str())
            .collect();
        ("Unlocked ultimates", names)
    } else if stage == Some("level_up")
        && num("talent_count") == Some(9)
        && count == Some(2)
        && num("level") == Some(10)
    {
        rank?;
        let ult = h.held(row).find(|t| t.stage == 2)?;
        let branch = ult.key.strip_prefix("ultimatepower")?;
        let prefix = format!("ultimate{branch}");
        let mut ids = [
            key(row.get("offer_1")?.as_str()?),
            key(row.get("offer_2")?.as_str()?),
        ];
        ids.sort();
        if ids != [format!("{prefix}upgrade1"), format!("{prefix}upgrade2")] {
            return None;
        }
        let names = h
            .talents
            .iter()
            .filter(known)
            .filter(|t| t.stage == 3 && t.key.starts_with(&prefix))
            .map(|t| t.name.as_str())
            .collect();
        (UNLOCKED_UPGRADES, names)
    } else {
        return None;
    };
    if names.is_empty() {
        return None;
    }
    Some(Advice {
        pair: match (label, names.as_slice()) {
            (ULTIMATE_CANDIDATES | UNLOCKED_UPGRADES, [left, right]) => {
                Some([coach::Card::new(left, ""), coach::Card::new(right, "")])
            }
            _ => None,
        },
        title: format!("{} · {label}", h.name),
        detail: names.join("  /  "),
    })
}

pub fn recommend(hero: &Hero, row: &Row) -> Option<Advice> {
    let stage = row.get("talent_stage").and_then(|v| v.as_str());
    if stage == Some("starting")
        || (stage.is_none() && row.contains_key("candidate_1") && !row.contains_key("offer_count"))
    {
        return starter(hero, row);
    }
    if matches!(stage, Some("ultimate" | "unverified")) {
        return None;
    }
    let cards = ranked_offers(hero, row)?;
    if cards[0].0 == cards[1].0 {
        return None;
    }
    let (_, best, detail) = cards.into_iter().next()?;
    Some(Advice {
        pair: None,
        title: format!("Suggested · {}", best.name),
        detail,
    })
}

pub fn tied_pair(row: &Row) -> Option<[coach::Card; 2]> {
    if row.get("skill_menu")?.as_u64()? != 1 || row.get("talent_stage")?.as_str()? != "level_up" {
        return None;
    }
    let hero = identify(row)?;
    let cards = ranked_offers(hero, row)?;
    if cards[0].0 != cards[1].0 || cards.get(2).is_some_and(|c| c.0 == cards[0].0) {
        return None;
    }
    Some([&cards[0], &cards[1]].map(|(_, talent, reason)| {
        let reason = reason
            .strip_prefix(&format!("{} · ", hero.name))
            .unwrap_or(reason);
        let reason = if reason == "Higher rarity" {
            talent.tags.first().map_or_else(
                || "Equal build score".to_owned(),
                |tag| format!("{tag} talent"),
            )
        } else {
            reason.into()
        };
        coach::Card::new(&talent.name, &reason)
    }))
}

fn ranked_offers<'a>(hero: &'a Hero, row: &Row) -> Option<Vec<(u64, &'a Talent, String)>> {
    let n = row.get("offer_count")?.as_u64()?;
    if !(2..=6).contains(&n) {
        return None;
    }
    let held: Vec<_> = hero.held(row).collect();
    let focus = crate::combat::focus(row);
    let lifesteal = attack_lifesteal(row);
    let healing_burst = lifesteal && hero.volcanic_shots(row).is_some();
    let rank = hero.rank(row);
    let mut seen = HashSet::new();
    let mut cards = Vec::new();
    for i in 1..=n {
        let t = hero.lookup(row.get(&format!("offer_{i}"))?.as_str()?)?;
        let tier = row.get(&format!("offer_tier_{i}"))?.as_u64()?;
        if tier > 3
            || !matches!(t.stage, 1 | 3)
            || t.partner.is_some()
            || rank.is_some_and(|r| t.rank > r)
            || !seen.insert(&t.name)
            || held.iter().any(|x| x.name == t.name)
        {
            return None;
        }
        let mut points = tier * 7;
        let mut reason = String::new();
        // Count each supporting talent once, giving the starting choice extra weight.
        for other in &held {
            if let Some(tag) = t.tags.iter().find(|tag| other.tags.contains(tag)) {
                points += if other.stage == 0 { 16 } else { 8 };
                if reason.is_empty() || other.stage == 0 {
                    reason = format!("{} · {} with {}", hero.name, tag, other.name);
                }
            }
        }
        for (tag, id) in [
            ("Power", "Reduce_Primary_CD"),
            ("Special", "Reduce_Secondary_CD"),
            ("Dash", "Reduce_Dash_CD"),
            ("Attack", "Damage_Attack"),
        ] {
            if t.tags.iter().any(|s| s == tag) && coach::item(row, id) {
                points += 6;
                if reason.is_empty() {
                    reason = format!("{tag} with {}", crate::items::name(id));
                }
            }
        }
        for (tag, stat) in [
            ("Power", "power_cooldown_multiplier"),
            ("Special", "special_cooldown_multiplier"),
        ] {
            if t.tags.iter().any(|s| s == tag)
                && row
                    .get(stat)
                    .and_then(|v| v.as_f64())
                    .is_some_and(|m| m > 0. && m < 1.)
            {
                points += 4;
                if reason.is_empty() {
                    reason = format!("Shorter {tag} cooldown");
                }
            }
        }
        if let Some(f) = focus.filter(|f| t.stage == 1 && t.tags.iter().any(|tag| tag == f.ability))
        {
            points += u64::from(f.points());
            reason = f.reason();
        }
        if let Some(combo) = held
            .iter()
            .find_map(|other| pairing(&hero.name, &other.name, &t.name))
        {
            points += 18;
            reason = combo.into();
        }
        if lifesteal && grants_attack_speed(&t.name) {
            points += 6;
            reason = "Faster attacks can sustain lifesteal".into();
        }
        if healing_burst && matches!(t.name.as_str(), "Defensive Reload" | "Large Chambers") {
            points += 6;
            reason = if t.name == "Defensive Reload" {
                "Defense reloads your next lifesteal burst"
            } else {
                "More ammo for Volcanic Shots lifesteal"
            }
            .into();
        }
        if reason.is_empty() {
            reason = format!("{} · Higher rarity", hero.name);
        }
        cards.push((points, t, reason));
    }
    cards.sort_by_key(|c| std::cmp::Reverse(c.0));
    Some(cards)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn catalog_matches_profiles_and_starter_sets() {
        let profiles: BTreeMap<String, String> =
            serde_json::from_str(include_str!("../data/heroes.json")).unwrap();
        assert_eq!(HEROES.len(), 13);
        for h in HEROES.iter() {
            assert!(profiles.values().any(|name| name == &h.name));
            assert_eq!(h.talents.len(), 28);
            for t in &h.talents {
                assert_eq!(
                    h.lookup(&format!("SkillController{}", t.key))
                        .map(|x| &x.name),
                    Some(&t.name),
                    "{} {}",
                    h.name,
                    t.name
                );
                assert!((1..=10).contains(&t.rank));
            }
            let starters: Vec<_> = h.talents.iter().filter(|t| t.stage == 0).collect();
            assert_eq!(starters.len(), 4);
            let mut row = json!({"skill_menu":1,"candidate_count":4,"talent_stage":"starting","talent_count":0});
            for (i, t) in starters.iter().rev().enumerate() {
                row[format!("candidate_{}", i + 1)] = json!(format!("SkillController{}", t.key));
            }
            assert_eq!(
                identify(row.as_object().unwrap()).map(|x| &x.name),
                Some(&h.name)
            );
            for rank in [1, 2, 5, 9] {
                row["hero_rank"] = json!(rank);
                let pick = coach::recommend(row.as_object().unwrap()).unwrap();
                assert!(
                    starters
                        .iter()
                        .any(|t| t.rank <= rank && pick.title.ends_with(&t.name)),
                    "{}",
                    pick.title
                );
            }
            row["hero_controllers"] = json!(
                h.talents
                    .iter()
                    .map(|t| t.key.as_str())
                    .collect::<Vec<_>>()
                    .join("|")
            );
            annotate(row.as_object_mut().unwrap());
            assert_eq!(row["hero_name"], h.name);
            assert!(row.get("hero_controllers").is_none());
        }
    }

    #[test]
    fn same_controller_different_heroes() {
        let id = "Skill Controller Special Quest Dream Shard";
        let mut row = json!({"held_talents":id});
        assert!(identify(row.as_object().unwrap()).is_none());
        assert!(display(row.as_object().unwrap(), id).is_none());
        for (hero, name) in [("Romeo", "Kiss the Bride"), ("Juliet", "Kiss the Groom")] {
            row["hero_name"] = json!(hero);
            assert_eq!(display(row.as_object().unwrap(), id), Some(name));
        }
    }

    #[test]
    fn juliet_rank_seven_unlocks_match_live_controllers() {
        let mut row = json!({"hero_name":"Juliet","hero_rank":6,"offer_count":2,
            "offer_1":"Skill Controller Defense More Shot","offer_tier_1":0,
            "offer_2":"Skill Controller Trait AOE","offer_tier_2":0});
        let hero = identify(row.as_object().unwrap()).unwrap();
        assert!(ranked_offers(hero, row.as_object().unwrap()).is_none());
        row["hero_rank"] = json!(7);
        let cards = ranked_offers(hero, row.as_object().unwrap()).unwrap();
        assert_eq!(cards[0].1.name, "Blind Shots");
        assert_eq!(cards[1].1.name, "Heartbeat");
        assert_eq!(hero.lookup("DefenseMoreShots").unwrap().name, "Blind Shots");
        row["offer_2"] = json!("Skill Controller Power Cone Damage");
        assert!(ranked_offers(hero, row.as_object().unwrap()).is_none());
    }

    #[test]
    fn juliet_burst_build_and_closed_menu() {
        let mut row = json!({"held_talents":"Skill Controller Attack Controller Burst","skill_menu":1,
            "offer_count":2,"offer_1":"Skill Controller Passive More Ammo","offer_tier_1":0,
            "offer_2":"Skill Controller Defense Reload","offer_tier_2":1});
        let read = |r: &serde_json::Value| coach::recommend(r.as_object().unwrap());
        assert_eq!(identify(row.as_object().unwrap()).unwrap().name, "Juliet");
        assert!(read(&row).unwrap().title.contains("Defensive Reload"));
        row["skill_menu"] = json!(0);
        assert!(read(&row).is_none());
        row["skill_menu"] = json!(1);
        row["offer_2"] = json!("Skill Controller Unknown");
        assert!(read(&row).is_none());
    }

    #[test]
    fn scarlet_start_changes_the_same_two_cards() {
        let mut row = json!({"hero_name":"Scarlet","skill_menu":1,"offer_count":2,"offer_1":"Skill Controller Primary Extra Combo Points",
            "offer_2":"SkillControllerSecondaryIgnite","offer_tier_1":1,"offer_tier_2":1});
        for (id, pick) in [
            ("PowerWolfQuest", "Energy"),
            ("SpecialCanHold", "Pyromania"),
        ] {
            row["held_talents"] = json!(id);
            assert!(
                coach::recommend(row.as_object().unwrap())
                    .unwrap()
                    .title
                    .contains(pick)
            );
        }
        row["offer_1"] = json!("SpecialIgnite");
        assert!(coach::recommend(row.as_object().unwrap()).is_none());
    }
    #[test]
    fn ambiguous_controller_sets_remain_unresolved_after_recording() {
        let mut row = json!({"hero_controllers":"PowerQuest|TraitQuest|SpecialIgnite|DefenseQuest|SpecialQuestDreamShard",
            "held_talents":"AttackMoveSpeed", "skill_menu":1});
        annotate(row.as_object_mut().unwrap());
        assert!(identify(row.as_object().unwrap()).is_none());
        assert!(coach::owned(row.as_object().unwrap()).is_empty());
        assert!(row.get("hero_controllers").is_none());
    }

    #[test]
    fn only_the_identified_hero_rank_is_published() {
        let ranks = crate::inventory::Ranks::from([("Scarlet".into(), 9), ("Romeo".into(), 2)]);
        let mut row = json!({"hero_name":"Romeo","level":10});
        attach_rank(row.as_object_mut().unwrap(), &ranks);
        assert_eq!(row["hero_rank"], 2);
        let row = row.as_object().unwrap();
        assert_eq!(
            restriction(row, "PowerChilled").as_deref(),
            Some("unlocks at rank 5")
        );
        assert_eq!(restriction(row, "DefenseQuest"), None);
    }

    #[test]
    fn cooldown_breaks_tie_and_locked_card_abstains() {
        let mut row = json!({"hero_name":"Scarlet","skill_menu":1,"offer_count":2,"offer_1":"PowerExtraComboPoints",
            "offer_2":"SpecialIgnite","offer_tier_1":0,"offer_tier_2":0,"hero_rank":1});
        let read = |r: &serde_json::Value| coach::recommend(r.as_object().unwrap());
        assert!(read(&row).is_none());
        row["special_cooldown_multiplier"] = json!(0.75);
        assert!(read(&row).unwrap().title.contains("Pyromania"));
        row["offer_1"] = json!("PassiveComboChain");
        assert!(read(&row).is_none());
    }

    #[test]
    fn item_advice_tracks_selected_starter() {
        let cards = ["Damage_Power".to_owned(), "Damage_Special".to_owned()];
        for (starter, index) in [("PowerWolfQuest", 0), ("SpecialCanHold", 1)] {
            let row = json!({"hero_name":"Scarlet","held_talents":starter});
            let picks = crate::items::rank(row.as_object().unwrap(), &cards).unwrap();
            assert_eq!(crate::items::winner(&picks).unwrap().id, cards[index]);
        }
    }

    #[test]
    fn rank_guidance_is_separate_from_offer_evidence() {
        let mut r =
            json!({"hero_name":"Juliet","skill_menu":1,"hero_rank":5,"level":5,"talent_count":4});
        let hint = |r: &serde_json::Value| ultimate(r.as_object().unwrap());
        assert_eq!(hint(&r).unwrap().detail, "Wild Waltz");
        r["hero_rank"] = json!(6);
        assert!(hint(&r).unwrap().detail.contains("Poison Flask"));
        r["hero_rank"] = json!(null);
        assert!(hint(&r).is_none());
        r["offer_count"] = json!(1);
        r["offer_1"] = json!("Skill Controller Ultimate Power 1");
        assert_eq!(hint(&r).unwrap().detail, "Wild Waltz");
    }

    #[test]
    fn wild_waltz_upgrades_respect_hero_rank() {
        let mut row = json!({"hero_name":"Juliet","hero_rank":6,"level":10,"talent_count":9,
            "held_talents":"Skill Controller Ultimate Power 1","talent_stage":"level_up",
            "offer_count":2,"offer_1":"SkillControllerUltimate1Upgrade1","offer_2":"SkillControllerUltimate1Upgrade2"});
        let single = ultimate(row.as_object().unwrap()).unwrap();
        assert_eq!(single.detail, "Passion Dance");
        assert!(single.pair.is_none());
        row["hero_rank"] = json!(9);
        let pair = ultimate(row.as_object().unwrap()).unwrap().pair.unwrap();
        assert_eq!(pair.map(|c| c.name), ["Flashy Ending", "Passion Dance"]);
    }

    #[test]
    fn upgrade_names_require_the_held_ultimate_and_a_complete_pair() {
        let mut r = json!({"hero_name":"Juliet","hero_rank":6,"level":10,"talent_count":9,
            "held_talents":"Skill Controller Ultimate Power 2","talent_stage":"level_up",
            "offer_count":2,"offer_1":"SkillControllerUltimate2Upgrade1","offer_2":"SkillControllerUltimate2Upgrade2"});
        assert_eq!(
            ultimate(r.as_object().unwrap()).unwrap().detail,
            "Plague Flask"
        );
        r["hero_rank"] = json!(9);
        assert!(
            ultimate(r.as_object().unwrap())
                .unwrap()
                .detail
                .contains("Unstable Concoction")
        );
        r["held_talents"] = json!("Skill Controller Ultimate Power 1");
        assert!(ultimate(r.as_object().unwrap()).is_none());
    }

    #[test]
    fn ultimate_names_require_hero_and_distinct_cards() {
        let mut row =
            json!({"offer_count":2,"offer_1":"UltimatePower1","offer_2":"UltimatePower2"});
        assert!(ultimate(row.as_object().unwrap()).is_none());
        row["hero_name"] = json!("Juliet");
        let text = ultimate(row.as_object().unwrap()).unwrap().detail;
        assert!(text.contains("Wild Waltz") && text.contains("Poison Flask"));
        row["offer_2"] = json!("UltimatePower1");
        assert!(ultimate(row.as_object().unwrap()).is_none());
    }

    #[test]
    fn lotus_breaks_ammo_tie_only_with_an_active_burst() {
        let mut r = json!({"hero_name":"Juliet","held_talents":"AttackBurst","talent_tiers":"AttackBurst=2",
            "skill_menu":1,"offer_count":2,"offer_1":"PassiveMoreAmmo","offer_tier_1":0,
            "offer_2":"AttackIgnite","offer_tier_2":0});
        let cards = |v: &serde_json::Value| {
            let row = v.as_object().unwrap();
            ranked_offers(identify(row).unwrap(), row).unwrap()
        };
        let before = cards(&r);
        assert_eq!(before[0].0, before[1].0);
        r["active_items"] = json!("Curse_Life_On_Hit");
        let after = cards(&r);
        assert!(after[0].0 > after[1].0);
        assert_eq!(after[0].1.name, "Large Chambers");
        assert!(after[0].2.contains("lifesteal"));
        r["offer_1"] = json!("DefenseReload");
        assert!(cards(&r)[0].2.contains("lifesteal"));
    }
}
