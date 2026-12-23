// Reconstruct transactions only from confirmed solo observations.
use crate::{coach::Row, items};

#[derive(Default)]
pub(crate) struct Interactions {
    shop: Option<Stock>,
    camp: Option<Row>,
}
struct Stock {
    serial: u64,
    chapter: u64,
    hero: String,
    slots: String,
    shards: u32,
    free: bool,
}

impl Stock {
    fn read(row: &Row) -> Option<Self> {
        items::shop_offers(row)?;
        Some(Self {
            serial: row.get("selection_serial")?.as_u64()?,
            chapter: row.get("chapter")?.as_u64()?,
            hero: row.get("hero_name")?.as_str()?.to_owned(),
            slots: row.get("shop_slots")?.as_str()?.to_owned(),
            shards: items::balance(row)?,
            free: row.get("reduce_sandman_dream_shard_prices")?.as_f64()? == 0.,
        })
    }

    fn purchase(&self, next: &Self) -> Option<String> {
        if self.serial != next.serial || self.chapter != next.chapter || self.hero != next.hero {
            return None;
        }
        let mut bought = None;
        for ((id, sold), (other, now)) in items::slots(&self.slots)?
            .into_iter()
            .zip(items::slots(&next.slots)?)
        {
            if id != other || (sold && !now) {
                return None;
            }
            if !sold && now && bought.replace(id).is_some() {
                return None;
            }
        }
        let name = items::name(bought?);
        let price = match self.shards.checked_sub(next.shards)? {
            0 if self.free && !next.free => "Free".into(),
            n if n > 0 && !self.free => format!("{n} shards"),
            _ => return None,
        };
        Some(format!("Sandman · {name} · {price}"))
    }
}
impl Interactions {
    pub(crate) fn observe(&mut self, row: &Row) -> Option<String> {
        if row
            .get("bridge_provider")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            != "native"
            || crate::coach::party(row)
            || row.get("hero_count").and_then(|v| v.as_u64()) != Some(1)
            || row.get("game_session_size").and_then(|v| v.as_u64()) != Some(1)
            || row.contains_key("hero_binding_lost")
            || row.contains_key("transformed_hero")
        {
            *self = Self::default();
            return None;
        }
        if row.get("shop") != Some(&1.into()) {
            self.shop = None;
            if row.get("selection_kind").is_some_and(|v| v == "refugee") {
                self.camp = Some(row.clone());
            } else if row.get("paused") == Some(&0.into()) || row.contains_key("selection_screen") {
                let before = self.camp.take()?;
                return camp_effect(&before, row);
            }
            return None;
        }
        self.camp = None;
        // The intermediate frame often has the new balance but no verified stock.
        if !row.contains_key("shop_slots") {
            return None;
        }
        let old = self.shop.take();
        self.shop = Stock::read(row);
        old?.purchase(self.shop.as_ref()?)
    }
}

#[test]
fn one_sale_needs_correlated_stock_and_balance() {
    let stock = |serial, sold, shards, free| Stock {
        serial,
        chapter: 1,
        hero: "Pied Piper".into(),
        slots: format!("Damage_Attack={sold}|Damage_Power=0|a=0|b=0|c=0|d=0"),
        shards,
        free,
    };
    let before = stock(1, 0, 970, false);
    let after = stock(1, 1, 822, false);
    assert_eq!(
        before.purchase(&after).unwrap(),
        "Sandman · Ace of Spades Card · 148 shards"
    );
    assert_eq!(
        stock(1, 0, 822, true).purchase(&after).unwrap(),
        "Sandman · Ace of Spades Card · Free"
    );
    for invalid in [
        stock(1, 1, 970, false),
        stock(1, 0, 800, false),
        stock(2, 1, 822, false),
    ] {
        assert_eq!(before.purchase(&invalid), None);
    }
    assert_eq!(after.purchase(&before), None);
}

// A conversation alone is not evidence that a player took a deal.
fn camp_effect(before: &Row, after: &Row) -> Option<String> {
    if before.get("chapter")? != after.get("chapter")?
        || before.get("hero_name")? != after.get("hero_name")?
        || after.contains_key("selection_screen")
        || after
            .get("play_ms")?
            .as_u64()?
            .checked_sub(before.get("play_ms")?.as_u64()?)?
            > 500
    {
        return None;
    }
    let id = before.get("selection_context")?.as_str()?;
    let name = super::scenario_name(id)?;
    let delta = |k: &str| Some(after.get(k)?.as_f64()? - before.get(k)?.as_f64()?);
    let mut effects = vec![];
    for (field, unit, scale) in [
        ("shards", "shards", 1.),
        ("armor", "armor", 1.),
        ("attack_power", "% damage", 100.),
        ("rerolls", "Stars of Fate", 1.),
        ("revives", "feathers", 1.),
    ] {
        if let Some(value) = delta(field).map(|d| (d * scale).round())
            && value != 0.
        {
            let space = if unit.starts_with('%') { "" } else { " " };
            let label = match (unit, value.abs() == 1.) {
                ("Stars of Fate", true) => "Star of Fate",
                ("feathers", true) => "feather",
                _ => unit,
            };
            effects.push(format!("{value:+.0}{space}{label}"));
        }
    }
    if before
        .get("inventory_status")
        .is_some_and(|v| v == "reconciled")
        && after.get("inventory_status") == before.get("inventory_status")
        && let (Some(a), Some(b)) = (
            before.get("item_stacks").and_then(|v| v.as_object()),
            after.get("item_stacks").and_then(|v| v.as_object()),
        )
    {
        for key in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
            let change = b
                .get(key)
                .map_or(Some(0), |v| v.as_i64())?
                .checked_sub(a.get(key).map_or(Some(0), |v| v.as_i64())?)?;
            if change != 0 && items::catalog_item(key).is_some() {
                effects.push(format!("{change:+} {}", items::name(key)));
            }
        }
    }
    (!effects.is_empty() && effects.len() <= 4).then(|| format!("{name} · {}", effects.join(" · ")))
}

#[test]
fn camp_history_requires_a_local_change_on_close() {
    let mut observations = Interactions::default();
    let mut row = serde_json::json!({"hero_name":"Pied Piper","game_session_size":1,"hero_count":1,"bridge_provider":"native","chapter":2,"paused":1,"selection_kind":"refugee","selection_context":"Refugee_Scenario_Man_4","play_ms":714310,"shards":1524,"armor":108});
    assert_eq!(observations.observe(row.as_object().unwrap()), None);
    row.as_object_mut().unwrap().remove("selection_kind");
    assert_eq!(observations.observe(row.as_object().unwrap()), None);
    row["paused"] = 0.into();
    row["play_ms"] = 714427.into();
    row["shards"] = 1724.into();
    row["armor"] = 98.into();
    assert_eq!(
        observations.observe(row.as_object().unwrap()).as_deref(),
        Some("King’s Man · +200 shards · -10 armor")
    );
    assert_eq!(observations.observe(row.as_object().unwrap()), None);
    let before = row.clone();
    assert_eq!(
        camp_effect(before.as_object().unwrap(), row.as_object().unwrap()),
        None
    );
    row["play_ms"] = 720000.into();
    row["shards"] = 2000.into();
    assert_eq!(
        camp_effect(before.as_object().unwrap(), row.as_object().unwrap()),
        None
    );
}
