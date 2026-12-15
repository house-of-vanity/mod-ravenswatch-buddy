use crate::{Result, Snapshot, coach::Row, events};
use std::io::{BufRead, Write};

const KINDS: [&str; 8] = [
    "attack", "power", "special", "defense", "trait", "ultimate", "dash", "other",
];

const WINDOW: u64 = 100;
const MIN_HITS: u64 = 40;
const MIN_DAMAGE: f64 = 1000.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Focus {
    pub ability: &'static str,
    pub percent: u8,
    pub sustained_attacks: bool,
}

impl Focus {
    pub fn reason(self) -> String {
        format!(
            "{} · {}% of recent enemy damage",
            self.ability, self.percent
        )
    }

    pub fn points(self) -> u8 {
        match self.percent {
            60.. => 10,
            50.. => 8,
            _ => 5,
        }
    }
}

fn number(row: &Row, key: &str) -> Option<f64> {
    let n = row.get(key).map_or(Some(0.), |v| v.as_f64())?;
    (n.is_finite() && n >= 0.).then_some(n)
}

// Some SDK builds read the game's float counter as a u32. Only accept that
// interpretation when the independently accumulated hit amounts agree.
fn game_total(raw: f64, observed: f64) -> Option<f64> {
    let matches =
        |n: f64| n.is_finite() && n >= 0. && (n - observed).abs() <= 1.0_f64.max(observed * 0.02);
    if matches(raw) {
        return Some(raw);
    }
    if raw.fract() != 0. || !(1_000_000_000.0..=u32::MAX as f64).contains(&raw) {
        return None;
    }
    let decoded = f64::from(f32::from_bits(raw as u32));
    matches(decoded).then_some(decoded)
}

struct Sample {
    total: f64,
    hits: u64,
    recent: f64,
    recent_hits: u64,
    burst: f64,
}

impl Sample {
    fn read(row: &Row, kind: &str) -> Option<Self> {
        let hits = |prefix: &str| {
            row.get(&format!("{prefix}_hits_{kind}"))
                .map_or(Some(0), |v| v.as_u64())
        };
        let s = Self {
            total: number(row, &format!("enemy_damage_{kind}"))?,
            hits: hits("enemy")?,
            recent: number(row, &format!("recent_damage_{kind}"))?,
            recent_hits: hits("recent")?,
            burst: number(row, &format!("recent_burst_{kind}"))?,
        };
        if s.recent_hits > s.hits
            || s.recent_hits > WINDOW
            || s.recent > s.total + 0.01
            || (s.hits == 0) != (s.total == 0.)
            || (s.recent_hits == 0) != (s.recent == 0.)
            || s.burst > s.recent + 0.01
            || s.burst * s.recent_hits as f64 + 0.01 < s.recent
        {
            return None;
        }
        Some(s)
    }
}

// One matching ability per offer. Shares include unclassified enemy damage.
pub(crate) fn focus(row: &Row) -> Option<Focus> {
    row.get("combat_run")?.as_u64().filter(|id| *id > 0)?;
    let mut samples = Vec::new();
    let (mut total, mut recent, mut observed) = (0., 0., 0.);
    let (mut hits, mut recent_hits) = (0u64, 0u64);
    for kind in KINDS {
        let s = Sample::read(row, kind)?;
        let all = number(row, &format!("dealt_{kind}"))?;
        if all + 0.01 < s.total {
            return None;
        }
        observed += all;
        total += s.total;
        recent += s.recent;
        hits = hits.checked_add(s.hits)?;
        recent_hits += s.recent_hits;
        samples.push((kind, s));
    }
    let unknown = number(row, "unknown_target_damage")?;
    let scenery = number(row, "scenery_damage")?;
    if recent_hits != hits.min(WINDOW)
        || recent_hits < MIN_HITS
        || recent < MIN_DAMAGE
        || !observed.is_finite()
        || unknown > total * 0.25
        || (observed - total - scenery - unknown).abs() > 1.0_f64.max(observed * 0.001)
    {
        return None;
    }
    // Recent damage counts twice as much as whole-run damage.
    let weight = |s: &Sample| (2. * s.recent / recent + s.total / total) / 3.;
    samples.sort_by(|a, b| weight(&b.1).total_cmp(&weight(&a.1)));
    let (kind, leader) = &samples[0];
    if leader.recent_hits < 8
        || leader.burst >= leader.recent * 0.5
        || leader.recent < recent * 0.4
        || samples[1..].iter().any(|(_, s)| s.recent >= leader.recent)
        || weight(leader) - weight(&samples[1].1) < 0.10
    {
        return None;
    }
    let ability = match *kind {
        "attack" => "Attack",
        "power" => "Power",
        "special" => "Special",
        "defense" => "Defense",
        "trait" => "Trait",
        "ultimate" => "Ultimate",
        "dash" => "Dash",
        _ => return None,
    };
    Some(Focus {
        ability,
        sustained_attacks: ability == "Attack"
            && sustained_attacks(row, leader.recent_hits, recent_hits),
        percent: (leader.recent / recent * 100.).round() as u8,
    })
}

