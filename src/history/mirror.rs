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
        && crate::telemetry::slots(row).any(|s| {
            s.text("event") == Some("ui:close")
                && s.text("class") == Some("MagicMirrorMenu")
                && s.number("screen_serial") == Some(menu)
        })
}

fn latest(row: &Row) -> Option<(u64, usize)> {
    (1..=8)
        .filter_map(|i| Some((row.get(&format!("grant_{i}_serial"))?.as_u64()?, i)))
        .max()
}

fn registration_matches(before: &Row, after: &Row) -> bool {
    match (
        before.get("item_registrations"),
        after.get("item_registrations"),
    ) {
        (Some(a), Some(b)) => a
            .as_u64()
            .and_then(|n| n.checked_add(1))
            .is_some_and(|n| b.as_u64() == Some(n)),
        // After a form swap we can still match a menu-specific grant with the
        // exact price paid from an independently checked solo scene balance.
        (None, None) => [before, after].iter().all(|row| {
            row.get("hero_name").and_then(|v| v.as_str()) == Some("Sun Wukong")
                && !crate::coach::party(row)
                && row.get("hero_count").and_then(|v| v.as_u64()) == Some(1)
                && row.get("game_session_size").and_then(|v| v.as_u64()) == Some(1)
                && row.get("wukong_form").and_then(|v| v.as_bool()) == Some(false)
                && row.get("scene_shards") == row.get("shards")
        }),
        _ => false,
    }
}

pub(super) fn purchase(before: &Row, after: &Row) -> Option<(&'static str, u16)> {
    let menu = before.get("selection_serial")?.as_u64()?;
    let same = open(after) && after.get("selection_serial") == before.get("selection_serial");
    if !(same || closed(after, menu))
        || before.get("chapter")? != after.get("chapter")?
        || before.get("hero_name")? != after.get("hero_name")?
        || !registration_matches(before, after)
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
    let factor = items::global_price_factor(before)?;
    let balance = after.get("shards")?.as_f64()?;
    let spent = before.get("shards")?.as_f64()? - balance;
    let expected = (f64::from(items::shop_price(id)?) * factor).round();
    if balance < 0. || expected < 1. || spent != expected {
        return None;
    }
    Some((item.name.as_deref()?, spent as u16))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    fn history(rows: &[Value]) -> String {
        let input = rows
            .iter()
            .enumerate()
            .map(|(i, data)| {
                json!({"version":1,"elapsed_ms":i*1000,"snapshot":{"status":"fresh","data":data}})
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut output = Vec::new();
        crate::history::run(input.as_bytes(), &mut output).unwrap();
        String::from_utf8(output).unwrap()
    }

    fn mirror() -> Value {
        json!({"hero_name":"Pied Piper", "chapter":2, "selection_kind":"mirror",
            "selection_screen":"MagicMirrorMenu","selection_serial":887,
            "shards":716.5,"item_registrations":11,"grant_8_serial":35,
            "reduce_all_dream_shard_prices":0.6561,"dream_shard_costs_modifier":0})
    }

    fn grant(row: &Value, id: &str, balance: f64) -> Value {
        let mut next = row.clone();
        next["grant_8_serial"] = json!(row["grant_8_serial"].as_u64().unwrap() + 1);
        next["item_registrations"] = json!(row["item_registrations"].as_u64().unwrap() + 1);
        next["grant_8_kind"] = json!("oCDtEntityCpntMagicalObject");
        next["grant_8_count"] = json!(1);
        next["grant_8_resource"] = json!(id);
        next["grant_8_screen_serial"] = row["selection_serial"].clone();
        next["shards"] = json!(balance);
        next
    }

    #[test]
    fn final_purchase_can_be_published_after_the_mirror_closed() {
        let start = mirror();
        let first = grant(&start, "Gain_Armor_From_Talents_Rarity", 618.5);
        let mut last = grant(&first, "Reduce_Secondary_CD", 454.5);
        for key in ["selection_screen", "selection_kind", "selection_serial"] {
            last.as_object_mut().unwrap().remove(key);
        }
        assert!(history(&[first.clone(), last.clone()]).is_empty());
        last["choice_1_event"] = json!("ui:close");
        last["choice_1_class"] = json!("MagicMirrorMenu");
        last["choice_1_screen_serial"] = json!(887);
        assert_eq!(
            history(&[start, first, last.clone(), last]),
            concat!(
                "00:01  Mirror  Dragon Hide  98 shards (balance change)\n",
                "00:02  Mirror  Raven Beak  164 shards (balance change)\n"
            )
        );
    }

    #[test]
    fn dreamcatcher_discounts_the_following_purchase() {
        let mut start = mirror();
        start["shards"] = json!(229);
        start["reduce_all_dream_shard_prices"] = json!(0.9);
        let mut first = grant(&start, "Reduce_All_DS_Price", 139.);
        first["reduce_all_dream_shard_prices"] = json!(0.81);
        let last = grant(&first, "Damage_Attack", 17.);
        let text = history(&[start, first.clone(), first, last]);
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("Dreamcatcher  90 shards"));
        assert!(text.contains("Ace of Spades Card  122 shards"));
    }

    #[test]
    fn returned_form_can_use_verified_scene_spend_and_a_single_mirror_grant() {
        let mut start = mirror();
        let mut end = grant(&start, "Gain_Armor_From_Talents_Rarity", 618.5);
        for row in [&mut start, &mut end] {
            row.as_object_mut().unwrap().remove("item_registrations");
            row["hero_name"] = json!("Sun Wukong");
            row["scene_shards"] = row["shards"].clone();
            row["wukong_form"] = json!(false);
            row["hero_count"] = json!(1);
            row["game_session_size"] = json!(1);
        }
        assert!(history(&[start.clone(), end.clone()]).contains("Dragon Hide"));
        for (k, v) in [
            ("scene_shards", json!(600)),
            ("game_session_size", json!(2)),
            ("grant_8_screen_serial", json!(889)),
            ("wukong_form", json!(true)),
        ] {
            let mut bad = end.clone();
            bad[k] = v;
            assert!(history(&[start.clone(), bad]).is_empty(), "{k}");
        }
    }

    #[test]
    fn reject_combined_or_unrelated_changes() {
        let start = mirror();
        for (key, value) in [
            ("selection_blocked", json!(true)),
            ("selection_serial", json!(888)),
            ("selection_kind", json!("shop")),
            ("chapter", json!(1)),
            ("hero_name", json!("Melusine")),
            ("item_registrations", json!(13)),
            ("grant_8_id", json!("Reduce_Secondary_CD")),
            ("grant_8_count", json!(2)),
            ("grant_8_serial", json!(37)),
            ("grant_8_screen_serial", json!(886)),
            ("shards", json!(617.5)),
        ] {
            let mut end = grant(&start, "Gain_Armor_From_Talents_Rarity", 618.5);
            end[key] = value;
            assert!(history(&[start.clone(), end]).is_empty(), "{key}");
        }
    }
}
