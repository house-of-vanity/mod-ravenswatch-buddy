// https://ravenswatch.wiki.gg/wiki/Difficulty
use crate::coach::Row;

pub(crate) fn ids(row: &Row) -> impl Iterator<Item = &str> {
    row.get("run_modifiers")
        .and_then(|v| v.as_str())
        .into_iter()
        .flat_map(|ids| ids.split('|'))
        .filter(|id| !id.is_empty())
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Modifiers {
    pub light_feet: bool,
    pub hyperactive: bool,
    pub rain: bool,
    pub day: bool,
    pub night: bool,
    pub single_chapter: bool,
    pub healing_enemies: bool,
    pub inflation: bool,
    pub fewer_choices: bool,
    pub dry_fountains: bool,
    pub disease: bool,
    pub bloodlust: bool,
    pub no_feathers: bool,
    pub fog: bool,
    pub berserk: bool,
    pub explorer: bool,
    pub shorter_cycle: bool,
    pub corruption: bool,
}

impl Modifiers {
    pub fn read(row: &Row) -> Self {
        let mut m = Self::default();
        for id in ids(row) {
            match id {
                "DashLowCooldown" => m.light_feet = true,
                "OneMoreAbilityCharge" => m.hyperactive = true,
                "OneFreeReroll" => m.rain = true,
                "DayOnly" => m.day = true,
                "NightOnly" => m.night = true,
                "OneChapter" => m.single_chapter = true,
                "EnemiesHealAtDeath" => m.healing_enemies = true,
                "HigherPrices" => m.inflation = true,
                "LessChoices" => m.fewer_choices = true,
                "NoFountains" => m.dry_fountains = true,
                "LessHealing" => m.disease = true,
                "LoseHpWhenNotInCombat" => m.bloodlust = true,
                "NoFeathers" => m.no_feathers = true,
                "NoMinimap" => m.fog = true,
                "StrongerLowLifeEnemies" => m.berserk = true,
                "NoBossTimer" => m.explorer = true,
                "OneLessDayNightCycle" => m.shorter_cycle = true,
                "AllEnemiesTainted" => m.corruption = true,
                // Starting shards, health, Legacy and XP are already in the observed build.
                _ => (),
            }
        }
        if m.day && m.night {
            m.day = false;
            m.night = false;
        }
        m
    }

    pub fn healing(self, name: &str) -> bool {
        !(self.night && matches!(name, "Angel and Demon" | "Adrenaline"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_ids_ignore_unknowns_duplicates_and_conflicting_phases() {
        let read = |s: &str| Modifiers::read(json!({"run_modifiers":s}).as_object().unwrap());
        assert_eq!(
            read("HigherPricesX|DayOnly|NightOnly|New"),
            Modifiers::default()
        );
        assert_eq!(
            read("DayOnly|NoFeathers|DayOnly"),
            read("NoFeathers|DayOnly")
        );
        assert_eq!(
            read("DreamShardsAtStart|MoreStartingHp|MoreExperience|OneLegendaryMOAtStart"),
            Modifiers::default()
        );
        assert_eq!(
            Modifiers::read(json!({"run_modifiers":true}).as_object().unwrap()),
            Modifiers::default()
        );
    }
}
