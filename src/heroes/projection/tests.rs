use super::*;
use crate::{coach, heroes::HEROES};
use serde_json::json;

#[test]
fn catalog_covers_all_regular_talents_and_tiers() {
    assert_eq!(RULES.len(), HEROES.len());
    for h in HEROES.iter() {
        let rules = &RULES[&h.name];
        let regular = h.talents.iter().filter(|t| t.stage == 1);
        assert_eq!(regular.clone().count(), rules.len());
        for t in regular {
            let r = &rules[&t.name];
            assert_eq!(r.values.is_none(), r.kind == Kind::Context);
            assert_eq!(r.sources.is_empty(), r.kind == Kind::Context);
            for (i, s) in r.sources.iter().enumerate() {
                assert!(combat::KINDS.iter().any(|k| k.eq_ignore_ascii_case(s)));
                assert!(!r.sources[..i].contains(s));
            }
            if let Some(v) = r.values {
                assert!(v.iter().all(|n| n.is_finite() && *n >= -100.));
                assert!(v.windows(2).all(|p| p[0] <= p[1]), "{}", t.name);
            }
            if r.kind != Kind::Bonus {
                assert!(r.condition.as_ref().is_some_and(|s| !s.is_empty()));
            }
        }
    }
}

fn row(hero: &str, a: &str, b: &str) -> Row {
    json!({"hero_name":hero,"hero_rank":9,"skill_menu":1,"talent_stage":"level_up",
        "offer_count":2,"offer_1":a,"offer_2":b,"offer_tier_1":0,"offer_tier_2":0,
        "combat_run":1,"recent_hits_power":60,"enemy_hits_power":60,
        "recent_damage_power":6000,"enemy_damage_power":6000,"dealt_power":6000,"recent_burst_power":100,
        "recent_hits_attack":40,"enemy_hits_attack":40,
        "recent_damage_attack":4000,"enemy_damage_attack":4000,"dealt_attack":4000,"recent_burst_attack":100
    }).as_object().unwrap().clone()
}

#[test]
fn different_power_effects_break_a_tie_without_overriding_unlocks() {
    for (a, b) in [
        ("PowerDoubleShot", "PowerConeDamage"),
        ("PowerConeDamage", "PowerDoubleShot"),
    ] {
        let mut r = row("Juliet", a, b);
        let advice = coach::recommend(&r).unwrap();
        assert!(advice.title.contains("Double Tap"));
        assert!(advice.detail.contains("+36%") && advice.detail.contains("both shots"));
        r.insert("hero_rank".into(), json!(1));
        assert!(coach::recommend(&r).is_none());
        r.insert("hero_rank".into(), json!(9));
        r.remove("recent_hits_power");
        assert!(coach::recommend(&r).is_none());
    }
}

#[test]
fn piper_wave_ratios_follow_the_offered_rarity_in_both_paths() {
    let mut r = row(
        "Pied Piper",
        "PrimaryWideSpread",
        "PrimaryMoreWavesAfterDefense",
    );
    for tier in 0..4 {
        r.insert("offer_tier_1".into(), json!(tier));
        r.insert("offer_tier_2".into(), json!(tier));
        let estimates = Comparison::new(&r, "Pied Piper", combat::evidence(&r).as_ref());
        let actual = |i: usize| estimates.cards[i].potential_total_percent.unwrap();
        assert!((actual(0) - (20. + 5. * tier as f64)).abs() < 0.001);
        assert!((actual(1) - (40. + 20. * tier as f64)).abs() < 0.001);
        assert_eq!(estimates.cards[1].comparison_points, 5);
        r.remove("held_talents");
        let pick = coach::recommend(&r).unwrap();
        assert!(
            pick.title.contains("Extra Measure") && pick.detail.contains("Defense hit"),
            "{pick:?}"
        );
        // Virtuoso already gives Quintuplets a 10 point lead. A full
        // trigger scenario alone should not outweigh that preference.
        r.insert(
            "held_talents".into(),
            json!("Skill Controller Attack Move Speed"),
        );
        assert!(coach::recommend(&r).unwrap().title.contains("Quintuplets"));
        if tier < 3 {
            r.insert("offer_tier_2".into(), json!(tier + 1));
            assert!(
                coach::recommend(&r)
                    .unwrap()
                    .title
                    .contains("Extra Measure")
            );
        }
    }
}

#[test]
fn wukong_adds_strikes_to_a_three_hit_chain() {
    // https://ravenswatch.wiki.gg/wiki/Sun_Wukong
    let mut r = row("Sun Wukong", "PowerExtraTargets", "PowerLightning");
    for tier in 0..4 {
        r.insert("offer_tier_1".into(), json!(tier));
        let estimates = Comparison::new(&r, "Sun Wukong", combat::evidence(&r).as_ref());
        let card = &estimates.cards[0];
        assert!((card.potential_total_percent.unwrap() - 20. * (tier + 1) as f64).abs() < 0.001);
        assert!(
            (card.break_even_coverage_percent.unwrap() - 60. / (tier + 1) as f64).abs() < 0.001
        );
    }
}

