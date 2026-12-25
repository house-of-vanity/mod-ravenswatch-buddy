pub(super) mod devices;
use super::*;
use crate::{combat, library::continuity};

impl Run {
    pub fn favorite(&self, settings: &library::Favorites) -> bool {
        self.parts.iter().any(|id| settings.favorites.contains(id))
    }

    // The chapter clock resets during loading. Only shorten gaps that end
    // at a chapter boundary, and only if they explain the entire difference.
    fn trim_loads(&mut self, mut excess: u64) {
        let mut cuts = Vec::new();
        for mark in self.marks.iter().rev().filter(|m| m.kind == Kind::Chapter) {
            let i = self.frames.partition_point(|f| f.ms < mark.ms);
            if i == 0 || !self.frames[i - 1].gap {
                continue;
            }
            let cut = excess.min(mark.ms - self.frames[i - 1].ms - 1);
            cuts.push((mark.ms, cut));
            excess -= cut;
            if excess == 0 {
                break;
            }
        }
        if excess != 0 {
            return;
        }
        for (at, cut) in cuts {
            for frame in self.frames.iter_mut().rev().take_while(|f| f.ms >= at) {
                frame.ms -= cut;
            }
            for mark in self.marks.iter_mut().rev().take_while(|m| m.ms >= at) {
                mark.ms -= cut;
            }
        }
    }

    pub(super) fn append(&mut self, next: &Run, saves: &[Arc<Run>]) {
        let mut offset = self.end().saturating_add(1);
        // Only a recording starting in Dark Hills shares the save's time origin.
        if num(&self.frames[0].party[0], "chapter") == Some(0)
            && let Some(ms) = resume_time(next, saves)
            && ms <= self.wall_ms
        {
            if ms < offset && self.timing == Timing::Estimated {
                self.trim_loads(offset - ms);
            }
            offset = ms.max(self.end().saturating_add(1));
        }
        let inventory = stacks(self.last());
        let traded = self
            .last()
            .get("review_trades")
            .and_then(Value::as_object)
            .cloned();
        let prior = talents(self.last());
        let damage = damage_before_resume(self.last());
        self.parts.push(next.id.clone());
        self.archived &= next.archived;
        self.wall_ms = self.wall_ms.saturating_add(next.wall_ms);
        if self.timing != next.timing {
            self.timing = Timing::Estimated;
        }
        self.result.clone_from(&next.result);
        self.marks.retain(|m| m.kind != Kind::Result);
        let mut opening = true;
        for source in &next.frames {
            let mut frame = source.expanded().into_owned();
            frame.ms = frame.ms.saturating_add(offset);
            let row = &mut Arc::make_mut(&mut frame.party)[0];
            // The first sample can precede the hero controller scan.
            if opening && !row.contains_key("hero_name") {
                for key in ["hero_name", "hero_rank", "held_talents", "talent_tiers"] {
                    if let Some(value) = self.last().get(key) {
                        row.entry(key).or_insert_with(|| value.clone());
                    }
                }
            } else {
                opening = false;
            }
            // A resumed controller scan has no acquisition order of its own.
            recovery::resume_order(row, &prior);
            // Grant counters restart on resume. A reconciled snapshot already includes the save.
            if !row.contains_key("item_stacks")
                && !row.contains_key("review_includes_save")
                && (row.contains_key("grant_totals") || row.contains_key("review_stacks"))
            {
                let mut combined = inventory.clone();
                for (id, count) in stacks(row) {
                    let entry = combined.entry(id).or_default();
                    *entry = entry.saturating_add(count);
                }
                row.insert("review_stacks".into(), serde_json::json!(combined));
            } else if let Some(traded) = &traded {
                pickups::carry_card_trades(row, traded, &inventory);
            }
            if text(row, "bridge_provider") != "native" {
                row.insert("saved_damage".into(), damage.clone());
            }
            self.observe(frame);
        }
        if let Some(mark) = next.marks.last().filter(|m| m.kind == Kind::Result) {
            self.mark(
                offset.saturating_add(mark.ms),
                Kind::Result,
                mark.label.clone(),
            );
        }
    }
}

