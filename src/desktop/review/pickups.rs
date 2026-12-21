use super::*;

#[derive(Default)]
pub(super) struct Pickups {
    counts: BTreeMap<String, u64>,
    screens: HashMap<(u64, &'static str), [u64; 2]>,
    grant_serial: u64,
    totals: String,
    anchored: bool,
    reload_checked: Option<u64>,
    removed: bool,
    menu: Option<Trade>,
    dodger: Option<CardTrade>,
    chest: Option<(u64, Vec<String>)>,
    sold: BTreeMap<&'static str, u64>,
}

impl Pickups {
    // Choice and grant callbacks can arrive in either order. Match by menu
    // and object, keeping additional grants such as Shaping copies.
    fn record(&mut self, screen: u64, id: &str, choice: bool, n: u64) {
        let Some(item) = items::catalog_item(id).filter(|m| m.rarity != "Powerups") else {
            return;
        };
        let pair = self.screens.entry((screen, &item.id)).or_default();
        let before = pair[0].max(pair[1]);
        let side = &mut pair[usize::from(choice)];
        *side = side.saturating_add(n);
        let added = pair[0].max(pair[1]) - before;
        if added > 0 {
            let count = self.counts.entry(item.id.clone()).or_default();
            if *count == 0 || !matches!(item.rarity.as_str(), "Legendary" | "Cursed") {
                *count = count.saturating_add(added);
            }
        }
    }

    pub fn choice(&mut self, row: &Row, choice: &crate::telemetry::Choice<'_>, id: &str) {
        let screen = choice.fields.number("screen_serial").unwrap_or_default();
        // A locked chest reports a single selection even when two copies drop.
        // The post-pick "locked" flag is already clear after spending the key.
        let doubled = self.chest.as_ref().is_some_and(|(serial, ids)| {
            choice.event == "object_selected"
                && screen == *serial
                && ids.iter().any(|offer| offer == id)
                && crate::telemetry::slots(row).any(|s| {
                    s.text("event") == Some("open_chest")
                        && s.number("screen_serial") == Some(screen)
                })
        });
        self.record(screen, id, true, if doubled { 2 } else { 1 });
    }

    pub fn trade(&mut self, row: &Row, screen: Option<u64>, refugee: &str) {
        self.dodger = None;
        if refugee == "Refugee_Scenario_Child_2" {
            self.dodger = self
                .menu
                .take()
                .filter(|m| Some(m.screen) == screen)
                .and_then(|m| m.cards);
            return;
        }
        if refugee != "Refugee_Scenario_Old_Man_2" {
            return;
        }
        if let Some(menu) = self.menu.take()
            && let Some(id) = menu.sold_raven(row, screen)
            && self.counts.get(id).copied().unwrap_or_default()
                > self.sold.get(id).copied().unwrap_or_default()
        {
            *self.sold.entry(id).or_default() += 1;
        }
    }

    pub fn removal(&mut self) {
        self.dodger = None;
        self.removed = true;
        self.counts.clear();
        self.screens.clear();
        self.sold.clear();
    }

    // A resumed chapter may have lost callbacks before a map change. Only
    // bridge the opening snapshot when the independent registration surplus
    // accounts for every copy and no previously observed item disappears.
    fn reload(&mut self, row: &Row) -> Option<BTreeMap<String, u64>> {
        let chapter = num(row, "chapter")?;
        if self.reload_checked == Some(chapter)
            || num(row, "resume_chapter")?.checked_add(1)? != chapter
            || num(row, "play_ms")? != 0
            || text(row, "grant_history") != "resumed"
            || text(row, "game_build") != "verified"
            || row.get("grant_observer")? != true
            || num(row, "grant_unresolved")? != 0
            || num(row, "item_registrations_unknown")? != 0
            || row.contains_key("transformed_hero")
            || row.contains_key("hero_binding_lost")
            || row.contains_key("item_stacks")
            || !self.sold.is_empty()
        {
            return None;
        }
        let registrations = num(row, "item_registrations")?;
        if num(row, "item_registrations_flagged")? != registrations {
            return None;
        }
        use crate::inventory::probe::{self, Probe};
        let Probe::Sample(entries) = probe::read(row)? else {
            return None;
        };
        self.reload_checked = Some(chapter);
        let mut counts = BTreeMap::new();
        for (id, value) in entries {
            let count = u64::from(value?);
            let item = items::catalog_item(id)?;
            if !(1..=99).contains(&count)
                || item.rarity == "Powerups"
                || (count > 1 && matches!(item.rarity.as_str(), "Legendary" | "Cursed"))
                || id == "Destroy_Legendary_To_Damage"
            {
                return None;
            }
            counts.insert(id.to_owned(), count);
        }
        if counts.len() < 2
            || !counts.values().any(|&v| v > 1)
            || registrations.checked_sub(num(row, "grant_calls")?)? != counts.values().sum::<u64>()
            || self.counts.is_empty()
            || self
                .counts
                .iter()
                .any(|(id, n)| counts.get(id).is_none_or(|v| v < n))
        {
            return None;
        }
        Some(counts)
    }

