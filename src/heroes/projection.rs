// Rarity scenarios derived from the same Build Maker descriptions as tooltips.json.
// A hit coefficient or a flat proc needs a trigger count. Neither scales a whole source.
use crate::{
    coach::Row,
    combat::{self, Focus},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Bonus,
    Crit,
    Speed,
    Hit,
    Flat,
    Context,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    kind: Kind,
    #[serde(default)]
    sources: Vec<String>,
    values: Option<[f64; 4]>,
    condition: Option<String>,
}

static RULES: LazyLock<BTreeMap<String, BTreeMap<String, Rule>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/projections.json")).expect("talent projections")
});

fn crit_gain(row: &Row, source: &str, points: f64) -> Option<f64> {
    let slot = match source {
        "Attack" => "basic",
        "Power" => "primary",
        "Special" => "secondary",
        "Defense" => "defensive",
        "Ultimate" => "ultimate",
        "Dash" => "dash",
        "Trait" => "trait",
        _ => return None,
    };
    let stat = |key: &str| row.get(key)?.as_f64().filter(|n| *n >= 0.);
    let key = format!("crit_chance_{slot}");
    let local = if row.contains_key(&key) {
        stat(&key)?
    } else {
        0.
    };
    let chance = (0.05 + stat("crit_chance")? + local).min(1.);
    let extra = 0.50 + stat("crit_damage")?;
    (extra <= 10.).then(|| points.min(100. * (1. - chance)) * extra / (1. + chance * extra))
}

impl Rule {
    // At full coverage of the described scenario, with the observed source mix.
    fn potential(&self, row: &Row, evidence: &combat::Evidence, value: f64) -> Option<f64> {
        if !self.sources.iter().any(|s| evidence.reliable(s)) {
            return None;
        }
        let mut gain = 0.;
        for source in &self.sources {
            let percent = match self.kind {
                Kind::Bonus => value,
                Kind::Crit => crit_gain(row, source, value)?,
                Kind::Speed if evidence.focus(row).is_some_and(|f| f.sustained_attacks) => value,
                _ => return None,
            };
            gain += evidence.share(source) * percent;
        }
        gain.is_finite().then_some(gain)
    }
}

#[derive(Serialize)]
struct Card {
    name: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'static str>,
    tier: usize,
    kind: Kind,
    sources: &'static [String],
    condition: Option<&'static str>,
    value: Option<f64>,
    potential_total_percent: Option<f64>,
    source_share_percent: Option<f64>,
    comparison_points: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    break_even_coverage_percent: Option<f64>,
}

#[derive(Default, Serialize)]
pub(crate) struct Comparison {
    cards: Vec<Card>,
}

impl Comparison {
    pub fn new(row: &Row, hero: &str, evidence: Option<&combat::Evidence>) -> Self {
        evidence
            .and_then(|e| Self::read(row, hero, Some(e)))
            .unwrap_or_default()
    }

    fn read(row: &Row, hero: &str, evidence: Option<&combat::Evidence>) -> Option<Self> {
        let n = row.get("offer_count")?.as_u64()?;
        if !(2..=6).contains(&n) {
            return None;
        }
        let h = super::HEROES.iter().find(|h| h.name == hero)?;
        let rules = RULES.get(hero)?;
        let mut cards = Vec::new();
        let mut estimates = Vec::new();
        for i in 1..=n {
            let t = h.lookup(row.get(&format!("offer_{i}"))?.as_str()?)?;
            let tier = usize::try_from(row.get(&format!("offer_tier_{i}"))?.as_u64()?).ok()?;
            if tier > 3 || cards.iter().any(|c: &Card| c.name == t.name) {
                return None;
            }
            let rule = rules.get(&t.name)?;
            let value = rule.values.map(|v| v[tier]);
            let potential = evidence.and_then(|e| rule.potential(row, e, value?));
            let share = evidence
                .filter(|_| !rule.sources.is_empty())
                .map(|e| 100. * rule.sources.iter().map(|s| e.share(s)).sum::<f64>());
            // Broad marks and global crit windows lack reliable uptime. Never give
            // them a full-coverage advantage over a single ability.
            if let Some(gain) = potential
                && rule.sources.len() <= 2
                && rule.sources.iter().all(|s| t.scales(s))
            {
                estimates.push((cards.len(), gain));
            }
            cards.push(Card {
                name: &t.name,
                description: None,
                tier,
                kind: rule.kind,
                sources: &rule.sources,
                condition: rule.condition.as_deref(),
                value,
                potential_total_percent: potential,
                source_share_percent: share,
                comparison_points: 0,
                break_even_coverage_percent: None,
            });
        }
        estimates.sort_by(|a, b| b.1.total_cmp(&a.1));
        if let [(best, gain), (next_index, next), ..] = estimates.as_slice() {
            if *gain - *next > 0.01 && *next > 0. && cards[*best].condition.is_some() {
                cards[*best].break_even_coverage_percent = Some(100. * next / gain);
            }
            // For a split build compare only the same affected sources.
            let common = cards[*best].sources == cards[*next_index].sources;
            let focused = evidence.and_then(|e| e.focus(row)).is_some_and(|f| {
                [*best, *next_index]
                    .iter()
                    .all(|&i| cards[i].sources.iter().any(|s| s == f.ability))
            });
            if !common && !focused {
                return Some(Self { cards });
            }
            // A conditional scenario can break a tie, never buy a rarity tier (7).
            let cap = if cards[*best].condition.is_some() {
                5.
            } else {
                10.
            };
            let margin = gain.max(0.) - next.max(0.);
            cards[*best].comparison_points = (margin / 2.).round().min(cap) as u8;
        }
        Some(Self { cards })
    }

