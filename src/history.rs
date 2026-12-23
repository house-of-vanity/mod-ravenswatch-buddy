pub(crate) mod corpse;
pub(crate) mod interactions;
mod mirror;

use crate::{Result, Snapshot, coach, player_events};
use serde_json::Value;
use std::{
    collections::HashSet,
    io::{BufRead, Write},
};

#[derive(Clone, Copy)]
struct Vitals {
    ms: u64,
    hp: f64,
    max_hp: f64,
    power: f64,
}

impl Vitals {
    fn read(row: &coach::Row, ms: u64) -> Option<Self> {
        let n = |k| row.get(k).and_then(Value::as_f64);
        Some(Self {
            ms,
            hp: n("hp")?,
            max_hp: n("max_hp")?,
            power: n("attack_power")?,
        })
    }

    fn idol_change(self, after: Self) -> bool {
        after.ms.saturating_sub(self.ms) <= 1500
            && self.max_hp > 0.
            && self.max_hp == after.max_hp
            && (after.hp - (self.hp - self.max_hp / 2.).max(1.)).abs() < 0.02
            && (after.power - self.power - 0.05).abs() < 0.0001
    }
}

// Dialogue aliases matched against observed effects and the camp trade list.
// https://ravenswatch.wiki.gg/wiki/Refugees
pub fn scenario_name(id: &str) -> Option<&'static str> {
    match id {
        "Refugee_Scenario_Child_1" => Some("Matchstick"),
        "Refugee_Scenario_Child_2" => Some("Dodger"),
        "Refugee_Scenario_Child_3" => Some("Lise"),
        "Refugee_Scenario_Man_1" => Some("Johann"),
        "Refugee_Scenario_Man_2" => Some("Wayland"),
        "Refugee_Scenario_Man_3" => Some("Victor"),
        "Refugee_Scenario_Man_4" => Some("King’s Man"),
        "Refugee_Scenario_Old_Man_1" => Some("Cowherd"),
        "Refugee_Scenario_Old_Man_2" => Some("Shylock"),
        "Refugee_Scenario_Old_Man_3" => Some("Finn"),
        "Refugee_Scenario_Old_Man_4" => Some("Arjan"),
        "Refugee_Scenario_Old_Woman_1" => Some("Shoe Lady"),
        "Refugee_Scenario_Old_Woman_2" => Some("Wandering Crone"),
        "Refugee_Scenario_Old_Woman_3" => Some("Rosina"),
        "Refugee_Scenario_Old_Woman_4" => Some("Hua"),
        "Refugee_Scenario_Woman_1" => Some("Fedelma"),
        "Refugee_Scenario_Woman_2" => Some("Elaine"),
        "Refugee_Scenario_Woman_3" => Some("Afiong"),
        "Refugee_Scenario_Woman_4" => Some("Maria"),
        _ => None,
    }
}

fn shard_reward(id: &str, reward: &Value) -> Option<u64> {
    if id == "stingy_jack" {
        return reward
            .as_str()?
            .split(';')
            .find_map(|s| s.strip_prefix("Reward:")?.parse().ok());
    }
    id.starts_with("cauldron_").then_some(())?;
    reward.as_u64().or_else(|| reward.as_str()?.parse().ok())
}

