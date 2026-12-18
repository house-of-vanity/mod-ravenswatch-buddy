// Presence in a recording is evidence for review, not a count of events or proof of accuracy.
use super::{BTreeSet, Row, number, text};

pub(super) fn observe(row: &Row, seen: &mut BTreeSet<&'static str>) {
    let n = |k| number(row, k).unwrap_or_default();
    let positive = |k: &str| row.get(k).and_then(|v| v.as_f64()).is_some_and(|x| x > 0.);
    for key in [
        "shield_amount",
        "chapter_reports",
        "down_signals",
        "token_loss_signals",
        "modifier_signals",
        "observed_gain_shards",
        "observed_gain_rerolls",
        "damage_taken",
        "discarded_hits",
        "engine_best_hit",
        "map_prior_reveal_matches",
        "map_teleporter_reveal",
        "map_teleporter_activation",
        "marker_changes",
        "grant_unresolved",
        "is_in_boss_fighting",
        "is_in_overtime",
    ] {
        if positive(key) {
            seen.insert(key);
        }
    }
    match n("hero_count") {
        1 => {
            seen.insert("solo");
        }
        2..=4 => {
            seen.insert("party");
        }
        _ => {}
    }
    if n("chapter_reports") > 0 && row.contains_key("chapter_report_damage_dealt") {
        seen.insert("chapter_damage");
    }
    if row
        .keys()
        .any(|key| key.starts_with("enemy_kills_") && positive(key))
    {
        seen.insert("enemy_kill");
    }
    if n("grant_object_types") > 0 && n("grant_object_copies") > n("grant_object_types") {
        seen.insert("repeated_object");
    }
    if text(row, "interaction_source").is_some() && text(row, "interaction_match") == Some("actor")
    {
        seen.insert("interaction_via_actor");
    }
    if row.get("selection_blocked").and_then(|v| v.as_bool()) == Some(true) {
        return;
    }
    if text(row, "selection_screen") == Some("SandmanMenu")
        && text(row, "shop_slots_status") == Some("sampled")
        && let Some(slots) = text(row, "shop_slots")
        && slots.split('|').count() == 6
        && slots.split('|').all(|s| {
            s.split_once('=')
                .is_some_and(|(id, flag)| !id.is_empty() && matches!(flag, "0" | "1"))
        })
    {
        seen.insert("six_shop_slots");
        if slots.split('|').any(|s| s.ends_with("=1")) {
            seen.insert("sold_shop_slot");
        }
    }
    if text(row, "selection_screen") == Some("SelectionMenu")
        && n("roll_index") > 1
        && let (Some(a), Some(b)) = (
            number(row, "roll_stars_before"),
            number(row, "roll_stars_after"),
        )
    {
        seen.insert(match a.checked_sub(b) {
            Some(0) => "replacement_same_stars",
            Some(1) => "replacement_one_star_less",
            Some(2) => "replacement_two_stars_less",
            _ => "replacement_other_balance",
        });
    }
}
