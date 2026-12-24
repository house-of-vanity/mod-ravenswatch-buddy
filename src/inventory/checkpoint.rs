use super::{CATALOG, class_index, melodies, registered_items, saved_stacks, single_profile, word};
use crate::coach::Row;
use serde_json::{Value, json};
use std::path::Path;

pub struct Checkpoint {
    hero: String,
    chapter: u32,
    level: u32,
    shards: f32,
    items: Value,
    damage: Option<Value>,
    play_ms: Option<u64>,
    registered_melody: bool,
    // Combat run and the opening level repeated by the collector.
    corrected_run: std::cell::Cell<Option<(u64, u64)>>,
}

// Object indices vary across saves. Ambiguous records can belong to other players.
fn record<'a>(buf: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let class = class_index(buf, name)?;
    let mut matches = buf
        .windows(8)
        .enumerate()
        .filter(|(_, s)| word(s) == Some(0xaabb1111) && word(&s[4..]) == Some(class));
    let (offset, _) = matches.next()?;
    matches.next().is_none().then_some(&buf[offset + 8..])
}

fn definition(data: &[u8]) -> Option<(&str, &[u8])> {
    let data = data.strip_prefix(b"\x0b\0\0\0Definitions")?;
    let n = word(data)? as usize;
    Some((
        std::str::from_utf8(data.get(4..4 + n)?).ok()?,
        &data[4 + n..],
    ))
}

fn hero_key(name: &str) -> String {
    let key = name
        .trim_start_matches("The ")
        .replace([' ', '_', '-'], "")
        .to_ascii_lowercase();
    match key.as_str() {
        "red" => "scarlet".into(),
        "piper" => "piedpiper".into(),
        "wukong" => "sunwukong".into(),
        _ => key,
    }
}

// Score fields follow the result page order, starting with Dash and Trait.
fn saved_damage(score: &[u8]) -> Option<Value> {
    if word(score.get(24..)?)? != 10 {
        return None;
    }
    let mut amounts = [0.; 9];
    for (n, bytes) in amounts
        .iter_mut()
        .zip(score.get(28..64)?.as_chunks::<4>().0)
    {
        *n = f64::from(f32::from_le_bytes(*bytes));
        if !n.is_finite() || *n < 0. {
            return None;
        }
    }
    let [
        total,
        dash,
        trait_damage,
        attack,
        power,
        special,
        defense,
        ultimate,
        other,
    ] = amounts;
    if total < 1. || (amounts[1..].iter().sum::<f64>() - total).abs() > total * 0.0001 {
        return None;
    }
    Some(
        json!({"total":total,"attack":attack,"power":power,"special":special,
        "defense":defense,"ultimate":ultimate,"other":other,"dash":dash,"trait":trait_damage}),
    )
}

// The current-run hero definition is followed by two words, cumulative seconds and a string.
fn saved_play_ms(fields: &[u8]) -> Option<u64> {
    let seconds = f32::from_le_bytes(fields.get(8..12)?.try_into().ok()?);
    if word(fields.get(12..)?)? != 112 || fields.len() < 128 || !(1.0..=86400.).contains(&seconds) {
        return None;
    }
    Some((f64::from(seconds) * 1000.).round() as u64)
}

impl Checkpoint {
    pub fn local(state: &Path) -> Option<Self> {
        Self::read(&single_profile(state)?).ok()
    }

    pub fn read(path: &Path) -> crate::Result<Self> {
        let bytes = std::fs::read(path)?;
        Self::parse(&bytes).ok_or_else(|| "No unambiguous supported checkpoint".into())
    }

    pub(crate) fn empty_run(buf: &[u8]) -> bool {
        let Some(run) = record(buf, "oCDtCurrentRunProfileData") else {
            return false;
        };
        let Some(container) = class_index(buf, "oCEntityPersistentDataContainer") else {
            return false;
        };
        // A cleared run starts with two empty entity containers.
        let empty = [0xaabb1111, container, 0, 0xaabb2222].map(u32::to_le_bytes);
        let Some(rest) = run
            .strip_prefix(empty.as_flattened())
            .and_then(|data| data.strip_prefix(empty.as_flattened()))
        else {
            return false;
        };
        record(buf, "HeroScoreData").is_some_and(|score| rest.ends_with(score))
            && class_index(buf, "oCDtEntityCpntGroupLevelPersistentData").is_none()
            && buf.ends_with(&0xaabb2222u32.to_le_bytes())
    }