pub fn run(input: impl BufRead, mut out: impl Write) -> Result<()> {
    let mut seen = HashSet::new();
    let mut feathers = None;
    let mut stars = None;
    let mut melody_start = None;
    let mut interactions = interactions::Interactions::default();
    let mut native_melodies = HashSet::new();
    let mut previous_menu = None;
    let mut mirror_before = None;
    let mut generation = None;
    let mut reveal_total = 0_u64;
    let mut last_vitals: Option<Vitals> = None;
    let mut idol: Option<Vitals> = None;
    for event in player_events(input) {
        let event = event?;
        let Snapshot::Fresh(row) = event.snapshot else {
            interactions = Default::default();
            feathers = None;
            stars = None;
            melody_start = None;
            previous_menu = None;
            mirror_before = None;
            last_vitals = None;
            idol = None;
            continue;
        };
        let multiplayer = crate::coach::party(&row);
        let sec = event.elapsed_ms / 1000;
        let stamp = format!("{:02}:{:02}", sec / 60, sec % 60);
        if let Some(label) = interactions.observe(&row) {
            writeln!(out, "{stamp}  {}", label.label())?;
        }
        if row.get("bridge_provider").and_then(Value::as_str) == Some("native") {
            for melody in crate::melodies::completed(&row) {
                let info = melody.for_run(&row);
                if native_melodies.insert(info.name) {
                    writeln!(out, "{stamp}  Melody  {} · {}", info.name, info.effect)?;
                }
            }
        }
        let current = row
            .get("map_generation")
            .and_then(Value::as_u64)
            .filter(|id| *id != 0);
        let new_map = current.is_some() && current != generation;
        if new_map {
            reveal_total = 0;
            stars = None;
            melody_start = None;
            generation = current;
        }
        if let Some(id) = current
            && let Some(named) = row.get("map_named_tiles").and_then(Value::as_u64)
            && new_map
        {
            write!(out, "{stamp}  Map {id}  {named} named tiles")?;
            if let Some(misses) = row.get("map_misses").and_then(Value::as_u64) {
                write!(out, "  {misses} unreadable")?;
            }
            writeln!(out)?;
        }
        let previous_stars = stars;
        stars = row
            .get("rerolls")
            .and_then(Value::as_u64)
            .filter(|_| !multiplayer);
        let mut reported_stars = false;
        let mut reveals = 0_u64;
        let mut dispatchers = HashSet::new();
        let mut labelled = 0;
        if let Some(n) = row.get("revives").and_then(Value::as_u64)
            && let Some(prev) = feathers.replace(n)
            && prev != n
        {
            writeln!(out, "{stamp}  Feathers  {prev} → {n}")?;
        }
        let power = row.get("attack_power").and_then(Value::as_f64);
        let before = previous_menu.take();
        previous_menu = row
            .get("selection_serial")
            .and_then(Value::as_u64)
            .zip(power);
        for choice in crate::telemetry::choices(&row) {
            let field = |key: &str| choice.fields.field(key);
            let string = |key: &str| choice.fields.text(key);
            let serial = choice.serial;
            let kind = choice.event;
            let (action, key, quality) = match kind {
                "gameplay:ALTAR_OF_HEROES_PAID" | "altar_revive" => {
                    ("Altar of Heroes", "event", "status")
                }
                "gameplay:CROWS_MAP_REVEAL" | "gameplay:MINIMAP_PING" => ("Map", "event", "status"),
                "gameplay:USE_BLOOD_FOUNTAIN" => ("Sacrificial Idol", "event", "status"),
                "event_end"
                    if string("event_name").is_some_and(|id| id.starts_with("grimoire_")) =>
                {
                    ("Grimoire", "event_name", "status")
                }
                "event_start" | "event_end"
                    if string("event_name")
                        .is_some_and(|id| id.starts_with("cauldron_") || id == "stingy_jack") =>
                {
                    ("Activity", "event_name", "status")
                }
                "skill_selected" => ("Talent", "skill_name", "skill_rarity"),
                "object_selected" => ("Reward", "object_name", "object_quality"),
                "sandman_buy" => ("Sandman", "article_name", "article_rarity"),
                "event_end"
                    if string("event_name")
                        .is_some_and(|s| s.starts_with("Refugee_Scenario_Corpse")) =>
                {
                    ("Corpse", "event_name", "status")
                }
                "event_end" if string("type") == Some("refugee") => {
                    ("Camp", "event_name", "status")
                }
                "event_start" if string("type") == Some("melody") => {
                    ("Melody started", "event_name", "status")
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
                | "gameplay:REMOVE_MELODY"
                | "gameplay:UPGRADE_RANDOM_SKILL"
                | "gameplay:UPGRADE_SPECIFIC_SKILL"
                | "gameplay:USE_HEAL_FOUNTAIN"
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
            if !seen.insert((serial, choice.time, kind.to_owned(), id.to_owned())) {
                continue;
            }
            if kind == "gameplay:GAIN_REROLL" {
                // The game sends this on spends too. Report the net change once per sample.
                if !reported_stars {
                    match previous_stars.zip(stars) {
                        Some((a, b)) if a != b => {
                            writeln!(out, "{stamp}  Stars of Fate  {a} → {b}")?
                        }
                        _ => writeln!(out, "{stamp}  Stars of Fate updated")?,
                    }
                    reported_stars = true;
                }
                continue;
            }
            if string("type") == Some("melody") && matches!(kind, "event_start" | "event_end") {
                // The same start can bracket an ACTIVITY_START signal.
                let start = choice
                    .time
                    .filter(|_| kind == "event_start" && !multiplayer && id != "Unknown");
                if let Some(time) = start
                    && let Some((last, at, name)) = &melody_start
                    && *at == time
                    && name == id
                    && matches!(serial.checked_sub(*last), Some(1 | 2))
                {
                    continue;
                }
                melody_start = start.map(|time| (serial, time, id.to_owned()));
            }
            if kind == "gameplay:CROWS_MAP_REVEAL" {
                if current.is_some()
                    && field("generation")
                        .and_then(Value::as_u64)
                        .is_some_and(|id| Some(id) != current)
                {
                    continue;
                }
                reveals += 1;
                if let Some(label) = field("dispatcher_label").and_then(Value::as_u64) {
                    labelled += 1;
                    dispatchers.insert((field("generation").and_then(Value::as_u64), label));
                }
                continue;
            }
            if !multiplayer && kind == "gameplay:USE_BLOOD_FOUNTAIN" {
                // Recording omits identical samples. Start the window at activation.
                idol = last_vitals.map(|v| Vitals {
                    ms: event.elapsed_ms,
                    ..v
                });
            }
            let name = if !multiplayer && matches!(action, "Talent" | "Sandman") {
                crate::heroes::display(&row, id).unwrap_or_else(|| crate::items::name(id))
            } else {
                crate::items::name(id)
            };
            let label = match action {
                "Corpse" if id == "Refugee_Scenario_Corpse_Reward_Rand_Dmg_Vulnerable" => {
                    "Damage or Vulnerable".into()
                }
                "Corpse" => id
                    .trim_start_matches("Refugee_Scenario_Corpse_")
                    .replace('_', " "),
                "Activity" => format!(
                    "{}  {}",
                    id.replace('_', " "),
                    if kind == "event_start" {
                        "started"
                    } else {
                        "ended"
                    }
                ),
                "Melody"
                    if string("status") == Some("success")
                        && let Some(melody) = crate::melodies::Melody::parse(id) =>
                {
                    let info = melody.for_run(&row);
                    format!(
                        "{} ({} notes) · {}  [{id}]",
                        info.name, info.notes, info.effect
                    )
                }
                "Camp" if let Some(alias) = scenario_name(id) => format!("{alias}  [{id}]"),
                "Camp" => name
                    .trim_start_matches("Refugee_Scenario_")
                    .replace('_', " "),
                "Altar of Heroes" if id == "altar_revive" => "Revive".into(),
                "Altar of Heroes" => "Payment".into(),
                "Map" => "Ping".into(),
                "Grimoire" => id.trim_start_matches("grimoire_").replace('_', " "),
                "Sacrificial Idol" => "Used".into(),
                "Mirror" => "Opened".into(),
                "Effect" => name
                    .trim_start_matches("gameplay:")
                    .replace('_', " ")
                    .to_lowercase(),
                _ => name.to_owned(),
            };
            let scope = if multiplayer
                && matches!(
                    action,
                    "Talent"
                        | "Sandman"
                        | "Reward"
                        | "Camp"
                        | "Corpse"
                        | "Sacrificial Idol"
                        | "Effect"
                ) {
                "Party · "
            } else {
                ""
            };
            write!(out, "{stamp}  {scope}{action}  {label}")?;
            if action == "Activity"
                && kind == "event_end"
                && string("status") == Some("success")
                && let Some(n) = field("reward").and_then(|v| shard_reward(id, v))
            {
                write!(out, "  {n} shards")?;
            }
            if action == "Reward"
                && let Some(amount) = crate::items::reward_amount(id)
            {
                write!(out, "  {amount}")?;
            }
            if action == "Camp" && string(quality) == Some("failed") {
                write!(out, "  (closed without choosing)")?;
            } else if let Some(q) = string(quality) {
                write!(out, "  ({q})")?
            }
            if !multiplayer
                && matches!(action, "Corpse" | "Camp")
                && let Some((menu, old)) = before
                && field("screen_serial").and_then(Value::as_u64) == Some(menu)
                && let Some(new) = power
                && (new - old).abs() >= 0.0001
            {
                write!(
                    out,
                    "  Attack power modifier {:.2}% → {:.2}%",
                    old * 100.,
                    new * 100.
                )?;
            }
            if let Some(price) = field("article_price").and_then(Value::as_u64) {
                write!(out, "  {price} shards")?;
                if kind == "sandman_buy"
                    && let Some(base) = crate::items::purchase_base(id, string(quality))
                    && price != u64::from(base)
                {
                    write!(out, "  (base {base})")?;
                }
            }
            writeln!(out)?;
        }
        // The stat update can arrive one publication after the interaction.
        last_vitals = Vitals::read(&row, event.elapsed_ms);
        if let (Some(old), Some(new)) = (idol.take(), last_vitals) {
            if old.idol_change(new) {
                writeln!(
                    out,
                    "{stamp}  Idol effect  HP {:.2} → {:.2}  Attack power modifier {:.2}% → {:.2}%",
                    old.hp,
                    new.hp,
                    old.power * 100.,
                    new.power * 100.
                )?;
            } else if new.ms - old.ms < 1500 && new.hp == old.hp && new.power == old.power {
                idol = Some(old);
            }
        }
        if let Some(before) = mirror_before.take()
            && let Some((name, spent)) = mirror::purchase(&before, &row)
        {
            writeln!(
                out,
                "{stamp}  Mirror  {name}  {spent} shards (balance change)"
            )?;
        }
        // The rolling choice window may have lost the beginning of a reveal burst.
        if current.is_some() {
            if let Some(total) = row.get("map_reveal_events").and_then(Value::as_u64) {
                reveals = reveals.max(total.saturating_sub(reveal_total));
            }
            reveal_total = reveal_total.saturating_add(reveals);
        }
        if mirror::open(&row) {
            mirror_before = Some(row);
        }
        if reveals > 0 {
            write!(out, "{stamp}  Map reveal events  {reveals}")?;
            if labelled == reveals {
                write!(out, "  Distinct dispatchers  {}", dispatchers.len())?;
            }
            writeln!(out)?;
        }
    }
    Ok(())
}

#[test]
fn solo_identity_resolves_sandman_upgrades_only_within_the_same_chapter() {
    let line = |data: Value| {
        serde_json::json!({"version":1,"elapsed_ms":500,
            "snapshot":{"status":"fresh","data":data}})
    };
    let hero = line(
        serde_json::json!({"hero_name":"Pied Piper","combat_run":2,"chapter":1,
        "level":10,"hp":70,"hero_count":1,"game_session_size":1}),
    );
    let buy = |chapter| {
        line(serde_json::json!({"combat_run":2,"chapter":chapter,
        "level":10,"hero_count":1,"game_session_size":1,"choice_1_serial":4,
        "choice_1_event":"sandman_buy","choice_1_article_name":"SkillControllerUltimate1Upgrade1"}))
    };
    for (chapter, label) in [(1, "Jig"), (2, "SkillControllerUltimate1Upgrade1")] {
        let mut out = vec![];
        run(format!("{hero}\n{}", buy(chapter)).as_bytes(), &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("00:00  Sandman  {label}\n")
        );
    }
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

#[test]
fn corpse_records_observed_change_once_for_the_same_menu() {
    let line = |data: Value| {
        serde_json::json!({"version":1,"elapsed_ms":948440,
        "snapshot":{"status":"fresh","data":data}})
    };
    let end = line(
        serde_json::json!({"attack_power":0.1,"choice_1_event":"event_end",
        "choice_1_event_name":"Refugee_Scenario_Corpse_Reward_Rand_Dmg_Vulnerable",
        "choice_1_type":"refugee","choice_1_screen_serial":38,"choice_1_serial":39,"choice_1_status":"success"}),
    );
    for menu in [37, 38] {
        let start = line(serde_json::json!({"selection_serial":menu,"attack_power":0}));
        let mut out = vec![];
        run(format!("{start}\n{end}\n{end}").as_bytes(), &mut out).unwrap();
        let delta = if menu == 38 {
            "  Attack power modifier 0.00% → 10.00%"
        } else {
            ""
        };
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("15:48  Corpse  Damage or Vulnerable  (success){delta}\n")
        );
    }
}

#[test]
fn altar_payment_does_not_assume_a_feather() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "choice_1_event":"gameplay:ALTAR_OF_HEROES_PAID","choice_1_serial":5,
        "choice_2_event":"altar_revive","choice_2_serial":6
    }}});
    let mut out = vec![];
    run(format!("{line}\n{line}\n").as_bytes(), &mut out).unwrap();
    assert_eq!(
        out,
        b"00:05  Altar of Heroes  Payment\n00:05  Altar of Heroes  Revive\n"
    );
}

