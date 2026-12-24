//! Typed, read-only view of the current level's scene values.
use super::{Image, valid};
use crate::coach::Row;
use std::collections::BTreeMap;

pub(super) const CLASS: u64 = 0xf79e00;
const SETTINGS: u64 = 0xf128d0;
const TIMERS: &[(u32, &str, f32)] = &[
    (0x1e533557, "current_hourglass_time", 86400.),
    (0x1e5c3007, "current_hourglass_time_ratio", 1.),
    (0x25c606ac, "last_map_hourglass_time_ratio", 1.),
];
const MENU: &[(u32, &str, u32); 4] = &[
    (0x1e408ac5, "paused", 1),
    (0x162b18c8, "skill_menu", 1),
    (0x1b4aab3e, "item_menu", 1),
    (0xd53e08e5, "shop", 1),
];
const FIELDS: &[(u32, &str, u32)] = &[
    (0x181d17fd, "chapter", 3),
    (0xf122efd2, "is_in_boss_fighting", 1),
    (0x18ab57ca, "is_in_safe_zone", 1),
    (0x1cd79255, "is_in_overtime", 1),
    (0x17de260e, "is_boss_awake", 1),
    (0x18700873, "game_difficulty", 3),
    (0x1599ae4c, "hero_count", 4),
    (0x186c0ec3, "game_session_size", 4),
    (0x1a124d8d, "deathdoor_hero_count", 4),
    (0x1633db76, "revives", 99),
    (0x187310ec, "dream_shard_costs_modifier", 2),
    (0x18ab42db, "defeat_sequence", 1),
    (0x18ab42d9, "victory_sequence", 1),
];
const MODIFIERS: &[(u32, &str, f32)] = &[
    (0x2bc7662e, "DashLowCooldown", 1.),
    (0xb7d68cb3, "DreamShardsAtStart", 1.),
    (0x1a77e2e4, "MoreExperience", 0.5),
    (0xcd8ac2af, "MoreStartingHp", 1.),
    (0x1a7945fc, "NoBossTimer", 1.),
    (0x634a1d8f, "OneLegendaryMOAtStart", 1.),
    (0x3eaa8a31, "OneMoreAbilityCharge", 1.),
    (0x0c1d13d8, "OneFreeReroll", 1.),
    (0x1a8b53b4, "DayOnly", 1.),
    (0x1a8b53bc, "NightOnly", 1.),
    (0x1a8a3688, "OneChapter", 1.),
    (0x794deeab, "EnemiesHealAtDeath", 1.),
    (0x187310ec, "HigherPrices", 2.),
    (0x672dce50, "LessChoices", 1.),
    (0x70e7a97a, "NoFountains", 1.),
    (0x2d53c153, "AllEnemiesTainted", 1.),
    (0xa789edfc, "LessHealing", 1.),
    (0xd99e7da9, "LoseHpWhenNotInCombat", 1.),
    (0x1a793d1a, "NoFeathers", 1.),
    (0x99f27eac, "NoMinimap", 1.),
    (0x1a77d42d, "OneLessDayNightCycle", 2.),
    (0x11496661, "StrongerLowLifeEnemies", 1.),
];

#[derive(Default)]
pub(super) struct Scene {
    object: u64,
    slots: u64,
    entries: BTreeMap<u32, (u64, u64)>,
}

fn value(g: &impl Image, entry: u64, key: u32) -> Option<f32> {
    // Read the key, type and inline value together on the frequent menu path.
    let bytes = g.bytes::<0x51>(entry)?;
    let owner = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    if bytes[..4] != key.to_le_bytes() || !valid(owner) || !g.typed(owner, SETTINGS) {
        return None;
    }
    let tag = u64::from_le_bytes(bytes[0x40..0x48].try_into().ok()?);
    let kind = bytes[0x50];
    let data: [u8; 4] = match tag {
        4 => bytes[0x48..0x4c].try_into().ok()?,
        n if valid(n & !1) => match kind {
            0 | 1 => g.bytes(n & !1)?,
            2 => [g.bytes::<1>(n & !1)?[0], 0, 0, 0],
            _ => return None,
        },
        _ => return None,
    };
    match kind {
        0 => Some(f32::from_le_bytes(data)).filter(|n| n.is_finite()),
        1 => Some(i32::from_le_bytes(data) as f32),
        2 if data[0] <= 1 => Some(data[0].into()),
        _ => None,
    }
}