    pub(crate) fn parse(buf: &[u8]) -> Option<Self> {
        let run = record(buf, "oCDtCurrentRunProfileData")?;
        let score = record(buf, "HeroScoreData")?;
        // HeroScoreData's first field can stay at 5 across chapter transitions.
        let group = record(buf, "oCDtEntityCpntGroupLevelPersistentData")?;
        let level = word(group.get(17..)?)?;
        // Group levels can exceed 10 before the final chapter.
        if !(1..=u32::from(u8::MAX)).contains(&level)
            || word(group.get(25..)?)? != 0xaabb2222
            || !run.ends_with(score)
            || !buf.ends_with(&0xaabb2222u32.to_le_bytes())
        {
            return None;
        }
        let header = &run[..run.len() - score.len()];
        let path = header
            .windows(15)
            .position(|w| w == b"\x0b\0\0\0Definitions")?;
        let (name, hero_fields) = definition(&header[path..])?;
        let stem = name.strip_prefix("Heroes\\")?.strip_suffix(".herodef.ot")?;
        let hero = hero_key(stem.split("_Update").next()?);
        let (mode, fields) = definition(record(buf, "GameModeDefault")?)?;
        let chapter = word(fields.get(4..)?)?;
        if mode != "GameModes\\All_Chapters.gamemodedefaultdef.ot"
            || !(1..=3).contains(&chapter)
            || word(fields.get(8..)?)? != 0xaabb2222
        {
            return None;
        }
        let controller = record(buf, "oCDtEntityCpntHeroControllerPersistentData")?;
        let shards = f32::from_le_bytes(controller.get(29..33)?.try_into().ok()?);
        if !shards.is_finite() || shards < 0. {
            return None;
        }

        let owned = saved_stacks(score, &CATALOG).ok()?;
        registered_items(buf, &CATALOG, &owned)?;
        let items = owned
            .into_iter()
            .map(|s| (s.item.id.clone(), json!(s.quantity)))
            .collect::<Row>();
        let registered_melody = melodies(buf).is_some_and(|m| !m.is_empty());
        Some(Self {
            hero,
            chapter,
            level,
            shards,
            items: Value::Object(items),
            damage: saved_damage(score),
            play_ms: saved_play_ms(hero_fields),
            registered_melody,
            corrected_run: Default::default(),
        })
    }

    pub(crate) fn summary(&self) -> Row {
        let heroes: std::collections::BTreeMap<String, String> =
            serde_json::from_str(include_str!("../../data/heroes.json")).unwrap();
        let name = heroes
            .values()
            .find(|name| hero_key(name) == self.hero)
            .unwrap_or(&self.hero);
        json!({"hero_name":name,"chapter":self.chapter,"level":self.level,"shards":self.shards,
            "checkpoint_play_ms":self.play_ms, "item_stacks":self.items, "inventory_status":"saved", "saved_damage":self.damage})
        .as_object()
        .unwrap()
        .clone()
    }

    fn matches_shards(&self, value: Option<&Value>) -> bool {
        value
            .and_then(Value::as_f64)
            .is_some_and(|n| n as f32 == self.shards)
    }

    // Older recordings label the whole resumed chapter as partial. Only
    // reconstruct its opening fields when explicitly given a matching save.
    pub fn matches_opening(&self, row: &Row) -> bool {
        !crate::coach::party(row)
            && row.get("grant_totals").and_then(Value::as_str) == Some("")
            && !row.contains_key("item_registrations")
            && row.get("chapter").and_then(Value::as_u64) == Some(self.chapter.into())
            && row.get("level").and_then(Value::as_u64) == Some(self.level.into())
            && self.matches_shards(row.get("shards"))
    }

    #[cfg(any(target_os = "linux", windows, test))]
    pub(crate) fn native_opening(&self, row: &Row) -> bool {
        row.get("bridge_provider").is_some_and(|v| v == "native")
            && row.get("game_session_size") == Some(&1.into())
            && row.get("hero_count") == Some(&1.into())
            && !crate::coach::party(row)
            && row
                .get("hero_name")
                .and_then(Value::as_str)
                .is_some_and(|v| hero_key(v) == self.hero)
            && row.get("chapter").and_then(Value::as_u64) == Some(self.chapter.into())
            && row.get("item_stacks") == Some(&self.items)
            && ((row.get("level").and_then(Value::as_u64) == Some(self.level.into())
                && self.matches_shards(row.get("shards")))
                || self.opening_reward(row))
    }

