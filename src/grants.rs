mod reload;
use crate::{coach::Row, items::catalog_item};
pub(crate) use reload::Reload;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const UNKNOWN_CATALOG_ITEM: &str = "unknown_catalog_item";

pub fn catalog_warning(row: &Row) -> Option<&'static str> {
    (row.get("inventory_status").and_then(Value::as_str) == Some(UNKNOWN_CATALOG_ITEM))
        .then_some("Item catalog may be out of date")
}

// Only discount chapter reloads witnessed by the collector. Keep raw counters for audits.
fn live_registrations(row: &Row, distinct: usize) -> Option<u64> {
    let calls = row
        .get("item_registrations")
        .map_or(Some(0), Value::as_u64)?;
    let Some(extra) = row.get("chapter_registrations") else {
        return Some(calls);
    };
    let extra = extra.as_u64()?;
    let chapter = row.get("chapter")?.as_u64()?;
    let flagged = row.get("item_registrations_flagged")?.as_u64()?;
    if row.get("grant_history")?.as_str()? != "first_chapter"
        || extra > chapter.checked_mul(distinct as u64)?
        || extra > flagged
        || flagged > calls
        || row.get("item_registrations_unknown")?.as_u64()? != 0
    {
        return None;
    }
    calls.checked_sub(extra)
}

// Cumulative grants are evidence, not proof of current ownership.
pub(crate) struct Grants {
    pub stacks: BTreeMap<&'static str, u32>,
    total: u64,
    distinct: usize,
}

pub(crate) fn parse(row: &Row) -> Result<Grants, &'static str> {
    parse_with_checkpoint(row, row.get("checkpoint_items"))
}

pub(crate) fn parse_with_checkpoint(
    row: &Row,
    checkpoint: Option<&Value>,
) -> Result<Grants, &'static str> {
    if row.get("catalog_miss") == Some(&Value::Bool(true)) {
        return Err(UNKNOWN_CATALOG_ITEM);
    }
    let raw = row
        .get("grant_totals")
        .and_then(Value::as_str)
        .ok_or("invalid")?;
    let mut total = 0u64;
    let mut stacks = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for pair in raw.split('|').filter(|_| !raw.is_empty()) {
        let (id, count) = pair.split_once('=').ok_or("invalid")?;
        let count = count.parse::<u32>().map_err(|_| "invalid")?;
        if id.is_empty() || count == 0 || !seen.insert(id) {
            return Err("invalid");
        }
        let item = catalog_item(id).ok_or(UNKNOWN_CATALOG_ITEM)?;
        total += u64::from(count);
        if count > 1 && matches!(item.rarity.as_str(), "Legendary" | "Cursed") {
            return Err("invalid");
        }
        if item.rarity != "Powerups" {
            stacks.insert(item.id.as_str(), count);
        }
    }
    if row.get("grant_history").and_then(Value::as_str) == Some("resumed") {
        // Only a solo checkpoint can supply the starting inventory.
        if crate::coach::party(row) {
            return Err("partial");
        }
        let saved = checkpoint
            .and_then(Value::as_object)
            .filter(|m| !m.is_empty())
            .ok_or("partial")?;
        for (id, value) in saved {
            let count = value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("invalid")?;
            if id.is_empty() || count == 0 {
                return Err("invalid");
            }
            let item = catalog_item(id).ok_or(UNKNOWN_CATALOG_ITEM)?;
            let current = stacks.entry(item.id.as_str()).or_default();
            let combined = current.checked_add(count).ok_or("invalid")?;
            if item.rarity == "Powerups"
                || combined > 1 && matches!(item.rarity.as_str(), "Legendary" | "Cursed")
            {
                return Err("invalid");
            }
            *current = combined;
        }
    }
    Ok(Grants {
        stacks,
        total,
        distinct: seen.len(),
    })
}

// Each frame contains cumulative counts, so replay and HUD sampling rates can differ.
pub fn annotate(row: &mut Row) {
    if !row.contains_key("grant_totals") {
        return;
    }
    row.remove("active_items");
    row.remove("item_stacks");
    let Grants {
        stacks,
        total,
        distinct,
    } = match parse(row) {
        Ok(grants) => grants,
        Err(status) => {
            row.insert("inventory_status".into(), status.into());
            return;
        }
    };
    let history = row.get("grant_history").and_then(Value::as_str);
    let status = match history {
        Some("removal") => "removal",
        Some("unresolved") => "unresolved",
        Some("first_chapter" | "resumed")
            if row.get("grant_observer") == Some(&Value::Bool(true)) =>
        {
            if live_registrations(row, distinct) != Some(total) {
                "registration_mismatch"
            } else if stacks.contains_key("Destroy_Legendary_To_Damage") {
                "destruction"
            } else {
                "reconciled"
            }
        }
        _ => "partial",
    };
    publish(row, status, &stacks);
}

