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
        "map_probe_owners",
        "map_probe_changes",
        "map_probe_lost",
        "map_signal_drops",
        "marker_changes",
        "grant_unresolved",
        "is_in_boss_fighting",
        "is_in_overtime",
    ] {
        if positive(key) {
            seen.insert(key);
        }
    }
    if text(row, "unrecognized_scenario").is_some() {
        seen.insert("unrecognized_scenario");
    }
    if text(row, "selection_kind") == Some("refugee")
        && let Some(id) = text(row, "selection_context")
    {
        if crate::history::corpse::Corpse::parse(id).is_some() {
            seen.insert("corpse_offer");
        } else if crate::history::scenario_name(id).is_some() {
            seen.insert("camp_offer");
        }
    }
    if crate::coach::party(row) {
        seen.insert("party");
    } else if n("hero_count") == 1 {
        seen.insert("solo");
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
        && let Some(slots) = text(row, "shop_slots").and_then(crate::items::slots)
    {
        seen.insert("six_shop_slots");
        if slots.iter().any(|(_, sold)| *sold) {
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

pub(super) fn recovered_partial(row: &Row) -> bool {
    use super::{Value, items};
    // Reconstructed timelines contain only witnessed stacks, never a full loadout.
    text(row, "inventory_status") == Some("partial")
        && !row.contains_key("grant_totals")
        && !row.contains_key("active_items")
        && !row.contains_key("bridge_provider")
        && text(row, "recovered_event").is_some_and(|s| !s.is_empty())
        && text(row, "recovered_kind").is_some()
        && row
            .get("item_stacks")
            .and_then(Value::as_object)
            .is_some_and(|m| {
                !m.is_empty()
                    && m.iter().all(|(id, n)| {
                        items::catalog_item(id).is_some()
                            && n.as_u64()
                                .is_some_and(|v| (1..=u32::MAX as u64).contains(&v))
                    })
            })
}

#[derive(serde::Serialize)]
pub(super) struct InventoryGap {
    elapsed_ms: u64,
    chapter: Option<u64>,
    grants: Option<u64>,
    registrations: Option<u64>,
    flagged: Option<u64>,
    transformed: bool,
}
impl InventoryGap {
    pub(super) fn new(row: &Row, elapsed_ms: u64) -> Self {
        let grants = text(row, "grant_totals").and_then(|raw| {
            raw.split('|')
                .filter(|_| !raw.is_empty())
                .try_fold(0u64, |sum, p| {
                    sum.checked_add(p.split_once('=')?.1.parse().ok()?)
                })
        });
        Self {
            elapsed_ms,
            chapter: number(row, "chapter"),
            grants,
            registrations: number(row, "item_registrations"),
            flagged: number(row, "item_registrations_flagged"),
            transformed: row.contains_key("transformed_hero")
                || row.get("wukong_form").is_some_and(|v| v == true),
        }
    }
}