fn resume_time(next: &Run, saves: &[Arc<Run>]) -> Option<u64> {
    let row = next
        .frames
        .iter()
        .filter_map(|f| f.party.first())
        .find(|r| r.contains_key("checkpoint_play_ms") || r.contains_key("checkpoint_damage"))?;
    if let Some(ms) = num(row, "checkpoint_play_ms") {
        return Some(ms);
    }
    // Older recordings have the checkpoint counters but no saved clock.
    let damage = row.get("checkpoint_damage")?.as_object()?;
    let mut matches = saves.iter().filter(|s| s.save.is_some()).filter_map(|s| {
        let saved = s.last();
        if hero(saved) != hero(row)
            || num(saved, "chapter") != num(row, "chapter")
            || saved.get("saved_damage")?.as_object()? != damage
        {
            return None;
        }
        num(saved, "checkpoint_play_ms")
    });
    let ms = matches.next()?;
    matches.all(|v| v == ms).then_some(ms)
}

fn damage_before_resume(row: &Row) -> Value {
    let totals = combat::damage_totals(row);
    let base = row
        .get("saved_damage")
        .and_then(Value::as_object)
        .or(totals.saved.filter(|_| totals.verified.is_some()));
    let mut damage = Row::new();
    for (name, amount) in combat::KINDS.into_iter().zip(totals.amounts) {
        let before = base.and_then(|m| m.get(name)?.as_f64()).unwrap_or_default();
        damage.insert(name.into(), (before + amount).into());
    }
    Value::Object(damage)
}

