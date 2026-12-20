pub(crate) mod report;
use crate::{coach::Row, combat, heroes};
use serde_json::Value;

fn n(row: &Row, key: &str) -> Option<usize> {
    row.get(key)?.as_u64()?.try_into().ok()
}

// Conflicting counts still rule out solo assumptions, but cannot confirm a partner.
pub(crate) fn size(row: &Row) -> Option<usize> {
    ["game_session_size", "hero_count", "reported_players"]
        .into_iter()
        .filter_map(|k| n(row, k))
        .chain(
            row.get("party_rows")
                .and_then(Value::as_array)
                .map(Vec::len),
        )
        .find(|count| (2..=4).contains(count))
        .or_else(|| row.contains_key("party_1_label").then_some(2))
}

pub(crate) fn compatible(row: &Row, count: usize) -> bool {
    (2..=4).contains(&count)
        && n(row, "is_connected_to_session") != Some(0)
        && ["game_session_size", "hero_count", "reported_players"]
            .iter()
            .all(|k| !row.contains_key(*k) || n(row, k) == Some(count))
        && !row.contains_key("hero_binding_lost")
        && !row.contains_key("transformed_hero")
        && !row.contains_key("hero_unresolved")
}

// These are lobby picks. They do not prove which controller dealt a hit.
pub(crate) fn picks(row: &Row) -> Option<Vec<&str>> {
    let count = size(row)?;
    if !compatible(row, count)
        || !row.get("local_confirmed")?.as_bool()?
        || !matches!(row.get("roster_status")?.as_str()?, "matched" | "lobby")
        || heroes::identify(row)?.name != row.get("lobby_self")?.as_str()?
    {
        return None;
    }
    let picks: Vec<_> = row
        .get("lobby_allies")?
        .as_str()?
        .split('|')
        .take(4)
        .collect();
    (picks.len() == count - 1 && picks.iter().all(|p| heroes::known(p))).then_some(picks)
}

pub(crate) fn matched_pick(row: &Row, index: usize) -> Option<&str> {
    if row.get("roster_status")?.as_str()? != "matched" {
        return None;
    }
    let picks = picks(row)?;
    let prefix = format!("party_{index}_");
    let slot = n(row, &format!("{prefix}slot"))?;
    let pick = row.get(&format!("{prefix}pick"))?.as_str()?;
    ((1..=4).contains(&slot)
        && index <= picks.len()
        && picks.contains(&pick)
        && (1..=3).all(|i| i == index || n(row, &format!("party_{i}_slot")) != Some(slot)))
    .then_some(pick)
}

pub(crate) fn down(row: &Row) -> Option<usize> {
    let count = size(row)?;
    let down = n(row, "deathdoor_hero_count")?;
    (down <= count && n(row, "hero_count") == Some(count)).then_some(down)
}

pub(crate) fn line(row: &Row) -> Option<(String, String)> {
    let count = size(row)?;
    if n(row, "is_connected_to_session") == Some(0) {
        return None;
    }
    if let Some(down @ 1..) = down(row) {
        return Some(("Death’s Door".into(), format!("{down} of {count}")));
    }
    if row.get("map_open") != Some(&Value::Bool(true)) {
        return None;
    }
    let observed: f64 = (1..count)
        .flat_map(|i| {
            combat::KINDS.map(|kind| {
                row.get(&format!("party_{i}_enemy_damage_{kind}"))
                    .and_then(Value::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.)
                    .unwrap_or_default()
            })
        })
        .sum();
    if (1.0..1e12).contains(&observed) {
        let who = if count == 2 {
            matched_pick(row, 1).unwrap_or("Ally")
        } else {
            "Allies"
        };
        return Some((
            format!("{who} · Ch. damage"),
            format!("{}", observed as u64),
        ));
    }
    if count == 2
        && let Some(p) = picks(row)
    {
        return Some(("Lobby pick".into(), p[0].into()));
    }
    Some(("Co-op".into(), format!("{count} heroes")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_matched_slot_labels_damage() {
        let mut r = json!({"map_open":true,"hero_name":"Juliet","local_confirmed":true,"hero_count":2,
            "lobby_self":"Juliet","lobby_allies":"Romeo","roster_status":"lobby",
            "party_1_slot":2,"party_1_pick":"Romeo","party_1_dealt_attack":200,
            "party_1_unknown_target_damage":200});
        let read = |r: &Value| line(r.as_object().unwrap()).unwrap();
        assert_eq!(read(&r).1, "Romeo");
        r["party_1_enemy_damage_attack"] = json!(30);
        assert_eq!(read(&r), ("Ally · Ch. damage".into(), "30".into()));
        r["roster_status"] = json!("matched");
        assert_eq!(read(&r).0, "Romeo · Ch. damage");
        r["transformed_hero"] = json!("Juliet");
        assert_eq!(read(&r).0, "Ally · Ch. damage");
        r["deathdoor_hero_count"] = json!(1);
        assert_eq!(read(&r), ("Death’s Door".into(), "1 of 2".into()));
    }

    #[test]
    fn party_details_follow_the_map_but_down_alerts_survive_closing_it() {
        let mut r = json!({"hero_count":3,"selection_blocked":true,
            "party_1_enemy_damage_attack":30,"party_2_enemy_damage_power":5});
        let read = |r: &Value| line(r.as_object().unwrap());
        assert_eq!(read(&r), None);
        r["map_open"] = json!(true);
        assert_eq!(read(&r).unwrap().1, "35");
        r["map_open"] = json!(false);
        assert_eq!(read(&r), None);
        r["deathdoor_hero_count"] = json!(2);
        assert_eq!(read(&r).unwrap().1, "2 of 3");
        r["is_connected_to_session"] = json!(0);
        assert_eq!(read(&r), None);
    }

    #[test]
    fn sizes_and_partial_data_do_not_turn_into_named_partners() {
        for v in [
            json!({"reported_players":3}),
            json!({"party_1_label":"Romeo"}),
            json!({"hero_count":1,"game_session_size":2,"lobby_allies":"Romeo"}),
        ] {
            let r = v.as_object().unwrap();
            assert!(size(r).is_some());
            assert!(picks(r).is_none());
        }
        assert!(
            line(
                json!({"hero_count":1,"reported_players":1})
                    .as_object()
                    .unwrap()
            )
            .is_none()
        );
    }
}
