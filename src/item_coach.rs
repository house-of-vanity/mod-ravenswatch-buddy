use crate::coach::{Advice, AdviceKind, Row};
use serde_json::Value;

fn reward_room(row: &Row) -> bool {
    // A teammate can finish a Grimoire while our chest is open.
    if crate::coach::party(row) {
        return false;
    }
    for slot in crate::telemetry::slots(row).rev() {
        let field = |key| slot.text(key);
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

pub(crate) fn item_menu(row: &Row) -> bool {
    let text = |key| row.get(key).and_then(Value::as_str);
    let active = |key| row.get(key).and_then(Value::as_u64) == Some(1);
    text("selection_screen") == Some("SelectionMenu")
        && text("selection_kind") == Some("item_or_reward")
        && active("item_menu")
        && row.get("selection_blocked") != Some(&Value::Bool(true))
        && !active("shop")
        && !active("skill_menu")
}

pub(crate) fn verified_ids(row: &Row) -> Option<Vec<String>> {
    let text = |key| row.get(key).and_then(Value::as_str);
    if !item_menu(row) || row.get("stock_probe_error") == Some(&Value::Bool(true)) {
        return None;
    }
    let ids: Vec<_> = text("stock_probe")?.split('|').map(str::to_owned).collect();
    if !(1..=6).contains(&ids.len())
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
    if let [a, b] = crate::items::top_choices(&picks) {
        let card = |p: &crate::items::Pick| -> Option<crate::coach::Card> {
            Some(crate::coach::Card::new(
                crate::items::name(p.id),
                &crate::items::reward_amount(p.id)?,
            ))
        };
        let pair = [card(a)?, card(b)?];
        return Some(Advice {
            kind: AdviceKind::Equal,
            title: format!("{room} · Equal top scores"),
            detail: format!("{}  /  {}", pair[0].name, pair[1].name),
            pair: Some(pair),
        });
    }
    let best = crate::items::winner(&picks)?;
    let amount = crate::items::reward_amount(best.id)?;
    let detail = if best.contextual
        || (room == "Astral" && best.id.contains("_Reroll_"))
        || (best.id.starts_with("Power_Up_Grimoire_Damage_")
            && crate::melodies::Melody::GooseGirl.completed(row))
    {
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
        kind: AdviceKind::Suggested,
        pair: None,
        title: format!("{room} · {}", crate::items::name(best.id)),
        detail,
    })
}

fn reward_ids(row: &Row) -> Option<Vec<String>> {
    let ids = verified_ids(row)?;
    if ids.iter().any(|id| id.starts_with("Power_Up_"))
        && !ids.iter().all(|id| {
            matches!(
                id.as_str(),
                "Power_Up_Heal"
                    | "Power_Up_Critical_Chance"
                    | "Power_Up_Critical_Damage"
                    | "Power_Up_Vitality"
                    | "Power_Up_Armor"
                    | "Power_Up_Damage"
                    | "Power_Up_Sandman_Minor_Reroll"
            )
        })
    {
        return None;
    }
    Some(ids)
}

pub fn available_items(row: &Row) -> Option<Vec<(&'static str, &'static str)>> {
    let ids = reward_ids(row)?;
    let mut entries = Vec::new();
    for id in &ids {
        let item = crate::items::catalog_item(id)?;
        let name = item.name.as_deref()?;
        if name == id || entries.iter().any(|&(n, _)| n == name) {
            return None;
        }
        entries.push((name, item.rarity.as_str()));
    }
    Some(entries)
}

pub fn reward_pick(row: &Row) -> Option<Advice> {
    let ids = reward_ids(row)?;
    if let [id] = ids.as_slice() {
        let (action, reason) = crate::items::single(row, id).or_else(|| {
            (id == "Copy_Card").then(|| ("", "Copies the other card types you own".to_string()))
        })?;
        let name = crate::items::name(id);
        return Some(Advice {
            kind: match action {
                "Take" => AdviceKind::Suggested,
                "" => AdviceKind::Available,
                "Consider a reroll" => AdviceKind::Reroll,
                _ => AdviceKind::Action,
            },
            pair: None,
            title: if action.is_empty() {
                name.into()
            } else {
                format!("{action} · {name}")
            },
            detail: reason,
        });
    }
    ranked_pick(row, &ids)
}

pub fn tied_cards(tied: &[crate::items::Pick]) -> Option<[crate::coach::Card; 2]> {
    let [a, b] = tied else { return None };
    Some([a, b].map(|p| crate::coach::Card::new(crate::items::name(p.id), &p.reason)))
}

fn ranked_pick(row: &Row, ids: &[String]) -> Option<Advice> {
    let ranked = crate::items::rank(row, ids).ok()?;
    let best = match crate::items::top_choices(&ranked) {
        [only] => only,
        [] => return None,
        tied => {
            let detail = if tied.len() == 2 {
                format!(
                    "{}  /  {}",
                    crate::items::name(tied[0].id),
                    crate::items::name(tied[1].id)
                )
            } else {
                let slots = tied
                    .iter()
                    .map(|p| {
                        ids.iter()
                            .position(|id| id == p.id)
                            .map(|i| (i + 1).to_string())
                    })
                    .collect::<Option<Vec<_>>>()?;
                format!("Slots {}", slots.join(", "))
            };
            return Some(Advice {
                kind: AdviceKind::Equal,
                pair: tied_cards(tied),
                title: "Item selection  ·  Equal top scores".into(),
                detail,
            });
        }
    };
    let slot = ids.iter().position(|id| id == best.id)? + 1;
    Some(Advice {
        kind: AdviceKind::Slot(slot),
        pair: None,
        title: format!("Pick {slot}  ·  {}", crate::items::name(best.id)),
        detail: best.reason.clone(),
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
    reward_pick(row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn another_players_grimoire_does_not_hide_a_local_chest() {
        let row = json!({"hero_count":2,"selection_screen":"SelectionMenu","item_menu":1,
            "selection_kind":"item_or_reward","stock_sources":"owner_resource|owner_resource",
            "stock_probe":"Damage_Attack|Reduce_Primary_CD","choice_1_event":"gameplay:GRIMOIRE_QUEST_FINISHED",
            "selection_context":"grimoire","interaction_source":"LocalChest"});
        let data = row.as_object().unwrap();
        assert_eq!(crate::screens::context(data), Some("LocalChest"));
        assert!(recommend(data).is_some());
    }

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
    fn near_equal_damage_gains_show_both_chapters_and_amounts() {
        let r = json!({"selection_screen":"SelectionMenu","item_menu":1,
            "selection_kind":"item_or_reward","stock_sources":"owner_resource|owner_resource|owner_resource",
            "stock_probe":"Power_Up_Grimoire_Armor_Medium|Power_Up_Grimoire_Crit_Damage_Medium|Power_Up_Grimoire_Damage_Medium",
            "attack_power":0,"crit_chance":0.30,"crit_damage":0});
        let [a, b] = room_pick(r.as_object().unwrap()).unwrap().pair.unwrap();
        assert_eq!(
            (a.name.as_str(), a.reason.as_str()),
            ("Chapter on Anatomy", "+30% Crit Damage")
        );
        assert_eq!(
            (b.name.as_str(), b.reason.as_str()),
            ("Chapter on War", "+9 DMG")
        );
    }

    #[test]
    fn mini_boss_rewards_change_with_the_build() {
        let mut r = json!({"selection_screen":"SelectionMenu","item_menu":1,
            "selection_kind":"item_or_reward","stock_sources":"owner_resource|owner_resource|owner_resource",
            "stock_probe":"Damage_Per_Cursed_Over_Legendary|Dash_Apply_Vulnerable|Extra_MO_Choice",
            "chapter":0,"rerolls":1});
        let read = |r: &Value| recommend(r.as_object().unwrap()).unwrap().title;
        assert_eq!(read(&r), "Pick 3  ·  Tamatebako");
        r["active_items"] = json!("Double_Shard|Curse_Life_On_Hit");
        assert_eq!(read(&r), "Pick 1  ·  Oni Mask");
        r["active_items"] = json!("Double_Shard|Curse_Life_On_Hit|Ultimate_Gain_Charge");
        assert_eq!(read(&r), "Pick 3  ·  Tamatebako");
    }

    #[test]
    fn dangerous_single_reward_checks_stars() {
        let mut r = json!({"selection_screen":"SelectionMenu","item_menu":1,
            "selection_kind":"item_or_reward","stock_sources":"owner_resource",
            "stock_probe":"Curse_Lose_Life_Gain_Damage","rerolls":0,"revives":0});
        let read = |r: &Value| recommend(r.as_object().unwrap()).unwrap().title;
        assert_eq!(read(&r), "Skip · Mad Hat");
        r["rerolls"] = json!(1);
        assert_eq!(read(&r), "Consider a reroll · Mad Hat");
    }

    #[test]
    fn single_cursed_reward_requires_a_verified_source() {
        let mut r = json!({"selection_screen":"SelectionMenu","item_menu":1,
            "selection_kind":"item_or_reward","stock_sources":"owner_resource",
            "stock_probe":"Temp_Dmg_Per_Health_Globe"});
        let read = |r: &Value| recommend(r.as_object().unwrap());
        assert_eq!(read(&r).unwrap().title, "Take · Hungry Grass");
        r["stock_sources"] = json!("unknown");
        assert!(read(&r).is_none());
    }

    #[test]
    fn melusine_light_feet_uses_the_actual_slot_and_preserves_uncertain_ties() {
        let mut row = json!({"hero_name":"Melusine","hero_count":1,"game_session_size":1,"hp":1138,"max_hp":1138,"revives":7,
            "inventory_status":"reconciled","item_stacks":{"Convert_Vitality_Into_AP":1},"active_items":"Convert_Vitality_Into_AP",
            "run_modifiers":"DashLowCooldown|DreamShardsAtStart|MoreStartingHp|NoBossTimer|OneMoreAbilityCharge",
            "item_menu":1,"selection_screen":"SelectionMenu","selection_kind":"item_or_reward",
            "stock_sources":"owner_resource|owner_resource|owner_resource|owner_resource",
            "stock_probe":"Avoid_Death_Once_Per_Chapter|Dash_Heal_For_Damage_Taken|Dash_Apply_Vulnerable|Clear_Dash_Cooldown_On_Defense"});
        let read = |r: &Value| recommend(r.as_object().unwrap()).unwrap();
        assert_eq!(read(&row).title, "Pick 3  ·  Ring of Dispel");
        row.as_object_mut().unwrap().remove("revives");
        assert_eq!(read(&row).detail, "Slots 1, 2, 3");
    }

    #[test]
    fn red_chest_tie_only_shows_offered_leaders() {
        let r = json!({"hero_name":"Juliet","item_menu":1,"selection_screen":"SelectionMenu",
            "selection_kind":"item_or_reward","stock_sources":"owner_resource|owner_resource|owner_resource",
            "stock_probe":"Reduce_Dash_CD|Secondary_Gain_Charge|Reduce_Secondary_CD",
            "held_talents":"Skill Controller Attack Controller Burst | Skill Controller Attack Controller Ignite | Skill Controller Passive More Ammo | Skill Controller Special Heal"});
        let advice = recommend(r.as_object().unwrap()).unwrap();
        assert_eq!(advice.detail, "Raven Wing  /  Raven Beak");
        let [left, right] = advice.pair.unwrap();
        assert_eq!(left.name, "Raven Wing");
        assert_eq!(right.name, "Raven Beak");
        assert!(!left.reason.is_empty() && !right.reason.is_empty());
        let rank = crate::items::rank(
            r.as_object().unwrap(),
            &[
                "Reduce_Dash_CD".into(),
                "Secondary_Gain_Charge".into(),
                "Reduce_Secondary_CD".into(),
            ],
        )
        .unwrap();
        assert!(tied_cards(&rank).is_none());
    }

    #[test]
    fn no_catalog_targets_for_missing_offers_or_shop() {
        let mut r = json!({"item_menu":1,"choice_1_object_name":"Old choice"});
        let read = |r: &Value| recommend(r.as_object().unwrap());
        assert!(read(&r).is_none());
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
