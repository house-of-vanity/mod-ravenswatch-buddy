use crate::coach::Row;

// https://ravenswatch.wiki.gg/wiki/Melodies
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Melody {
    FairyGodmother,
    Galahad,
    Lady,
    Tortoise,
    Hansel,
    MerryMen,
    GooseGirl,
    Tailor,
    LongJohnSilver,
    LuckyHans,
    Otohime,
    Sheherazad,
}

impl Melody {
    pub fn parse(id: &str) -> Option<Self> {
        use Melody::*;
        Some(match id.strip_suffix("_Melody")? {
            "Lady_Of_The_Lake" => Lady,
            "Turtle" | "Tortoise" => Tortoise,
            "Hansel_&_Gretel" | "Hansel_And_Gretel" => Hansel,
            "Merry_Men" => MerryMen,
            "The_Tailor" | "The_Little_Tailor" => Tailor,
            "Lucky_Hans" => LuckyHans,
            "Otohime" => Otohime,
            "Sherazade" | "Sheherazad" => Sheherazad,
            // Provisional event spellings until seen in recordings.
            "Fairy_Godmother" | "Godmother" | "Godfairy" => FairyGodmother,
            "Galahad" => Galahad,
            "The_Goose_Girl" | "Goose_Girl" | "Goose" => GooseGirl,
            "Long_John_Silver" | "LongJohnSilver" => LongJohnSilver,
            _ => return None,
        })
    }

    pub fn completed(self, row: &Row) -> bool {
        completed(row).any(|m| m == self)
    }

    pub fn for_run(self, row: &Row) -> Info {
        let mut info = self.info();
        let m = crate::modifiers::Modifiers::read(row);
        info.effect = match self {
            Self::Galahad if m.no_feathers && (m.day || m.night) => {
                "No Feathers · Check for healing before taking risks"
            }
            Self::Galahad if m.no_feathers => "Dawn and dusk healing · No Feathers this run",
            Self::Galahad if m.day || m.night => "+1 Feather · Don’t count on a phase change",
            Self::Galahad if m.disease => "+1 Feather · Healing at dawn and dusk",
            Self::LongJohnSilver if m.fog => "Shadowy Fog hides the map",
            Self::Lady if m.dry_fountains => "Double idol DMG · Fountains are empty",
            Self::Hansel if m.explorer => "Damage bonus requires the boss to awaken",
            _ => info.effect,
        };
        info
    }

    pub fn info(self) -> Info {
        use Melody::*;
        let (name, notes, effect) = match self {
            FairyGodmother => (
                "Fairy Godmother",
                4,
                "+1 level · Check talents before upgrading",
            ),
            Galahad => ("Galahad", 4, "+1 feather · Full heal at dawn and dusk"),
            Lady => (
                "Lady of the Lake",
                4,
                "Double fountain Vitality and idol DMG",
            ),
            Tortoise => (
                "Tortoise",
                4,
                "+20% speed · Reconsider trading armor for speed",
            ),
            Hansel => (
                "Hansel and Gretel",
                5,
                "+8 DMG every 20s from awakening until the final fight",
            ),
            MerryMen => (
                "Merry Men",
                5,
                "Locks open freely · Each key gives 150 shards",
            ),
            GooseGirl => (
                "The Goose Girl",
                5,
                "Wind every 10s in combat · Scales with DMG",
            ),
            Tailor => (
                "The Little Tailor",
                5,
                "One consumable per level gained above 6",
            ),
            LongJohnSilver => (
                "Long John Silver",
                6,
                "Plan a route using the revealed Raven Marks",
            ),
            LuckyHans => (
                "Lucky Hans",
                6,
                "Sets need 4 Common, 3 Rare or 2 Epic copies",
            ),
            Otohime => ("Otohime", 6, "The Hourglass of Dreams drains 25% slower"),
            Sheherazad => (
                "Sheherazad",
                6,
                "Sandman Dreams restock once after purchase",
            ),
        };
        Info {
            name,
            notes,
            effect,
        }
    }
}

pub struct Info {
    pub name: &'static str,
    pub notes: u8,
    pub effect: &'static str,
}

fn completed(row: &Row) -> impl Iterator<Item = Melody> + '_ {
    row.get("completed_melodies")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .split('|')
        .filter_map(Melody::parse)
}

pub fn at_limit(row: &Row) -> bool {
    let mut seen = Vec::new();
    for melody in completed(row) {
        if !seen.contains(&melody) {
            seen.push(melody);
            if seen.len() == 3 {
                return true;
            }
        }
    }
    false
}