    // Hourglass XP and shards can land before the first playable frame.
    #[cfg(any(target_os = "linux", windows, test))]
    fn opening_reward(&self, row: &Row) -> bool {
        let n = |k: &str| row.get(k).and_then(Value::as_f64);
        let Some(saved) = self.damage.as_ref().and_then(|d| d.get("total")?.as_f64()) else {
            return false;
        };
        let level = u64::from(self.level);
        n("play_ms") == Some(0.)
            && n("is_in_safe_zone") == Some(1.)
            && !row.contains_key("hero_binding_lost")
            && !row.contains_key("transformed_hero")
            && saved > 0.
            && n("damage") == Some(saved)
            && row
                .get("level")
                .and_then(Value::as_u64)
                .is_some_and(|v| v == level || v == level + 1)
            && n("shards").is_some_and(|s| {
                s >= f64::from(self.shards)
                    && (s == f64::from(self.shards)
                        || n("last_map_hourglass_time_ratio").is_some_and(|r| r > 0. && r <= 1.))
            })
    }

    pub fn mark_resume(&self, row: &mut Row) {
        row.insert("grant_history".into(), "resumed".into());
        row.insert("resume_chapter".into(), self.chapter.into());
        row.insert("resume_level".into(), self.level.into());
        row.insert("resume_shards".into(), self.shards.into());
    }

    // A level-up can precede the first sample in the next chapter.
    fn opening_level_up(&self, row: &Row, level: u64) -> bool {
        let n = |k| row.get(k).and_then(Value::as_u64);
        let Some(saved) = self.damage.as_ref().and_then(|d| d.get("total")?.as_f64()) else {
            return false;
        };
        if n("hero_count") != Some(1)
            || n("game_session_size") != Some(1)
            || n("play_ms") != Some(0)
            || !row.contains_key("hero_name")
            || row.contains_key("hero_binding_lost")
            || row.contains_key("transformed_hero")
            || row
                .get("damage")
                .and_then(Value::as_f64)
                .and_then(|raw| crate::combat::game_total(raw, saved))
                != Some(saved)
        {
            return false;
        }
        // The level-up can leave the event window before a shop opens.
        if let Some(sample @ super::probe::Probe::Sample(_)) = super::probe::read(row) {
            return crate::grants::parse_with_checkpoint(row, Some(&self.items))
                .is_ok_and(|grants| sample.agrees(&grants.stacks));
        }
        crate::telemetry::choices(row).any(|event| {
            event.event == "levelup_run" && event.fields.number("level_up_reach") == Some(level)
        })
    }

    fn reconcile_level(&self, row: &mut Row) {
        let run = row
            .get("combat_run")
            .and_then(Value::as_u64)
            .filter(|&id| id > 0);
        if run != self.corrected_run.get().map(|(id, _)| id) {
            self.corrected_run.set(None);
        }
        let Some(reported) = row.get("resume_level").and_then(Value::as_u64) else {
            return;
        };
        let saved_level = u64::from(self.level);
        let loading = reported == 32 && saved_level < 32;
        if (!loading && reported != saved_level + 1) || !self.matches_identity(row) {
            return;
        }
        let correction = run.map(|id| (id, reported));
        let level = row.get("level").and_then(Value::as_u64);
        let chapter = row.get("chapter").and_then(Value::as_u64);
        let minimum = if loading { saved_level } else { reported };
        if correction.is_some()
            && self.corrected_run.get() == correction
            && chapter.is_some_and(|c| c >= u64::from(self.chapter))
            && level.is_some_and(|l| l >= minimum && l != 32)
        {
            row.insert("resume_level".into(), self.level.into());
            return;
        }
        if chapter != Some(self.chapter.into()) {
            return;
        }
        if !loading {
            if run.is_none() || level != Some(reported) || !self.opening_level_up(row, reported) {
                return;
            }
        } else if level == Some(32) {
            // Hero binding can lag the opening sample. Verify the combat
            // counter against saved damage plus hits in this chapter.
            let Some(saved) = self.damage.as_ref().and_then(|d| d.get("total")?.as_f64()) else {
                return;
            };
            let expected = saved + crate::combat::damage_totals(row).observed;
            if saved <= 0.
                || !row
                    .get("damage")
                    .and_then(Value::as_f64)
                    .and_then(|n| crate::combat::game_total(n, expected))
                    .is_some_and(|total| (total - expected).abs() <= 1.0_f64.max(expected * 0.0001))
            {
                return;
            }
            row.insert("level".into(), self.level.into());
        } else if level != Some(self.level.into()) || !row.contains_key("hero_name") {
            return;
        }
        self.corrected_run.set(correction);
        row.insert("resume_level".into(), self.level.into());
    }