    pub fn bonus(&self, name: &str, focus: Option<Focus>) -> Option<(u8, String)> {
        let card = self.cards.iter().find(|c| c.name == name);
        let extra = card.map_or(0, |c| c.comparison_points);
        if extra == 0 && focus.is_none() {
            return None;
        }
        if let Some(card) = card
            && let Some(gain) = card.potential_total_percent
            && gain >= 1.
            && card.sources.len() <= 2
            && (extra > 0 || focus.is_some_and(|f| card.sources.iter().any(|s| s == f.ability)))
        {
            let percent = card.source_share_percent?;
            let sources = card.sources.join(" + ");
            let condition = card
                .condition
                .map(|s| format!(" · {s}"))
                .unwrap_or_default();
            return Some((
                focus.map_or(0, Focus::points) + extra,
                format!("{sources} {percent:.0}% · potential +{gain:.0}% total{condition}"),
            ));
        }
        focus.map(|f| (f.points(), f.reason()))
    }
}

pub(crate) fn report(row: &Row) -> crate::Result<String> {
    if row.get("skill_menu").and_then(|v| v.as_u64()) != Some(1)
        || !matches!(
            crate::screens::classify(row),
            crate::screens::Screen::Normal
        )
        || row
            .get("talent_stage")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s != "level_up")
    {
        return Err("Expected an open regular talent selection".into());
    }
    let hero = super::identify(row).ok_or("Unknown hero")?;
    let evidence = combat::evidence(row);
    let focus = evidence.as_ref().and_then(|e| e.focus(row));
    let mut comparison = Comparison::read(row, &hero.name, evidence.as_ref())
        .ok_or("Expected regular talent offers with known tiers")?;
    for card in &mut comparison.cards {
        card.description = crate::descriptions::talent(&hero.name, card.name)
            .and_then(|tiers| tiers.get(card.tier))
            .map(String::as_str);
        for value in [
            &mut card.potential_total_percent,
            &mut card.source_share_percent,
            &mut card.break_even_coverage_percent,
            &mut card.value,
        ]
        .into_iter()
        .flatten()
        {
            *value = (*value * 10.).round() / 10.;
        }
    }
    Ok(serde_json::to_string_pretty(&serde_json::json!({
        "hero":hero.name, "focus":focus.map(|f|f.ability), "recent_share_percent":focus.map(|f|f.percent),
        "suggestion":crate::coach::recommend(row).map(|advice|advice.title),
        "scenario":"Full coverage of stated conditions at the recent damage mix. Hit and flat values are per trigger. Break-even compares the best damage scenario against the runner-up at full coverage.",
        "cards":comparison.cards
    }))?)
}

#[cfg(test)]
mod tests {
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
            assert!(
                (card.potential_total_percent.unwrap() - 20. * (tier + 1) as f64).abs() < 0.001
            );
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
                        let result = super::super::ranked_offers(h, r).unwrap();
                        let get = |which: &str| {
                            result.iter().find(|c| c.1.name == which).unwrap().0 as i64
                        };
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
}
