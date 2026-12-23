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

const OBJECT: u64 = 0xf0c638;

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
    let mut ids = Vec::new();
    let mut stacks = std::collections::BTreeMap::new();
    let mut observed = Vec::new();
    for i in 0..count {
        let addr = list + 8 * u64::from(i);
        let item = game.ptr(addr)?;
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
        observed.push((addr, item, entity, n));
    }
    if observed.into_iter().any(|(addr, item, entity, n)| {
        game.ptr(addr) != Some(item)
            || game.ptr(item + 8) != Some(entity)
            || copies(game, item) != Some(n)
    }) || header != game.bytes::<16>(base)?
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
