use super::*;

// Early files followed the game process, sometimes across multiple starts.
#[derive(Default, Clone)]
pub(super) struct Session {
    pub inactive: bool,
    serial: u64,
    starter: Option<&'static str>,
    conflict: bool,
}

impl Session {
    pub fn restarted(&self, row: &Row) -> bool {
        self.inactive
            && !self.conflict
            && self.serial > 0
            && !row.contains_key("combat_run")
            && num(row, "level") == Some(1)
            && num(row, "chapter") == Some(0)
            && num(row, "choice_1_serial").is_some_and(|s| s > self.serial)
            && text(row, "choice_1_event") == "ui:open"
            && text(row, "choice_1_class") == "LoadingScreen"
            && text(row, "choice_2_event") == "event_start"
            && text(row, "choice_3_event") == "gameplay:GENERATE_REWARDS"
            && text(row, "choice_4_event") == "ui:close"
            && text(row, "choice_4_class") == "LoadingScreen"
    }

    pub fn observe(&mut self, row: &Row) {
        self.inactive = false;
        if self.conflict
            || crate::coach::party(row)
            || [
                "combat_run",
                "hero_unresolved",
                "transformed_hero",
                "party_rows",
                "party_1_label",
                "game_session_size",
                "hero_count",
            ]
            .iter()
            .any(|k| row.contains_key(*k))
        {
            self.conflict = true;
            return;
        }
        self.serial = crate::telemetry::slots(row)
            .rev()
            .find_map(|s| s.number("serial"))
            .unwrap_or(self.serial);
        if num(row, "chapter") != Some(0)
            || num(row, "level") != Some(1)
            || text(row, "held_talents").is_empty()
            || self.starter.is_some()
        {
            return;
        }
        for choice in crate::telemetry::slots(row) {
            if choice.text("event") != Some("skill_selected")
                || choice.number("skill_tier") != Some(0)
            {
                continue;
            }
            let Some(screen) = choice.number("screen_serial") else {
                continue;
            };
            let Some(count @ 3..=4) = choice.number("skill_count") else {
                continue;
            };
            let offered: Vec<_> = crate::telemetry::slots(row)
                .filter(|s| {
                    s.text("event") == Some("skill_proposed")
                        && s.number("screen_serial") == Some(screen)
                        && s.number("skill_tier") == Some(0)
                })
                .map(|s| s.text("skill_name").unwrap_or_default())
                .collect();
            if offered.len() == count as usize {
                self.starter = heroes::recorded_starter(
                    row,
                    &offered,
                    choice.text("skill_name").unwrap_or_default(),
                );
            }
        }
    }

    pub fn finish(self, run: &mut Run) {
        let Some(name) = self.starter else { return };
        if self.conflict
            || run.frames.iter().any(|f| {
                f.party.len() != 1 || f.party[0].get("hero_name").is_some_and(|v| v != name)
            })
        {
            return;
        }
        for frame in &mut run.frames {
            if !frame.party[0].contains_key("hero_name") {
                Arc::make_mut(&mut frame.party)[0].insert("hero_name".into(), name.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cards() -> Value {
        json!({"chapter":0,"level":1,"held_talents":"Skill Controller Special Quest Dream Shard",
            "choice_1_event":"skill_proposed","choice_1_skill_tier":0,"choice_1_screen_serial":23,
            "choice_1_skill_name":"SpecialQuestDreamShard",
            "choice_2_event":"skill_selected","choice_2_skill_tier":0,"choice_2_screen_serial":23,
            "choice_2_skill_count":3,"choice_2_skill_name":"SkillControllerSpecialQuestDreamShard",
            "choice_3_event":"skill_proposed","choice_3_skill_tier":0,"choice_3_screen_serial":23,
            "choice_3_skill_name":"AttackPanache",
            "choice_4_event":"skill_proposed","choice_4_skill_tier":0,"choice_4_screen_serial":23,
            "choice_4_skill_name":"DefenseQuest","choice_4_serial":27})
    }

    #[test]
    fn ambiguous_starter_requires_the_whole_confirmed_menu() {
        for delta in [
            json!({"choice_3_screen_serial":22}),
            json!({"hero_unresolved":true}),
            json!({"choice_3_skill_name":"DefenseQuest"}),
            json!({"held_talents":""}),
            json!({"game_session_size":2}),
            json!({"choice_4_skill_tier":1}),
        ] {
            let mut row = cards();
            row.as_object_mut()
                .unwrap()
                .extend(delta.as_object().unwrap().clone());
            let mut evidence = Session::default();
            evidence.observe(row.as_object().unwrap());
            assert!(evidence.starter.is_none());
        }
    }

    #[test]
    fn only_a_new_opening_after_inactivity_splits_level_one_attempts() {
        let temp = library::tests::Temp::new();
        let path = temp.0.join("attempts.jsonl");
        let mut opening = json!({"chapter":0,"level":1,"choice_1_serial":30,
            "choice_1_event":"ui:open","choice_1_class":"LoadingScreen",
            "choice_2_event":"event_start","choice_3_event":"gameplay:GENERATE_REWARDS",
            "choice_4_event":"ui:close","choice_4_class":"LoadingScreen"});
        let read = |status: &str, data: &Value| {
            let lines = [
                json!({"status":"fresh","data":cards()}),
                json!({"status":status}),
                json!({"status":"fresh","data":data}),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, s)| json!({"version":1,"elapsed_ms":i*1000,"snapshot":s}).to_string())
            .collect::<Vec<_>>()
            .join("\n");
            std::fs::write(&path, lines).unwrap();
            load(&path, SystemTime::now()).unwrap()
        };
        let runs = read("inactive", &opening);
        assert_eq!(runs.len(), 2);
        assert_eq!(hero(runs[0].last()), "Romeo");
        assert_eq!(talents(runs[0].last())[0].0, "Kiss the Bride");
        assert_eq!(runs[0].end(), 0);
        assert_eq!(runs[1].offset, 2000);
        assert_eq!(hero(runs[1].last()), "Unknown hero");
        assert_eq!(read("stale", &opening).len(), 1);
        opening["choice_1_serial"] = json!(1);
        assert_eq!(read("inactive", &opening).len(), 1);
    }
}