#[test]
fn reveal_events_are_not_marker_counts() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "map_generation":1,"map_named_tiles":139,"map_misses":0,
        "choice_1_event":"gameplay:CROWS_MAP_REVEAL","choice_1_serial":5,"choice_1_dispatcher_label":1,
        "choice_2_event":"gameplay:CROWS_MAP_REVEAL","choice_2_serial":6,"choice_2_dispatcher_label":1,
        "choice_3_event":"gameplay:CROWS_MAP_REVEAL","choice_3_serial":7,"choice_3_dispatcher_label":2
    }}});
    let mut out = vec![];
    run(format!("{line}\n{line}\n").as_bytes(), &mut out).unwrap();
    assert_eq!(out,b"00:05  Map 1  139 named tiles  0 unreadable\n00:05  Map reveal events  3  Distinct dispatchers  2\n");
}

#[test]
fn map_counter_recovers_bursts_without_inventing_dispatchers() {
    let rows = [
        serde_json::json!({"map_generation":2,"map_reveal_events":4,
            "choice_1_event":"gameplay:CROWS_MAP_REVEAL","choice_1_serial":65,
            "choice_1_generation":2,"choice_1_dispatcher_label":4}),
        serde_json::json!({"map_generation":2,"map_reveal_events":4}),
        serde_json::json!({"map_generation":2,"map_reveal_events":8}),
        serde_json::json!({"map_generation":3,"map_reveal_events":2,
            "choice_1_event":"gameplay:CROWS_MAP_REVEAL","choice_1_serial":87,
            "choice_1_generation":2,"choice_1_dispatcher_label":7}),
    ];
    let input = rows
        .map(|data| {
            serde_json::json!({"version":1,"elapsed_ms":5000,
        "snapshot":{"status":"fresh","data":data}})
            .to_string()
        })
        .join("\n");
    let mut out = vec![];
    run(input.as_bytes(), &mut out).unwrap();
    assert_eq!(
        out,
        b"00:05  Map reveal events  4\n00:05  Map reveal events  4\n00:05  Map reveal events  2\n"
    );
}

