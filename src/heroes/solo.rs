use super::{Row, identify};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Solo {
    owner: Option<Row>,
    ultimate: Option<&'static str>,
    last_choice: u64,
}

impl Solo {
    // When the SDK switches away from the player, the scene still has the run
    // and group level. Never identify an actor from a zero health/balance value.
    pub fn observe(&mut self, row: &mut Row) {
        let n = |k: &str| row.get(k).and_then(Value::as_u64);
        if n("hero_count") != Some(1)
            || n("game_session_size") != Some(1)
            || n("combat_run").unwrap_or(0) == 0
            || n("chapter").is_none()
            || n("level").is_none()
            || row.contains_key("buddy_status")
            || row.contains_key("party_rows")
            || row.contains_key("transformed_hero")
            || row.contains_key("hero_unresolved")
        {
            self.owner = None;
            return;
        }
        let recovered = row.get("hero_binding_lost") == Some(&Value::Bool(true));
        if !recovered && row.contains_key("hero_name") {
            let hero = identify(row).filter(|h| h.name != "Sun Wukong" && row.contains_key("hp"));
            self.ultimate = hero.and_then(|h| h.held_ultimate(row));
            self.last_choice = (1..=12)
                .rev()
                .find_map(|i| n(&format!("choice_{i}_serial")))
                .unwrap_or_default();
            self.owner = hero.map(|_| {
                [
                    "hero_name",
                    "hero_rank",
                    "level",
                    "chapter",
                    "combat_run",
                    "current_map_id",
                    "random_seed",
                    "resume_chapter",
                    "resume_level",
                    "resume_shards",
                ]
                .into_iter()
                .filter_map(|k| Some((k.into(), row.get(k)?.clone())))
                .collect()
            });
            return;
        }
        let Some(owner) = &mut self.owner else { return };
        // The SDK can briefly point at one of Piper's shots. This is only
        // evidence of a missing actor, never evidence of who owns the run.
        let projectile = owner.get("hero_name").and_then(Value::as_str) == Some("Pied Piper")
            && matches!(
                row.get("hero_template").and_then(Value::as_str),
                Some("Hero_Piper_Projectile" | "Hero_Piper_Ghost_Note_Projectile")
            );
        if crate::library::restarted(owner, row)
            || [
                "chapter",
                "current_map_id",
                "random_seed",
                "resume_chapter",
                "resume_level",
                "resume_shards",
            ]
            .iter()
            .any(|&k| owner.get(k) != row.get(k))
            || (row.contains_key("hero_template") && !projectile)
            || ["hp", "max_hp", "talent_count", "hero_controllers"]
                .iter()
                .any(|&k| row.contains_key(k))
            || row
                .get("held_talents")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
        {
            self.owner = None;
            return;
        }
        update_icon(row, owner, &mut self.last_choice, &mut self.ultimate);
        owner.insert("level".into(), row["level"].clone());
        for key in ["hero_name", "hero_rank"] {
            if let Some(value) = owner.get(key) {
                row.insert(key.into(), value.clone());
            }
        }
        row.insert("hero_binding_lost".into(), true.into());
        row.remove("display_ultimate");
        if let Some(icon) = self.ultimate {
            row.insert("display_ultimate".into(), icon.into());
        }
        // Armor and attack power come from the independent stat report.
        // Older recordings only have the unreliable actor balances.
        for (key, scene, max) in [
            ("shards", "scene_shards", 1_000_000),
            ("rerolls", "scene_rerolls", 999),
        ] {
            if let Some(value) = row.get(scene).and_then(Value::as_u64).filter(|&v| v <= max) {
                row.insert(key.into(), value.into());
            } else {
                row.remove(key);
            }
        }
        if !row.contains_key("rerolls") {
            row.remove("roll_stars_before");
            row.remove("roll_stars_after");
        }
        for key in ["held_talents", "talent_tiers"] {
            row.remove(key);
        }
    }
}

