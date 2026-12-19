use super::*;

#[derive(Default)]
pub(super) struct Pickups {
    counts: BTreeMap<String, u64>,
    screens: HashMap<(u64, &'static str), [u64; 2]>,
    grant_serial: u64,
    totals: String,
    anchored: bool,
    removed: bool,
    menu: Option<Trade>,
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

    pub fn choice(&mut self, row: &Row, i: usize, id: &str) {
        let screen = num(row, &format!("choice_{i}_screen_serial")).unwrap_or_default();
        // A locked chest reports a single selection even when two copies drop.
        // The post-pick "locked" flag is already clear after spending the key.
        let doubled = self.chest.as_ref().is_some_and(|(serial, ids)| {
            screen == *serial
                && ids.iter().any(|offer| offer == id)
                && text(row, &format!("choice_{i}_event")) == "object_selected"
                && (1..=12).any(|j| {
                    text(row, &format!("choice_{j}_event")) == "open_chest"
                        && num(row, &format!("choice_{j}_screen_serial")) == Some(screen)
                })
        });
        self.record(screen, id, true, if doubled { 2 } else { 1 });
    }

    pub fn sale(&mut self, row: &Row, i: usize) {
        if let Some(menu) = self.menu.take()
            && let Some(id) = menu.sold_raven(row, i)
            && self.counts.get(id).copied().unwrap_or_default()
                > self.sold.get(id).copied().unwrap_or_default()
        {
            *self.sold.entry(id).or_default() += 1;
        }
    }

    pub fn removal(&mut self) {
        self.removed = true;
        self.counts.clear();
        self.screens.clear();
        self.sold.clear();
    }

    pub fn update(&mut self, row: &mut Row) {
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
            self.counts = stacks(row);
            self.anchored = true;
            self.removed = false;
            totals.clone_into(&mut self.totals);
            // Old recordings briefly reported cumulative grants as reconciled
            // after a trade, before the next registration callback.
            if self.sold.is_empty() || text(row, "grant_history") != "first_chapter" {
                self.sold.clear();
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
            if self.anchored {
                row.insert("review_includes_save".into(), true.into());
            }
        }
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
        })
    }

    fn sold_raven(&self, row: &Row, i: usize) -> Option<&'static str> {
        if num(row, &format!("choice_{i}_screen_serial"))? != self.screen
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