    pub(crate) fn matches_resume(&self, row: &Row) -> bool {
        self.matches_identity(row)
            && row.get("resume_level").and_then(Value::as_u64) == Some(self.level.into())
    }

    fn matches_identity(&self, row: &Row) -> bool {
        !crate::coach::party(row)
            && row.get("grant_history").and_then(Value::as_str) == Some("resumed")
            && row.get("resume_chapter").and_then(Value::as_u64) == Some(self.chapter.into())
            && self.matches_shards(row.get("resume_shards"))
            && row
                .get("hero_name")
                .is_none_or(|v| v.as_str().is_some_and(|name| hero_key(name) == self.hero))
    }

    pub fn attach(&self, row: &mut Row) -> bool {
        if row
            .get("checkpoint_items")
            .is_some_and(|items| items != &self.items)
        {
            return false;
        }
        self.reconcile_level(row);
        let Some(hero) = crate::heroes::identify(row) else {
            return false;
        };
        if hero_key(&hero.name) != self.hero || !self.matches_resume(row) {
            return false;
        }
        row.entry("checkpoint_items")
            .or_insert_with(|| self.items.clone());
        if let Some(damage) = &self.damage {
            row.entry("checkpoint_damage")
                .or_insert_with(|| damage.clone());
        }
        if let Some(ms) = self.play_ms {
            row.entry("checkpoint_play_ms").or_insert_with(|| ms.into());
        }
        // A save can register an unfinished melody. Prefer the live hero display.
        if self.registered_melody && !row.contains_key("completed_melodies") {
            row.insert("melody_seen".into(), true.into());
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::grants;

    #[test]
    fn saved_time_requires_a_recognized_header() {
        let mut b = [0; 128];
        b[8..12].copy_from_slice(&2321.5117_f32.to_le_bytes());
        assert_eq!(saved_play_ms(&b), None);
        b[12..16].copy_from_slice(&112u32.to_le_bytes());
        assert_eq!(saved_play_ms(&b), Some(2321512));
        assert_eq!(saved_play_ms(&b[..127]), None);
        b[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(saved_play_ms(&b), None);
    }

    #[test]
    fn score_damage_requires_consistent_finite_totals() {
        let mut b = vec![0; 24];
        b.extend(10u32.to_le_bytes());
        for v in [100f32, 1., 2., 70., 20., 0., 0., 0., 7.] {
            b.extend(v.to_le_bytes());
        }
        let d = saved_damage(&b).unwrap();
        assert_eq!(d["attack"], 70.);
        assert_eq!(d["dash"], 1.);
        assert_eq!(d["trait"], 2.);
        assert!(saved_damage(&b[..60]).is_none());
        for invalid in [f32::NAN, -2., 90.] {
            b[40..44].copy_from_slice(&invalid.to_le_bytes());
            assert!(saved_damage(&b).is_none());
        }
    }

    pub(crate) fn profile() -> Vec<u8> {
        profile_with_shards(206.)
    }

    fn profile_with_shards(shards: f32) -> Vec<u8> {
        chapter_profile(shards, 1, 5)
    }

    pub(crate) fn chapter_profile(shards: f32, chapter: u32, level: u32) -> Vec<u8> {
        fn number(b: &mut Vec<u8>, n: u32) {
            b.extend(n.to_le_bytes());
        }
        fn string(b: &mut Vec<u8>, text: &str) {
            number(b, text.len() as u32);
            b.extend(text.as_bytes());
        }
        fn begin(b: &mut Vec<u8>, class: u32) {
            number(b, 0xaabb1111);
            number(b, class);
        }
        let classes = [
            "oCDtEntityCpntHeroControllerPersistentData",
            "GameModeDefault",
            "HeroMOPersistentData",
            "oCDtCurrentRunProfileData",
            "HeroScoreData",
            "oCDtEntityCpntGroupLevelPersistentData",
        ];
        let end = 0xaabb2222;
        let jack = 0x2e0c614f7b33c845a829eb2629378773u128.to_be_bytes();
        let mut b = vec![0; 16];
        begin(&mut b, classes.len() as u32);
        for class in classes {
            string(&mut b, class);
            b.extend([0; 16]);
        }
        begin(&mut b, 0);
        b.extend([0; 29]);
        b.extend(shards.to_le_bytes());
        number(&mut b, end);
        begin(&mut b, 1);
        string(&mut b, "Definitions");
        string(&mut b, "GameModes\\All_Chapters.gamemodedefaultdef.ot");
        number(&mut b, 123);
        number(&mut b, chapter);
        number(&mut b, end);
        begin(&mut b, 5);
        b.extend([0; 17]);
        number(&mut b, level);
        number(&mut b, 0);
        number(&mut b, end);
        number(&mut b, 1);
        begin(&mut b, 2);
        b.extend(jack);
        number(&mut b, 0);
        number(&mut b, end);
        begin(&mut b, 3);
        string(&mut b, "Definitions");
        string(&mut b, "Heroes\\Snow_Queen_Update6.herodef.ot");
        begin(&mut b, 4);
        number(&mut b, 5);
        number(&mut b, 1);
        b.extend(jack);
        number(&mut b, 1);
        number(&mut b, 3);
        number(&mut b, end);
        number(&mut b, end);
        b
    }

    #[test]
    fn fractional_shards_survive_backup_and_resume() {
        let cp = Checkpoint::parse(&profile_with_shards(58.5)).unwrap();
        let mut row = cp.summary();
        assert_eq!(row["shards"], 58.5);
        row.insert("grant_totals".into(), "".into());
        assert!(cp.matches_opening(&row));
        let mut live = resumed();
        live.insert("resume_shards".into(), 58.into());
        assert!(!cp.attach(&mut live));
        cp.mark_resume(&mut live);
        assert!(cp.attach(&mut live));
        for invalid in [-1., f32::INFINITY, f32::NAN] {
            assert!(Checkpoint::parse(&profile_with_shards(invalid)).is_none());
        }
    }

    fn resumed() -> Row {
        json!({"hero_name":"The Snow Queen","grant_history":"resumed","grant_observer":true,
            "resume_level":5,"resume_chapter":1,"resume_shards":206,"grant_totals":"",
            "level":6,"chapter":1,"shards":103})
        .as_object()
        .unwrap()
        .clone()
    }

    fn level_up_at_resume() -> (Checkpoint, Row) {
        let mut cp = Checkpoint::parse(&chapter_profile(286., 2, 8)).unwrap();
        cp.hero = "kintaro".into();
        cp.items = json!({"Damage_Attack":4,"Reroll_To_Dream_Shards":5});
        cp.damage = Some(json!({"total":123311.0703125}));
        let opening = json!({"hero_name":"Kintaro","hero_count":1,"game_session_size":1,
            "combat_run":3,"chapter":2,"level":9,"play_ms":0,"shards":286,"damage":1206966153,
            "resume_chapter":2,"resume_level":9,"resume_shards":286,
            "grant_history":"resumed","grant_observer":true,"grant_totals":"",
            "choice_1_event":"levelup_run","choice_1_level_up_reach":9,"choice_1_serial":483})
        .as_object()
        .unwrap()
        .clone();
        (cp, opening)
    }

    #[test]
    fn opening_level_up_requires_matching_solo_evidence() {
        let (cp, opening) = level_up_at_resume();
        for (key, value) in [
            ("damage", json!(1206966154)),
            ("resume_shards", json!(285)),
            ("hero_name", json!("Scarlet")),
            ("game_session_size", json!(2)),
            ("combat_run", json!(0)),
            ("play_ms", json!(5000)),
            ("choice_1_level_up_reach", json!(8)),
            ("resume_level", json!(10)),
        ] {
            let mut other = opening.clone();
            other.insert(key.into(), value);
            assert!(!cp.attach(&mut other), "{key}");
            assert!(!other.contains_key("checkpoint_items"));
        }
    }

    #[test]
    fn late_shop_sample_requires_exact_stacks_when_level_up_has_scrolled_out() {
        let (cp, mut row) = level_up_at_resume();
        row.retain(|key, _| !key.starts_with("choice_"));
        row.insert("grant_totals".into(), "Damage_Special=1".into());
        row.insert("inventory_probe_status".into(), "sampled".into());
        row.insert(
            "inventory_probe".into(),
            "Damage_Attack=4|Reroll_To_Dream_Shards=5".into(),
        );
        assert!(!cp.attach(&mut row));
        row.insert(
            "inventory_probe".into(),
            "Damage_Attack=4|Reroll_To_Dream_Shards=5|Damage_Special=1".into(),
        );
        assert!(cp.attach(&mut row));
        assert_eq!(row["level"], 9);
    }

    #[test]
    fn opening_level_up_keeps_the_live_level_and_restores_sandman_advice() {
        let (cp, mut opening) = level_up_at_resume();
        let mut shop = opening.clone();
        assert!(cp.attach(&mut opening));
        assert!(cp.matches_resume(&opening));
        assert_eq!(opening["level"], 9);
        assert_eq!(opening["resume_level"], 8);

        shop.retain(|key, _| !key.starts_with("choice_"));
        shop.extend(json!({"shop":1,"selection_screen":"SandmanMenu","selection_kind":"shop",
            "shop_slots_status":"sampled","shop_slots_matched":6,"hp":610,"max_hp":610,
            "talent_count":2,"talent_tiers":"DashAttack=1 | TraitHeal=1",
            "shards":518,"grant_totals":"Damage_Special=1|Reduce_All_DS_Price=1","item_registrations":2,
            "dream_shard_costs_modifier":1,"reduce_all_dream_shard_prices":0.9,
            "reduce_sandman_dream_shard_prices":1,
            "shop_slots":concat!("Power_Up_Sandman_Minor_Strength=0|Power_Up_Sandman_Minor_Shield=0|",
                "Power_Up_Sandman_Medium_Upgrade_2_Talent=0|Power_Up_Sandman_Medium_Duplicate_Rare_Object=0|",
                "Kill_Low_Life_Enemies=0|Power_Up_Sandman_Major_Upgrade_Talent_To_Legendary=0")})
            .as_object().unwrap().clone());
        let mut later = shop.clone();
        assert!(cp.attach(&mut shop));
        grants::annotate(&mut shop);
        assert_eq!(
            shop["item_stacks"],
            json!({"Damage_Attack":4,"Reroll_To_Dream_Shards":5,"Damage_Special":1,"Reduce_All_DS_Price":1})
        );
        let pick = crate::items::sandman(&shop).unwrap();
        assert_eq!(pick.title, "Sandman · Sand of Knowledge");
        assert!(pick.detail.starts_with("~180 shards · 338 left"));

        later.insert("level".into(), 10.into());
        later.insert("play_ms".into(), 30000.into());
        assert!(cp.attach(&mut later));
        assert_eq!(later["level"], 10);
        later.insert("combat_run".into(), 4.into());
        later.insert("resume_level".into(), 9.into());
        later.remove("checkpoint_items");
        assert!(!cp.attach(&mut later));
    }

    #[test]
    fn epilogue_corrects_only_matching_resume_samples() {
        assert!(Checkpoint::parse(&chapter_profile(166., 4, 12)).is_none());
        let mut cp = Checkpoint::parse(&chapter_profile(166., 3, 12)).unwrap();
        cp.damage = Some(json!({"total":485725.125}));
        let mut opening = json!({"level":32,"chapter":3,"resume_level":32,"resume_chapter":3,
            "grant_history":"resumed","resume_shards":166,"damage":1223502756})
        .as_object()
        .unwrap()
        .clone();
        for (key, value) in [
            ("damage", json!(486000)),
            ("reported_players", json!(2)),
            ("hero_name", json!("Aladdin")),
            ("resume_shards", json!(165)),
            ("chapter", json!(2)),
        ] {
            let mut other = opening.clone();
            other.insert(key.into(), value);
            assert!(!cp.attach(&mut other));
            assert_eq!(other["level"], 32);
            assert_eq!(other["resume_level"], 32);
        }
        let mut later = opening.clone();
        assert!(!cp.attach(&mut opening));
        assert!(cp.matches_resume(&opening));
        assert_eq!(opening["level"], 12);
        later.insert("hero_name".into(), json!("The Snow Queen"));
        later.insert("level".into(), json!(12));
        assert!(cp.attach(&mut later));
        assert_eq!(later["resume_level"], 12);
        assert_eq!(later["checkpoint_damage"]["total"], 485725.125);
    }

    #[test]
    fn level_correction_follows_only_the_confirmed_resume() {
        let mut cp = Checkpoint::parse(&profile()).unwrap();
        cp.damage = Some(json!({"total":37550.171875}));
        let mut row = resumed();
        row.remove("hero_name");
        row.extend(
            json!({"level":32,"resume_level":32,"combat_run":2,"damage":1192406572})
                .as_object()
                .unwrap()
                .clone(),
        );
        cp.attach(&mut row);
        assert_eq!(row["level"], 5);
        assert!(cp.matches_resume(&row));
        for (ch, run, ok) in [(1, 2, true), (2, 2, true), (2, 3, false)] {
            let mut later = resumed();
            later.extend(
                json!({"chapter":ch,"combat_run":run,"resume_level":32})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            assert_eq!(cp.attach(&mut later), ok);
            assert_eq!(later.contains_key("checkpoint_damage"), ok);
        }
    }

    #[test]
    fn party_cannot_inherit_a_matching_solo_checkpoint() {
        let checkpoint = Checkpoint::parse(&profile()).unwrap();
        let mut row = resumed();
        row.insert("reported_players".into(), 2.into());
        assert!(!checkpoint.attach(&mut row));
        assert!(!row.contains_key("checkpoint_items"));
    }

    #[test]
    fn use_group_level_even_when_score_header_is_unchanged() {
        let mut b = profile();
        let offset = b.len()
            - record(&b, "oCDtEntityCpntGroupLevelPersistentData")
                .unwrap()
                .len()
            + 17;
        for level in [8u32, 11, 14] {
            b[offset..offset + 4].copy_from_slice(&level.to_le_bytes());
            let checkpoint = Checkpoint::parse(&b).unwrap();
            let mut row = resumed();
            assert!(!checkpoint.attach(&mut row));
            row.insert("resume_level".into(), json!(level));
            assert!(checkpoint.attach(&mut row));
        }
        for level in [0u32, 256, u32::MAX] {
            b[offset..offset + 4].copy_from_slice(&level.to_le_bytes());
            assert!(Checkpoint::parse(&b).is_none());
        }
    }

    #[test]
    fn saved_copies_and_live_grants_have_separate_counts() {
        let checkpoint = Checkpoint::parse(&profile()).unwrap();
        let mut row = resumed();
        assert!(checkpoint.attach(&mut row));
        grants::annotate(&mut row);
        assert_eq!(row["item_stacks"], json!({"Damage_Special":3}));
        row.insert(
            "grant_totals".into(),
            json!("Damage_Special=1|Power_Up_Sandman_Minor_Reroll=1|Damage_Attack=2"),
        );
        row.insert("item_registrations".into(), json!(4));
        for _ in 0..2 {
            grants::annotate(&mut row);
            assert_eq!(
                row["item_stacks"],
                json!({"Damage_Special":4,"Damage_Attack":2})
            );
        }
        row.insert("item_registrations".into(), json!(5));
        grants::annotate(&mut row);
        assert_eq!(row["inventory_status"], "registration_mismatch");
        assert!(!row.contains_key("active_items"));
    }

    #[test]
    fn reject_other_runs_and_uncertain_grants() {
        let checkpoint = Checkpoint::parse(&profile()).unwrap();
        for (key, value) in [
            ("hero_name", json!("Scarlet")),
            ("resume_level", json!(6)),
            ("resume_chapter", json!(2)),
            ("resume_shards", json!(0)),
            ("grant_history", json!("first_chapter")),
            ("grant_history", json!("removal")),
            ("grant_history", json!("unresolved")),
            ("grant_history", json!("partial")),
        ] {
            let mut row = resumed();
            row.insert(key.into(), value);
            assert!(!checkpoint.attach(&mut row), "{key}");
            assert!(!row.contains_key("checkpoint_items"));
        }
    }

    #[test]
    fn legacy_advice_needs_a_matching_opening_before_the_first_grant() {
        let checkpoint = Checkpoint::parse(&profile()).unwrap();
        let event = |data: Value| json!({"elapsed_ms":100,"version":1,"snapshot":{"status":"fresh","data":data}});
        let opening = event(json!({"grant_history":"partial","grant_observer":true,
            "chapter":1,"level":5,"shards":206,"grant_totals":""}));
        let offer = event(json!({"grant_history":"partial","grant_observer":true,
            "chapter":1,"level":6,"shards":100,"hero_name":"The Snow Queen",
            "grant_totals":"Damage_Attack=1","item_registrations":1,
            "selection_screen":"SelectionMenu","item_menu":1,"selection_serial":1,
            "selection_kind":"item_or_reward","stock_sources":"owner_resource|owner_resource",
            "stock_probe":"Damage_Special|Damage_Attack"}));
        let input = format!("{opening}\n{offer}");
        let mut output = vec![];
        crate::choices::run(input.as_bytes(), &mut output, true, Some(&checkpoint)).unwrap();
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("Set 4/4 · +40% Special crit chance")
        );
        assert!(
            crate::choices::run(
                offer.to_string().as_bytes(),
                std::io::sink(),
                true,
                Some(&checkpoint)
            )
            .is_err()
        );
    }

    #[test]
    fn reject_invalid_save_and_mismatched_registered_types() {
        let mut b = profile();
        assert!(Checkpoint::parse(&b[..b.len() - 1]).is_none());
        let index = b
            .windows(16)
            .position(|v| v == 0x2e0c614f7b33c845a829eb2629378773u128.to_be_bytes())
            .unwrap();
        b[index..index + 16].copy_from_slice(&0xc8de1682dbc70349b45df89f77073dd5u128.to_be_bytes());
        assert!(Checkpoint::parse(&b).is_none());
    }
}

#[test]
fn native_resume_requires_a_matching_local_build() {
    let cp = Checkpoint::parse(&tests::chapter_profile(500., 1, 5)).unwrap();
    let mut row = cp.summary();
    row.insert("bridge_provider".into(), "native".into());
    row.insert("game_session_size".into(), 1.into());
    row.insert("hero_count".into(), 1.into());
    assert!(cp.native_opening(&row));
    for (key, value) in [
        ("hero_name", json!("Scarlet")),
        ("chapter", json!(0)),
        ("shards", json!(499)),
        ("level", json!(4)),
        ("game_session_size", json!(2)),
        ("hero_count", json!(2)),
        ("item_stacks", json!({})),
    ] {
        let mut other = row.clone();
        other.insert(key.into(), value);
        assert!(!cp.native_opening(&other), "{key}");
    }
}

#[test]
fn native_opening_accepts_early_rewards_only_with_saved_damage_and_inventory() {
    let mut cp = Checkpoint::parse(&tests::chapter_profile(133., 2, 8)).unwrap();
    cp.damage = Some(json!({"total":126339.734375}));
    let mut row = cp.summary();
    row.extend(json!({"bridge_provider":"native","game_session_size":1,"hero_count":1,"play_ms":0,"is_in_safe_zone":1,"damage":126339.734375,"level":9,"shards":279,"last_map_hourglass_time_ratio":0.147}).as_object().unwrap().clone());
    assert!(cp.native_opening(&row));
    for (key, value) in [
        ("damage", json!(126340)),
        ("play_ms", json!(1)),
        ("is_in_safe_zone", json!(0)),
        ("shards", json!(132)),
        ("level", json!(10)),
        ("hero_count", json!(2)),
        ("item_stacks", json!({})),
        ("last_map_hourglass_time_ratio", json!(0)),
    ] {
        let mut mismatch = row.clone();
        mismatch.insert(key.into(), value);
        assert!(!cp.native_opening(&mismatch), "{key}");
    }
    cp.mark_resume(&mut row);
    assert!(cp.matches_resume(&row));
    assert_eq!(row["resume_level"], 8);
    assert_eq!(row["resume_shards"], 133.);
    assert_eq!(row["level"], 9);
    assert_eq!(row["shards"], 279);
}