// Count seconds with enemy damage, excluding travel and menus. A multi-target
// hit contributes only one second of coverage, regardless of victim count.
fn sustained_attacks(row: &Row, hits: u64, total: u64) -> bool {
    let count = |key| row.get(key).and_then(|v| v.as_u64()).unwrap_or_default();
    let active = count("recent_enemy_seconds");
    let attacking = count("recent_attack_seconds");
    (8..=total).contains(&active)
        && (6..=active).contains(&attacking)
        && attacking <= hits
        && attacking * 3 >= active * 2
        && hits * 2 >= total
}

fn report(run: u64, row: &Row, out: &mut impl Write) -> Result<()> {
    let n = |key: &str| row.get(key).and_then(|v| v.as_f64()).unwrap_or_default();
    let enemy = |kind: &str| n(&format!("enemy_damage_{kind}"));
    let total: f64 = KINDS.iter().map(|kind| enemy(kind)).sum();
    writeln!(out, "Run {run} · {total:.0} confirmed enemy damage")?;
    let observed: f64 = KINDS.iter().map(|kind| n(&format!("dealt_{kind}"))).sum();
    write!(out, "Recorded {observed:.0}")?;
    if let Some(game) = row.get("damage").and_then(|v| v.as_f64()) {
        if let Some(value) = game_total(game, observed) {
            write!(out, " · Game total {value:.0}")?;
            if game != value {
                write!(out, " (decoded from raw bits)")?;
            }
        } else {
            write!(out, " · Game total unverified (raw {game})")?;
        }
    }
    writeln!(out)?;
    if let Some(f) = focus(row) {
        writeln!(out, "Recent focus · {}", f.reason())?;
    }
    if let (Some(a), Some(t)) = (
        row.get("recent_attack_seconds"),
        row.get("recent_enemy_seconds"),
    ) {
        writeln!(
            out,
            "Attack landed in {a} of {t} recent seconds with enemy hits"
        )?;
    }
    writeln!(out, "Ability       All    Enemy    Share    Enemy hits")?;
    for kind in KINDS {
        let all = n(&format!("dealt_{kind}"));
        if all <= 0. {
            continue;
        }
        let amount = enemy(kind);
        let share = if total > 0. {
            format!("{:.1}%", 100. * amount / total)
        } else {
            "—".into()
        };
        let hits = n(&format!("enemy_hits_{kind}"));
        writeln!(
            out,
            "{kind:<9} {all:>7.0} {amount:>8.0} {share:>8} {hits:>13.0}"
        )?;
    }
    writeln!(
        out,
        "Scenery {:.0} · Unknown target {:.0}",
        n("scenery_damage"),
        n("unknown_target_damage")
    )?;
    Ok(())
}

fn check_counters(run: u64, before: &Row, after: &Row, out: &mut impl Write) -> Result<()> {
    for (key, value) in before {
        if key.starts_with("dealt_")
            || key.starts_with("enemy_damage_")
            || key.starts_with("enemy_hits_")
        {
            let prev = value.as_f64().unwrap_or_default();
            let next = number(after, key).unwrap_or_default();
            if next < prev {
                writeln!(
                    out,
                    "Run {run} · Counter decreased · {key} {prev:.0} → {next:.0}"
                )?;
            }
        }
    }
    let chapter = |r: &Row| r.get("chapter")?.as_u64()?.checked_add(1);
    if let (Some(a), Some(b)) = (chapter(before), chapter(after))
        && a != b
    {
        let damage = |r: &Row| {
            r.iter()
                .filter(|(k, _)| k.starts_with("enemy_damage_"))
                .filter_map(|(_, n)| n.as_f64())
                .sum::<f64>()
        };
        writeln!(
            out,
            "Run {run} · Chapter {a} → {b} · Enemy damage {:.0} → {:.0}",
            damage(before),
            damage(after)
        )?;
    }
    Ok(())
}

