use crate::coach::{Advice, Row};
use serde_json::Value;

fn reward_room(row: &Row) -> bool {
    for i in (1..=12).rev() {
        let field = |key| {
            row.get(&format!("choice_{i}_{key}"))
                .and_then(Value::as_str)
        };
        match field("event") {
            Some("ui:open") if field("class") == Some("SelectionMenu") => continue,
            Some("event_end") => {
                return field("event_name")
                    .is_some_and(|s| s.starts_with("grimoire_") || s.contains("astral"));
            }
            Some("gameplay:GRIMOIRE_QUEST_FINISHED") => return true,
            Some(_) => return false,
            None => (),
        }
    }
    false
}

fn chest_pick(row: &Row) -> Option<Advice> {
    let text = |key| row.get(key).and_then(Value::as_str);
    if text("selection_screen") != Some("SelectionMenu")
        || text("selection_kind") != Some("item_or_reward")
        || row.get("item_menu")?.as_u64()? != 1
        || text("stock_sources") != Some("owner_resource|owner_resource|owner_resource")
    {
        return None;
    }
    let ids: Vec<_> = text("stock_probe")?.split('|').map(str::to_owned).collect();
    if ids.len() != 3 || ids.iter().any(|id| id.starts_with("Power_Up_")) {
        return None;
    }
    let ranked = crate::items::rank(row, &ids).ok()?;
    let best = crate::items::winner(&ranked)?;
    let slot = ids.iter().position(|id| id == best.id)? + 1;
    Some(Advice {
        title: format!("Pick {slot}  ·  {}", crate::items::name(best.id)),
        detail: best.reason.into(),
    })
}

pub fn recommend(row: &Row) -> Option<Advice> {
    let n = |key: &str| row.get(key).and_then(Value::as_u64);
    let shop =
        n("shop") == Some(1) || row.get("selection_kind").and_then(Value::as_str) == Some("shop");
    let item = n("item_menu") == Some(1)
        || row.get("selection_kind").and_then(Value::as_str) == Some("item_or_reward");
    if n("skill_menu") == Some(1) || !(shop || item) || (!shop && reward_room(row)) {
        return None;
    }
    if !shop && let Some(pick) = chest_pick(row) {
        return Some(pick);
    }
    let [common, rare, epic] = crate::items::targets(row)?;
    let label = if shop { "Shop targets" } else { "Item targets" };
    Some(Advice {
        title: format!("{label}  ·  Common: {common}"),
        detail: format!("Rare: {rare}   /   Epic: {epic}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_during_item_or_shop_menu() {
        let mut r = json!({"held_talents":"Skill Controller Attack Move Speed | Skill Controller Primary Evasion | Skill Controller Attack Ghost Notes","item_menu":1,"power_cooldown_multiplier":0.75,"choice_1_object_name":"Old choice"});
        let read = |r: &Value| recommend(r.as_object().unwrap());
        let advice = read(&r).unwrap();
        assert!(advice.title.contains("Eternal Rose"));
        assert!(
            advice.detail.contains("Ace of Spades Card") && advice.detail.contains("Charmstone")
        );
        r["choice_1_event"] = json!("event_end");
        r["choice_1_event_name"] = json!("grimoire_medium");
        r["choice_2_event"] = json!("ui:open");
        r["choice_2_class"] = json!("SelectionMenu");
        assert!(read(&r).is_none());
        r["item_menu"] = json!(0);
        assert!(read(&r).is_none());
        r["shop"] = json!(1);
        r["revives"] = json!(1);
        assert!(read(&r).unwrap().detail.contains("Fairy Dust"));
        r["skill_menu"] = json!(1);
        assert!(read(&r).is_none());
        r["skill_menu"] = json!(0);
        r["held_talents"] = json!("");
        assert!(read(&r).unwrap().detail.contains("Fairy Dust"));
    }
}
