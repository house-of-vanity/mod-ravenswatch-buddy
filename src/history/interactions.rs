// Reconstruct transactions only from confirmed solo observations.
use crate::{coach::Row, items};

#[derive(Default)]
pub(crate) struct Interactions {
    shop: Option<Stock>,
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
            return None;
        }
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