    pub fn update(&mut self, row: &mut Row) {
        if let Some(trade) = self.dodger.take()
            && trade.current(row)
        {
            if let Some((id, before)) = trade.lost_card(row) {
                let sold = self.sold.entry(id).or_default();
                if self.counts.get(id).copied() == sold.checked_add(before) {
                    *sold += 1;
                }
            } else {
                self.dodger = Some(trade);
            }
        }
        self.menu = Trade::open(row);
        self.chest = num(row, "selection_serial")
            .filter(|&s| {
                s > 0
                    && text(row, "selection_flow") == "chest"
                    && num(row, "roll_cost_probe") == Some(2)
            })
            .map(|s| {
                (
                    s,
                    items::keyed_offers(row, crate::modifiers::Modifiers::read(row).fewer_choices),
                )
            });
        if text(row, "grant_history") == "removal" {
            self.removal();
        }
        for i in 1..=8 {
            let Some(serial) = num(row, &format!("grant_{i}_serial")) else {
                continue;
            };
            if serial <= self.grant_serial {
                continue;
            }
            self.grant_serial = serial;
            let id = text(row, &format!("grant_{i}_resource"));
            let screen = num(row, &format!("grant_{i}_screen_serial")).unwrap_or_default();
            let count = num(row, &format!("grant_{i}_count")).unwrap_or_default();
            self.record(screen, id, false, count);
        }
        let totals = text(row, "grant_totals");
        if row.contains_key("item_stacks") {
            let counts = stacks(row);
            if text(row, "grant_history") == "resumed" {
                // A saved score can still count the card given to Dodger.
                self.sold.retain(|id, _| {
                    items::card_source(id).is_some()
                        && counts
                            .get(*id)
                            .zip(self.counts.get(*id))
                            .is_some_and(|(new, old)| new >= old)
                });
            } else if !matches!(text(row, "grant_history"), "first_chapter" | "unresolved") {
                self.sold.clear();
            }
            self.counts = counts;
            self.anchored = true;
            self.removed = false;
            totals.clone_into(&mut self.totals);
            // Old recordings briefly reported cumulative grants as reconciled
            // after a trade, before the next registration callback.
            if self.sold.is_empty() {
                return;
            }
        }
        if self.removed {
            return;
        }
        if totals != self.totals || self.counts.is_empty() {
            for (id, count) in stacks(row) {
                let current = self.counts.entry(id).or_default();
                *current = (*current).max(count);
            }
            totals.clone_into(&mut self.totals);
        }
        if let Some(counts) = self.reload(row) {
            self.counts = counts;
            self.anchored = true;
            row.insert("review_reload".into(), true.into());
        }
        if !self.counts.is_empty() {
            let shown: Row = self
                .counts
                .iter()
                .filter_map(|(id, &earned)| {
                    let sold = self.sold.get(id.as_str()).copied().unwrap_or_default();
                    let n = earned.saturating_sub(sold);
                    (n > 0).then(|| (id.clone(), n.into()))
                })
                .collect();
            row.insert("review_stacks".into(), shown.into());
            if !self.sold.is_empty() {
                row.insert("review_trades".into(), serde_json::json!(self.sold));
            }
            if self.anchored {
                row.insert("review_includes_save".into(), true.into());
            }
        }
    }
}

// Only subtract trades still counted in a linked checkpoint.
pub(super) fn carry_card_trades(row: &mut Row, traded: &Row, inventory: &BTreeMap<String, u64>) {
    let Some(saved) = row.get("checkpoint_items").and_then(Value::as_object) else {
        return;
    };
    let mut shown = stacks(row);
    let mut carried = row
        .get("review_trades")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (id, value) in traded {
        let prior = inventory.get(id).copied().unwrap_or_default();
        if items::card_source(id).is_some()
            && let Some(n) = value.as_u64()
            && prior
                .checked_add(n)
                .is_some_and(|total| num(saved, id) == Some(total))
            && let Some(count) = shown.get_mut(id)
            && *count >= n
        {
            *count -= n;
            carried.insert(
                id.clone(),
                n.saturating_add(num(&carried, id).unwrap_or_default())
                    .into(),
            );
        }
    }
    if !carried.is_empty() {
        shown.retain(|_, count| *count > 0);
        row.insert("review_stacks".into(), serde_json::json!(shown));
        row.insert("review_trades".into(), Value::Object(carried));
    }
}

// A Shylock sale reports no item ID. Require the exact Epic payout and
// one slot losing one multiplicative 25% reduction in the same menu.
const RAVENS: [(&str, &str); 5] = [
    ("Reduce_Primary_CD", "power_cooldown_multiplier"),
    ("Reduce_Secondary_CD", "special_cooldown_multiplier"),
    ("Reduce_Defensive_CD", "cooldown_reduction_defensive"),
    ("Reduce_Dash_CD", "cooldown_reduction_dash"),
    ("Reduce_CD_And_Buff_Ultimate", "cooldown_reduction_ultimate"),
];

struct Trade {
    screen: u64,
    shards: f64,
    before: [Option<f64>; 5],
    cards: Option<CardTrade>,
}

impl Trade {
    fn open(row: &Row) -> Option<Self> {
        if text(row, "selection_screen") != "SelectionMenu"
            || text(row, "selection_kind") != "other"
        {
            return None;
        }
        Some(Self {
            screen: num(row, "selection_serial")?,
            shards: row.get("shards")?.as_f64()?,
            before: RAVENS.map(|(_, k)| row.get(k).and_then(Value::as_f64)),
            cards: CardTrade::open(row),
        })
    }