fn publish(row: &mut Row, status: &str, stacks: &BTreeMap<&str, u32>) {
    row.insert("inventory_status".into(), json!(status));
    if status == "reconciled" {
        row.insert(
            "active_items".into(),
            json!(stacks.keys().copied().collect::<Vec<_>>().join("|")),
        );
        row.insert("item_stacks".into(), json!(stacks));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame() -> Row {
        json!({"grant_history":"first_chapter","grant_observer":true,
            "grant_totals":"Damage_Attack=2|Power_Up_Sandman_Minor_Reroll=1",
            "item_registrations":3})
        .as_object()
        .unwrap()
        .clone()
    }
    #[test]
    fn filtered_unknown_grant_invalidates_partial_totals() {
        let mut row=json!({"grant_totals":"Damage_Attack=1","catalog_miss":true,"item_stacks":{},"active_items":[]}).as_object().unwrap().clone();
        annotate(&mut row);
        assert!(catalog_warning(&row).is_some());
        assert!(!row.contains_key("item_stacks") && !row.contains_key("active_items"));
    }

    #[test]
    fn counts_copies_once_and_excludes_services() {
        let mut row = frame();
        annotate(&mut row);
        annotate(&mut row);
        assert_eq!(row["active_items"], "Damage_Attack");
        assert_eq!(row["item_stacks"], json!({"Damage_Attack":2}));
        row.insert("grant_history".into(), json!("removal"));
        annotate(&mut row);
        assert!(!row.contains_key("active_items"));
    }
    #[test]
    fn chapter_reload_preserves_set_scoring_and_detects_new_mismatches() {
        let horn = "Gain_Regeneration_On_Low_Life";
        let mut row = json!({"chapter":1,"grant_history":"first_chapter","grant_observer":true,
            "grant_totals":format!("{horn}=3|Power_Up_Critical_Chance=1|Reduce_Dash_CD=1"),
            "item_registrations":8,"item_registrations_flagged":8,"item_registrations_unknown":0,
            "hp":115,"max_hp":171,"revives":5})
        .as_object()
        .unwrap()
        .clone();
        let ids = [horn, "Gain_Shield_From_Orbs", "Reduce_All_DS_Price"].map(String::from);
        let winner = |row: &Row| {
            crate::items::winner(&crate::items::rank(row, &ids).unwrap())
                .unwrap()
                .id
                .to_owned()
        };
        annotate(&mut row);
        assert_eq!(winner(&row), "Reduce_All_DS_Price");
        row.insert("chapter_registrations".into(), json!(3));
        annotate(&mut row);
        assert_eq!(winner(&row), horn);
        assert_eq!(row["item_stacks"][horn], 3);
        for (key, value) in [
            ("chapter", 0),
            ("item_registrations", 9),
            ("item_registrations_flagged", 2),
            ("item_registrations_unknown", 1),
        ] {
            let mut bad = row.clone();
            bad.insert(key.into(), json!(value));
            annotate(&mut bad);
            assert_eq!(bad["inventory_status"], "registration_mismatch");
            assert!(!bad.contains_key("item_stacks"));
        }
    }

    #[test]
    fn unknown_catalog_items_are_distinct_from_malformed_inventory_data() {
        let mut row = frame();
        row.insert(
            "grant_totals".into(),
            json!("Damage_Attack=2|UnlistedObject=1"),
        );
        annotate(&mut row);
        assert_eq!(
            catalog_warning(&row),
            Some("Item catalog may be out of date")
        );
        assert!(!row.contains_key("item_stacks"));

        row.insert("grant_totals".into(), json!("UnlistedObject=0"));
        annotate(&mut row);
        assert_eq!(catalog_warning(&row), None);
        assert_eq!(row["inventory_status"], "invalid");
    }

    #[test]
    fn uncertain_history_never_confirms_ownership() {
        for (key, value) in [
            ("grant_totals", json!("Unknown=3")),
            ("grant_totals", json!("Damage_Attack=2|Damage_Attack=1")),
            (
                "grant_totals",
                json!("Destroy_Legendary_To_Damage=1|Damage_Attack=2"),
            ),
            ("grant_observer", json!(false)),
            ("item_registrations", json!(4)),
            ("grant_history", json!("unresolved")),
            ("grant_history", json!("partial")),
        ] {
            let mut row = frame();
            row.insert(key.into(), value);
            annotate(&mut row);
            assert!(!row.contains_key("active_items"));
        }
    }
}