#[test]
fn keep_actual_shop_cost_separate_from_base() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "choice_1_event":"sandman_buy","choice_1_serial":5,"choice_1_article_name":"Power_Up_Sandman_Minor_Reroll","choice_1_article_price":36,
        "choice_2_event":"sandman_buy","choice_2_serial":6,"choice_2_article_name":"SkillControllerPrimaryWideSpread","choice_2_article_price":117,"choice_2_article_rarity":"Legendary"
    }}});
    let mut out = vec![];
    run(line.to_string().as_bytes(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("36 shards  (base 50)") && text.contains("117 shards  (base 160)"));
}

#[test]
fn idol_change_requires_matching_stats_and_recent_activation() {
    let line = |ms, hp, power, active| {
        let mut data = serde_json::json!({"hp":hp,"max_hp":99,"attack_power":power});
        if active {
            data["choice_1_event"] = serde_json::json!("gameplay:USE_BLOOD_FOUNTAIN");
            data["choice_1_serial"] = serde_json::json!(12);
        }
        serde_json::json!({"version":1,"elapsed_ms":ms,"snapshot":{"status":"fresh","data":data}})
    };
    for (hp, after, ms, expected) in [
        (95.4, 45.9, 1000, true),
        (33., 1., 1000, true),
        (95.4, 41., 1000, false),
        (95.4, 45.9, 5000, false),
    ] {
        let input = format!(
            "{}\n{}\n{}",
            line(0, hp, 0.1, false),
            line(500, hp, 0.1, true),
            line(ms, after, 0.15, true)
        );
        let mut out = vec![];
        run(input.as_bytes(), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches("Sacrificial Idol").count(), 1);
        assert_eq!(text.contains("10.00% → 15.00%"), expected);
    }
}

