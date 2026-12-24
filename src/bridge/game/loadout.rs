use super::{ENTITY, Image, resource};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Talents {
    held_talents: String,
    talent_tiers: String,
    talent_count: usize,
}

pub(super) fn talents(game: &impl Image, hero: u64, entity: u64) -> Option<Talents> {
    let base = hero + 0x1020;
    let slots = game.bytes::<320>(base)?;
    let mut names = vec![];
    let mut tiers = vec![];
    for slot in slots.as_chunks::<32>().0 {
        let c = u64::from_le_bytes(slot[..8].try_into().ok()?);
        if c == 0 {
            continue;
        }
        if !super::valid(c) || game.ptr(c + 8) != Some(entity) || game.ptr(c + 0x78) != Some(hero) {
            return None;
        }
        let tier = game.word(game.ptr(c + 0x68)?)?;
        let name = game.label(game.ptr(c + 0x10)? + 0xe8)?;
        if tier > 4
            || !name.starts_with("Skill Controller ")
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b" _-".contains(&c))
            || names.contains(&name)
        {
            return None;
        }
        tiers.push(format!("{name}={tier}"));
        names.push(name);
    }
    (game.bytes::<320>(base)? == slots).then(|| Talents {
        held_talents: names.join("|"),
        talent_tiers: tiers.join("|"),
        talent_count: names.len(),
    })
}

pub(super) const OBJECT: u64 = 0xf0c638;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Objects {
    active_items: String,
    item_stacks: std::collections::BTreeMap<&'static str, u32>,
    inventory_status: &'static str,
}

fn copies(g: &impl Image, object: u64) -> Option<u32> {
    g.word(g.ptr(object + 0x2a8)? + 0x50)
        .filter(|n| (1..=255).contains(n))
}

// One controller per distinct item. Grandiose Shaping increases the copy
// count on the existing controller without appending a second entry.
pub(super) fn objects(game: &impl Image, hero: u64) -> Option<Objects> {
    let base = hero + 0xdb0;
    let header = game.bytes::<16>(base)?;
    let count = u32::from_le_bytes(header[8..12].try_into().ok()?);
    let cap = u32::from_le_bytes(header[12..].try_into().ok()?);
    if count > 104 || cap < count || cap > 256 {
        return None;
    }
    let list = u64::from_le_bytes(header[..8].try_into().ok()?);
    if count > 0 && !super::valid(list) {
        return None;
    }
    let mut slots = [0u8; 104 * 8];
    let slots = &mut slots[..count as usize * 8];
    if count > 0 && !game.copy(list, slots) {
        return None;
    }
    let mut ids = Vec::with_capacity(count as usize);
    let mut stacks = std::collections::BTreeMap::new();
    let mut observed = Vec::with_capacity(count as usize);
    for slot in slots.as_chunks::<8>().0 {
        let item = u64::from_le_bytes(*slot);
        if !super::valid(item) {
            return None;
        }
        let entity = game.ptr(item + 8)?;
        if !game.typed(item, OBJECT) || !game.typed(entity, ENTITY) {
            return None;
        }
        let id = resource(game, entity)?;
        let entry = crate::items::catalog_item(&id).or_else(|| {
            crate::inventory::CATALOG
                .values()
                .find(|it| it.id.eq_ignore_ascii_case(&id))
        })?;
        let n = copies(game, item)?;
        if entry.rarity == "Powerups"
            || (n > 1 && matches!(entry.rarity.as_str(), "Cursed" | "Legendary"))
            || stacks.insert(entry.id.as_str(), n).is_some()
        {
            return None;
        }
        ids.push(entry.id.as_str());
        observed.push((item, entity, n));
    }
    if observed.iter().any(|&(item, entity, n)| {
        game.ptr(item + 8) != Some(entity) || copies(game, item) != Some(n)
    }) || (count > 0 && !game.copy(list, slots))
        || slots
            .as_chunks::<8>()
            .0
            .iter()
            .zip(observed)
            .any(|(slot, (item, _, _))| u64::from_le_bytes(*slot) != item)
        || header != game.bytes::<16>(base)?
    {
        return None;
    }
    Some(Objects {
        active_items: ids.join("|"),
        item_stacks: stacks,
        inventory_status: "reconciled",
    })
}

// A roster can establish the fixed starting pool, never randomized card order.
pub(super) fn roster(g: &impl Image, hero: u64) -> Option<String> {
    let entity = super::owner(g, hero)?;
    let mut ids = Vec::new();
    for i in 0..5 {
        let base = hero + 0xfc8 + i * 16;
        let count = g.word(base + 8)?;
        if count == 0 {
            continue;
        }
        if count > 64 {
            return None;
        }
        let list = g.ptr(base)?;
        for j in 0..count {
            let c = g.ptr(list + u64::from(j) * 8)?;
            if g.ptr(c + 8) != Some(entity) || g.ptr(c + 0x78) != Some(hero) {
                return None;
            }
            let name = g.label(g.ptr(c + 0x10)? + 0xe8)?;
            if name.starts_with("Skill Controller ")
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b" _-".contains(&c))
            {
                ids.push(name)
            }
        }
        if g.word(base + 8) != Some(count) || g.ptr(base) != Some(list) {
            return None;
        }
    }
    (!ids.is_empty()).then(|| ids.join("|"))
}

