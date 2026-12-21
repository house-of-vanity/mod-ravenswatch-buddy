use super::{Row, identify};
use serde_json::Value;

// A form changes the actor, not the owner of the run or the skill tree.
#[derive(Default)]
pub(crate) struct Transfiguration {
    owner: Option<Row>,
    inventory: Option<Inventory>,
}

struct Inventory {
    evidence: Row,
    stacks: Value,
    active: Value,
    form_calls: Option<u64>,
}

// The hero template can be ready before the new controller roster. Only
// use exact hero resources here, since skills and summons share the prefix.
fn template_form(row: &Row) -> Option<&'static str> {
    if row.contains_key("hero_unresolved") || row.contains_key("transformed_hero") {
        return None;
    }
    let id = row.get("hero_template")?.as_str()?.strip_prefix("Hero_")?;
    let base = ["_Default_LowRes", "_Default", "_Raven"]
        .into_iter()
        .find_map(|suffix| id.strip_suffix(suffix))
        .unwrap_or(id);
    let name = match base {
        "Snow_Queen" => "The Snow Queen",
        "Piper" => "Pied Piper",
        "Red" => "Scarlet",
        "Aladdin_Guardian" if id == base => "Aladdin",
        "SunWukong" | "Sun Wukong" => return None,
        other => other,
    };
    super::HEROES
        .iter()
        .find(|h| h.name == name)
        .map(|h| h.name.as_str())
}

impl Transfiguration {
    pub fn observe(&mut self, row: &mut Row) {
        if row.contains_key("buddy_status") {
            self.owner = None;
            self.inventory = None;
            return;
        }
        if !row.contains_key("level") {
            return;
        }
        if row.get("hero_name").and_then(Value::as_str) == Some("Sun Wukong") {
            self.owner = identify(row)
                .filter(|hero| hero.held_ultimate(row) == Some("Transfiguration"))
                .map(|_| {
                    [
                        "hero_name",
                        "hero_rank",
                        "held_talents",
                        "talent_tiers",
                        "talent_count",
                        "level",
                        "chapter",
                        "combat_run",
                    ]
                    .into_iter()
                    .filter_map(|k| Some((k.into(), row.get(k)?.clone())))
                    .collect()
                });
            if self.owner.is_none() {
                self.inventory = None;
            } else if row.get("wukong_form") == Some(&Value::Bool(true))
                && !crate::coach::party(row)
                && let Some(form) = template_form(row)
            {
                // The collector verified Wukong's roster independently of the actor.
                row.insert("transformed_hero".into(), form.into());
            }
            return;
        }
        let Some(owner) = &self.owner else { return };
        let number = |r: &Row, k: &str| r.get(k).and_then(Value::as_u64);
        if number(row, "combat_run").is_none()
            || number(row, "combat_run") != number(owner, "combat_run")
            || ["level", "chapter"]
                .iter()
                .any(|k| matches!((number(owner,k),number(row,k)),(Some(a),Some(b)) if b<a))
        {
            self.owner = None;
            self.inventory = None;
            return;
        }
        if row.get("wukong_form") == Some(&Value::Bool(false)) && !crate::coach::party(row) {
            row.remove("transformed_hero");
        } else if let Some(name) = row.remove("hero_name") {
            row.insert("transformed_hero".into(), name);
        } else if let Some(name) = template_form(row) {
            row.insert("transformed_hero".into(), name.into());
        }
        row.remove("hero_unresolved");
        for key in [
            "hero_name",
            "hero_rank",
            "held_talents",
            "talent_tiers",
            "talent_count",
        ] {
            row.remove(key);
            if let Some(value) = owner.get(key) {
                row.insert(key.into(), value.clone());
            }
        }
    }