#[test]
fn activities_keep_payouts_separate_from_timers_and_failed_rewards() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "choice_1_event":"event_start","choice_1_serial":1,"choice_1_event_name":"cauldron_medium",
        "choice_2_event":"event_end","choice_2_serial":2,"choice_2_event_name":"cauldron_medium","choice_2_status":"success","choice_2_reward":"155",
        "choice_3_event":"event_end","choice_3_serial":3,"choice_3_event_name":"stingy_jack","choice_3_status":"success","choice_3_reward":"Reward:100;Timer:43",
        "choice_4_event":"event_end","choice_4_serial":4,"choice_4_event_name":"cauldron_easy","choice_4_status":"failed","choice_4_reward":199,
        "choice_5_event":"event_end","choice_5_serial":5,"choice_5_event_name":"Refugee_Scenario_Man_2","choice_5_type":"refugee"
    }}});
    let mut out = vec![];
    run(format!("{line}\n{line}\n").as_bytes(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.matches("155 shards").count(), 1);
    assert!(text.contains("100 shards") && !text.contains("199 shards"));
    assert!(text.contains("Wayland  [Refugee_Scenario_Man_2]"));
}

#[test]
fn camp_dialogue_can_be_revisited_after_closing() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "choice_1_event":"event_end","choice_1_serial":1,"choice_1_type":"refugee","choice_1_event_name":"Refugee_Scenario_Woman_1","choice_1_status":"failed",
        "choice_2_event":"event_end","choice_2_serial":2,"choice_2_type":"refugee","choice_2_event_name":"Refugee_Scenario_Woman_1","choice_2_status":"success"
    }}});
    let mut out = vec![];
    run(line.to_string().as_bytes(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.matches("Camp  Fedelma").count(), 2);
    assert_eq!(text.matches("closed without choosing").count(), 1);
    assert!(text.contains("(success)"));
}

