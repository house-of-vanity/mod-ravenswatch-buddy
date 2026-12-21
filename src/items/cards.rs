use super::{Build, Pick};

// Ace, King and Jack add 20 percentage points to their own ability.
// Do not extrapolate mismatched counters, Joker copies or collection bonuses.
pub(crate) fn source(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "Damage_Attack" => Some(("Attack", "attack_power_basic")),
        "Damage_Power" => Some(("Power", "attack_power_primary")),
        "Damage_Special" => Some(("Special", "attack_power_secondary")),
        _ => None,
    }
}

impl Build<'_> {
    pub(super) fn compare_cards(&self, picks: &mut [Pick]) {
        if self.fragile
            || self.healing_burst
            || self.uncertain_set_size
            || self.row.get("inventory_status").and_then(|v| v.as_str()) != Some("reconciled")
            || self.row.contains_key("transformed_hero")
            || picks.iter().filter(|p| source(p.id).is_some()).count() < 2
        {
            return;
        }
        let Some(stacks) = self.stacks else {
            return;
        };
        if stacks.contains_key("Copy_Card") || crate::coach::item(self.row, "Copy_Card") {
            return;
        }
        let Some(evidence) = &self.evidence else {
            return;
        };
        let needed = super::set_size("Rare", self.lucky).unwrap();
        let mut gains = Vec::new();
        for (i, p) in picks.iter().enumerate() {
            let Some((ability, stat)) = source(p.id) else {
                continue;
            };
            let Some(count) = stacks.get(p.id).map_or(Some(0), |v| v.as_u64()) else {
                return;
            };
            let copies = if self.doubled.iter().any(|id| id == p.id) {
                2
            } else {
                1
            };
            let Some(current) = self.row.get(stat).and_then(|v| v.as_f64()) else {
                return;
            };
            if p.contextual
                || self.conflict(p.id).is_some()
                || !evidence.reliable(ability)
                || count >= needed - copies
                || (current - 0.20 * count as f64).abs() > 0.001
            {
                return;
            }
            let share = evidence.share(ability);
            let gain = 20. * copies as f64 * share / (1. + current);
            gains.push((i, ability, 100. * share, gain));
        }
        gains.sort_by(|a, b| b.3.total_cmp(&a.3));
        if let [(i, ability, share, gain), (_, _, _, next), ..] = gains.as_slice() {
            // Small adjustment only. Keep the existing affinity and survival rules.
            let points = ((gain - next) * 2.).round().min(6.) as u8;
            let best = &mut picks[*i];
            if points > 0 && best.score < 96 {
                best.score = (best.score + points).min(96);
                best.contextual = true;
                let prefix = if self.doubled.iter().any(|id| id == best.id) {
                    "Likely ×2 · "
                } else {
                    ""
                };
                best.reason =
                    format!("{prefix}{ability} {share:.0}% · about +{gain:.0}% total damage");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn sample() -> Value {
        json!({"combat_run":1,"inventory_status":"reconciled","item_stacks":{"Damage_Attack":2},
            "attack_power_basic":0.4,"attack_power_primary":0.,
            "recent_damage_attack":5000,"recent_hits_attack":50,"enemy_damage_attack":5000,
            "enemy_hits_attack":50,"recent_burst_attack":100,"dealt_attack":5000,
            "recent_damage_power":5000,"recent_hits_power":50,"enemy_damage_power":5000,
            "enemy_hits_power":50,"recent_burst_power":100,"dealt_power":5000})
    }
    fn picks(r: &Value) -> Vec<Pick> {
        super::super::rank(
            r.as_object().unwrap(),
            &["Damage_Attack".into(), "Damage_Power".into()],
        )
        .unwrap()
    }
    #[test]
    fn first_king_outgains_a_third_ace_with_the_same_damage_share() {
        let mut r = sample();
        r["revives"] = json!(1);
        let best = picks(&r).remove(0);
        assert_eq!(best.id, "Damage_Power");
        assert_eq!(best.reason, "Power 50% · about +10% total damage");
        r["item_stacks"]["Damage_Attack"] = json!(3);
        r["attack_power_basic"] = json!(0.6);
        let best = picks(&r).remove(0);
        assert_eq!(best.id, "Damage_Attack");
        assert!(best.reason.contains("Set 4/4"));
    }
    #[test]
    fn double_rewards_retain_the_inference_and_set_warning() {
        let mut r = sample();
        let mut build = Build::from(r.as_object().unwrap());
        build.doubled = vec!["Damage_Attack".into(), "Damage_Power".into()];
        assert!(
            build
                .score("Damage_Attack")
                .unwrap()
                .reason
                .starts_with("Likely ×2 · Set 4/4")
        );
        r["item_stacks"]["Damage_Attack"] = json!(1);
        r["attack_power_basic"] = json!(0.2);
        let mut build = Build::from(r.as_object().unwrap());
        build.doubled = vec!["Damage_Attack".into(), "Damage_Power".into()];
        let mut picks = ["Damage_Attack", "Damage_Power"].map(|id| build.score(id).unwrap());
        build.compare_cards(&mut picks);
        assert!(
            picks[1]
                .reason
                .starts_with("Likely ×2 · Power 50% · about +20%")
        );
    }

    #[test]
    fn missing_or_ambiguous_evidence_preserves_existing_card_scores() {
        for (k, v) in [
            ("inventory_status", json!("partial")),
            ("item_stacks", json!({"Damage_Attack":2,"Copy_Card":1})),
            ("attack_power_basic", json!(0.2)),
            ("transformed_hero", json!("Merlin")),
            ("recent_burst_power", json!(4000)),
            ("revives", json!(0)),
        ] {
            let mut r = sample();
            r[k] = v;
            assert!(
                picks(&r).iter().all(|p| !p.reason.contains("total damage")),
                "{k}"
            );
        }
    }
}
