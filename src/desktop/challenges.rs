use crate::coach::Row;
use std::collections::HashMap;

const DIFFICULTIES: [&str; 4] = ["Adventure", "Twilight", "Darkness", "Nightmare"];

pub struct Modifier {
    pub id: &'static str,
    pub name: &'static str,
    pub effect: &'static str,
    pub helpful: bool,
    icon: &'static str,
}

const fn modifier(
    id: &'static str,
    icon: &'static str,
    helpful: bool,
    name: &'static str,
    effect: &'static str,
) -> Modifier {
    Modifier {
        id,
        icon,
        helpful,
        name,
        effect,
    }
}

// IDs and texture suffixes follow the game's GameModifierDefinition files.
#[rustfmt::skip]
static MODIFIERS: &[Modifier] = &[
    modifier("DashLowCooldown", "FastWalker", true, "Light Feet", "Dash recharges much faster."),
    modifier("DreamShardsAtStart", "LivingDream", true, "Living the Dream", "Start with 500 Dream Shards."),
    modifier("MoreExperience", "QuickLearner", true, "Quick Learner", "Earn 50% more XP."),
    modifier("MoreStartingHp", "Beefy Heroes", true, "Solid Heroes", "Start with increased maximum health."),
    modifier("NoBossTimer", "Explorer", true, "Explorer", "The Master Nightmare has no wake-up timer."),
    modifier("OneLegendaryMOAtStart", "Legacy", true, "Legacy", "Choose a Legendary object at the start."),
    modifier("OneMoreAbilityCharge", "Hyperactive", true, "Hyperactive", "Gain a charge of Power, Special and Defense."),
    modifier("OneFreeReroll", "RainStars", true, "Rain of Stars", "Each choice gets a free first reroll."),
    modifier("DayOnly", "LongDay", true, "Eternal Sun", "Daylight lasts the entire run."),
    modifier("NightOnly", "LongNight", true, "Solar Eclipse", "Night lasts the entire run."),
    modifier("OneChapter", "OneChapter", true, "Single Chapter", "Play one randomly chosen chapter."),
    modifier("EnemiesHealAtDeath", "InvgoratingDeath", false, "Invigorating Death", "Dying enemies heal nearby foes."),
    modifier("HigherPrices", "Inflation", false, "Inflation", "Dream Shard prices are doubled."),
    modifier("LessChoices", "LackOfImagination", false, "Lack of Inspiration", "One fewer option for talents and rewards."),
    modifier("NoFountains", "DiedUpFountains", false, "Dried-up Fountains", "Fountains provide no healing."),
    modifier("AllEnemiesTainted", "Corruption", false, "Corruption", "Every enemy is corrupted."),
    modifier("LessHealing", "Disease", false, "Disease", "Healing is halved."),
    modifier("LoseHpWhenNotInCombat", "BloodLust", false, "Bloodlust", "Lose 1% of maximum health per second outside combat."),
    modifier("NoFeathers", "AngryBirds", false, "Angry Birds", "No Raven Feathers at the start or during the run."),
    modifier("NoMinimap", "ShadowyFog", false, "Shadowy Fog", "The map is unavailable."),
    modifier("OneLessDayNightCycle", "EarlyBirds", false, "Oppressive Nightmare", "The boss wakes one cycle earlier."),
    modifier("StrongerLowLifeEnemies", "BerserkerFoes", false, "Berserker Foes", "Wounded enemies deal up to 50% more damage."),
];

pub fn add_icons(art: &mut HashMap<String, String>) {
    for (i, name) in DIFFICULTIES.iter().enumerate() {
        art.insert(
            format!("@Challenge/{name}"),
            format!("Common/Difficulty Icons/Icon_NewDifficulty_{i}"),
        );
    }
    for m in MODIFIERS {
        art.insert(
            format!("@Challenge/{}", m.id),
            format!("Challenges/UI_Icon_Modifier_{}", m.icon),
        );
    }
}

#[derive(Default, Clone)]
pub struct Challenges {
    pub difficulty: Option<&'static str>,
    pub modifiers: Vec<&'static Modifier>,
}

impl Challenges {
    // These are run settings. A missing sample or an older chapter must not erase them.
    pub fn observe(&mut self, row: &Row) {
        if self.difficulty.is_none()
            && let Some(n) = row.get("game_difficulty").and_then(|v| v.as_f64())
            && n >= 0.
            && n.fract() == 0.
        {
            self.difficulty = DIFFICULTIES.get(n as usize).copied();
        }
        for id in crate::modifiers::ids(row) {
            if !self.modifiers.iter().any(|m| m.id == id)
                && let Some(m) = MODIFIERS.iter().find(|m| m.id == id)
            {
                self.modifiers.push(m);
            }
        }
    }
}

#[test]
fn game_definitions_have_distinct_art_and_collector_ids() {
    let source = include_str!("../../mod/RavenswatchOverlay/modifiers.lua");
    let mut art = HashMap::new();
    add_icons(&mut art);
    assert_eq!(art.len(), 26);
    for m in MODIFIERS {
        let row = serde_json::json!({"run_modifiers":m.id});
        let rules = crate::modifiers::Modifiers::read(row.as_object().unwrap());
        let observed = matches!(
            m.id,
            "DreamShardsAtStart" | "MoreExperience" | "MoreStartingHp" | "OneLegendaryMOAtStart"
        );
        assert_eq!(
            rules == crate::modifiers::Modifiers::default(),
            observed,
            "{}",
            m.id
        );
        assert!(source.contains(&format!("{{\"{}\",", m.id)), "{}", m.id);
    }
}