// The effect list also holds progress objects, including duplicates after resume.
// Only accept completed effects linked from this hero's displayed miniatures.
pub(super) fn melodies(g: &impl Image, hero: u64) -> Option<String> {
    let base = hero + 0x13c0;
    let header = g.bytes::<32>(base)?;
    let count = g.word(base + 8)?;
    let effects = g.word(base + 24)?;
    if count > 3
        || (count > 0 && effects == 0)
        || effects > 16
        || !(count..=16).contains(&g.word(base + 12)?)
        || !(effects..=32).contains(&g.word(base + 28)?)
    {
        return None;
    }
    if count == 0 {
        return (effects == 0).then(String::new);
    }
    let display = g.ptr(base)?;
    let list = g.ptr(base + 16)?;
    // A slot under construction must not mask other completed melodies.
    let confirmed = |slot: u64| {
        let icon = g.ptr(slot)?;
        let effect = g.ptr(icon + 0x68)?;
        let entity = g.ptr(effect + 8)?;
        if !g.typed(icon, 0xf2ff68)
            || !g.typed(effect, 0xed8f10)
            || !g.typed(entity, ENTITY)
            || g.ptr(effect + 0x70) != Some(hero)
            || g.word(effect + 0x68) != Some(2)
            || !(0..u64::from(effects)).any(|j| g.ptr(list + 8 * j) == Some(effect))
        {
            return None;
        }
        let name = resource(g, entity)?;
        let id = crate::melodies::RESOURCES.iter().find(|r| r.1 == name)?.2;
        if g.ptr(slot) != Some(icon)
            || g.ptr(icon + 0x68) != Some(effect)
            || g.ptr(effect + 8) != Some(entity)
            || g.ptr(effect + 0x70) != Some(hero)
            || g.word(effect + 0x68) != Some(2)
        {
            return None;
        }
        Some(id)
    };
    let mut ids = Vec::new();
    for i in 0..u64::from(count) {
        if let Some(id) = confirmed(display + 8 * i)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    (!ids.is_empty() && g.bytes::<32>(base)? == header).then(|| ids.join("|"))
}

// An active effect checks the local note balance against its own threshold.
// Never promote a full counter to a completed effect without the displayed icon.
pub(super) fn progress(g: &impl Image, hero: u64) -> Option<(&'static str, u16, u32)> {
    let base = hero + 0x13d0;
    let header = g.bytes::<16>(base)?;
    let list = g.ptr(base)?;
    let count = g.word(base + 8)?;
    if !(1..=16).contains(&count) || !(count..=32).contains(&g.word(base + 12)?) {
        return None;
    }
    let mut pending = None;
    for i in 0..u64::from(count) {
        let slot = list + 8 * i;
        let effect = g.ptr(slot)?;
        if !g.typed(effect, 0xed8f10)
            || g.ptr(effect + 0x70) != Some(hero)
            || g.word(effect + 0x68) != Some(1)
        {
            continue;
        }
        let entity = g.ptr(effect + 8)?;
        if !g.typed(entity, ENTITY) {
            return None;
        }
        let name = resource(g, entity)?;
        let id = crate::melodies::RESOURCES.iter().find(|r| r.1 == name)?.2;
        let def = g.ptr(effect + 0x168)?;
        let required = g.word(def + 0x320)?;
        if !(1..=16).contains(&required) || pending.is_some() {
            return None;
        }
        pending = Some((slot, effect, def, id, required));
    }
    let (slot, effect, def, id, required) = pending?;
    let purse = g.ptr(hero + 0x1dc0)?;
    let start = purse + 0x48;
    let resources = g.bytes::<16>(start)?;
    let entries = g.ptr(start)?;
    let size = g.word(start + 8)?;
    if !(1..=128).contains(&size) || !(size..=256).contains(&g.word(start + 12)?) {
        return None;
    }
    let mut notes = None;
    for i in 0..u64::from(size) {
        let p = entries + 24 * i + 8;
        if g.word(p)? == 0xc978d974 {
            if notes.is_some() {
                return None;
            }
            notes = Some((p, u16::from_le_bytes(g.bytes(p + 4)?)));
        }
    }
    let (p, current) = notes?;
    (u32::from(current) <= required
        && g.bytes::<16>(base)? == header
        && g.ptr(slot)? == effect
        && g.ptr(effect + 0x70)? == hero
        && g.word(effect + 0x68)? == 1
        && g.ptr(effect + 0x168)? == def
        && g.word(def + 0x320)? == required
        && g.ptr(hero + 0x1dc0)? == purse
        && g.bytes::<16>(start)? == resources
        && g.word(p)? == 0xc978d974
        && u16::from_le_bytes(g.bytes(p + 4)?) == current)
        .then_some((id, current, required))
}
