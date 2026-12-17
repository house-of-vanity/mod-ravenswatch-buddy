use super::{Row, identify};
use serde_json::Value;

// A form changes the actor, not the owner of the run or the skill tree.
#[derive(Default)]
pub(crate) struct Transfiguration {
    owner: Option<Row>,
}

impl Transfiguration {
    pub fn observe(&mut self, row: &mut Row) {
        if row.contains_key("buddy_status") {
            self.owner = None;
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
            return;
        }
        if let Some(name) = row.remove("hero_name") {
            row.insert("transformed_hero".into(), name);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
