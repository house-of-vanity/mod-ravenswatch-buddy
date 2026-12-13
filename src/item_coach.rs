use crate::coach::{Advice, Row, owned};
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

pub fn recommend(row: &Row) -> Option<Advice> {
    let n = |key: &str| row.get(key).and_then(Value::as_u64);
    let shop =
        n("shop") == Some(1) || row.get("selection_kind").and_then(Value::as_str) == Some("shop");
    let item = n("item_menu") == Some(1)
        || row.get("selection_kind").and_then(Value::as_str) == Some("item_or_reward");
    if n("skill_menu") == Some(1) || !(shop || item) || (!shop && reward_room(row)) {
        return None;
    }
    let skills = owned(row);
    if !skills.contains(&"Virtuoso") {
        let detail = if n("revives").is_some_and(|v| v <= 1) {
            "Look for Fairy Dust or Dragon Hide"
        } else if n("rerolls").is_some_and(|v| v > 0) {
            "Look for Leprechaun Coin if you plan to reroll"
        } else {
            "Look for Dreamcatcher before spending shards"
        };
        return Some(Advice {
            title: if shop { "Shop targets" } else { "Item targets" }.into(),
            detail: detail.into(),
        });
    }
    let dash = skills.contains(&"Spinning Solo") || skills.contains(&"Music of the Spheres");
    let attack = skills.contains(&"Ghost Notes") || skills.contains(&"Chorus");
    let defense = n("revives").is_some_and(|v| v <= 1);
    let common = if defense {
        "Mermaid Tears"
    } else if dash {
        "Eternal Rose"
    } else if n("rerolls").unwrap_or(0) > 0 {
        "Leprechaun Coin"
    } else {
        "Dreamcatcher"
    };
    let rare = if defense {
        "Fairy Dust"
    } else if attack {
        "Ace of Spades Card"
    } else {
        "King of Clubs Card"
    };
    let epic = if dash
        && row
            .get("power_cooldown_multiplier")
            .and_then(Value::as_f64)
            .is_some_and(|v| v < 1.)
    {
        "Charmstone"
    } else if skills.contains(&"Chorus") {
        "Raven Beak"
    } else {
        "Raven Claw"
    };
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
