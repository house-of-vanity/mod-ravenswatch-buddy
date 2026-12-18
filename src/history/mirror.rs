// Mirror purchases can arrive with the menu close and no object_selected event.
// Correlate adjacent observations only. The recorder skips unchanged frames.
use crate::{coach::Row, items};

pub(super) fn open(row: &Row) -> bool {
    row.get("selection_kind").and_then(|v| v.as_str()) == Some("mirror")
        && row.get("selection_screen").and_then(|v| v.as_str()) == Some("MagicMirrorMenu")
        && !row.get("selection_blocked").is_some_and(|v| v == true)
}

fn closed(row: &Row, menu: u64) -> bool {
    !row.contains_key("selection_serial")
        && (1..=12).any(|i| {
            let field = |key| row.get(&format!("choice_{i}_{key}"));
            field("event").and_then(|v| v.as_str()) == Some("ui:close")
                && field("class").and_then(|v| v.as_str()) == Some("MagicMirrorMenu")
                && field("screen_serial").and_then(|v| v.as_u64()) == Some(menu)
        })
}

fn latest(row: &Row) -> Option<(u64, usize)> {
    (1..=8)
        .filter_map(|i| Some((row.get(&format!("grant_{i}_serial"))?.as_u64()?, i)))
        .max()
}

pub(super) fn purchase(before: &Row, after: &Row) -> Option<(&'static str, u16)> {
    let menu = before.get("selection_serial")?.as_u64()?;
    let same = open(after) && after.get("selection_serial") == before.get("selection_serial");
    if !(same || closed(after, menu))
        || before.get("chapter")? != after.get("chapter")?
        || before.get("hero_name")? != after.get("hero_name")?
        || after.get("item_registrations")?.as_u64()?
            != before.get("item_registrations")?.as_u64()?.checked_add(1)?
    {
        return None;
    }
    let (serial, index) = latest(after)?;
    let grant = |field| after.get(&format!("grant_{index}_{field}"));
    if serial != latest(before)?.0.checked_add(1)?
        || grant("screen_serial")?.as_u64()? != menu
        || grant("count")?.as_u64()? != 1
        || grant("kind")?.as_str()? != "oCDtEntityCpntMagicalObject"
    {
        return None;
    }
    let id = grant("resource")?.as_str()?;
    if grant("id")
        .and_then(|v| v.as_str())
        .is_some_and(|other| other != "unknown" && other != id)
    {
        return None;
    }
    let item = items::catalog_item(id)?;
    if !matches!(item.rarity.as_str(), "Common" | "Rare" | "Epic") {
        return None;
    }
    // Buying Dreamcatcher changes the next price. Use the previous global
    // multiplier and never apply a Sandman-specific discount here.
    let factor = before.get("reduce_all_dream_shard_prices")?.as_f64()?;
    if !(0. < factor && factor <= 1.) || before.get("dream_shard_costs_modifier")?.as_f64()? != 0. {
        return None;
    }
    let balance = after.get("shards")?.as_f64()?;
    let spent = before.get("shards")?.as_f64()? - balance;
    let expected = (f64::from(items::shop_price(id)?) * factor).round();
    if balance < 0. || expected < 1. || spent != expected {
        return None;
    }
    Some((item.name.as_deref()?, spent as u16))
}