    fn sold_raven(&self, row: &Row, screen: Option<u64>) -> Option<&'static str> {
        if screen? != self.screen
            || (row.get("shards")?.as_f64()? - self.shards - 450.).abs() > 0.001
        {
            return None;
        }
        let mut sold = None;
        for ((id, key), before) in RAVENS.into_iter().zip(self.before) {
            let (Some(a), Some(b)) = (before, row.get(key).and_then(Value::as_f64)) else {
                continue;
            };
            if a == b {
                continue;
            }
            if sold.is_some() || a < 0.01 || (a - b * 0.75).abs() > 0.00015 {
                return None;
            }
            sold = Some(id);
        }
        sold
    }
}

// Success alone does not prove a trade. The object list and ability
// bonus can update several samples apart after the dialogue closes.
struct CardTrade {
    play: u64,
    chapter: u64,
    run: u64,
    grants: String,
    cards: BTreeMap<&'static str, (u64, f64)>,
}

impl CardTrade {
    fn open(row: &Row) -> Option<Self> {
        if row.contains_key("transformed_hero") || row.contains_key("hero_binding_lost") {
            return None;
        }
        let crate::inventory::probe::Probe::Sample(values) = crate::inventory::probe::read(row)?
        else {
            return None;
        };
        let cards = values
            .into_iter()
            .filter_map(|(id, count)| {
                let (_, key) = items::card_source(id)?;
                Some((id, (u64::from(count?), row.get(key)?.as_f64()?)))
            })
            .collect::<BTreeMap<_, _>>();
        if cards.is_empty() {
            return None;
        }
        Some(Self {
            cards,
            play: num(row, "play_ms")?,
            chapter: num(row, "chapter")?,
            run: num(row, "combat_run")?,
            grants: text(row, "grant_totals").into(),
        })
    }

    fn current(&self, row: &Row) -> bool {
        num(row, "chapter") == Some(self.chapter)
            && num(row, "combat_run") == Some(self.run)
            && !row.contains_key("transformed_hero")
            && !row.contains_key("hero_binding_lost")
            && text(row, "grant_totals") == self.grants
            && num(row, "play_ms")
                .and_then(|t| t.checked_sub(self.play))
                .is_some_and(|ms| ms <= 5000)
    }

    fn lost_card(&self, row: &Row) -> Option<(&'static str, u64)> {
        let crate::inventory::probe::Probe::Sample(values) = crate::inventory::probe::read(row)?
        else {
            return None;
        };
        let mut lost = None;
        for (&id, &(before, power)) in &self.cards {
            let (_, key) = items::card_source(id)?;
            let delta = power - row.get(key)?.as_f64()?;
            let remaining = u64::from(values.get(id).copied().unwrap_or(Some(0))?);
            if remaining == before && delta == 0. {
                continue;
            }
            if lost.is_some() || remaining + 1 != before || (delta - 0.2).abs() > 0.00015 {
                return None;
            }
            lost = Some((id, before));
        }
        lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_stale_linked_checkpoint_needs_the_trade_subtracted() {
        let traded = json!({"Damage_Special":1});
        let previous = BTreeMap::from([("Damage_Special".into(), 1)]);
        for saved in [1, 2] {
            let mut row = json!({"checkpoint_items":{"Damage_Special":saved},
                "item_stacks":{"Damage_Special":saved+1,"Copy_Card":1}});
            carry_card_trades(
                row.as_object_mut().unwrap(),
                traded.as_object().unwrap(),
                &previous,
            );
            let result = stacks(row.as_object().unwrap());
            assert_eq!(result["Damage_Special"], 2);
            assert_eq!(result["Copy_Card"], 1);
        }
    }
}