impl Scene {
    pub fn find(g: &impl Image, object: u64) -> Option<Self> {
        if !g.typed(object, CLASS) {
            return None;
        }
        let mask = u64::from_le_bytes(g.bytes(object + 0xb0)?);
        if !(31..=4095).contains(&mask) || !(mask + 1).is_power_of_two() {
            return None;
        }
        let slots = g.ptr(object + 0xa0)?;
        let flags = g.ptr(object + 0x98)?;
        let mut entries = BTreeMap::new();
        for i in 0..mask {
            if g.bytes::<1>(flags + i)?[0] >= 128 {
                continue;
            }
            let Some(entry) = g.ptr(slots + i * 8) else {
                continue;
            };
            let Some(key) = g.word(entry) else { continue };
            if (TIMERS.iter().any(|f| f.0 == key)
                || FIELDS.iter().chain(MENU).any(|f| f.0 == key)
                || MODIFIERS.iter().any(|f| f.0 == key)
                || matches!(
                    key,
                    0x189e4b06 | 0x189512bc | 0x18ab6b3b | 0x181d17fe | 0x181d17ff
                ))
                && entries.insert(key, (slots + i * 8, entry)).is_some()
            {
                return None;
            }
        }
        let scene = Self {
            object,
            slots,
            entries,
        };
        if std::env::var_os("RW_BUDDY_DIAGNOSTICS").is_some() {
            eprintln!(
                "Bridge: scene {}/{} recognized values",
                scene
                    .entries
                    .iter()
                    .filter(|(k, p)| value(g, p.1, **k).is_some())
                    .count(),
                scene.entries.len()
            );
        }
        (scene.entries.contains_key(&0x181d17fd) && scene.entries.contains_key(&0x189e4b06))
            .then_some(scene)
    }
    fn current(&self, g: &impl Image) -> bool {
        g.typed(self.object, CLASS) && g.ptr(self.object + 0xa0) == Some(self.slots)
    }

    fn field(&self, g: &impl Image, key: u32) -> Option<f32> {
        let &(slot, entry) = self.entries.get(&key)?;
        if g.ptr(slot) != Some(entry) {
            return None;
        }
        value(g, entry, key)
    }

    pub fn flags(row: &Row) -> [Option<u64>; 4] {
        MENU.map(|(_, name, _)| row.get(name).and_then(|v| v.as_u64()))
    }

    // Only wake the collector. Full sampling still verifies the scene and owner.
    pub fn menu_changed(&self, g: &impl Image, previous: [Option<u64>; 4]) -> bool {
        self.current(g)
            && MENU.iter().zip(previous).any(|(&(key, _, _), before)| {
                before.is_some_and(
                |n| matches!(self.field(g,key), Some(v) if (v == 0. || v == 1.) && v != n as f32),
            )
            })
    }

    pub fn read(&self, g: &impl Image, row: &mut Row) -> bool {
        if !self.current(g) {
            return false;
        }
        let read = |key| self.field(g, key);
        if read(0x181d17fe) == Some(1.) || read(0x181d17ff) == Some(1.) {
            return false;
        }
        let Some(chapter) = read(0x181d17fd) else {
            return false;
        };
        if chapter.fract() != 0.
            || !(0.0..=3.0).contains(&chapter)
            || row
                .get("chapter")
                .is_some_and(|c| c.as_f64() != Some(chapter as f64))
        {
            return false;
        }
        for &(k, name, limit) in FIELDS.iter().chain(MENU) {
            if let Some(n) = read(k)
                && (0.0..=limit as f32).contains(&n)
                && n.fract() == 0.
            {
                row.insert(name.into(), (n as u32).into());
            }
        }
        for &(key, name, limit) in TIMERS {
            if let Some(n) = read(key)
                && (0.0..=limit).contains(&n)
            {
                row.insert(name.into(), n.into());
            }
        }
        if let Some(t) = read(0x189e4b06)
            && (0.0..=86400.).contains(&t)
        {
            row.insert("play_ms".into(), ((t * 1000.).round() as u64).into());
        }
        let active = MODIFIERS
            .iter()
            .filter_map(|&(key, name, n)| (read(key) == Some(n)).then_some(name))
            .collect::<Vec<_>>();
        if !active.is_empty() {
            row.insert("run_modifiers".into(), active.join("|").into());
        }
        if read(0x189512bc) == Some(1.)
            && !active.contains(&"NoBossTimer")
            && let Some(n) = read(0x18ab6b3b)
            && (0.0..=86400.).contains(&n)
        {
            row.insert("chapter_seconds".into(), n.into());
        }
        true
    }
}
