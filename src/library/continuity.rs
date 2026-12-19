use super::*;

// A missing parent field identifies recordings made before explicit linking.
// An empty parent is an intentional new run, including a restored checkpoint.
pub fn follows(previous_id: &str, previous: &Row, next: &Row) -> bool {
    let n = |r: &Row, k: &str| r.get(k).and_then(|v| v.as_u64());
    if next.contains_key("recording_fork") {
        return false;
    }
    if let Some(parent) = next.get("recording_parent") {
        return parent.as_str() == Some(previous_id)
            && next.get("grant_history").and_then(|v| v.as_str()) == Some("resumed");
    }
    if next.get("grant_history").and_then(|v| v.as_str()) != Some("resumed")
        || previous
            .get("hero_name")
            .and_then(|v| v.as_str())
            .is_none_or(str::is_empty)
        || previous.get("hero_name") != next.get("hero_name")
        || !matches!((n(previous,"chapter"), n(next,"resume_chapter")), (Some(a),Some(b)) if a < 2 && b == a+1)
        || next.get("chapter") != next.get("resume_chapter")
        || previous.get("level").is_none()
        || previous.get("level") != next.get("resume_level")
    {
        return false;
    }

    // Old files need evidence from both sides of the transition.
    let shards = |r: &Row, k: &str| r.get(k).and_then(|v| v.as_f64());
    previous.get("chapter_boss") == Some(&true.into())
        && shards(previous, "shards").is_some()
        && shards(previous, "shards") == shards(next, "resume_shards")
        && previous
            .get("talent_tiers")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.is_empty())
        && [
            "held_talents",
            "talent_tiers",
            "max_hp",
            "revives",
            "rerolls",
            "level",
            "hero_rank",
            "damage",
        ]
        .iter()
        .all(|&k| previous.contains_key(k) && previous.get(k) == next.get(k))
}

pub fn boss(row: &Row) -> Option<u64> {
    (1..=12).rev().find_map(|i| {
        if row.get(&format!("choice_{i}_event"))?.as_str()? != "gameplay:BOSS_DEFEATED" {
            return None;
        }
        Some(
            row.get(&format!("choice_{i}_serial"))
                .and_then(|v| v.as_u64())
                .unwrap_or_default(),
        )
    })
}

pub fn id(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    let id = name
        .strip_suffix(".jsonl.zst")
        .or_else(|| name.strip_suffix(".jsonl"))?;
    chrono::NaiveDateTime::parse_from_str(id.strip_prefix("run-")?, "%Y%m%d-%H%M%S-%6f").ok()?;
    Some(id)
}

// Only legacy archives require scanning past the opening row.
fn boundaries(path: &Path) -> Result<(Row, Row)> {
    let mut first = None;
    let mut last = Row::new();
    let mut ready = false;
    for line in reader(path)?.lines() {
        let line = line?;
        if first.is_some()
            && !line.contains("buddy_status")
            && !line.contains("gameplay:BOSS_DEFEATED")
        {
            continue;
        }
        let Ok(Event {
            snapshot: Snapshot::Fresh(mut row),
            ..
        }) = serde_json::from_str(&line)
        else {
            continue;
        };
        if let Some(status) = row.get("buddy_status") {
            ready = status == "ready";
            break;
        }
        if !row.contains_key("level") {
            continue;
        }
        if row.contains_key("recording_parent") {
            return Ok((row.clone(), row));
        }
        if row.contains_key("hero_name") {
            first.get_or_insert_with(|| row.clone());
        }
        if boss(&row).is_some() {
            row.insert("chapter_boss".into(), true.into());
            last = row;
        }
    }
    Ok((
        first.unwrap_or_default(),
        if ready { last } else { Row::new() },
    ))
}

pub(super) fn groups(paths: Vec<PathBuf>) -> Result<Vec<Vec<PathBuf>>> {
    let mut groups: Vec<Vec<PathBuf>> = vec![];
    let mut prev = Row::new();
    for path in paths {
        let (first, last) = boundaries(&path)?;
        if let Some(group) = groups.last_mut()
            && let Some(previous) = group.last().and_then(|p| id(p))
            && follows(previous, &prev, &first)
        {
            group.push(path);
        } else {
            groups.push(vec![path]);
        }
        prev = last;
    }
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn retention_counts_whole_runs_and_preserves_a_star_on_any_part() {
        let tmp = super::super::tests::Temp::new();
        let dir = tmp.0.join("recordings");
        fs::create_dir(&dir).unwrap();
        let id = |i| format!("run-20261217-1200{i:02}-000000");
        for i in 0..10 {
            let path = dir.join(format!("{}.jsonl", id(i)));
            let parent = if [1, 3, 5].contains(&i) {
                id(i - 1)
            } else {
                String::new()
            };
            let event = json!({"version":1,"elapsed_ms":0,"snapshot":{"status":"fresh","data":{
                "level":1,"recording_parent":parent,"grant_history":"resumed"}}});
            fs::write(&path, event.to_string()).unwrap();
            compress(&path).unwrap();
        }
        fs::write(
            tmp.0.join("favorites.json"),
            json!({"favorites":[id(1)]}).to_string(),
        )
        .unwrap();
        trim(
            &tmp.0,
            Archive::Runs,
            json!({"keep_runs":5}).as_object().unwrap(),
        )
        .unwrap();
        for i in 0..10 {
            assert_eq!(
                dir.join(format!("{}.jsonl.zst", id(i))).exists(),
                ![2, 3].contains(&i)
            );
        }
    }
}