pub fn run(input: impl BufRead, mut out: impl Write) -> Result<()> {
    // Snapshots are cumulative across chapters, including repeated menu frames.
    let mut last = None;
    for event in events(input) {
        let Snapshot::Fresh(row) = event?.snapshot else {
            continue;
        };
        let Some(run) = row.get("combat_run").and_then(|v| v.as_u64()) else {
            continue;
        };
        if let Some((id, previous)) = &last {
            if *id != run {
                report(*id, previous, &mut out)?;
            } else {
                check_counters(run, previous, &row, &mut out)?;
            }
        }
        last = Some((run, row));
    }
    if let Some((id, row)) = last {
        report(id, &row, &mut out)?;
    } else {
        writeln!(out, "No ability damage telemetry in this recording.")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{coach, items};
    use serde_json::json;

    fn sample(kinds: &[(&str, u64, u64)]) -> Row {
        let mut row = Row::new();
        row.insert("combat_run".into(), json!(1));
        for &(kind, hits, damage) in kinds {
            for field in ["dealt", "enemy_damage", "recent_damage"] {
                row.insert(format!("{field}_{kind}"), json!(damage));
            }
            for field in ["enemy_hits", "recent_hits"] {
                row.insert(format!("{field}_{kind}"), json!(hits));
            }
            row.insert(format!("recent_burst_{kind}"), json!(damage.div_ceil(hits)));
        }
        row
    }

    #[test]
    fn raw_game_total_requires_independent_confirmation() {
        assert_eq!(game_total(2100., 2102.), Some(2100.));
        assert_eq!(game_total(1110704128., 45.), Some(45.));
        assert_eq!(game_total(1110704128., 200.), None);
        assert_eq!(game_total(100., 3000.), None);
    }

    #[test]
    fn sparse_or_ambiguous_evidence_is_neutral() {
        assert!(focus(&Row::new()).is_none());
        for row in [
            sample(&[("power", 39, 2000)]),
            sample(&[("power", 40, 999)]),
            sample(&[("power", 25, 1200), ("special", 25, 1190)]),
            sample(&[("attack", 50, 1200), ("ultimate", 1, 5000)]),
            sample(&[("other", 50, 2000)]),
        ] {
            assert_eq!(focus(&row), None);
        }
        let mut row = sample(&[("power", 40, 1000)]);
        assert_eq!(focus(&row).unwrap().ability, "Power");
        for (key, value) in [
            ("recent_hits_power", json!(43)),
            ("recent_burst_power", json!(750)),
            ("recent_damage_power", json!(-1)),
            ("enemy_damage_power", json!(null)),
            ("dealt_power", json!(400)),
            ("combat_run", json!(0)),
        ] {
            let mut bad = row.clone();
            bad.insert(key.into(), value);
            assert!(focus(&bad).is_none(), "{key}");
        }
        row.insert("dealt_attack".into(), json!(4000));
        row.insert("scenery_damage".into(), json!(4000));
        assert_eq!(focus(&row).unwrap().percent, 100);
        row.remove("scenery_damage");
        row.insert("unknown_target_damage".into(), json!(4000));
        assert!(focus(&row).is_none());
    }

    #[test]
    fn old_leader_cannot_override_newer_damage() {
        let mut row = sample(&[("attack", 45, 4500), ("power", 55, 5500)]);
        row.insert("enemy_damage_attack".into(), json!(94500));
        row.insert("dealt_attack".into(), json!(94500));
        row.insert("enemy_hits_attack".into(), json!(945));
        assert!(focus(&row).is_none());
    }

    #[test]
    fn recent_play_can_overtake_a_cumulative_lead() {
        let mut row = sample(&[("attack", 20, 2000), ("power", 80, 8000)]);
        for key in ["dealt_attack", "enemy_damage_attack"] {
            row.insert(key.into(), json!(32000));
        }
        row.insert("enemy_hits_attack".into(), json!(320));
        assert_eq!(
            focus(&row),
            Some(Focus {
                ability: "Power",
                sustained_attacks: false,
                percent: 80
            })
        );
    }

    #[test]
    fn power_majority_can_outweigh_attack_starter_without_losing_survival_or_set_advice() {
        let mut row = json!({"hero_name":"Juliet","held_talents":"AttackBurst","hero_rank":6})
            .as_object()
            .unwrap()
            .clone();
        let best = |r: &Row, other: &str| {
            let picks = items::rank(r, &[other.into(), "Damage_Power".into()]).unwrap();
            let winner = items::winner(&picks).unwrap();
            (winner.id, winner.reason.clone())
        };
        assert_eq!(best(&row, "Damage_Attack").0, "Damage_Attack");
        row.extend(sample(&[
            ("attack", 21, 2100),
            ("power", 57, 5700),
            ("special", 22, 2200),
        ]));
        let (id, why) = best(&row, "Damage_Attack");
        assert_eq!(id, "Damage_Power");
        assert!(why.contains("57%"));
        row.insert("revives".into(), json!(1));
        assert_eq!(best(&row, "Increase_Shield").0, "Increase_Shield");
        row.remove("revives");
        row.insert("item_stacks".into(), json!({"Damage_Attack":3}));
        assert!(best(&row, "Damage_Attack").1.contains("Set 4/4"));
    }

    #[test]
    fn talent_bonus_applies_to_offered_tags_in_both_scorers() {
        let mut row = json!({"hero_name":"Juliet","hero_rank":6,"skill_menu":1,
            "talent_stage":"level_up","offer_count":2,"offer_1":"PowerDoubleShot",
            "offer_2":"DefenseReload","offer_tier_1":0,"offer_tier_2":0})
        .as_object()
        .unwrap()
        .clone();
        assert!(coach::recommend(&row).is_none());
        row.extend(sample(&[("power", 40, 2100)]));
        let pick = coach::recommend(&row).unwrap();
        assert!(pick.title.contains("Double Tap") && pick.detail.contains("100%"));
        row.insert("hero_rank".into(), json!(1));
        assert!(coach::recommend(&row).is_none());
        row.extend(
            json!({"hero_name":"Pied Piper","hero_rank":9,"held_talents":"AttackMoveSpeed",
            "offer_1":"SecondaryDOT","offer_2":"TraitBigPets"})
            .as_object()
            .unwrap()
            .clone(),
        );
        assert!(coach::recommend(&row).unwrap().pair.is_some());
        row.retain(|key, _| !key.ends_with("_power"));
        row.extend(sample(&[("special", 45, 3000)]));
        let pick = coach::recommend(&row).unwrap();
        assert!(pick.title.contains("Acoustic Pulses") && pick.detail.contains("100%"));
    }

    #[test]
    fn report_checks_chapter_transitions_and_ignores_window_evictions() {
        let before = sample(&[("attack", 40, 1000)]);
        let mut a = before.clone();
        a.insert("chapter".into(), json!(0));
        let mut b = before;
        b.insert("chapter".into(), json!(1));
        b.insert("recent_damage_attack".into(), json!(900));
        let mut out = Vec::new();
        check_counters(1, &a, &b, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap().trim(),
            "Run 1 · Chapter 1 → 2 · Enemy damage 1000 → 1000"
        );
        let mut out = Vec::new();
        b.remove("enemy_hits_attack");
        check_counters(1, &a, &b, &mut out).unwrap();
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains("Counter decreased · enemy_hits_attack")
        );
    }

    #[test]
    fn cumulative_frames_and_props_do_not_inflate_shares() {
        let mut input = String::new();
        for (i, id) in [1, 1, 2].into_iter().enumerate() {
            let frame = serde_json::json!({"version":1,"elapsed_ms":i,"snapshot":{"status":"fresh","data":{
                "combat_run":id,"dealt_power":85,"enemy_damage_power":75,"enemy_hits_power":3,
                "dealt_attack":25,"enemy_damage_attack":25,"scenery_damage":10}}});
            input.push_str(&format!("{frame}\n"));
        }
        let mut output = Vec::new();
        run(input.as_bytes(), &mut output).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.matches("100 confirmed enemy damage").count(), 2);
        assert_eq!(text.matches("75.0%").count(), 2);
    }
}
