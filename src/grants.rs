use crate::{coach::Row, items::catalog_item};
use serde_json::{Value, json};
use std::collections::BTreeMap;

// Each frame contains cumulative counts, so replay and HUD sampling rates can differ.
pub fn annotate(row: &mut Row) {
    if !row.contains_key("grant_totals") {
        return;
    }
    row.remove("active_items");
    row.remove("item_stacks");
    row.insert("inventory_status".into(), json!("invalid"));
    let Some(raw) = row.get("grant_totals").and_then(Value::as_str) else {
        return;
    };
    let mut total = 0u64;
    let mut stacks = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for pair in raw.split('|').filter(|_| !raw.is_empty()) {
        let Some((id, count)) = pair.split_once('=') else {
            return;
        };
        let Some(item) = catalog_item(id) else { return };
        let Ok(count) = count.parse::<u32>() else {
            return;
        };
        if count == 0 || !seen.insert(id) {
            return;
        }
        total += u64::from(count);
        if count > 1 && matches!(item.rarity.as_str(), "Legendary" | "Cursed") {
            return;
        }
        if item.rarity != "Powerups" {
            stacks.insert(item.id.as_str(), count);
        }
    }
    let history = row.get("grant_history").and_then(Value::as_str);
    if history == Some("resumed") {
        let Some(saved) = row
            .get("checkpoint_items")
            .and_then(Value::as_object)
            .filter(|m| !m.is_empty())
        else {
            row.insert("inventory_status".into(), json!("partial"));
            return;
        };
        for (id, value) in saved {
            let Some(item) = catalog_item(id) else { return };
            let Some(count) = value.as_u64().and_then(|n| u32::try_from(n).ok()) else {
                return;
            };
            let current = stacks.entry(item.id.as_str()).or_default();
            let Some(combined) = current.checked_add(count) else {
                return;
            };
            if item.rarity == "Powerups"
                || count == 0
                || combined > 1 && matches!(item.rarity.as_str(), "Legendary" | "Cursed")
            {
                return;
            }
            *current = combined;
        }
    }
    let status = match history {
        Some("removal") => "removal",
        Some("unresolved") => "unresolved",
        Some("first_chapter" | "resumed")
            if row.get("grant_observer") == Some(&Value::Bool(true)) =>
        {
            // The collector omits zero registrations before the first live grant.
            let registrations = row.get("item_registrations").map_or(Some(0), Value::as_u64);
            if registrations != Some(total) {
                "registration_mismatch"
            } else if stacks.contains_key("Destroy_Legendary_To_Damage") {
                "destruction"
            } else {
                "reconciled"
            }
        }
        _ => "partial",
    };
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