#[test]
fn native_melody_history_records_each_confirmed_effect_once() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "bridge_provider":"native","completed_melodies":"Long_John_Silver_Melody","pending_melody":"Galahad_Melody"
    }}});
    let mut out = vec![];
    run(format!("{line}\n{line}\n").as_bytes(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.matches("Long John Silver").count(), 1);
    assert!(!text.contains("Galahad"));
}

#[test]
fn melody_effect_is_logged_once_and_only_on_success() {
    let line = serde_json::json!({"version":1,"elapsed_ms":5000,"snapshot":{"status":"fresh","data":{
        "choice_1_event":"event_start","choice_1_serial":1,"choice_1_type":"melody","choice_1_event_name":"Merry_Men_Melody",
        "choice_2_event":"event_end","choice_2_serial":2,"choice_2_type":"melody","choice_2_event_name":"Merry_Men_Melody","choice_2_status":"failed",
        "choice_3_event":"event_end","choice_3_serial":3,"choice_3_type":"melody","choice_3_event_name":"Merry_Men_Melody","choice_3_status":"success"
    }}});
    let mut out = vec![];
    run(format!("{line}\n{line}\n").as_bytes(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.matches("150 shards").count(), 1);
    assert!(
        text.contains("Merry Men (5 notes)")
            && text.contains("150 shards  [Merry_Men_Melody]  (success)")
    );
}

#[test]
fn star_spend_and_repeated_melody_start_use_observed_evidence() {
    let before = serde_json::json!({"version":1,"elapsed_ms":0,"snapshot":{"status":"fresh","data":{"rerolls":5}}});
    let after = serde_json::json!({"version":1,"elapsed_ms":200,"snapshot":{"status":"fresh","data":{
        "rerolls":4, "choice_1_event":"gameplay:GAIN_REROLL","choice_1_serial":1,
        "choice_2_event":"event_start","choice_2_serial":2,"choice_2_time":5,"choice_2_type":"melody","choice_2_event_name":"The_Tailor_Melody",
        "choice_3_event":"event_start","choice_3_serial":4,"choice_3_time":5,"choice_3_type":"melody","choice_3_event_name":"The_Tailor_Melody",
        "choice_4_event":"event_end","choice_4_serial":5,"choice_4_time":5,"choice_4_type":"melody","choice_4_event_name":"The_Tailor_Melody",
        "choice_5_event":"event_start","choice_5_serial":6,"choice_5_time":5,"choice_5_type":"melody","choice_5_event_name":"The_Tailor_Melody"
    }}});
    let mut out = vec![];
    run(format!("{before}\n{after}\n{after}\n").as_bytes(), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.matches("Stars of Fate  5 → 4").count(), 1);
    assert_eq!(text.matches("Melody started").count(), 2);
}
