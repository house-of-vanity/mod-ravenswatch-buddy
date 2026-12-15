use crate::coach::{Advice, Row};
use serde_json::Value;

pub enum Screen {
    Normal,
    Blocked,
    Hint(Advice),
}

fn hint(title: &str, detail: &str) -> Screen {
    Screen::Hint(Advice {
        pair: None,
        title: title.into(),
        detail: detail.into(),
    })
}

// Older collectors also retain UI transitions in a rolling event buffer.
pub fn classify(row: &Row) -> Screen {
    let text = |k: &str| row.get(k).and_then(Value::as_str);
    let flag = |k: &str| row.get(k).and_then(Value::as_u64) == Some(1);
    if row.get("selection_blocked") == Some(&Value::Bool(true)) {
        return Screen::Blocked;
    }
    let mut class = text("selection_screen");
    for i in (1..=12).rev() {
        let event = text(&format!("choice_{i}_event"));
        if !matches!(event, Some("ui:open" | "ui:close")) {
            continue;
        }
        let ui = text(&format!("choice_{i}_class"));
        if event == Some("ui:open") {
            match ui {
                Some(
                    "InventoryMenu" | "EscapeGameMenu" | "SocialOptionsMenu" | "Modal"
                    | "LoadingScreen",
                ) => return Screen::Blocked,
                Some("MagicMirrorMenu" | "SelectionMenu" | "SandmanMenu") => class = class.or(ui),
                _ => (),
            }
        }
        break;
    }
    let low = match (
        row.get("hp").and_then(Value::as_f64),
        row.get("max_hp").and_then(Value::as_f64),
    ) {
        (Some(h), Some(m)) if m > 0. => h / m < 0.45,
        _ => false,
    };
    let risky = low
        || row
            .get("revives")
            .and_then(Value::as_u64)
            .is_some_and(|v| v <= 1);
    let no_rolls = row.get("rerolls").and_then(Value::as_u64) == Some(0);
    if class == Some("MagicMirrorMenu") {
        return hint(
            "Magic Mirror · Duplicate",
            if risky {
                "Favor defensive copies if offered"
            } else {
                "Compare the next set bonus with the shard cost"
            },
        );
    }
    if class == Some("SandmanMenu") || flag("shop") {
        return Screen::Normal;
    }
    if flag("skill_menu")
        || text("selection_kind") == Some("talent")
        || text("selection_flow") == Some("talent")
    {
        if let Some(advice) = crate::heroes::ultimate(row) {
            return Screen::Hint(advice);
        }
        if text("talent_stage") == Some("ultimate") {
            return hint("Ultimate selection", "Check the ability and its cooldown");
        }
        if (row.get("talent_count").and_then(Value::as_u64) == Some(0)
            || text("talent_stage") == Some("starting"))
            && flag("skill_menu")
        {
            if let Some(advice) = crate::coach::recommend(row) {
                return Screen::Hint(advice);
            }
            return hint(
                "Starting talent",
                "Choose the playstyle you want for this run",
            );
        }
        return Screen::Normal;
    }
    if class != Some("SelectionMenu") && !flag("item_menu") {
        return Screen::Normal;
    }
    if text("stock_probe_status") == Some("awaiting_reroll") {
        return Screen::Blocked;
    }
    let context = text("selection_context")
        .or_else(|| text("interaction_source"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    let trade = if risky {
        "Avoid health costs. Protect your core talents"
    } else if no_rolls {
        "Favor rerolls or upgrades over a full reset"
    } else {
        "Weigh the reward against lost items or abilities"
    };
    if context.contains("corpse") || context.contains("altar") {
        return Screen::Blocked;
    }
    if context.contains("refugee") {
        return hint("Refugees’ Camp", trade);
    }
    if let Some(pick) = crate::item_coach::room_pick(row) {
        return Screen::Hint(pick);
    }
    if context.contains("grimoire") {
        return hint(
            "Grimoire · Reward",
            if risky {
                "Favor armor or vitality if offered"
            } else {
                "Look for damage or critical chance"
            },
        );
    }
    if context.contains("astral") {
        return hint(
            "Astral Shrine",
            if no_rolls {
                "Look for rerolls"
            } else {
                "Favor an upgrade if your build is working"
            },
        );
    }
    if context.contains("wishing_well") || context.starts_with("well_") {
        if let Some(pick) = crate::item_coach::reward_pick(row) {
            return Screen::Hint(pick);
        }
        if crate::item_coach::reward_names(row).is_some() {
            return Screen::Normal;
        }
        return hint("Wishing Well", "No verified pick");
    }
    if context.contains("melody") || context == "harpe" {
        return hint("Melody", "Check which bonus you would replace");
    }
    if context.contains("hourglass") {
        return hint(
            "Hourglass of Dreams",
            "Check the rewards saved from the previous chapter",
        );
    }
    if context.contains("fountain") || context.contains("sacrificial_idol") {
        return hint("Fountain", trade);
    }
    if context.contains("quest") {
        return hint(
            "Quest reward",
            if risky {
                "Prioritize survival if offered"
            } else {
                "Look for a bonus that fits your main ability"
            },
        );
    }
    if class == Some("SelectionMenu")
        && !flag("item_menu")
        && text("selection_flow") != Some("chest")
    {
        return hint("Interaction · Check the cost", trade);
    }
    Screen::Normal
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn well_ranks_verified_rewards_only() {
        let mut r = json!({"selection_screen":"SelectionMenu","item_menu":1,
            "selection_kind":"item_or_reward","selection_context":"wishing_well","rerolls":0,
            "stock_probe":"Power_Up_Critical_Damage|Power_Up_Damage|Power_Up_Sandman_Minor_Reroll",
            "stock_sources":"owner_resource|owner_resource|owner_resource"});
        let title = |v: &Value| match classify(v.as_object().unwrap()) {
            Screen::Hint(a) => a.title,
            _ => panic!("missing Well advice"),
        };
        assert!(title(&r).contains("Star Fragment"));
        r["selection_context"] = json!("well_easy");
        r["stock_probe"] = json!("Healing_Effect|Defense_To_Damage|Reduce_All_DS_Price");
        assert!(title(&r).starts_with("Pick "));
        r["stock_sources"] = json!("owner_resource|owner_resource|unknown");
        assert_eq!(title(&r), "Wishing Well");
    }

    #[test]
    fn screen_precedence_and_close() {
        let mut r = json!({"selection_screen":"MagicMirrorMenu","item_menu":1});
        let title = |v: &Value| match classify(v.as_object().unwrap()) {
            Screen::Hint(a) => a.title,
            Screen::Blocked => "blocked".into(),
            _ => "normal".into(),
        };
        assert!(title(&r).contains("Mirror"));
        r["selection_blocked"] = json!(true);
        assert_eq!(title(&r), "blocked");
        r["selection_blocked"] = json!(false);
        r["selection_screen"] = json!("SelectionMenu");
        for (context, expected) in [
            ("grimoire_easy", "Grimoire"),
            ("Refugee_Scenario_Corpse_Reward_Rand_Dmg", "blocked"),
            ("Altar_Of_Heroes", "blocked"),
            ("Hourglass_Of_Dreams", "Hourglass"),
            ("Refugee_Scenario_Old_Man_3", "Refugees"),
            ("astral_medium", "Astral"),
            ("wishing_well", "Wishing"),
            ("The_Tailor_Melody", "Melody"),
        ] {
            r["selection_context"] = json!(context);
            assert!(title(&r).contains(expected));
        }
        r["skill_menu"] = json!(1);
        assert_eq!(title(&r), "normal");
        let mut old = json!({"choice_1_event":"ui:open","choice_1_class":"MagicMirrorMenu"});
        assert!(title(&old).contains("Mirror"));
        old["choice_2_event"] = json!("ui:close");
        old["choice_2_class"] = json!("MagicMirrorMenu");
        assert_eq!(title(&old), "normal");
    }
}
