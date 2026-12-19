use super::{Hero, Row, Talent, heals_heroes};
use crate::modifiers::Modifiers;

// Shapeshifter lets Scarlet change form independently of the clock.
pub(super) fn for_talents(row: &Row, hero: &Hero) -> Modifiers {
    let mut m = Modifiers::read(row);
    if (m.day || m.night)
        && hero.name == "Scarlet"
        && hero.held(row).any(|t| t.name == "Shapeshifter")
    {
        m.day = false;
        m.night = false;
    }
    m
}

impl Talent {
    pub(super) fn active_tag(&self, m: Modifiers, tag: &str) -> bool {
        match tag {
            "Heal" => m.healing(&self.name),
            "Attack" if self.name == "Adrenaline" => !m.day,
            _ => true,
        }
    }

    // One adjustment, at most one rarity step. Keep stronger combo evidence.
    pub(super) fn modifier_fit(&self, m: Modifiers) -> Option<(i8, &'static str)> {
        let heals = heals_heroes(&self.name) && m.healing(&self.name);
        Some(match self.name.as_str() {
            "Angel and Demon" if m.night => (6, "Solar Eclipse · Trait grants Strength"),
            "Fiery Golden Eyes" if m.fog => (0, "Shadowy Fog hides marks · +20% shard gains"),
            _ if heals && m.disease => (-4, "Disease halves healing"),
            "Angel and Demon" if m.day => (5, "Eternal Sun · Trait heals nearby heroes"),
            "Adrenaline" if m.day => (5, "Eternal Sun · Spend combo points to heal"),
            "Adrenaline" if m.night => (5, "Solar Eclipse · Spend points for Attack speed"),
            _ if m.light_feet && self.uses("Dash") => {
                (7, "Light Feet · Trigger with frequent Dashes")
            }
            _ if heals && m.bloodlust => (7, "Bloodlust · Recover health lost between fights"),
            _ if heals && m.dry_fountains => (6, "Dried-up Fountains · Bring your own healing"),
            _ if self.tags.iter().any(|t| t == "Shield") && (m.disease || m.no_feathers) => {
                (6, "Shield against hits before losing health")
            }
            _ if m.hyperactive && ["Power", "Special", "Defense"].iter().any(|a| self.uses(a)) => {
                (3, "Hyperactive · Extra ability charge")
            }
            _ => return None,
        })
    }
}

pub(crate) fn piper_fit(row: &Row, name: &str) -> Option<(i8, &'static str)> {
    super::piper_talent(name)?.modifier_fit(Modifiers::read(row))
}

#[cfg(test)]
mod tests {
    use crate::{coach, heroes};
    use serde_json::json;

    #[test]
    fn eternal_sun_keeps_scarlet_in_human_starters_at_both_ranks() {
        let mut r = json!({"skill_menu":1,"hero_name":"Scarlet","talent_stage":"starting",
            "candidate_count":4, "candidate_1":"PowerWolfQuest","candidate_2":"TraitActive",
            "candidate_3":"DefenseHumanQuest","candidate_4":"SpecialCanHold","hero_rank":1});
        let pick = |r: &serde_json::Value| coach::recommend(r.as_object().unwrap()).unwrap().title;
        assert_eq!(pick(&r), "Suggested · Devourer");
        r["run_modifiers"] = json!("DayOnly|HigherPrices");
        assert_eq!(pick(&r), "Suggested · Distant Explosions");
        r["hero_rank"] = json!(2);
        assert_eq!(pick(&r), "Suggested · Shadow Strikes");
        r["run_modifiers"] = json!("DayOnly|LessChoices");
        r["candidate_count"] = json!(3);
        r["candidate_3"] = json!("SpecialCanHold");
        r.as_object_mut().unwrap().remove("candidate_4");
        assert_eq!(pick(&r), "Suggested · Distant Explosions");
        r["run_modifiers"] = json!("NightOnly|LessChoices");
        assert_eq!(pick(&r), "Suggested · Devourer");
    }

    #[test]
    fn shapeshifter_can_still_use_werewolf_speed() {
        let mut r = json!({"hero_name":"Scarlet","run_modifiers":"DayOnly",
            "held_talents":"PassiveComboUseBonus|DefenseHumanQuest"});
        let speed = |v: &serde_json::Value| {
            let r = v.as_object().unwrap();
            heroes::affinities(r, heroes::identify(r)).speed_talent
        };
        assert!(!speed(&r));
        r["held_talents"] = json!("PassiveComboUseBonus|TraitActive");
        assert!(speed(&r));
    }

    #[test]
    fn eclipse_removes_carmillas_healing_synergy() {
        let mut r = json!({"hero_name":"Carmilla","held_talents":"TraitHealBuff","run_modifiers":"NightOnly"});
        let healing = |v: &serde_json::Value| {
            let r = v.as_object().unwrap();
            heroes::affinities(r, heroes::identify(r)).healing_talent
        };
        assert!(!healing(&r));
        r["run_modifiers"] = json!("DayOnly");
        assert!(healing(&r));
    }

    #[test]
    fn both_piper_paths_reward_dash_triggers() {
        let mut r = json!({"hero_name":"Pied Piper","skill_menu":1,"hero_rank":9,
            "offer_count":2,"offer_1":"DashTrap","offer_tier_1":0,
            "offer_2":"AttackGhostNotes","offer_tier_2":0, "talent_stage":"level_up",
            "run_modifiers":"DashLowCooldown"});
        for held in ["", "AttackMoveSpeed"] {
            r["held_talents"] = json!(held);
            assert_eq!(
                coach::recommend(r.as_object().unwrap()).unwrap().title,
                "Suggested · Music of the Spheres"
            );
        }
    }
}
