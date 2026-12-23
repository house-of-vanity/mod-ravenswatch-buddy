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

// Objects/Melodies entity GUID, template stem and recording identifier.
pub(crate) const RESOURCES: &[(u128, &str, &str)] = &[
    (
        0x1f8363450d4b9d4a9bd5ef4efae46c7b,
        "Instant_Level_Up",
        "Fairy_Godmother_Melody",
    ),
    (
        0xd74b15932844974c8ac874e1575ac8f3,
        "Power_Up_Level_Max",
        "The_Tailor_Melody",
    ),
    (
        0x8e39850c20f70d4e8976e964bf56f4a1,
        "Increase_Move_Speed_At_Day",
        "Turtle_Melody",
    ),
    (
        0x5eb132959ec7de4bb19611ac926140f2,
        "Slow_Hourglass_Flow",
        "Otohime_Melody",
    ),
    (
        0x390f6d753f4da64397a4cd42b03d84e4,
        "Increase_Fountain_Effect",
        "Lady_Of_The_Lake_Melody",
    ),
    (
        0xa1ce4719ced3564cb6c1780fb4b4c7e2,
        "Refill_Sandman_Dreams",
        "Sherazade_Melody",
    ),
    (
        0xfbd02d0e4f962942b6df6f2d8521021a,
        "Grant_Damage_Overtime",
        "Hansel_And_Gretel_Melody",
    ),
    (
        0xeeb9b5b237666f4babe0c686efd464ff,
        "Reduce_MO_Per_Collection",
        "Lucky_Hans_Melody",
    ),
    (
        0xaa26da2300c9814da9d936b65f2c4418,
        "Deal_Damage_Around",
        "The_Goose_Girl_Melody",
    ),
    (
        0x3aad65b7e8682c48b1d9e81ebb0c2bda,
        "Reveal_Map",
        "Long_John_Silver_Melody",
    ),
    (
        0x81b92a3b8b658e41919c36bba7de848a,
        "Fully_Heal",
        "Galahad_Melody",
    ),
    (
        0x6d6b4135c454104dad62d371c7306295,
        "Remove_Key_Requirement",
        "Merry_Men_Melody",
    ),
];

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

pub(crate) fn completed(row: &Row) -> impl Iterator<Item = Melody> + '_ {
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
