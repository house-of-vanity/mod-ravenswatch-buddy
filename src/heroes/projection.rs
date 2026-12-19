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
    let chance = (combat::BASE_CRIT_CHANCE + stat("crit_chance")? + local).min(1.);
    let extra = combat::BASE_CRIT_DAMAGE + stat("crit_damage")?;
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
        let modifiers = super::modifiers::for_talents(row, h);
        let mut cards = Vec::new();
        let mut estimates = Vec::new();
        for i in 1..=n {
            let t = h.lookup(row.get(&format!("offer_{i}"))?.as_str()?)?;
            let tier = usize::try_from(row.get(&format!("offer_tier_{i}"))?.as_u64()?).ok()?;
            if tier > 3 || cards.iter().any(|c: &Card| c.name == t.name) {
                return None;
            }
            let rule = rules.get(&t.name)?;
            let enabled = rule.sources.iter().all(|s| t.active_tag(modifiers, s));
            let value = rule.values.filter(|_| enabled).map(|v| v[tier]);
            let potential = evidence.and_then(|e| rule.potential(row, e, value?));
            let share = evidence
                .filter(|_| enabled && !rule.sources.is_empty())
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
                condition: if !enabled {
                    Some("Eternal Sun · Human form heals instead")
                } else if t.name == "Angel and Demon" && modifiers.day {
                    Some("Eternal Sun · Trait heals instead of granting Strength")
                } else {
                    rule.condition.as_deref()
                },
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
mod tests;