// The rolling event buffer repeats. Only newer confirmations can replace
// the damage icon, and no inferred talents enter the build used for scoring.
fn update_icon(row: &Row, owner: &Row, last: &mut u64, icon: &mut Option<&'static str>) {
    for i in 1..=12 {
        let Some(serial) = row
            .get(&format!("choice_{i}_serial"))
            .and_then(Value::as_u64)
        else {
            continue;
        };
        if serial <= *last {
            continue;
        }
        *last = serial;
        let field = |key| {
            row.get(&format!("choice_{i}_{key}"))
                .and_then(Value::as_str)
        };
        match field("event") {
            Some("gameplay:RESET_SKILLS") => *icon = None,
            Some("skill_selected") => {
                if let Some(talent) = identify(owner)
                    .and_then(|h| h.lookup(field("skill_name")?))
                    .filter(|t| t.stage == 2)
                {
                    *icon = Some(&talent.name);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Row {
        json!({"hero_count":1,"game_session_size":1,"combat_run":2,"chapter":1,"level":7,"shards":0,"rerolls":0}).as_object().unwrap().clone()
    }

    #[test]
    fn detached_balances_require_independent_scene_evidence() {
        let mut solo = Solo::default();
        let mut owner = sample();
        owner.insert("hero_name".into(), "Pied Piper".into());
        owner.insert("hp".into(), 80.into());
        solo.observe(&mut owner);
        let mut row = sample();
        row.insert("rerolls".into(), (-24874).into());
        row.insert("armor".into(), 44.into());
        solo.observe(&mut row);
        assert_eq!(row["armor"], 44);
        assert!(!row.contains_key("shards") && !row.contains_key("rerolls"));
        row.insert("scene_shards".into(), 573.into());
        row.insert("scene_rerolls".into(), 0.into());
        solo.observe(&mut row);
        assert_eq!(row["shards"], 573);
        assert_eq!(row["rerolls"], 0);
        row.insert("scene_rerolls".into(), 19502.into());
        solo.observe(&mut row);
        assert!(!row.contains_key("rerolls"));
    }

    #[test]
    fn projectiles_never_establish_or_override_identity() {
        let mut solo = Solo::default();
        for previous in [None, Some("Merlin")] {
            if let Some(hero) = previous {
                let mut owner = sample();
                owner.insert("hero_name".into(), hero.into());
                owner.insert("hp".into(), 80.into());
                solo.observe(&mut owner);
            }
            let mut projectile = sample();
            projectile.insert("hero_template".into(), "Hero_Piper_Projectile".into());
            solo.observe(&mut projectile);
            assert!(!projectile.contains_key("hero_name"));
            let mut later = sample();
            solo.observe(&mut later);
            assert!(!later.contains_key("hero_name"));
        }
    }

    #[test]
    fn only_a_matching_solo_scene_can_keep_its_owner() {
        for delta in [
            json!({"hero_count":2}),
            json!({"game_session_size":2}),
            json!({"hero_unresolved":true}),
            json!({"chapter":2}),
            json!({"level":6}),
            json!({"combat_run":3}),
            json!({"buddy_status":"ready"}),
            json!({"hero_template":"Hero_Piper"}),
            json!({"hero_template":"Hero_Piper_Projectile","hp":0}),
            json!({"hero_template":"Hero_Piper_Ghost_Note_Projectile","game_session_size":2}),
            json!({"transformed_hero":"Merlin"}),
            json!({"hp":0}),
        ] {
            let mut state = Solo::default();
            let mut owner = sample();
            owner.extend(
                json!({"hero_name":"Pied Piper","hp":12})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            state.observe(&mut owner);
            assert_eq!(owner["shards"], 0);
            let mut row = sample();
            row.extend(delta.as_object().unwrap().clone());
            state.observe(&mut row);
            assert!(!row.contains_key("hero_binding_lost"));
            let mut later = sample();
            state.observe(&mut later);
            assert!(!later.contains_key("hero_name"));
        }
    }
}
