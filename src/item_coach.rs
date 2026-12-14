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

fn verified_ids(row: &Row) -> Option<Vec<String>> {
    let text = |key| row.get(key).and_then(Value::as_str);
    if text("selection_screen") != Some("SelectionMenu")
        || text("selection_kind") != Some("item_or_reward")
        || row.get("item_menu")?.as_u64()? != 1
        || row.get("selection_blocked") == Some(&Value::Bool(true))
        || row.get("stock_probe_error") == Some(&Value::Bool(true))
        || row.get("shop").and_then(Value::as_u64) == Some(1)
        || row.get("skill_menu").and_then(Value::as_u64) == Some(1)
    {
        return None;
    }
    let ids: Vec<_> = text("stock_probe")?.split('|').map(str::to_owned).collect();
    if !(2..=6).contains(&ids.len())
        || !text("stock_sources")?
            .split('|')
            .eq(ids.iter().map(|_| "owner_resource"))
        || ids
            .iter()
            .any(|id| id.is_empty() || id.contains([';', '?']))
    {
        return None;
    }
    Some(ids)
}

pub fn room_pick(row: &Row) -> Option<Advice> {
    let ids = verified_ids(row)?;
    let (kind, tier) = ids.first()?.rsplit_once('_')?;
    let room = if kind.starts_with("Power_Up_Astral_") {
        "Astral"
    } else if kind.starts_with("Power_Up_Grimoire_") {
        "Grimoire"
    } else {
        return None;
    };
    let prefix = format!("Power_Up_{room}_");
    if !ids.iter().all(|id| {
        id.starts_with(&prefix) && id.ends_with(tier) && crate::items::reward_name(id).is_some()
    }) {
        return None;
    }
    let picks = crate::items::rank(row, &ids).ok()?;
    let best = crate::items::winner(&picks)?;
    let amount = crate::items::reward_amount(best.id)?;
    let detail = if room == "Astral" && best.id.contains("_Reroll_") {
        format!("{amount} · {}", best.reason)
    } else if room == "Astral"
        && best.id.contains("_Upgrade_Talents_")
        && matches!((row.get("level").and_then(Value::as_u64), row.get("talent_count").and_then(Value::as_u64)), (Some(level),Some(count)) if level > count && level <= 10)
    {
        format!("{amount} · Pick talents first")
    } else {
        amount
    };
    Some(Advice {
        title: format!("{room} · {}", crate::items::name(best.id)),
        detail,
    })
}

fn chest_pick(row: &Row) -> Option<Advice> {
    let ids = verified_ids(row)?;
    if ids.iter().any(|id| id.starts_with("Power_Up_")) {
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
    if n("skill_menu") == Some(1) || shop || !item || reward_room(row) {
        return None;
    }
    if let Some(pick) = chest_pick(row) {
        return Some(pick);
    }
    if row
        .get("stock_probe")
        .and_then(Value::as_str)
        .is_some_and(|s| s.contains("Power_Up_") || s.contains(';'))
    {
        return None;
    }
    let [common, rare, epic] = crate::items::target_ids(row)?;
    let [common, rare, epic] = [common, rare, epic].map(crate::items::name);
    Some(Advice {
        title: format!("Item targets  ·  Common: {common}"),
        detail: format!("Rare: {rare}   /   Epic: {epic}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn early_shrine_and_pending_talent_advice() {
        let mut row = json!({"level":3, "talent_count":1,"rerolls":3, "selection_screen":"SelectionMenu",
            "selection_kind":"item_or_reward","item_menu":1,
            "stock_probe":"Power_Up_Astral_Relearn_Talents_High|Power_Up_Astral_Upgrade_Talents_High|Power_Up_Astral_Reroll_High",
            "stock_sources":"owner_resource|owner_resource|owner_resource"});
        let advice = |r: &Value| room_pick(r.as_object().unwrap());
        let early = advice(&row).unwrap();
        assert_eq!(early.title, "Astral · Vision of Fate");
        assert!(early.detail.contains("+4 Stars of Fate"));
        row["level"] = json!(5);
        row["talent_count"] = json!(4);
        let later = advice(&row).unwrap();
        assert_eq!(later.title, "Astral · Vision of Enlightenment");
        assert!(later.detail.contains("Pick talents first"));
        row["selection_blocked"] = json!(true);
        assert!(advice(&row).is_none());
    }

    #[test]
    fn item_targets_exclude_shop_even_with_generated_stock() {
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
        assert!(read(&r).is_none());
        r["skill_menu"] = json!(1);
        assert!(read(&r).is_none());
        r["skill_menu"] = json!(0);
        r["shop"] = json!(0);
        r["selection_kind"] = json!("shop");
        r["stock_probe"] = json!("Spawn_Consumables");
        r["item_menu"] = json!(1);
        assert!(read(&r).is_none());
    }
}
