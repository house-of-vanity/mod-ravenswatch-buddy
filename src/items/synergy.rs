use super::{Build, Pick, catalog_item, complete, name, set_size};
use crate::coach::item;

// Use one contextual score per offer. Keep conversions ahead of general
// benefits so the explanation describes what the player actually receives.
impl Build<'_> {
    pub(super) fn has(&self, id: &str) -> bool {
        item(self.row, id)
            || self
                .stacks
                .and_then(|s| s.get(id))
                .and_then(|v| v.as_u64())
                .is_some_and(|n| n > 0)
    }

    pub(super) fn set(&self, id: &str) -> bool {
        complete(self.row, id)
    }

    pub(super) fn shaping(&self, id: &'static str) -> Option<Pick> {
        let rarity = match id.strip_prefix("Power_Up_Sandman_")? {
            "Medium_Duplicate_Object" => None,
            "Medium_Duplicate_Common_Object" => Some("Common"),
            "Medium_Duplicate_Rare_Object" => Some("Rare"),
            "Major_Duplicate_Epic_Object" => Some("Epic"),
            _ => return None,
        };
        let mut eligible = 0;
        let mut finishes = 0;
        let mut target = None;
        for (key, value) in self.stacks? {
            let count = value.as_u64()?;
            let item = catalog_item(key)?;
            if count == 0 || rarity.is_some_and(|r| r != item.rarity) {
                continue;
            }
            if let Some(size) = set_size(&item.rarity, self.lucky) {
                eligible += 1;
                target = Some(item.id.as_str());
                if !self.uncertain_set_size && count == size - 1 && !self.coin_overlap(key) {
                    finishes += 1;
                }
            }
        }
        // Only a single eligible type has a predictable outcome. Score
        // the additional copy against this build, including any set bonus.
        if eligible == 1
            && self
                .row
                .get("inventory_status")
                .is_some_and(|s| s == "reconciled")
        {
            let target = target?;
            let copy = self.score(target)?;
            return Some(Pick {
                id,
                score: if finishes == 1 {
                    copy.score.max(96)
                } else {
                    copy.score
                },
                contextual: true,
                copy: Some(target),
                reason: format!("{} · {}", name(target), copy.reason),
            });
        }
        let (score, reason) = if eligible == 0 {
            (0, "No matching object to copy")
        } else if finishes == eligible {
            (96, "Any matching copy finishes a set")
        } else if finishes > 0 {
            (83, "A random copy could finish a set")
        } else {
            (67, "Copy a random matching object")
        };
        Some(Pick {
            id,
            score,
            reason: reason.into(),
            contextual: true,
            copy: None,
        })
    }

    // Estimate the marginal gain for crit-eligible hits. RSMM gives bonuses
    // above base (5% chance and 50% extra damage), in fractions.
    // https://ravenswatch.wiki.gg/wiki/Critical_Chance
    // https://ravenswatch.wiki.gg/wiki/Critical_Damage
    pub(super) fn damage_reward(&self, id: &str) -> Option<(u8, String)> {
        let normalize = |fraction: f64| {
            // Diminishing returns. A 1% increase is worth less than a spare Star.
            (53. + 42. * fraction / (fraction + 0.028)).round() as u8
        };
        // https://ravenswatch.fandom.com/wiki/Consumables
        if id == "Power_Up_Damage" || id.starts_with("Power_Up_Grimoire_Damage_") {
            let power = self.row.get("attack_power")?.as_f64()?;
            if self.wind || power <= -1. {
                return None;
            }
            let amount = super::grimoire(id).map_or(4, |(_, n, _)| n);
            let gain = f64::from(amount) / (1. + power);
            return Some((
                normalize(gain / 100.),
                format!("About +{gain:.1}% relative damage"),
            ));
        }
        let damage =
            id == "Power_Up_Critical_Damage" || id.starts_with("Power_Up_Grimoire_Crit_Damage_");
        if !damage
            && id != "Power_Up_Critical_Chance"
            && !id.starts_with("Power_Up_Grimoire_Crit_Chance_")
        {
            return None;
        }
        let bonus = |key| self.row.get(key)?.as_f64().filter(|v| *v >= 0.);
        let global = 0.05 + bonus("crit_chance")?;
        let extra = 0.50 + bonus("crit_damage")?;
        let mut chance = global;
        let mut target = None;
        if let Some(f) = self.focus {
            let slot = match f.ability {
                "Attack" => "basic",
                "Power" => "primary",
                "Special" => "secondary",
                "Defense" => "defensive",
                "Ultimate" => "ultimate",
                "Dash" => "dash",
                "Trait" => "trait",
                _ => return None,
            };
            if let Some(positive) = bonus(&format!("crit_chance_{slot}")).filter(|v| *v > 0.) {
                // Approximate the build-wide benefit using the observed share.
                chance += (positive.min((1. - global).max(0.)) * f64::from(f.percent)) / 100.;
                target = Some(f.ability);
            }
        }
        // Avoid assuming an overflow conversion ratio above 100%.
        if global >= 1. || extra > 10. {
            return None;
        }
        let amount = super::grimoire(id)
            .map(|(_, n, _)| n)
            .unwrap_or(if damage { 13 } else { 4 });
        let increment = f64::from(amount) / 100.;
        let gain = if damage {
            chance * increment
        } else {
            increment.min(1. - chance) * extra
        };
        let fraction = gain / (1. + chance * extra);
        let score = normalize(fraction);
        let why = if let Some(target) = target {
            format!("Includes {target} crit bonus")
        } else if damage {
            format!("Stronger crits at {:.0}% chance", 100. * global)
        } else {
            format!("More crits at +{:.0}% crit DMG", 100. * extra)
        };
        Some((score, why))
    }

    pub(super) fn synergy(&self, id: &str) -> Option<(u8, String)> {
        let has = |id| self.has(id);
        let skill = |name| self.skills.contains(&name);
        let stat = |key| {
            self.row
                .get(key)
                .and_then(|v| v.as_f64())
                .unwrap_or_default()
        };
        let mirror = has("Convert_Vitality_Into_AP");
        let ogre = has("Damage_Per_Vitality");
        let hide = self.set("Gain_Armor_From_Talents_Rarity");
        let porridge = self.set("Gain_Shield_From_Orbs");
        let moon = has("Defense_To_Damage");
        let defense_sources = self.defense_count
            + [
                "Reduce_Defensive_CD",
                "Defensive_Gain_Charge",
                "Defense_Heal",
                "Reduce_All_Abilities_CD",
                "Clear_Dash_Cooldown_On_Defense",
            ]
            .iter()
            .filter(|x| has(x))
            .count();
        let (score, why) = match id {
            "Primary_Gain_Charge" if has("Charge_To_Damage") => (
                if self.power_damage { 97 } else { 82 },
                "Balor converts the charge to Power damage",
            ),
            "Secondary_Gain_Charge" if has("Charge_To_Damage") => (
                if self.special_damage { 97 } else { 82 },
                "Balor converts the charge to Special damage",
            ),
            "All_Abilities_Gain_Charge" if has("Charge_To_Damage") => {
                (97, "Balor converts both charges to damage")
            }
            "Charge_To_Damage" if has("All_Abilities_Gain_Charge") => {
                (94, "Trade both Effigy charges for burst damage")
            }
            "Dash_Apply_Vulnerable"
                if self.set("Primary_Gain_Charge") && !self.statuses.contains("Vulnerable") =>
            {
                (94, "Vulnerable also fuels Flaming Pearl")
            }
            "Primary_Gain_Charge"
                if self.power_damage && self.statuses.len() >= 2 && !self.set(id) =>
            {
                (93, "Build toward Pearl’s bonus per debuff")
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge"
                if skill("Bold Strike") && (skill("Deafening Cry") || skill("Raijin Axe")) =>
            {
                (96, "Repeat Defense into a Bold Strike finisher")
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge"
                if skill("Grace of Heaven") && skill("Celestial Wrath") =>
            {
                (95, "Cycle Sacred spells to recharge Trait lightning")
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge"
                if skill("Acrobatics") && (skill("Shard Blades") || skill("Dream Scimitars")) =>
            {
                (93, "Jump through enemies to recharge Enchantment")
            }
            "Reduce_Primary_CD" | "Primary_Gain_Charge"
                if skill("Double Shock") && skill("Eruption") =>
            {
                (95, "Repeat twin explosive shockwaves")
            }
            "Damage_Attack" if skill("Dual Lances") && skill("Strafe") => {
                (96, "Strafe fires double lances during Defense")
            }
            "Damage_Special"
                if skill("Lightning Storm") || skill("Fire Barrage") || skill("Frost Arcane") =>
            {
                (93, "Arcane spells scale with Special")
            }
            "Damage_Power"
                if skill("Brambles Whirlwind")
                    || skill("Shooting Stars")
                    || skill("Freezing Stones") =>
            {
                (93, "Nature spells scale with Power")
            }
            "Damage_Attack" if skill("Chorus") => (95, "Chorus fires Attack notes from Special"),
            "Damage_Attack" if skill("Razor Tail") => (95, "Razor Tail scales with Attack damage"),
            "Damage_Attack" if skill("Ice Cores") => (95, "Ice Cores fire Attacks when consumed"),
            "Damage_Power" if skill("Ch'i Outburst") => (95, "The charged beam scales with Power"),
            "Damage_Power" if skill("Power Dive") => {
                (95, "Defense triggers Power through Power Dive")
            }
            "Damage_Power" if skill("Injection") => (95, "Special plants a Power explosion"),
            "Damage_Power" if skill("Lucky Shot") => (94, "Lucky Shot can turn Attacks into Power"),
            "Damage_Special" if skill("Explosive Rush") => {
                (94, "Three combo points trigger Special on Power")
            }
            "Damage_Special" if skill("Grand Finale") || skill("Acoustic Pulses") => {
                (92, "Boost direct damage from the Special zone")
            }
            "Reduce_Secondary_CD" | "Secondary_Gain_Charge" if skill("Chorus") => {
                (91, "Cast Special more often for Chorus notes")
            }
            "Reduce_Secondary_CD" | "Secondary_Gain_Charge"
                if skill("Sforzando") && skill("Explosive Blast") =>
            {
                (93, "Special triggers a damaging Defense")
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge" if skill("Razor Tail") => {
                (93, "Use Defense for more Razor Tail strikes")
            }
            "Primary_Gain_Charge" if skill("Airbender") && skill("Focused Strikes") => {
                (94, "Bank another focused Power chain")
            }
            "Reduce_Primary_CD" if skill("Airbender") && skill("Focused Strikes") => {
                (96, "Repeat focused Power chains on one target")
            }
            "Damage_Power" if skill("Airbender") && skill("Focused Strikes") => {
                (95, "Boost every hit of your focused Power chain")
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge"
                if skill("Blind Shots") && skill("Bullet Ballet") =>
            {
                (96, "Fire ricocheting Defense volleys more often")
            }
            "Damage_Per_Vitality" if skill("Thirst for Immortality") && stat("vitality") < 0.50 => {
                (84, "Ogre Blood scales with the quest’s Vitality")
            }
            "Damage_Per_Legendary_Skill" | "Defense_Heal" | "Reduce_All_Abilities_CD"
                if skill("Trinity") =>
            {
                (97, "Merlin’s Trinity quest · +2 Stars")
            }
            "Upgrade_All_Talents_Once"
                if has("Damage_Per_Legendary_Skill") && self.upgradeable.is_some_and(|n| n > 0) =>
            {
                (95, "Legendary upgrades fuel Excalibur")
            }
            "Power_Up_Sandman_Major_Upgrade_Talent_To_Legendary"
                if has("Damage_Per_Legendary_Skill") && self.upgradeable? > 0 =>
            {
                (96, "Legendary upgrade adds 10 DMG via Excalibur")
            }
            "Damage_Per_Legendary_Skill" if has("Upgrade_All_Talents_Once") && self.early => {
                (81, "Sun Crown improves future talent quality")
            }
            "Defense_To_Damage" if defense_sources >= 2 => {
                return Some((
                    (82 + 3 * defense_sources.min(5) as u8).min(96),
                    format!("{defense_sources} Defense sources fuel Moonstone"),
                ));
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge" if skill("Water Communion") => {
                (95, "Defense resets Special with Water Communion")
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge"
                if skill("Strafe") || skill("Power Dive") =>
            {
                (
                    93,
                    if skill("Strafe") {
                        "Defense fires successive Attacks"
                    } else {
                        "Defense triggers Power Dive"
                    },
                )
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge" | "Defense_Heal" if moon => {
                (91, "Defense gear adds Moonstone DMG")
            }
            "Reduce_Defensive_CD" | "Defensive_Gain_Charge" if self.defense_count >= 2 => {
                (88, "Trigger your Defense talents more often")
            }
            "Defense_To_Damage" if has("Reduce_Defensive_CD") || has("Defensive_Gain_Charge") => {
                (78, "Your Defense gear adds Moonstone DMG")
            }
            "Damage_Per_Vitality" if (0.50..=10.).contains(&stat("vitality")) => {
                let dmg = (stat("vitality") * 100.).round() as u16 / 10;
                return Some((
                    (78 + 2 * dmg.min(9)) as u8,
                    format!("About +{dmg} DMG per copy from Vitality"),
                ));
            }
            "Damage_Per_Vitality" if has("Increase_Vitality_Reduce_Crit_Chance") => {
                (87, "Cauldron’s 60 Vitality fuels Ogre Blood")
            }
            "Damage_Per_Vitality" if has("Vitality_Per_Health_Globe") || skill("Life Essence") => {
                (80, "Vitality gains build Ogre Blood DMG")
            }
            "Increase_Vitality_Reduce_Crit_Chance" if mirror && !self.fragile => {
                (94, "Mirror adds 30 DMG · 25% less healing")
            }
            "Increase_Vitality_Reduce_Crit_Chance" if ogre && !self.fragile => {
                (81, "+6 DMG per Ogre Blood · 25% less healing")
            }
            "Convert_Vitality_Into_AP"
                if !self.fragile
                    && (stat("vitality") >= 0.5 || has("Increase_Vitality_Reduce_Crit_Chance")) =>
            {
                (92, "High Vitality adds DMG but grants half HP")
            }
            "Vitality_Per_Health_Globe" if (mirror || ogre) && !self.late => {
                (91, "Orb Vitality now also builds DMG")
            }
            "Avoid_Death_Once_Per_Chapter" if mirror || ogre => {
                (94, "Death protection and Vitality for DMG")
            }
            "Power_Up_Vitality" if mirror => (92, "Mirror turns Vitality into DMG too"),
            "Power_Up_Vitality" if ogre => (79, "Vitality builds toward Ogre Blood DMG"),
            "Power_Up_Vitality" if skill("Heart Ties") => (78, "Share Vitality with your dummies"),
            _ if id.starts_with("Power_Up_Grimoire_Vitality_") && mirror => {
                let gain = super::grimoire(id)?.1 / 2;
                return Some((94, format!("Mirror · +{gain} DMG as well as health")));
            }
            _ if id.starts_with("Power_Up_Grimoire_Vitality_") && ogre => {
                (84, "Vitality adds health and Ogre Blood DMG")
            }
            "Armor_Per_Object" if hide => (90, "Green Armor feeds Dragon Hide DMG"),
            "Gain_Armor_From_Talents_Rarity"
                if skill("Rampart")
                    || skill("Hardened Skin")
                    || skill("Stone Monkey")
                    || has("Armor_Per_Object") =>
            {
                (77, "Finish Dragon Hide to convert armor to DMG")
            }
            _ if hide && (id == "Power_Up_Armor" || id.starts_with("Power_Up_Grimoire_Armor_")) => {
                (91, "Dragon Hide also grants 40% of armor as DMG")
            }
            "Increase_Shield" | "Gain_Shield_From_Orbs" | "Power_Up_Sandman_Minor_Shield"
                if skill("Flux Capacitor") =>
            {
                (90, "Shield enables Power on all nearby dummies")
            }
            "Increase_Shield" | "Power_Up_Sandman_Minor_Shield" if porridge => {
                (88, "Activate Porridge’s +30 DMG while shielded")
            }
            "Healing_Effect" if has("Curse_Life_On_Hit") => (82, "Boost Black Lotus lifesteal"),
            "Healing_Effect"
                if has("Defense_Heal")
                    || self.skills.iter().any(|name| {
                        crate::heroes::heals_heroes(name)
                            && (self.rules.healing(name)
                                || (*name == "Adrenaline" && skill("Shapeshifter")))
                    }) =>
            {
                (80, "Boost healing from your abilities")
            }
            "Healing_Effect" if self.set("Gain_Passive_Heal") => {
                (81, "Heal to full for Queen of Hearts DMG")
            }
            "Reduce_Primary_CD" if has("Curse_Increase_Power_Damage_And_Cooldown") => {
                (95, "Offset Nightmare Thorn’s longer cooldown")
            }
            "Reduce_Secondary_CD" if has("Curse_Increase_Special_Damage_And_Cooldown") => {
                (95, "Offset Nightmare Ichor’s longer cooldown")
            }
            "Curse_Increase_Power_Damage_And_Cooldown" if skill("Power Dive") => {
                (93, "Defense can trigger Power despite longer cooldown")
            }
            "Curse_Increase_Power_Damage_And_Cooldown"
                if self.power_damage && self.power_reduced =>
            {
                (91, "+100% Power DMG · slower recharge")
            }
            "Curse_Increase_Special_Damage_And_Cooldown"
                if self.special_damage && (self.special_reduced || skill("Water Communion")) =>
            {
                (91, "+100% Special DMG · slower recharge")
            }
            "Collection_To_Damage" => {
                let sets = self
                    .stacks?
                    .keys()
                    .filter(|key| {
                        self.set(key)
                            && catalog_item(key).is_some_and(|i| {
                                matches!(i.rarity.as_str(), "Common" | "Rare")
                                    || i.rarity == "Epic" && self.set("Collection_To_Damage")
                            })
                    })
                    .count();
                if sets == 0 {
                    return None;
                }
                return Some((
                    80 + 4 * sets.min(4) as u8,
                    format!("+{} DMG from sets · +1 Star", 6 * sets),
                ));
            }
            "AP_For_Dream_Shards_Stack" if skill("Raijin Axe") => {
                (83, "Shard spending scales both Egg and Raijin Axe")
            }
            "Double_Shard"
                if !self.fragile
                    && !self.late
                    && (has("AP_For_Dream_Shards_Stack") || has("Curse_Stack_Shard_Quest")) =>
            {
                (86, "More shards · lose them at Death’s Door")
            }
            "Power_Up_Sandman_Minor_Reroll" if has("Reroll_To_Dream_Shards") && !self.late => {
                (83, "Spend the Star for Leprechaun Coin shards")
            }
            _ if has("Reroll_To_Dream_Shards")
                && !self.late
                && (id.starts_with("Power_Up_Grimoire_Reroll_")
                    || id.starts_with("Power_Up_Astral_Reroll_")) =>
            {
                (87, "Spent Stars also earn Leprechaun Coin shards")
            }
            _ => return None,
        };
        Some((score, why.into()))
    }

    // At two converted charges another additive +100% gives at most a third
    // more damage per cast, at +50% cooldown. Extra triggers change this trade.
    fn converted_charges(&self, id: &str) -> u64 {
        if !self.has("Charge_To_Damage") {
            return 0;
        }
        let count = self
            .stacks
            .and_then(|s| s.get(id))
            .and_then(|v| v.as_u64())
            .unwrap_or_default();
        count.saturating_add(
            u64::from(self.has("All_Abilities_Gain_Charge")) + u64::from(self.rules.hyperactive),
        )
    }

    pub(super) fn conflict(&self, id: &str) -> Option<(u8, &'static str)> {
        Some(match id {
            "Damage_Special" | "Curse_Increase_Special_Damage_And_Cooldown"
                if self.piper_field_only =>
            {
                (18, "No direct Special damage in this build")
            }
            "Secondary_Gain_Charge" if self.piper_field_only && self.has("Charge_To_Damage") => {
                (18, "Balor removes the extra field charge")
            }
            "Charge_To_Damage"
                if self.piper_field_only
                    && self.has("Secondary_Gain_Charge")
                    && !self.has("Primary_Gain_Charge")
                    && !self.has("All_Abilities_Gain_Charge")
                    && !self.rules.hyperactive =>
            {
                (15, "Lose field charges without direct Special DMG")
            }
            "Curse_Increase_Power_Damage_And_Cooldown"
                if self.converted_charges("Primary_Gain_Charge") >= 2
                    && !self.skills.iter().any(|name| {
                        matches!(
                            *name,
                            "Power Dive" | "Lucky Shot" | "Injection" | "Floral Dodge"
                        )
                    }) =>
            {
                (48, "Balor already boosts Power · +50% cooldown")
            }
            "Curse_Increase_Special_Damage_And_Cooldown"
                if self.converted_charges("Secondary_Gain_Charge") >= 2
                    && !self.skills.iter().any(|name| {
                        matches!(*name, "Water Communion" | "Explosive Rush" | "Leaping Dash")
                    }) =>
            {
                (48, "Balor already boosts Special · +50% cooldown")
            }
            "Reduce_Dash_CD"
                if self.has("Clear_Dash_Cooldown_On_Defense")
                    && (self.power || self.special || self.defense) =>
            {
                (68, "Seven-league Boots already reset Dash")
            }
            "Reduce_Secondary_CD" if self.skills.contains(&"Water Communion") => {
                (68, "Water Communion already resets Special")
            }
            "Move_Speed_Reduced_Armor" if self.set("Gain_Armor_From_Talents_Rarity") => {
                (18, "Losing armor also costs Dragon Hide DMG")
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{rank, winner};
    use serde_json::{Value, json};

    fn pick(row: Value, choices: &[&str]) -> crate::items::Pick {
        let ids = choices.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut picks = rank(row.as_object().unwrap(), &ids).unwrap();
        assert!(winner(&picks).is_some(), "{picks:?}");
        picks.remove(0)
    }

    #[test]
    fn wukong_chain_prefers_repeat_casts_until_balor_converts_charges() {
        let mut r = json!({"hero_name":"Sun Wukong","held_talents":"PowerExtraTargets|PowerHold","power_cooldown_multiplier":0.75});
        let choices = ["Primary_Gain_Charge", "Reduce_Primary_CD", "Reduce_Dash_CD"];
        assert!(pick(r.clone(), &choices).reason.contains("focused"));
        r["active_items"] = json!("Charge_To_Damage");
        let p = pick(r, &choices);
        assert!(p.reason.contains("Balor"));
    }

    #[test]
    fn defense_and_moonstone_work_in_both_directions() {
        let mut r = json!({"hero_name":"Beowulf","held_talents":"DefenseDash|AttackFlurry"});
        let p = pick(
            r.clone(),
            &[
                "Defense_To_Damage",
                "Increase_Damage_To_Boss_And_Ignore_Resistance",
            ],
        );
        assert!(p.reason.contains("2 Defense"));
        r["active_items"] = json!("Defense_To_Damage");
        assert!(
            pick(r, &["Reduce_Defensive_CD", "Reduce_Dash_CD"])
                .reason
                .contains("Moonstone")
        );
    }

    #[test]
    fn trinity_values_only_the_three_quest_objects() {
        let r = json!({"hero_name":"Merlin","held_talents":"TraitQuestGainCharge","talent_count":1,"talent_tiers":"TraitQuestGainCharge=0"});
        for id in [
            "Defense_Heal",
            "Reduce_All_Abilities_CD",
            "Damage_Per_Legendary_Skill",
        ] {
            let p = pick(r.clone(), &["Upgrade_All_Talents_Once", id]);
            assert!(p.reason.contains("Trinity"));
        }
        assert_eq!(
            pick(
                json!({"hero_name":"Merlin"}),
                &["Defense_Heal", "Upgrade_All_Talents_Once"]
            )
            .id,
            "Upgrade_All_Talents_Once"
        );
    }

    #[test]
    fn conversion_rewards_require_evidence_and_respect_melody() {
        let choices = ["Power_Up_Armor", "Power_Up_Damage", "Power_Up_Vitality"];
        let mut r = json!({"item_stacks":{"Gain_Armor_From_Talents_Rarity":3},"pending_melody":"Lucky_Hans_Melody"});
        assert_eq!(pick(r.clone(), &choices).id, "Power_Up_Damage");
        r["completed_melodies"] = json!("Lucky_Hans_Melody");
        assert!(pick(r.clone(), &choices).reason.contains("Dragon Hide"));
        r["active_items"] = json!("Convert_Vitality_Into_AP");
        assert!(pick(r, &choices).reason.contains("Mirror"));
    }

    #[test]
    fn crit_tradeoff_changes_with_build_and_tier() {
        let choices = ["Power_Up_Critical_Chance", "Power_Up_Critical_Damage"];
        for (chance, damage, best) in [(0., 0., 0), (0.3, 0., 1), (0.3, 1., 0)] {
            let p = pick(json!({"crit_chance":chance,"crit_damage":damage}), &choices);
            assert_eq!(p.id, choices[best]);
        }
        let mut r = json!({"crit_chance":0.05,"crit_damage":0.,"crit_chance_primary":0.4});
        assert_eq!(pick(r.clone(), &choices).id, choices[0]);
        r["combat_run"] = json!(1);
        for (k, v) in [
            ("dealt_power", 2000),
            ("enemy_damage_power", 2000),
            ("enemy_hits_power", 80),
            ("recent_damage_power", 2000),
            ("recent_hits_power", 80),
            ("recent_burst_power", 40),
        ] {
            r[k] = json!(v);
        }
        let p = pick(r, &choices);
        assert!(p.id == choices[1] && p.reason.contains("Power"));
        let r = json!({"crit_chance":0.05,"crit_damage":0.});
        let b = Build::from(r.as_object().unwrap());
        assert!(
            b.score("Power_Up_Grimoire_Crit_Chance_High").unwrap().score
                > b.score("Power_Up_Grimoire_Crit_Chance_Low").unwrap().score
        );
    }

    #[test]
    fn damage_and_crit_rewards_compare_marginal_gains() {
        let options = [
            "Power_Up_Damage",
            "Power_Up_Critical_Chance",
            "Power_Up_Critical_Damage",
        ];
        let mut r = json!({"crit_chance":0.0,"crit_damage":0.0,"attack_power":0.1});
        assert_eq!(pick(r.clone(), &options).id, options[0]);
        r["attack_power"] = json!(1.8);
        assert_eq!(pick(r.clone(), &options).id, options[1]);
        r["crit_chance"] = json!(0.40);
        assert_eq!(pick(r, &options).id, options[2]);
    }

    #[test]
    fn shaping_distinguishes_possible_from_certain_sets() {
        let id = "Power_Up_Sandman_Major_Duplicate_Epic_Object";
        let mut r = json!({"item_stacks":{"Reduce_Primary_CD":2,"Damage_Attack":1}});
        let reason = |r: &Value| {
            Build::from(r.as_object().unwrap())
                .score(id)
                .unwrap()
                .reason
        };
        assert!(reason(&r).contains("Any matching"));
        r["item_stacks"]["Reduce_Dash_CD"] = json!(1);
        assert!(reason(&r).contains("could"));
        r["melody_seen"] = json!(true);
        assert!(!reason(&r).contains("finish"));
        assert!(Build::from(&crate::coach::Row::new()).score(id).is_none());
    }

    #[test]
    fn avoid_redundant_resets_but_keep_set_payoff() {
        let mut r = json!({"hero_name":"Melusine","held_talents":"DefenseImproveSpecial"});
        let choices = ["Reduce_Secondary_CD", "Reduce_Defensive_CD"];
        assert_eq!(pick(r.clone(), &choices).id, choices[1]);
        r["item_stacks"] = json!({"Reduce_Secondary_CD":2});
        let b = Build::from(r.as_object().unwrap());
        assert!(
            b.score("Reduce_Secondary_CD")
                .unwrap()
                .reason
                .contains("Set 3/3")
        );
    }

    #[test]
    fn prophecy_counts_only_completed_eligible_sets() {
        let r = json!({"item_stacks":{"Reduce_Dash_CD":3,"Damage_Attack":4,"Defense_To_Damage":5,"Damage_Special":3}});
        assert!(
            pick(r, &["Collection_To_Damage", "AP_For_Dream_Shards_Stack"])
                .reason
                .contains("+12 DMG")
        );
    }

    #[test]
    fn verified_mirror_grimoire_keeps_the_amount_and_explanation() {
        let mut r = json!({"selection_screen":"SelectionMenu","item_menu":1,"selection_kind":"item_or_reward",
            "stock_probe":"Power_Up_Grimoire_Damage_High|Power_Up_Grimoire_Vitality_High",
            "stock_sources":"owner_resource|owner_resource","active_items":"Convert_Vitality_Into_AP"});
        let advice = crate::item_coach::room_pick(r.as_object().unwrap()).unwrap();
        assert!(advice.detail.contains("+32 Vitality") && advice.detail.contains("+16 DMG"));
        r["stock_sources"] = json!("owner_resource|unknown");
        assert!(crate::item_coach::room_pick(r.as_object().unwrap()).is_none());
    }

    #[test]
    fn healing_takes_priority_only_when_hurt() {
        let mut r = json!({"selection_screen":"SelectionMenu","item_menu":1,"selection_kind":"item_or_reward",
            "stock_probe":"Power_Up_Heal|Power_Up_Vitality","stock_sources":"owner_resource|owner_resource",
            "active_items":"Convert_Vitality_Into_AP","hp":20,"max_hp":100});
        let title = |r: &Value| {
            crate::item_coach::reward_pick(r.as_object().unwrap())
                .unwrap()
                .title
        };
        assert!(title(&r).contains("Gingerbread Man"));
        r["hp"] = json!(100);
        assert!(title(&r).contains("Golden Apple"));
    }
}

#[cfg(test)]
mod interactions {
    use super::*;
    use serde_json::{Value, json};
    fn score(row: &Value, id: &'static str) -> super::super::Pick {
        Build::from(row.as_object().unwrap()).score(id).unwrap()
    }

    #[test]
    fn piper_chorus_is_attack_damage_but_special_cooldown() {
        let mut r = json!({"hero_name":"Pied Piper","held_talents":"AttackMoveSpeed|SpecialSendsAttacks","talent_count":2});
        let jack = "Damage_Special";
        let ichor = "Curse_Increase_Special_Damage_And_Cooldown";
        assert!(score(&r, "Damage_Attack").reason.contains("Chorus"));
        assert!(score(&r, "Reduce_Secondary_CD").reason.contains("Chorus"));
        assert!(score(&r, jack).score < score(&r, "Reduce_Secondary_CD").score);
        assert!(score(&r, ichor).reason.contains("No direct"));
        assert!(!crate::heroes::piper_matches("Chorus", "Special"));
        r["talent_count"] = json!(3);
        assert!(!score(&r, jack).reason.contains("No direct"));
        r["held_talents"] = json!("AttackMoveSpeed|SpecialSendsAttacks|SecondaryExplosiveZone");
        assert!(score(&r, jack).score > score(&r, "Reduce_Secondary_CD").score);
        assert!(score(&r, ichor).score > 50);
    }

    #[test]
    fn two_button_spells_scale_with_merlins_school() {
        for (key, school) in [
            ("SpecialPowerLightning", "Special"),
            ("PowerSpecialVulnerable", "Power"),
            ("DefenseSpecialIgnite", "Defense"),
        ] {
            let r = json!({"hero_name":"Merlin","held_talents":key});
            let b = Build::from(r.as_object().unwrap());
            assert_eq!(b.power_damage, school == "Power");
            assert_eq!(b.special_damage, school == "Special");
            assert_eq!(b.defense, school == "Defense");
        }
    }

    #[test]
    fn attack_input_can_produce_power_damage_and_vice_versa() {
        for (hero, key, card) in [
            ("Sun Wukong", "AttackBeam", "Damage_Power"),
            ("Juliet", "AttackPower", "Damage_Power"),
            ("Juliet", "AttackIgnite", "Damage_Attack"),
            ("The Snow Queen", "SpecialIcicles", "Damage_Attack"),
            ("Carmilla", "PowerSpecialBomb", "Damage_Power"),
        ] {
            let r = json!({"hero_name":hero,"held_talents":key});
            for id in ["Damage_Attack", "Damage_Power", "Damage_Special"] {
                assert_eq!(score(&r, id).score >= 90, id == card, "{hero} {key} {id}");
            }
        }
    }

    #[test]
    fn kintaro_loop_rewards_skull_and_adder_stone() {
        let r = json!({"hero_name":"Kintaro","held_talents":"AttackQuestLightning|DefenseAttackBlock|DefenseDealsDamage"});
        for id in ["Reduce_Defensive_CD", "Defensive_Gain_Charge"] {
            let p = score(&r, id);
            assert!(p.reason.contains("Bold Strike"));
            assert!(p.score > score(&r, "Reduce_Secondary_CD").score);
        }
    }

    #[test]
    fn bleed_payoffs_are_not_bleed_sources() {
        let mut r =
            json!({"hero_name":"Carmilla","held_talents":"PowerBleedCrit|PassiveCriticalBleed"});
        let statuses = |r: &Value| Build::from(r.as_object().unwrap()).statuses;
        assert!(statuses(&r).is_empty());
        r["held_talents"] = json!("PowerBleedCrit|AttackBleed|DefenseAoeBleed");
        assert_eq!(statuses(&r).len(), 1);
        r["active_items"] = json!("Dash_Apply_Vulnerable");
        assert_eq!(statuses(&r).len(), 2);
        assert!(score(&r, "Primary_Gain_Charge").reason.contains("debuff"));
    }

    #[test]
    fn balor_tradeoff_uses_only_same_slot_charges_and_allows_free_triggers() {
        let mut r = json!({"hero_name":"Melusine","held_talents":"PowerCore",
            "active_items":"Charge_To_Damage|All_Abilities_Gain_Charge",
            "item_stacks":{"Secondary_Gain_Charge":3}});
        let thorn = "Curse_Increase_Power_Damage_And_Cooldown";
        assert!(score(&r, thorn).score > 50);
        r["item_stacks"]["Primary_Gain_Charge"] = json!(1);
        assert!(score(&r, thorn).score < 50);
        r["held_talents"] = json!("PowerCore|DefensePower");
        assert!(score(&r, thorn).reason.contains("Defense"));
    }
}