    // Registrations belong to the current actor. Grants belong to the run.
    // A replacement actor's counter cannot tell us how many copies were granted.
    pub fn reconcile(&mut self, row: &mut Row) {
        crate::grants::annotate(row);
        // Old collectors can lose the owner entirely after a swap. Absent
        // counters cannot verify either an empty bag or a saved checkpoint.
        if self.owner.is_some()
            && row.contains_key("transformed_hero")
            && !row.contains_key("wukong_form")
            && !crate::coach::party(row)
            && row.contains_key("grant_totals")
            && matches!(
                row.get("inventory_status").and_then(Value::as_str),
                Some("registration_mismatch" | "reconciled")
            )
            && [
                "item_registrations",
                "item_registrations_flagged",
                "item_registrations_unknown",
            ]
            .iter()
            .all(|key| !row.contains_key(*key))
        {
            self.inventory = None;
            row.remove("active_items");
            row.remove("item_stacks");
            row.insert("inventory_status".into(), "owner_unavailable".into());
            return;
        }
        let number = |key| row.get(key).and_then(Value::as_u64);
        let calls = number("item_registrations").unwrap_or_default();
        if self.owner.is_none()
            || calls == 0
            || number("item_registrations_flagged") != Some(calls)
            || number("item_registrations_unknown") != Some(0)
            || number("combat_run").unwrap_or_default() == 0
            || number("chapter").is_none()
            || number("level").is_none()
            || row.get("grant_observer") != Some(&Value::Bool(true))
            || !row.contains_key("grant_totals")
        {
            self.inventory = None;
            return;
        }
        let evidence = [
            "chapter",
            "level",
            "combat_run",
            "grant_history",
            "grant_totals",
            "checkpoint_items",
            "chapter_registrations",
            "resume_chapter",
            "resume_level",
            "resume_shards",
        ]
        .into_iter()
        .filter_map(|k| Some((k.into(), row.get(k)?.clone())))
        .collect::<Row>();
        let status = row.get("inventory_status").and_then(Value::as_str);
        if status == Some("reconciled") && !row.contains_key("transformed_hero") {
            self.inventory = Some(Inventory {
                evidence,
                stacks: row["item_stacks"].clone(),
                active: row["active_items"].clone(),
                form_calls: None,
            });
            return;
        }
        let Some(previous) = &mut self.inventory else {
            return;
        };
        // A fresh run includes every registered type, including services.
        // A resumed save only lists held items, so it supplies a lower bound.
        let types = row["grant_totals"]
            .as_str()
            .unwrap_or_default()
            .split('|')
            .count() as u64;
        if status != Some("registration_mismatch")
            || previous.evidence != evidence
            || previous.form_calls.is_some_and(|seen| seen != calls)
            || (row["grant_history"] == "first_chapter" && calls != types)
            || calls < previous.stacks.as_object().unwrap().len() as u64
        {
            self.inventory = None;
            return;
        }
        previous.form_calls = Some(calls);
        // The controller roster can take a few samples to identify the form.
        let Some(form) = row.get("transformed_hero").and_then(Value::as_str) else {
            return;
        };
        if form == "Sun Wukong" || !super::HEROES.iter().any(|h| h.name == form) {
            self.inventory = None;
            return;
        }
        row.insert("item_stacks".into(), previous.stacks.clone());
        row.insert("active_items".into(), previous.active.clone());
        row.insert("inventory_status".into(), "reconciled".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(tracker: &mut Transfiguration, mut data: Value, calls: u64) -> Value {
        data["item_registrations"] = calls.into();
        data["item_registrations_flagged"] = calls.into();
        let row = data.as_object_mut().unwrap();
        tracker.observe(row);
        tracker.reconcile(row);
        data
    }

    fn wukong() -> Value {
        json!({"level":5,"hero_name":"Sun Wukong","combat_run":1,"chapter":0,
            "held_talents":"Skill Controller Ultimate Power 2","grant_observer":true,
            "grant_history":"first_chapter","item_registrations_unknown":0,
            "grant_totals":"Damage_Attack=3|Damage_Power=2|Power_Up_Critical_Chance=1"})
    }

    #[test]
    fn independent_roster_updates_during_a_form_and_stale_template_is_ignored() {
        let mut tracker = Transfiguration::default();
        let mut row = wukong();
        row["hero_template"] = "Hero_Beowulf_Default_LowRes".into();
        row["wukong_form"] = true.into();
        row["held_talents"] =
            "Skill Controller Ultimate Power 2 | Skill Controller Dash Sprint".into();
        let active = sample(&mut tracker, row.clone(), 6);
        assert_eq!(active["transformed_hero"], "Beowulf");
        assert_eq!(active["held_talents"], row["held_talents"]);
        row["wukong_form"] = false.into();
        let returned = sample(&mut tracker, row.clone(), 6);
        assert_eq!(returned["hero_name"], "Sun Wukong");
        assert!(returned.get("transformed_hero").is_none());
        row["wukong_form"] = true.into();
        row["hero_template"] = "Hero_Merlin_Default".into();
        assert_eq!(
            sample(&mut tracker, row.clone(), 6)["transformed_hero"],
            "Merlin"
        );
        row["held_talents"] = "".into();
        assert!(
            sample(&mut tracker, row, 6)
                .get("transformed_hero")
                .is_none()
        );
    }

    #[test]
    fn template_bridges_the_roster_gap_only_with_a_known_owner() {
        let mut tracker = Transfiguration::default();
        let mut form = wukong();
        form.as_object_mut().unwrap().remove("hero_name");
        form["hero_template"] = "Hero_Merlin_Default".into();
        assert!(
            sample(&mut tracker, form.clone(), 3)
                .get("transformed_hero")
                .is_none()
        );
        let owner = sample(&mut tracker, wukong(), 6);
        for (resource, name) in [
            ("Hero_Merlin_Default", "Merlin"),
            ("Hero_Aladdin_Guardian", "Aladdin"),
            ("Hero_Red", "Scarlet"),
            ("Hero_Snow_Queen_Default", "The Snow Queen"),
            ("Hero_Piper_Raven", "Pied Piper"),
            ("Hero_Kintaro_Default_LowRes", "Kintaro"),
        ] {
            form["hero_template"] = resource.into();
            let result = sample(&mut tracker, form.clone(), 3);
            assert_eq!(result["transformed_hero"], name);
            assert_eq!(result["hero_name"], "Sun Wukong");
            assert_eq!(result["item_stacks"], owner["item_stacks"]);
        }
        for resource in [
            "Hero_Merlin_Fireball",
            "Hero_Kintaro_Bear",
            "Hero_SunWukong",
            "Hero_Mod",
        ] {
            form["hero_template"] = resource.into();
            let result = sample(&mut tracker, form.clone(), 3);
            assert!(result.get("transformed_hero").is_none());
            assert!(result.get("item_stacks").is_none());
        }
        form["hero_template"] = "Hero_Merlin_Default".into();
        form["wukong_form"] = false.into();
        let returned = sample(&mut tracker, form.clone(), 3);
        assert!(returned.get("transformed_hero").is_none());
        assert_eq!(returned["hero_name"], "Sun Wukong");
        form.as_object_mut().unwrap().remove("wukong_form");
        form["hero_name"] = "Juliet".into();
        assert_eq!(sample(&mut tracker, form, 3)["transformed_hero"], "Juliet");
    }

    #[test]
    fn lost_form_counters_are_neither_zero_nor_a_verified_checkpoint() {
        let mut tracker = Transfiguration::default();
        sample(&mut tracker, wukong(), 6);
        for grants in ["", "Damage_Attack=1"] {
            let mut lost = wukong();
            lost["grant_history"] = "resumed".into();
            lost["grant_totals"] = grants.into();
            lost["checkpoint_items"] = json!({"Damage_Attack":2});
            lost["hero_name"] = "Kintaro".into();
            let row = lost.as_object_mut().unwrap();
            row.remove("item_registrations_unknown");
            tracker.observe(row);
            tracker.reconcile(row);
            assert_eq!(row["inventory_status"], "owner_unavailable");
            assert!(!row.contains_key("active_items") && !row.contains_key("item_stacks"));
        }
        let mut confirmed = wukong();
        confirmed["grant_totals"] = "".into();
        confirmed["wukong_form"] = true.into();
        confirmed["hero_template"] = "Hero_Kintaro_Default_LowRes".into();
        let row = confirmed.as_object_mut().unwrap();
        row.remove("item_registrations_unknown");
        tracker.observe(row);
        tracker.reconcile(row);
        assert_eq!(row["inventory_status"], "reconciled");
        let returned = sample(&mut tracker, wukong(), 6);
        assert_eq!(returned["inventory_status"], "reconciled");
        assert_eq!(returned["item_stacks"]["Damage_Attack"], 3);
    }

    #[test]
    fn known_forms_reuse_owner_copies_without_changing_raw_registration_counts() {
        let mut tracker = Transfiguration::default();
        let mut frame = wukong();
        let owner = sample(&mut tracker, frame.clone(), 6);
        frame.as_object_mut().unwrap().remove("hero_name");
        let pending = sample(&mut tracker, frame.clone(), 3);
        assert_eq!(pending["inventory_status"], "registration_mismatch");
        assert!(pending.get("item_stacks").is_none());
        for form in ["Kintaro", "Aladdin"] {
            frame["hero_name"] = form.into();
            let result = sample(&mut tracker, frame.clone(), 3);
            assert_eq!(result["item_registrations"], 3);
            assert_eq!(result["inventory_status"], "reconciled");
            assert_eq!(result["active_items"], owner["active_items"]);
            assert_eq!(
                result["item_stacks"],
                json!({"Damage_Attack":3,"Damage_Power":2})
            );
        }
        let changed = sample(&mut tracker, frame.clone(), 4);
        assert!(changed.get("item_stacks").is_none());
        assert!(sample(&mut tracker, frame, 3).get("item_stacks").is_none());
    }

    #[test]
    fn resumed_form_needs_an_unchanged_verified_checkpoint_and_live_grants() {
        let mut frame = wukong();
        frame["chapter"] = 1.into();
        frame["grant_history"] = "resumed".into();
        frame["checkpoint_items"] = json!({"Damage_Attack":3,"Primary_Gain_Charge":1,
            "Reduce_All_DS_Price":2,"Reroll_To_Dream_Shards":1});
        frame["grant_totals"] = "Damage_Power=1".into();
        for (key, value) in [
            ("grant_totals", json!("Damage_Power=2")),
            ("checkpoint_items", json!({"Damage_Attack":1})),
            ("grant_observer", false.into()),
            ("grant_history", "removal".into()),
            ("grant_history", "unresolved".into()),
            ("combat_run", 2.into()),
            ("chapter", 2.into()),
            ("level", 6.into()),
            ("item_registrations_unknown", 1.into()),
        ] {
            let mut tracker = Transfiguration::default();
            let owner = sample(&mut tracker, frame.clone(), 1);
            let mut form = frame.clone();
            form["transformed_hero"] = "Merlin".into();
            let result = sample(&mut tracker, form.clone(), 8);
            assert_eq!(result["item_stacks"], owner["item_stacks"]);
            assert_eq!(result["item_stacks"]["Damage_Power"], 1);
            let mut bad = form.clone();
            bad[key] = value;
            assert!(
                sample(&mut tracker, bad, 8).get("item_stacks").is_none(),
                "{key}"
            );
            assert!(
                sample(&mut tracker, form, 8).get("item_stacks").is_none(),
                "{key}"
            );
        }
    }

    #[test]
    fn no_recovery_without_a_verified_owner_in_the_same_run() {
        let mut frame = wukong();
        let mut tracker = Transfiguration::default();
        sample(&mut tracker, frame.clone(), 5);
        frame["hero_name"] = "Kintaro".into();
        assert!(
            sample(&mut tracker, frame.clone(), 3)
                .get("item_stacks")
                .is_none()
        );
        sample(&mut tracker, wukong(), 6);
        tracker.observe(json!({"buddy_status":"ready"}).as_object_mut().unwrap());
        assert!(sample(&mut tracker, frame, 3).get("item_stacks").is_none());
    }
    #[test]
    fn temporary_forms_keep_the_owner_only_within_the_same_run() {
        let mut tracker = Transfiguration::default();
        let mut owner = json!({"level":5,"hero_name":"Sun Wukong","hero_rank":6,"combat_run":1,
            "held_talents":"Skill Controller Ultimate Power 2"});
        tracker.observe(owner.as_object_mut().unwrap());
        for form in [None, Some("Kintaro"), None, Some("Aladdin")] {
            let mut row = json!({"level":5,"hero_rank":2,"combat_run":1,"shards":17});
            if let Some(name) = form {
                row["hero_name"] = json!(name);
            }
            tracker.observe(row.as_object_mut().unwrap());
            assert_eq!(row["hero_name"], "Sun Wukong");
            assert_eq!(row["hero_rank"], 6);
            assert_eq!(row["transformed_hero"], json!(form));
            assert_eq!(row["shards"], 17);
        }
        let mut next = json!({"level":5,"hero_name":"Aladdin","combat_run":2});
        tracker.observe(next.as_object_mut().unwrap());
        assert_eq!(next["hero_name"], "Aladdin");
        owner["held_talents"] = json!("Skill Controller Ultimate Power 1");
        tracker.observe(owner.as_object_mut().unwrap());
        next["combat_run"] = json!(1);
        tracker.observe(next.as_object_mut().unwrap());
        assert_eq!(next["hero_name"], "Aladdin");
    }
}