#[test]
fn scenarios_cover_every_hero_without_treating_global_conditions_as_measured() {
    for h in HEROES.iter() {
        let cards: Vec<_> = h.talents.iter().filter(|t| t.stage == 1).collect();
        for (i, t) in cards.iter().enumerate() {
            let other = cards[(i + 1) % cards.len()];
            let mut r = row(&h.name, &t.key, &other.key);
            for tier in 0..4 {
                r.insert("offer_tier_1".into(), json!(tier));
                let c = Comparison::read(&r, &h.name, combat::evidence(&r).as_ref())
                    .unwrap_or_else(|| panic!("{} / {}", h.name, t.name));
                assert_eq!(c.cards[0].name, t.name);
                assert_eq!(c.cards[0].tier, tier);
                if c.cards[0].sources.len() > 2 {
                    assert_eq!(c.cards[0].comparison_points, 0);
                }
            }
        }
    }
}

#[test]
fn split_damage_compares_same_source_without_claiming_a_leader() {
    let mut r = row("Juliet", "PowerDoubleShot", "PowerConeDamage");
    for prefix in ["dealt", "enemy_damage", "recent_damage"] {
        r.insert(format!("{prefix}_attack"), json!(6000));
    }
    r.insert("recent_burst_attack".into(), json!(150));
    assert!(combat::focus(&r).is_none());
    let advice = coach::recommend(&r).unwrap();
    assert!(advice.title.contains("Double Tap") && advice.detail.contains("+30%"));
    r.insert("recent_burst_power".into(), json!(4000));
    assert!(coach::recommend(&r).is_none());
    r.insert("recent_burst_power".into(), json!(100));
    r.insert("offer_2".into(), json!("AttackIgnite"));
    assert!(coach::recommend(&r).is_none());
}

#[test]
fn no_multisource_double_counting_or_speed_claims_from_bursts() {
    let mut r = row("Pied Piper", "PrimaryWideSpread", "AttackPowerLongShots");
    let read = |r: &Row| Comparison::new(r, "Pied Piper", combat::evidence(r).as_ref());
    let comparison = read(&r);
    assert_eq!(comparison.cards[1].source_share_percent, Some(100.));
    assert_eq!(comparison.cards[1].potential_total_percent, Some(20.));
    assert!(comparison.cards.iter().all(|c| c.comparison_points == 0));
    let rule = &RULES["Beowulf"]["Blademaster"];
    r.insert("recent_enemy_seconds".into(), json!(20));
    r.insert("recent_attack_seconds".into(), json!(8));
    assert_eq!(
        rule.potential(&r, &combat::evidence(&r).unwrap(), 10.),
        None
    );
}

#[test]
fn report_uses_open_selections_and_preserves_a_missing_estimate() {
    let mut r = row("Pied Piper", "PrimaryWideSpread", "DefensiveHealOnHit");
    let v: serde_json::Value = serde_json::from_str(&report(&r).unwrap()).unwrap();
    assert_eq!(v["cards"][0]["potential_total_percent"], 20.);
    assert!(
        v["cards"][1]["description"]
            .as_str()
            .unwrap()
            .contains("Health")
    );
    assert!(v["cards"][1]["potential_total_percent"].is_null());
    for (k, v) in [
        ("selection_blocked", json!(true)),
        ("skill_menu", json!(0)),
        ("talent_stage", json!("unverified")),
        ("offer_tier_2", json!(4)),
    ] {
        let mut hidden = r.clone();
        hidden.insert(k.into(), v);
        assert!(report(&hidden).is_err());
    }
    r.insert("hero_rank".into(), json!(1));
    r.insert("offer_1".into(), r["offer_2"].clone());
    assert!(report(&r).is_err());
}

#[test]
fn every_pair_is_order_independent_and_improving_a_tier_cannot_lower_its_margin() {
    for h in HEROES.iter() {
        let pool: Vec<_> = h
            .talents
            .iter()
            .filter(|t| t.stage == 1 && t.partner.is_none())
            .collect();
        for (i, a) in pool.iter().enumerate() {
            for b in &pool[i + 1..] {
                let mut r = row(&h.name, &a.key, &b.key);
                r.insert("crit_chance".into(), json!(0.25));
                r.insert("crit_damage".into(), json!(0.15));
                let margin = |r: &Row| {
                    let result = super::super::ranked_offers(h, r).unwrap().cards;
                    let get =
                        |which: &str| result.iter().find(|c| c.1.name == which).unwrap().0 as i64;
                    get(&a.name) - get(&b.name)
                };
                let mut last = [i64::MIN; 4];
                for first in 0..4 {
                    let mut prior = i64::MAX;
                    for (second, lower) in last.iter_mut().enumerate() {
                        r.insert("offer_tier_1".into(), json!(first));
                        r.insert("offer_tier_2".into(), json!(second));
                        let score = margin(&r);
                        assert!(score >= *lower, "{} / {} / {}", h.name, a.name, b.name);
                        assert!(score <= prior, "{} / {} / {}", h.name, a.name, b.name);
                        prior = score;
                        *lower = score;
                        let mut reversed = r.clone();
                        for k in ["offer_", "offer_tier_"] {
                            reversed.insert(format!("{k}1"), r[&format!("{k}2")].clone());
                            reversed.insert(format!("{k}2"), r[&format!("{k}1")].clone());
                        }
                        assert_eq!(score, margin(&reversed), "{}/{}", a.name, b.name);
                    }
                }
            }
        }
    }
}

