use super::*;

#[derive(Default)]
pub(super) struct Pickups {
    counts: BTreeMap<String, u64>,
    screens: HashMap<(u64, &'static str), [u64; 2]>,
    grant_serial: u64,
    totals: String,
    anchored: bool,
    removed: bool,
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
        self.record(screen, id, true, 1);
    }

    pub fn removal(&mut self) {
        self.removed = true;
        self.counts.clear();
        self.screens.clear();
    }

    pub fn update(&mut self, row: &mut Row) {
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
            return;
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
            row.insert("review_stacks".into(), serde_json::json!(self.counts));
            if self.anchored {
                row.insert("review_includes_save".into(), true.into());
            }
        }
    }
}
