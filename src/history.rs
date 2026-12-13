use crate::{Result, Snapshot, coach, events};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, Write},
};

pub fn run(input: impl BufRead, mut out: impl Write) -> Result<()> {
    let catalog: HashMap<String, Value> = serde_json::from_str(include_str!("../data/items.json"))?;
    let names: HashMap<_, _> = catalog
        .values()
        .filter_map(|v| Some((v["id"].as_str()?, v["name"].as_str()?)))
        .collect();
    let mut seen = HashSet::new();
    let mut feathers = None;
    for event in events(input) {
        let event = event?;
        let Snapshot::Fresh(row) = event.snapshot else {
            feathers = None;
            continue;
        };
        let sec = event.elapsed_ms / 1000;
        let stamp = format!("{:02}:{:02}", sec / 60, sec % 60);
        if let Some(n) = row.get("revives").and_then(Value::as_u64)
            && let Some(prev) = feathers.replace(n)
            && prev != n
        {
            writeln!(out, "{stamp}  Feathers  {prev} → {n}")?;
        }
        for i in 1..=12 {
            let field = |key: &str| row.get(&format!("choice_{i}_{key}"));
            let string = |key: &str| field(key).and_then(Value::as_str);
            let Some(serial) = field("serial").and_then(Value::as_u64) else {
                continue;
            };
            let Some(kind) = string("event") else {
                continue;
            };
            let (action, key, quality) = match kind {
                "skill_selected" => ("Talent", "skill_name", "skill_rarity"),
                "object_selected" => ("Reward", "object_name", "object_quality"),
                "sandman_buy" => ("Sandman", "article_name", "article_rarity"),
                "event_end" if string("type") == Some("refugee") => {
                    ("Camp", "event_name", "status")
                }
                "event_end" if string("type") == Some("melody") => {
                    ("Melody", "event_name", "status")
                }
                "ui:open" if string("class") == Some("MagicMirrorMenu") => {
                    ("Mirror", "class", "status")
                }
                "gameplay:GAIN_REROLL"
                | "gameplay:RESET_SKILLS"
                | "gameplay:WISHING_WELL_FILLED"
                | "gameplay:CHOOSE_MELODY"
                | "gameplay:UPGRADE_RANDOM_SKILL"
                | "gameplay:UPGRADE_SPECIFIC_SKILL"
                | "gameplay:USE_HEAL_FOUNTAIN"
                | "gameplay:USE_BLOOD_FOUNTAIN"
                | "gameplay:STORY_QUEST_FINISHED" => ("Effect", "event", "status"),
                event
                    if event.starts_with("gameplay:DUPLICATE_RANDOM_")
                        || event.starts_with("gameplay:REMOVE_RANDOM_") =>
                {
                    ("Effect", "event", "status")
                }
                _ => continue,
            };
            let id = string(key).unwrap_or("Unknown");
            if !seen.insert((
                serial,
                field("time").and_then(Value::as_u64),
                kind.to_owned(),
                id.to_owned(),
            )) {
                continue;
            }
            let name = coach::talent(id)
                .or_else(|| names.get(id).copied())
                .unwrap_or(id);
            let label = match action {
                "Camp" => name
                    .trim_start_matches("Refugee_Scenario_")
                    .replace('_', " "),
                "Mirror" => "Opened".into(),
                "Effect" => name
                    .trim_start_matches("gameplay:")
                    .replace('_', " ")
                    .to_lowercase(),
                _ => name.to_owned(),
            };
            write!(out, "{stamp}  {action}  {label}")?;
            if let Some(q) = string(quality) {
                write!(out, "  ({q})")?
            }
            if let Some(price) = field("article_price").and_then(Value::as_u64) {
                write!(out, "  {price} shards")?
            }
            writeln!(out)?;
        }
    }
    Ok(())
}

#[test]
fn ignores_proposals_and_repeated_slots() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "choice_1_event":"skill_selected","choice_1_serial":5,"choice_1_skill_name":"SkillControllerBasicBigShots",
        "choice_2_event":"skill_proposed","choice_2_serial":6,"choice_2_skill_name":"Other"
    }}});
    let mut out = vec![];
    run(format!("{line}\n{line}\n").as_bytes(), &mut out).unwrap();
    assert_eq!(out, b"00:05  Talent  Low Notes\n");
}
