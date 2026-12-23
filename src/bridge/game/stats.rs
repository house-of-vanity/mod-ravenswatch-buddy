//! Resolve only the fixed gameplay stat keys, with local overrides first.
//! Unlike the scene table, hero slots contain inline key/pointer pairs.
use super::{Image, valid};
use crate::coach::Row;
use std::collections::BTreeMap;

const KEYS: &[(u32, &str)] = &[
    (0x188671a6, "vitality"),
    (0x15a486c4, "attack_power"),
    (0x15c7d482, "crit_chance"),
    (0x15c82d13, "crit_damage"),
    (0x15b45d80, "cooldown_reduction"),
    (0x1894f1a2, "life_on_hit"),
    (0x1893b9e4, "extra_mo_choice"),
    (0x1a7a3166, "extra_skill_choice"),
    (0x1aa49d8d, "free_reroll"),
    (0x1d60ae52, "reduce_all_dream_shard_prices"),
    (0x173900b2, "reduce_sandman_dream_shard_prices"),
    (0x18852cb7, "shield_increase"),
    (0x15efab05, "increase_damage_taken"),
    (0x15a5cf51, "attack_power_basic"),
    (0x183a609a, "attack_power_dash"),
    (0x15c7d484, "crit_chance_basic"),
    (0x183a60b6, "crit_chance_dash"),
    (0x15b45d82, "cooldown_reduction_basic"),
    (0x183a5fc9, "cooldown_reduction_dash"),
    (0x15b45d84, "power_cooldown_multiplier"),
    (0x15b45d86, "special_cooldown_multiplier"),
    (0x15b45d88, "cooldown_reduction_defensive"),
    (0x15b45d8a, "cooldown_reduction_trait"),
    (0x15b45d8c, "cooldown_reduction_ultimate"),
    (0x15a5cf40, "attack_power_primary"),
    (0x15a5cf42, "attack_power_secondary"),
    (0x15a5cf44, "attack_power_defensive"),
    (0x15a5cf46, "attack_power_trait"),
    (0x15a5cf48, "attack_power_ultimate"),
    (0x15c7d486, "crit_chance_primary"),
    (0x15c7d488, "crit_chance_secondary"),
    (0x15c7d48a, "crit_chance_defensive"),
    (0x15c7d48c, "crit_chance_trait"),
    (0x15c7d48e, "crit_chance_ultimate"),
    (0x18a8b357, "life_on_hit_basic"),
    (0x18a8b363, "life_on_hit_dash"),
    (0x18a8b35e, "life_on_hit_defensive"),
    (0x18a8b35a, "life_on_hit_primary"),
    (0x18a8b35c, "life_on_hit_secondary"),
    (0x18a8b35f, "life_on_hit_trait"),
    (0x18a8b361, "life_on_hit_ultimate"),
];

fn inline(g: &impl Image, p: u64) -> Option<f32> {
    let bytes = g.bytes::<17>(p + 8)?;
    if u64::from_le_bytes(bytes[..8].try_into().ok()?) != 4 || bytes[16] != 0 {
        return None;
    }
    let n = f32::from_le_bytes(bytes[8..12].try_into().ok()?);
    (-10000.0..=10000.).contains(&n).then_some(n)
}

pub(super) fn observe(g: &impl Image, hero: u64, row: &mut Row) -> Option<()> {
    let cc = g.ptr(hero + 0x2f8)?;
    let store = g.ptr(cc + 0x4c8)?;
    let dict = g.ptr(store + 0x80)?;
    let flags = g.ptr(dict + 0x30)?;
    let data = g.ptr(dict + 0x38)?;
    let mask = u64::from_le_bytes(g.bytes(dict + 0x48)?);
    if !(15..=4095).contains(&mask) || !(mask + 1).is_power_of_two() {
        return None;
    }
    let count = g.word(store + 0xc8)?;
    if count > 512 {
        return None;
    }
    let mut entries = BTreeMap::new();
    if count > 0 {
        let base = g.ptr(store + 0xc0)?;
        for i in 0..count {
            let p = base + u64::from(i) * 56;
            entries.entry(g.word(p)?).or_insert(p + 8);
        }
    }
    let mut used = vec![0; mask as usize];
    let mut slots = vec![0; used.len() * 16];
    if !g.copy(flags, &mut used) || !g.copy(data, &mut slots) {
        return None;
    }
    for (slot, flag) in slots.as_chunks::<16>().0.iter().zip(used) {
        if flag >= 128 {
            continue;
        }
        let key = u32::from_le_bytes(slot[..4].try_into().ok()?);
        let v = u64::from_le_bytes(slot[8..].try_into().ok()?);
        if valid(v) {
            entries.entry(key).or_insert(v + 0x48);
        }
    }
    let vit = inline(g, *entries.get(&0x188671a6)?)?;
    if !(-1.0..=1000.).contains(&vit)
        || g.ptr(cc + 0x4c8) != Some(store)
        || g.word(store + 0xc8) != Some(count)
        || g.ptr(dict + 0x38) != Some(data)
    {
        return None;
    }
    for &(key, name) in KEYS {
        if let Some(&addr) = entries.get(&key)
            && let Some(n) = inline(g, addr)
        {
            row.entry(name).or_insert(n.into());
        }
    }
    Some(())
}