pub(super) fn group(list: Vec<Arc<Run>>) -> Vec<Arc<Run>> {
    let (sessions, mut other): (Vec<_>, Vec<_>) = list
        .into_iter()
        .partition(|r| continuity::id(&r.file).is_some());
    let grouped = devices::join(sessions, &other, false);
    other.extend(grouped);
    other.sort_by_key(|r| std::cmp::Reverse(r.when));
    other
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    pub(super) fn segment(root: &Path, chapter: u64, parent: Option<&str>, end: &str) -> String {
        let id = format!("run-20261217-12000{chapter}-000000");
        let mut row = json!({"chapter":chapter,"level":6,"hero_name":"Pied Piper","hero_rank":9,
            "talent_tiers":"Sniper=1","held_talents":"Sniper","shards":58.5,"max_hp":150,"rerolls":2,"revives":3,
            "grant_totals":"","play_ms":0,"damage":100*chapter,"enemy_damage_attack":0});
        if chapter > 0 {
            row["grant_history"] = json!("resumed");
            row["resume_chapter"] = json!(chapter);
            row["resume_shards"] = json!(58.5);
            row["resume_level"] = json!(6);
        }
        let mut opening = row.clone();
        opening.as_object_mut().unwrap().remove("hero_name");
        if let Some(parent) = parent {
            opening["recording_parent"] = json!(parent);
        }
        let mut last = row.clone();
        last["grant_totals"] = json!("Damage_Attack=1");
        last["enemy_damage_attack"] = json!(100);
        last["play_ms"] = json!(1000);
        last["damage"] = json!(100 * (chapter + 1));
        last["choice_1_event"] = json!("gameplay:BOSS_DEFEATED");
        opening["combat_run"] = json!(1);
        opening["is_in_boss_fighting"] = json!(0);
        row["combat_run"] = json!(1);
        row["is_in_boss_fighting"] = json!(1);
        last["combat_run"] = json!(1);
        last["is_in_boss_fighting"] = json!(0);
        let lines = [
            (0, opening),
            (100, row),
            (1000, last),
            (9000, json!({"buddy_status":"ready","run_outcome":end})),
        ]
        .into_iter()
        .map(|(ms, r)| {
            json!({"version":1,"elapsed_ms":ms,"snapshot":{"status":"fresh","data":r}}).to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
        std::fs::write(root.join(format!("{id}.jsonl")), lines).unwrap();
        id
    }

    #[test]
    fn legacy_and_linked_chapters_show_one_build_and_one_result() {
        for explicit in [false, true] {
            let tmp = library::tests::Temp::new();
            let dir = tmp.recordings();
            let root = &tmp.0;
            let first = segment(&dir, 0, explicit.then_some(""), "");
            let second = segment(&dir, 1, explicit.then_some(&first), "");
            segment(&dir, 2, explicit.then_some(&second), "");
            let mut index = Index::default();
            let runs = index.scan(root).unwrap();
            assert_eq!(runs.len(), 1);
            let run = &runs[0];
            assert_eq!(run.id, first);
            assert_eq!(run.parts.len(), 3);
            assert_eq!(run.marks.iter().filter(|m| m.kind == Kind::Boss).count(), 3);
            assert!(
                run.marks
                    .iter()
                    .all(|m| m.kind != Kind::Talent || m.ms < 1002)
            );
            assert_eq!(hero(&run.at(1002).party[0]), "Pied Piper");
            assert_eq!(run.result, "Victory");
            assert_eq!(run.end(), 3005);
            assert_eq!(run.wall_ms, 27000);
            assert_eq!(
                run.marks.iter().filter(|m| m.kind == Kind::Result).count(),
                1
            );
            assert_eq!(
                run.marks.iter().filter(|m| m.kind == Kind::Chapter).count(),
                3
            );
            assert_eq!(stacks(&run.at(1002).party[0])["Damage_Attack"], 1);
            assert_eq!(stacks(run.last())["Damage_Attack"], 3);
            assert_eq!(damage_before_resume(run.last())["attack"], 300.);
            assert_eq!(run.marks.iter().filter(|m| m.kind == Kind::Item).count(), 3);
            let mut stars = library::Favorites::default();
            stars.favorites.insert(second);
            assert!(run.favorite(&stars));
            assert!(Arc::ptr_eq(run, &index.scan(root).unwrap()[0]));
        }
    }

    #[test]
    fn saved_clock_can_remove_loading_time_but_never_combat() {
        let tmp = library::tests::Temp::new();
        let dir = tmp.recordings();
        let path = tmp.0.join("loads.jsonl");
        let samples = [
            (0, Some((0, 0))),
            (1000, Some((0, 1000))),
            (1200, None),
            (6200, Some((1, 0))),
            (7200, Some((1, 1000))),
            (7400, None),
            (12400, Some((2, 0))),
            (13400, Some((2, 1000))),
        ];
        let body = samples.into_iter().map(|(ms,sample)| {
            let snapshot = match sample {
                Some((chapter,play)) => json!({"status":"fresh","data":{"level":12,"chapter":chapter,"play_ms":play}}),
                None => json!({"status":"inactive"}),
            };
            json!({"version":1,"elapsed_ms":ms,"snapshot":snapshot}).to_string()
        }).collect::<Vec<_>>().join("\n");
        std::fs::write(&path, body).unwrap();
        let first = load(&path, SystemTime::now()).unwrap().remove(0);
        assert_eq!(first.timing, Timing::Estimated);
        assert_eq!(first.end(), 13400);
        for (clock, expected) in [(4401, 4401), (3000, 13401)] {
            let id = segment(&dir, 3, None, "victory");
            let mut last = load(&dir.join(format!("{id}.jsonl")), SystemTime::now())
                .unwrap()
                .remove(0);
            Arc::make_mut(&mut Arc::make_mut(&mut last).frames[0].party)[0]
                .insert("checkpoint_play_ms".into(), json!(clock));
            let mut run = (*first).clone();
            run.append(&last, &[]);
            assert_eq!(run.frames[8].ms, expected);
            assert_eq!(
                run.marks
                    .iter()
                    .rfind(|m| m.kind == Kind::Chapter)
                    .unwrap()
                    .ms,
                expected
            );
            assert!(run.frames.windows(2).all(|pair| pair[0].ms < pair[1].ms));
            for i in [0, 3, 6] {
                assert_eq!(run.frames[i + 1].ms - run.frames[i].ms, 1000);
            }
        }
    }

    #[test]
    fn resume_clock_anchors_the_next_chapter_only_for_complete_runs() {
        for (start, ms, expected) in [(0, 2500, 3501), (0, 99999, 2003), (1, 2500, 2003)] {
            let tmp = library::tests::Temp::new();
            let dir = tmp.recordings();
            let first = segment(&dir, start, Some(""), "");
            let second = segment(&dir, start + 1, Some(&first), "defeat");
            let path = dir.join(format!("{second}.jsonl"));
            let body = std::fs::read_to_string(&path).unwrap();
            std::fs::write(
                &path,
                body.replace(
                    r#""resume_level":6"#,
                    &format!(r#""resume_level":6,"checkpoint_play_ms":{ms}"#),
                ),
            )
            .unwrap();
            let runs = Index::default().scan(&tmp.0).unwrap();
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].end(), expected);
            assert_eq!(runs[0].marks.last().unwrap().ms, expected);
        }
    }

    #[test]
    fn legacy_join_requires_matching_damage_and_a_completed_session() {
        let tmp = library::tests::Temp::new();
        let dir = tmp.recordings();
        let first = segment(&dir, 0, None, "");
        let second = segment(&dir, 1, None, "");
        let opening = dir.join(format!("{second}.jsonl"));
        let original = std::fs::read_to_string(&opening).unwrap();
        let mut index = Index::default();
        std::fs::write(
            &opening,
            original.replace(r#""damage":100"#, r#""damage":2000"#),
        )
        .unwrap();
        assert_eq!(index.scan(&tmp.0).unwrap().len(), 2);
        std::fs::write(&opening, original).unwrap();
        assert_eq!(index.scan(&tmp.0).unwrap().len(), 1);
        let path = dir.join(format!("{first}.jsonl"));
        let body = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, body.rsplit_once('\n').unwrap().0).unwrap();
        assert_eq!(index.scan(&tmp.0).unwrap().len(), 2);
    }

    #[test]
    fn preserved_fragments_never_duplicate_the_stitched_victory() {
        let tmp = library::tests::Temp::new();
        let local = tmp.0.join("library");
        let dir = local.join("recordings");
        std::fs::create_dir_all(&dir).unwrap();
        let originals = tmp.0.join("preserved/repair/originals");
        std::fs::create_dir_all(&originals).unwrap();
        segment(&originals, 1, None, "");
        let id = segment(&originals, 2, None, "");
        assert_eq!(segment(&dir, 2, None, "victory"), id);
        for all in [false, true] {
            let runs = Index::new(all)
                .scan(if all { &tmp.0 } else { &local })
                .unwrap();
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].result, "Victory");
            assert!(runs[0].file.starts_with(&dir));
        }
    }

    #[test]
    fn a_restored_save_stays_separate_and_explicit_defeat_wins() {
        let tmp = library::tests::Temp::new();
        let dir = tmp.recordings();
        segment(&dir, 0, None, "");
        let second = segment(&dir, 1, Some(""), "");
        segment(&dir, 2, Some(&second), "defeat");
        let runs = Index::default().scan(&tmp.0).unwrap();
        assert_eq!(runs.len(), 2);
        assert!(
            runs.iter()
                .any(|r| r.parts.len() == 2 && r.result == "Defeat")
        );
        assert!(
            runs.iter()
                .any(|r| r.parts.len() == 1 && r.result == "Recorded")
        );
    }
}
