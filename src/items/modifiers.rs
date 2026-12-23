use super::Build;

impl Build<'_> {
    // A close Dash choice can favor a new debuff over redundant protection.
    // Only break an existing tie. Never displace a higher-scoring offer.
    pub(super) fn dash_tie(&self, picks: &mut [super::Pick]) {
        let row = self.row;
        if !self.rules.light_feet
            || self.risk > 0.
            || self.statuses.contains("Vulnerable")
            || self.has("Dash_Apply_Vulnerable")
            || crate::coach::party(row)
            || row.contains_key("transformed_hero")
            || row
                .get("inventory_status")
                .is_none_or(|s| s != "reconciled")
            || self.stacks.is_none()
            || !["hero_count", "game_session_size"]
                .iter()
                .all(|k| row.get(*k).is_some_and(|v| v == 1))
            || row
                .get("revives")
                .and_then(|v| v.as_u64())
                .is_none_or(|n| n < 2)
            || row
                .get("hp")
                .and_then(|v| v.as_f64())
                .zip(row.get("max_hp").and_then(|v| v.as_f64()))
                .is_none_or(|(hp, max)| hp <= 0. || hp != max)
        {
            return;
        }
        let leaders = super::top_choices(picks);
        if leaders.len() < 2
            || leaders.iter().any(|p| {
                !matches!(
                    p.id,
                    "Dash_Apply_Vulnerable"
                        | "Dash_Heal_For_Damage_Taken"
                        | "Avoid_Death_Once_Per_Chapter"
                ) || p.score >= 99
            })
        {
            return;
        }
        if let Some(i) = leaders.iter().position(|p| p.id == "Dash_Apply_Vulnerable") {
            picks[i].score += 1;
            picks[i].reason = "Light Feet · Full health, Dash to apply Vulnerable".into();
            picks.swap(0, i);
        }
    }

    // Adjust the best ordinary explanation once, before conflicts and set bonuses.
    // These are relative preferences, not estimates of hidden game multipliers.
    pub(super) fn modifier_fit(&self, id: &str, points: u8) -> Option<(u8, &'static str)> {
        let m = self.rules;
        let floor = |n, why| (points < n).then_some((n, why));
        let cap = |n, why| (points > n).then_some((n, why));
        match id {
            "Extra_MO_Choice" if m.fewer_choices => {
                floor(96, "Recover a missing object choice · +2 Stars")
            }
            "Charge_To_Damage" if m.hyperactive && !self.piper_field_only => floor(
                94,
                "Trade Hyperactive’s Power and Special charges for damage",
            ),
            "Reduce_All_Abilities_CD" if m.hyperactive => {
                floor(92, "Recharge Hyperactive’s extra ability charges")
            }
            "Reduce_Dash_CD" | "Clear_Dash_Cooldown_On_Defense" if m.light_feet => {
                cap(40, "Light Feet already gives a short Dash cooldown")
            }
            "Dash_Apply_Vulnerable" if m.light_feet => {
                floor(94, "Light Feet · Dash through foes to reapply Vulnerable")
            }
            "Dash_Crit_Chance" if m.light_feet => {
                floor(88, "Light Feet · Refresh crit chance after Dash")
            }
            "Dash_Deal_Damage" if m.light_feet => {
                floor(85, "Light Feet · Hit enemies with repeated Dashes")
            }
            "Dash_Heal_For_Damage_Taken" if m.light_feet && !m.disease => {
                floor(94, "Light Feet · Dash soon after taking a hit")
            }
            "Kill_Low_Life_Enemies" if m.berserk => {
                floor(95, "Finish wounded foes before their strongest hits")
            }
            "Kill_Low_Life_Enemies" if m.healing_enemies => {
                floor(87, "Finish wounded foes before a nearby kill heals them")
            }
            "Kill_Low_Life_Enemies" if m.corruption => {
                floor(86, "Execute wounded corrupted enemies and elites")
            }
            "Clamp_High_Damage" if m.berserk || m.corruption => {
                floor(90, "Limit burst damage from stronger enemies")
            }
            "Avoid_Death_Once_Per_Chapter" if m.no_feathers => {
                Some((99, "Prevent a lethal hit without spending a Feather"))
            }
            "Curse_Lose_Life_Gain_Damage" if m.bloodlust => {
                cap(4, "Bloodlust already drains health between fights")
            }
            "Gain_Passive_Heal" if m.bloodlust => Some((
                points.max(86),
                "Offset part of Bloodlust’s drain between fights",
            )),
            "Gain_Passive_Heal" if m.dry_fountains && !m.disease => {
                floor(83, "Recover between fights without fountains")
            }
            "Increase_Shield" | "Gain_Shield_From_Orbs" | "Power_Up_Sandman_Minor_Shield"
                if m.disease =>
            {
                floor(85, "Shields protect you despite reduced healing")
            }
            "Gain_Passive_Heal"
            | "Gain_Regeneration_On_Low_Life"
            | "Defense_Heal"
            | "Dash_Heal_For_Damage_Taken"
                if m.disease && !(id == "Defense_Heal" && self.skills.contains(&"Trinity")) =>
            {
                cap(if self.fragile { 85 } else { 72 }, "Disease halves healing")
            }
            "Power_Up_Heal" | "Power_Up_Sandman_Minor_Heal" if m.disease && points < 100 => {
                cap(70, "Disease halves healing")
            }
            "Power_Up_Sandman_Minor_Reroll" if m.rain => {
                cap(59, "Rain of Stars covers the first reroll")
            }
            _ if id.starts_with("Power_Up_Grimoire_Reroll_")
                || id.starts_with("Power_Up_Astral_Reroll_") =>
            {
                if m.fewer_choices && self.stars.is_some_and(|s| s <= 1) {
                    floor(91, "Fewer options · Keep Stars for another roll")
                } else if m.rain {
                    cap(69, "Rain of Stars covers the first reroll")
                } else {
                    None
                }
            }
            "Reduce_All_DS_Price"
                if m.inflation && super::global_price_factor(self.row).is_some() && !self.late =>
            {
                // Do not defer a near-term purchase for an unaffordable discount.
                if self.row.get("shop").is_some_and(|v| v == 1) {
                    let cost = super::estimated_price(self.row, super::shop_price(id)?)?;
                    if super::balance(self.row)? < u32::from(cost) {
                        return None;
                    }
                }
                floor(86, "Dreamcatcher discounts inflated prices")
            }
            "Curse_Stack_Shard_Quest" if m.shorter_cycle && !m.explorer => {
                cap(40, "Shorter chapters leave less time to collect 400 shards")
            }
            "Increase_Damage_To_Boss_And_Ignore_Resistance" if m.single_chapter => {
                floor(82, "Boss damage for this run’s only chapter")
            }
            _ => None,
        }
    }

    pub(super) fn coin_overlap(&self, id: &str) -> bool {
        self.rules.rain && id == "Reroll_To_Dream_Shards"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{Pick, rank};
    use serde_json::{Value, json};

    fn pick(row: &Value, id: &'static str) -> Pick {
        Build::from(row.as_object().unwrap()).score(id).unwrap()
    }

    #[test]
    fn light_feet_breaks_only_verified_full_health_ties() {
        let row = json!({"hero_name":"Melusine","hero_count":1,"game_session_size":1,"hp":100,"max_hp":100,"revives":7,
            "inventory_status":"reconciled","item_stacks":{},"run_modifiers":"DashLowCooldown"});
        let mut ids = [
            "Dash_Heal_For_Damage_Taken".to_string(),
            "Dash_Apply_Vulnerable".to_string(),
        ];
        let best = |r: &Value, offers: &[String]| {
            let picks = rank(r.as_object().unwrap(), offers).unwrap();
            super::super::winner(&picks).map(|p| p.id)
        };
        for _ in 0..2 {
            assert_eq!(best(&row, &ids), Some("Dash_Apply_Vulnerable"));
            for (key, value) in [
                ("hp", json!(99)),
                ("revives", json!(1)),
                ("hero_count", json!(2)),
                ("game_session_size", json!(null)),
                ("inventory_status", json!("partial")),
                ("transformed_hero", json!("Pied Piper")),
            ] {
                let mut changed = row.clone();
                changed[key] = value;
                assert_eq!(best(&changed, &ids), None, "{key}");
            }
            ids.reverse();
        }
    }

    #[test]
    fn hyperactive_counts_only_one_converted_charge_per_ability() {
        let mut row = json!({"run_modifiers":"OneMoreAbilityCharge","active_items":"Charge_To_Damage",
            "item_stacks":{"Primary_Gain_Charge":1}});
        assert_eq!(pick(&row, "Charge_To_Damage").score, 94);
        assert!(
            !pick(&row, "Curse_Increase_Special_Damage_And_Cooldown")
                .reason
                .contains("Balor")
        );
        assert!(
            pick(&row, "Curse_Increase_Power_Damage_And_Cooldown")
                .reason
                .contains("Balor")
        );
        row["run_modifiers"] = json!("");
        assert!(
            !pick(&row, "Curse_Increase_Power_Damage_And_Cooldown")
                .reason
                .contains("Balor")
        );
    }

    #[test]
    fn no_double_free_roll_value_in_direct_or_shaping_picks() {
        let mut row = json!({"chapter":0,"rerolls":2,"inventory_status":"reconciled",
            "item_stacks":{"Reroll_To_Dream_Shards":4}});
        for n in [false, true] {
            row["run_modifiers"] = json!(if n { "OneFreeReroll" } else { "" });
            for id in [
                "Reroll_To_Dream_Shards",
                "Power_Up_Sandman_Medium_Duplicate_Common_Object",
            ] {
                let p = pick(&row, id);
                assert_eq!(p.reason.contains("Rain of Stars"), n);
                assert_eq!(p.score, if n { 80 } else { 99 });
            }
        }
        row["item_stacks"]["Damage_Attack"] = json!(3);
        assert_eq!(pick(&row, "Damage_Attack").score, 88);
    }

    #[test]
    fn challenge_combinations_change_the_order_without_stacking_bonuses() {
        for (rules, best, other) in [
            (
                "DashLowCooldown|LessHealing|StrongerLowLifeEnemies",
                "Dash_Deal_Damage",
                "Reduce_Dash_CD",
            ),
            (
                "LessHealing|StrongerLowLifeEnemies",
                "Kill_Low_Life_Enemies",
                "Dash_Heal_For_Damage_Taken",
            ),
            (
                "NoFeathers|OneChapter|LessChoices",
                "Avoid_Death_Once_Per_Chapter",
                "Extra_MO_Choice",
            ),
            ("OneChapter|LessChoices", "Extra_MO_Choice", "Double_Shard"),
            (
                "NoFountains|DayOnly|HigherPrices",
                "Gain_Passive_Heal",
                "Damage_Attack",
            ),
            (
                "LoseHpWhenNotInCombat|MoreExperience|OneLessDayNightCycle",
                "Gain_Passive_Heal",
                "Curse_Stack_Shard_Quest",
            ),
            ("LessHealing", "Increase_Shield", "Defense_Heal"),
            (
                "EnemiesHealAtDeath|AllEnemiesTainted",
                "Kill_Low_Life_Enemies",
                "Damage_Attack",
            ),
        ] {
            let row = json!({"run_modifiers":rules,"chapter":0});
            for offer in [
                [best.to_owned(), other.to_owned()],
                [other.to_owned(), best.to_owned()],
            ] {
                let ranked = rank(row.as_object().unwrap(), &offer).unwrap();
                assert_eq!(super::super::winner(&ranked).unwrap().id, best, "{rules}");
            }
        }
    }

    #[test]
    fn disease_keeps_emergency_healing_and_trinity_quest() {
        let row = json!({"run_modifiers":"LessHealing","hp":25,"max_hp":100,"hero_name":"Merlin","held_talents":"TraitQuestGainCharge"});
        assert_eq!(pick(&row, "Power_Up_Heal").score, 100);
        assert!(pick(&row, "Defense_Heal").reason.contains("Trinity"));
    }

    #[test]
    fn a_single_chapter_discounts_long_payoffs_even_on_the_first_map() {
        let mut row = json!({"run_modifiers":"OneChapter","chapter":0,"rerolls":2});
        assert_eq!(pick(&row, "Reroll_To_Dream_Shards").score, 52);
        row["run_modifiers"] = json!("OneLessDayNightCycle");
        assert_eq!(pick(&row, "Curse_Stack_Shard_Quest").score, 40);
        row["run_modifiers"] = json!("OneLessDayNightCycle|NoBossTimer");
        assert_eq!(pick(&row, "Curse_Stack_Shard_Quest").score, 66);
    }
}