#[test]
fn crit_accounts_for_local_bonuses_and_saturation() {
    let mut r = Row::new();
    assert_eq!(crit_gain(&r, "Power", 40.), None);
    r.insert("crit_chance".into(), json!(0.45));
    r.insert("crit_damage".into(), json!(0.5));
    r.insert("crit_chance_primary".into(), json!(0.4));
    assert!((crit_gain(&r, "Power", 40.).unwrap() - 10. / 1.9).abs() < 0.001);
    assert_eq!(crit_gain(&r, "Attack", 40.), Some(40. / 1.5));
    r.insert("crit_chance_primary".into(), json!(0.6));
    assert_eq!(crit_gain(&r, "Power", 40.), Some(0.));
}

#[test]
fn trigger_damage_does_not_scale_the_whole_ability() {
    let r = row("Sun Wukong", "PowerHold", "PowerChain");
    let f = combat::evidence(&r).unwrap();
    for rules in RULES.values() {
        for rule in rules
            .values()
            .filter(|r| matches!(r.kind, Kind::Hit | Kind::Flat | Kind::Context))
        {
            assert_eq!(rule.potential(&r, &f, 400.), None);
        }
    }
}

// A catalog refresh should flag changed coefficients before the next playtest.
// Only the test reads prose. Gameplay always uses the reviewed scenario values.
#[test]
fn projected_values_match_the_companion_tooltips() {
    for (hero, rules) in RULES.iter() {
        for (name, rule) in rules {
            let Some(values) = rule.values else {
                continue;
            };
            let descriptions = crate::descriptions::talent(hero, name).unwrap();
            for (tier, desc) in descriptions.iter().enumerate() {
                let n: Vec<f64> = desc
                    .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
                    .filter_map(|s| s.parse().ok())
                    .collect();
                let actual = values[tier];
                let expected = match name.as_str() {
                    "Jinn's Fury" => n[0] * n[1] - 100.,
                    "Double Shock" => 2. * (100. - n[0]) - 100.,
                    "Low Notes" => (100. + n[0]) * (1. - n[1] / 100.) - 100.,
                    "Quintuplets" => n[0] * (100. - n[2]) / n[1] - 100.,
                    "Extra Measure" => n[1] * 100. / 3.,
                    "Airbender" => n[0] * 100. / 3.,
                    "Cleave" => n[0] * n[1] / 100.,
                    "Adrenaline" | "Energy" => n[1] * 3.,
                    "Evisceration" => n[0] * 3.,
                    "Cruel Strike" | "Heavy Strikes" | "Power Dive" | "Brambles Whirlwind"
                    | "Freezing Stones" => 100. + n[0],
                    "Spinning Strikes" | "Maelstrom" => 100. + n.last().unwrap(),
                    "Retaliation" if hero == "Merlin" => n[2],
                    "Rush Strikes" | "Retaliation" => 2. * n.last().unwrap(),
                    "Lance Burst" | "Strafe" | "Flurry of Shards" => 100. * n[0],
                    "Fire Barrage" => n[0] * n[2],
                    "Ice Cores" => n[1] * n[2],
                    "Pirouette" => n[0] * (1. + n[1] / 100.),
                    "Enchanted Jinn" | "Tornado Jump" | "Bladestorm" | "Fiery Seismo"
                    | "Furious Blows" | "Runes of War" | "Love Sparks" | "Power Charge"
                    | "Celestial Wrath" | "Love Thread" | "Thorns Aura" | "Fan of Spikes"
                    | "Stick Twirl" | "Cold Heart" | "Frost Surge" | "Hailstorm" => n[0] * n[1],
                    _ => {
                        assert!(
                            n.contains(&actual),
                            "{hero} / {name} tier {tier}: {actual} missing from {desc}"
                        );
                        continue;
                    }
                };
                assert!(
                    (actual - expected).abs() < 0.00001,
                    "{hero} / {name} tier {tier}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn human_only_adrenaline_has_no_attack_speed_projection() {
    let mut r = row("Scarlet", "PassiveComboUseBonus", "TraitBetterForms");
    r.insert("run_modifiers".into(), json!("DayOnly"));
    let c = Comparison::read(&r, "Scarlet", combat::evidence(&r).as_ref()).unwrap();
    assert!(c.cards[0].value.is_none() && c.cards[0].potential_total_percent.is_none());
    r.insert("held_talents".into(), json!("TraitActive"));
    assert_eq!(
        Comparison::read(&r, "Scarlet", None).unwrap().cards[0].value,
        Some(12.)
    );
}
