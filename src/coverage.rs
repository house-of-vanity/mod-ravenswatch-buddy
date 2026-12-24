// Count menu openings independently of the events emitted when a choice is made.
use crate::{Result, Snapshot, coach::Row, heroes, history, items, player_events};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, Write},
};

#[derive(Default)]
struct Window {
    kind: String,
    evidence: &'static str,
    context: String,
    outcome: String,
    finished: bool,
    stars: Option<u64>,
    hero: Option<&'static heroes::Hero>,
    cards: Vec<String>,
    repeated: bool,
    cached: bool,
    selected_outside: bool,
    proposals: Vec<String>,
    expected: Option<usize>,
    gap: bool,
    grants: BTreeMap<u64, String>,
}

fn skill_key(hero: Option<&heroes::Hero>, id: &str, tier: u64) -> String {
    // The preview may use a named controller and the confirmation a numbered one.
    let name = hero.and_then(|h| h.talent_name(id)).unwrap_or(id);
    format!("{}@{tier}", name.replace(' ', ""))
}

impl Window {
    fn comparison(&self) -> Option<&'static str> {
        if self.proposals.is_empty() || self.cards.is_empty() {
            return None;
        }
        if self.gap || self.expected.is_some_and(|n| n != self.proposals.len()) {
            return Some("incomplete events");
        }
        if self.cards == self.proposals {
            return Some("match");
        }
        if self.kind == "talent"
            && self.proposals.len() < self.cards.len()
            && self.proposals.iter().all(|id| self.cards.contains(id))
        {
            return Some("subset of candidates");
        }
        let (mut first, mut second) = (self.cards.clone(), self.proposals.clone());
        first.sort_unstable();
        second.sort_unstable();
        Some(if first == second {
            "different order"
        } else {
            "different cards or tiers"
        })
    }

    fn sample(&mut self, row: &Row) {
        let text = |k: &str| row.get(k).and_then(Value::as_str);
        if self.finished || row.get("selection_blocked") == Some(&Value::Bool(true)) {
            return;
        }
        let Some(kind) = text("selection_kind") else {
            return;
        };
        self.kind = kind.into();
        if kind == "shop"
            && !crate::coach::party(row)
            && row
                .get("shop_purchases")
                .and_then(Value::as_u64)
                .is_some_and(|n| n > 0)
        {
            self.finished = true;
            return;
        }
        self.cached = row.get("candidates_cached").and_then(Value::as_bool) == Some(true);
        if let Some(context) = crate::screens::context(row) {
            self.context = context.into();
        }
        let mut cards = Vec::new();
        self.evidence = match kind {
            // Count an opening once, even if a later refresh is pending.
            "shop"
                if self.evidence == "verified shop slots" || items::shop_offers(row).is_some() =>
            {
                "verified shop slots"
            }
            "shop" | "mirror"
                if self.evidence == "pool only"
                    || text("stock_probe").is_some_and(|s| s.contains([';', '|'])) =>
            {
                "pool only"
            }
            "talent" => {
                self.hero = heroes::identify(row);
                let key = if row.contains_key("candidate_count") {
                    "candidate"
                } else {
                    "offer"
                };
                let n = row
                    .get(&format!("{key}_count"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let mut named = true;
                if (1..=6).contains(&n) {
                    for i in 1..=n {
                        if let Some(id) = text(&format!("{key}_{i}"))
                            && let Some(tier @ 0..=4) =
                                row.get(&format!("{key}_tier_{i}")).and_then(Value::as_u64)
                            && (tier < 4 || text("talent_stage") == Some("ultimate"))
                        {
                            named &= heroes::display(row, id).is_some();
                            cards.push(skill_key(self.hero, id, tier));
                        }
                    }
                }
                if n == 0 {
                    "no cards"
                } else if !named
                    || n as usize != cards.len()
                    || text("talent_stage") == Some("unverified")
                {
                    "partial"
                } else {
                    "talent candidates"
                }
            }
            "item_or_reward" => {
                if let Some(ids) = crate::item_coach::verified_ids(row) {
                    cards = ids;
                    if cards.iter().any(|id| items::name(id) == id) {
                        "unknown ID"
                    } else if cards.len() == 1 {
                        "single offer"
                    } else {
                        "item offers"
                    }
                } else if text("stock_probe_status") == Some("awaiting_reroll") {
                    "pending reroll"
                } else if text("stock_probe").is_some_and(|s| s.contains(';')) {
                    "multiple pools"
                } else {
                    "unconfirmed"
                }
            }
            _ => "no cards",
        };
        if let Some(stars) = row.get("rerolls").and_then(Value::as_u64) {
            if !crate::coach::party(row)
                && self.stars.is_some_and(|prev| prev > stars)
                && !cards.is_empty()
                && cards == self.cards
            {
                self.repeated = true;
            }
            self.stars = Some(stars);
        }
        self.cards = cards;
    }
}

pub fn run(input: impl BufRead, mut out: impl Write) -> Result<()> {
    let mut windows = BTreeMap::<(u64, u64), Window>::new();
    let mut totals = BTreeMap::new();
    let mut missing = BTreeSet::new();
    let mut comparisons = BTreeMap::new();
    let (mut session, mut last) = (0, 0);
    let mut native_scope = None;
    for event in player_events(input) {
        let Snapshot::Fresh(row) = event?.snapshot else {
            continue;
        };
        // The native menu counter restarts with each loaded chapter.
        if row.get("bridge_provider").is_some_and(|id| id == "native")
            && let Some(chapter) = row.get("chapter").and_then(Value::as_u64)
        {
            let scope = (row.get("combat_run").and_then(Value::as_u64), chapter);
            if native_scope
                .replace(scope)
                .is_some_and(|prev| prev != scope)
            {
                session += 1;
                last = 0;
            }
        }
        let latest = crate::telemetry::slots(&row)
            .filter_map(|s| s.number("serial"))
            .max();
        if latest.is_some_and(|s| s < last) {
            session += 1;
            last = 0;
        }
        for choice in crate::telemetry::choices(&row) {
            let serial = choice.serial;
            let text = |key| choice.fields.text(key);
            if serial <= last {
                continue;
            }
            if last > 0 && serial - last > 1 {
                for w in windows.values_mut().filter(|w| !w.finished) {
                    w.gap = true;
                }
            }
            last = serial;
            let kind = choice.event;
            if kind == "ui:open"
                && matches!(
                    text("class"),
                    Some("SelectionMenu" | "MagicMirrorMenu" | "SandmanMenu")
                )
            {
                let window = windows.entry((session, serial)).or_default();
                window.kind = text("class").unwrap_or_default().into();
            }
            let Some(owner) = choice.fields.number("screen_serial") else {
                continue;
            };
            let Some(w) = windows.get_mut(&(session, owner)) else {
                continue;
            };
            if crate::coach::party(&row) && kind != "ui:close" {
                continue;
            }
            match kind {
                "sandman_buy" => w.finished = true,
                "skill_proposed" => {
                    w.finished = true;
                    w.expected = choice.fields.number("skill_count").map(|n| n as usize);
                    let tier = match text("skill_rarity") {
                        Some("Common") => 0,
                        Some("Rare") => 1,
                        Some("Epic") => 2,
                        Some("Legendary") => 3,
                        Some("None") => 4,
                        _ => {
                            w.gap = true;
                            continue;
                        }
                    };
                    w.proposals
                        .push(skill_key(w.hero, text("skill_name").unwrap_or("?"), tier));
                }
                "object_proposed" => {
                    w.finished = true;
                    w.proposals
                        .push(text("object_name").unwrap_or("?").to_owned());
                }
                "event_end" if text("type") == Some("refugee") => {
                    let id = text("event_name").unwrap_or("unknown");
                    w.outcome = history::scenario_name(id).unwrap_or(id).to_owned();
                    w.finished = true;
                }
                "skill_selected" | "object_selected" => {
                    let name = text("skill_name")
                        .or_else(|| text("object_name"))
                        .unwrap_or("unknown");
                    if kind == "object_selected"
                        && matches!(w.evidence, "item offers" | "single offer")
                    {
                        w.selected_outside = !w.cards.iter().any(|id| id == name);
                    }
                    w.outcome = heroes::display(&row, name)
                        .unwrap_or_else(|| items::name(name))
                        .to_owned();
                    w.finished = true;
                }
                "ui:close"
                    if matches!(
                        text("class"),
                        Some("SelectionMenu" | "SandmanMenu" | "MagicMirrorMenu")
                    ) =>
                {
                    w.finished = true
                }
                _ => (),
            }
        }
        for i in 1..=8 {
            let field = |key| row.get(&format!("grant_{i}_{key}"));
            let Some(owner) = field("screen_serial").and_then(Value::as_u64) else {
                continue;
            };
            let Some(serial) = field("serial").and_then(Value::as_u64) else {
                continue;
            };
            if let Some(window) = windows.get_mut(&(session, owner)) {
                let resource = field("resource").and_then(Value::as_str);
                let label = resource.map(items::name).unwrap_or("unidentified");
                window.grants.insert(serial, label.to_owned());
            }
        }
        if let Some(serial) = row.get("selection_serial").and_then(Value::as_u64) {
            let w = windows.entry((session, serial)).or_default();
            w.sample(&row);
            if w.evidence == "item offers" {
                for id in items::unranked(&row, &w.cards) {
                    missing.insert(items::name(id).to_owned());
                }
            }
        }
    }
    for ((_, serial), w) in &windows {
        let evidence = if w.evidence.is_empty() {
            "no earlier sample"
        } else {
            w.evidence
        };
        *totals.entry(evidence).or_insert(0) += 1;
        write!(out, "#{serial}  {}  [{evidence}]", w.kind)?;
        if w.evidence == "single offer" {
            write!(out, "  {}", items::name(&w.cards[0]))?;
        }
        if !w.context.is_empty() {
            write!(out, "  context {}", w.context)?;
        }
        if !w.outcome.is_empty() {
            write!(out, "  outcome {}", w.outcome)?;
        }
        if let Some(result) = w.comparison() {
            *comparisons.entry(result).or_insert(0) += 1;
            write!(out, "  proposals: {result}")?;
        }
        for name in w.grants.values() {
            write!(out, "  grant during menu: {name}")?;
        }
        if w.cached {
            write!(out, "  cached")?;
        }
        if w.selected_outside {
            write!(out, "  selection absent from last observation")?;
        }
        if w.repeated {
            write!(out, "  unchanged cards after Star spend")?;
        }
        writeln!(out)?;
    }
    writeln!(out, "{} menu openings", windows.len())?;
    for (status, n) in totals {
        writeln!(out, "  {status}: {n}")?;
    }
    for (status, n) in comparisons {
        writeln!(out, "  proposals {status}: {n}")?;
    }
    if !missing.is_empty() {
        writeln!(
            out,
            "Unranked items: {}",
            missing.into_iter().collect::<Vec<_>>().join(", ")
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(rows: &[Value]) -> String {
        let input = rows
            .iter()
            .map(|row| {
                json!({"version":1,"elapsed_ms":500,
            "snapshot":{"status":"fresh","data":row}})
                .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut out = Vec::new();
        run(input.as_bytes(), &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn native_menu_ids_are_chapter_local() {
        let open = |chapter| {
            json!({"bridge_provider":"native","chapter":chapter,
            "selection_serial":8,"selection_kind":"refugee","selection_context":"Refugee_Scenario_Man_3"})
        };
        let s = report(&[open(1), open(1), open(2)]);
        assert_eq!(s.matches("#8  refugee").count(), 2);
    }

    #[test]
    fn late_scenario_does_not_count_as_preview() {
        let open = json!({"choice_1_event":"ui:open","choice_1_class":"SelectionMenu","choice_1_serial":5,
            "selection_serial":5,"selection_kind":"other"});
        let end = json!({"choice_1_event":"event_end","choice_1_type":"refugee","choice_1_screen_serial":5,
            "choice_1_event_name":"Refugee_Scenario_Man_2","choice_1_serial":6,
            "selection_kind":"other","selection_serial":5,"selection_context":"late"});
        let s = report(&[open, end.clone(), end]);
        assert!(s.contains("#5  other  [no cards]  outcome Wayland") && !s.contains("late"));
        assert_eq!(s.matches("Wayland").count(), 1);
    }

    #[test]
    fn coverage_requires_visible_slots_before_the_first_purchase() {
        let open = json!({"shop":1,"selection_screen":"SandmanMenu","selection_kind":"shop",
            "selection_serial":7,"stock_probe":"Extra_MO_Choice;Power_Up_Sandman_Minor_Reroll",
            "shop_slots_status":"pending"});
        let mut verified = open.clone();
        verified["shop_slots_status"] = json!("sampled");
        verified["shop_slots_matched"] = json!(6);
        verified["shop_slots"] = json!(concat!(
            "Power_Up_Sandman_Minor_Reroll=0|Power_Up_Sandman_Minor_Heal=1|",
            "Power_Up_Sandman_Medium_Duplicate_Rare_Object=0|Reduce_All_DS_Price=0|",
            "Power_Up_Sandman_Major_Duplicate_Epic_Object=0|Dash_Gain_Charge=0"
        ));
        let s = report(&[open.clone(), verified.clone(), open.clone()]);
        assert!(s.contains("verified shop slots: 1") && !s.contains("pool only"));
        for (k, v) in [
            ("shop_slots_matched", json!(5)),
            ("shop_purchases", json!(1)),
            ("selection_blocked", json!(true)),
            ("shop_slots", json!("unknown=0")),
            ("selection_kind", json!("mirror")),
        ] {
            let mut row = verified.clone();
            row[k] = v;
            assert!(report(&[open.clone(), row]).contains("pool only: 1"), "{k}");
        }
        let purchase =
            json!({"choice_1_event":"sandman_buy","choice_1_screen_serial":7,"choice_1_serial":8});
        assert!(report(&[open, purchase, verified]).contains("pool only: 1"));
    }

    #[test]
    fn single_offers_pools_and_missing_samples_stay_distinct() {
        let s = report(&[
            json!({"selection_kind":"shop","selection_serial":4,"stock_probe":"Healing_Effect;Copy_Card"}),
            json!({"selection_kind":"item_or_reward","selection_serial":7,"item_menu":1,
                "selection_screen":"SelectionMenu","stock_probe":"Temp_Dmg_Per_Health_Globe","stock_sources":"owner_resource"}),
            json!({"choice_1_serial":9,"choice_1_class":"SelectionMenu","choice_1_event":"ui:open",
                "choice_2_serial":10,"choice_2_class":"SelectionMenu","choice_2_event":"ui:close","choice_2_screen_serial":9}),
        ]);
        assert!(s.contains("3 menu openings") && s.contains("single offer: 1"));
        assert!(s.contains("pool only: 1") && s.contains("no earlier sample: 1"));
    }

    #[test]
    fn numbered_upgrade_aliases_match_only_at_the_observed_rarity() {
        let open = json!({"selection_serial":3,"selection_kind":"talent","hero_name":"Pied Piper",
            "candidate_count":1,"candidate_1":"Skill Controller Ultimate 2 Explosion","candidate_tier_1":1});
        let mut result = json!({"choice_1_serial":4,"choice_1_screen_serial":3,
            "choice_1_event":"skill_proposed","choice_1_skill_name":"SkillControllerUltimate2Upgrade1",
            "choice_1_skill_rarity":"Rare","choice_1_skill_count":1});
        assert!(report(&[open.clone(), result.clone()]).contains("proposals: match"));
        result["choice_1_skill_rarity"] = json!("Common");
        assert!(report(&[open, result]).contains("different cards or tiers"));
    }

    #[test]
    fn proposals_compare_against_the_previous_frame_even_when_selection_arrives_first() {
        let open = json!({"selection_serial":3,"selection_kind":"talent","hero_name":"Juliet","candidate_count":2,
            "candidate_1":"Skill Controller Attack Controller Burst","candidate_tier_1":1,
            "candidate_2":"Skill Controller Passive Bonus Object","candidate_tier_2":0});
        let mut result = json!({"hero_name":"Juliet",
            "choice_1_serial":4,"choice_1_screen_serial":3,"choice_1_event":"skill_selected",
            "choice_1_skill_name":"SkillControllerAttackControllerBurst",
            "choice_2_serial":5,"choice_2_screen_serial":3,"choice_2_event":"skill_proposed",
            "choice_2_skill_name":"SkillControllerAttackControllerBurst","choice_2_skill_rarity":"Rare","choice_2_skill_count":1});
        assert!(report(&[open.clone(), result.clone()]).contains("subset of candidates"));
        result["choice_2_skill_rarity"] = json!("Epic");
        assert!(report(&[open, result]).contains("different cards or tiers"));
    }

    #[test]
    fn unchanged_paid_roll_survives_deduplication() {
        let mut row = json!({"selection_kind":"item_or_reward","selection_serial":7,"item_menu":1,
            "selection_screen":"SelectionMenu","stock_probe":"Damage_Power|Healing_Effect",
            "stock_sources":"owner_resource|owner_resource","rerolls":2});
        let before = row.clone();
        row["rerolls"] = json!(1);
        let pick = json!({"choice_1_serial":8,"choice_1_event":"object_selected","choice_1_screen_serial":7,
            "choice_1_object_name":"Damage_Attack"});
        let output = report(&[before, row.clone(), row, pick]);
        assert!(output.contains("unchanged cards after Star spend"));
        assert!(output.contains("selection absent from last observation"));
    }
}
