use crate::coach::Row;

pub(crate) struct Corpse {
    pub reward: &'static str,
    pub health_cost: bool,
    field: Option<(&'static str, f64, &'static str)>,
}

impl Corpse {
    pub(crate) fn parse(id: &str) -> Option<Self> {
        let offer = id.strip_prefix("Refugee_Scenario_Corpse_Reward_Rand_")?;
        let (reward, health_cost) = if let Some(name) = offer.strip_suffix("_Lose_Health") {
            (name, true)
        } else {
            (offer.strip_suffix("_Vulnerable")?, false)
        };
        let (reward, field) = match reward {
            "Reroll" => ("Star of Fate", Some(("rerolls", 1., "Star of Fate"))),
            "DS" => ("Dream Shards", Some(("shards", 1., "shards"))),
            "Armor" => ("Armor", Some(("armor", 1., "Armor"))),
            "Dmg" => ("Damage", Some(("attack_power", 100., "% damage"))),
            "Vitality" => ("Vitality", Some(("vitality", 100., "Vitality"))),
            "PowerUp" => ("Consumable", None),
            _ => return None,
        };
        Some(Self {
            reward,
            health_cost,
            field,
        })
    }

    pub(super) fn outcome(&self, before: &Row, after: &Row) -> Option<String> {
        let difference = |key: &str| Some(after.get(key)?.as_f64()? - before.get(key)?.as_f64()?);
        let gain = self.field.and_then(|(key, scale, unit)| {
            let value = (difference(key)? * scale).round();
            if value <= 0. || (key == "rerolls" && value != 1.) {
                return None;
            }
            let space = if unit.starts_with('%') { "" } else { " " };
            Some(format!("+{value:.0}{space}{unit}"))
        });
        // Closing the dialogue or receiving an unobserved status proves no outcome.
        let effect = if self.health_cost && difference("hp")? < -0.5 {
            // Reject unrelated damage on the first frame after a cancelled gamble.
            let lost = -difference("hp")?;
            let max = before.get("max_hp")?.as_f64()?;
            if gain.is_some()
                || difference("max_hp")? != 0.
                || ![0.25, 0.35, 0.50]
                    .iter()
                    .any(|fraction| (lost - max * fraction).abs() <= 1.)
            {
                return None;
            }
            format!("-{lost:.0} HP")
        } else {
            gain?
        };
        Some(format!("Corpse · {effect}"))
    }
}

#[test]
fn archived_corpse_rewards_preserve_both_risk_types() {
    for (id, label) in [
        ("Armor", "Armor"),
        ("DS", "Dream Shards"),
        ("Dmg", "Damage"),
        ("PowerUp", "Consumable"),
        ("Reroll", "Star of Fate"),
        ("Vitality", "Vitality"),
    ] {
        for (risk, health) in [("Lose_Health", true), ("Vulnerable", false)] {
            let resource = format!("Refugee_Scenario_Corpse_Reward_Rand_{id}_{risk}");
            let offer = Corpse::parse(&resource).unwrap();
            assert_eq!(offer.reward, label);
            assert_eq!(offer.health_cost, health);
        }
    }
}
