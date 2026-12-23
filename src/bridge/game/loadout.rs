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

// This vector has one entry per distinct object. It cannot prove stack counts.
pub(super) fn objects(game: &impl Image, hero: u64) -> Option<String> {
    let base = hero + 0xdb0;
    let header = game.bytes::<16>(base)?;
    let count = game.word(base + 8)?;
    let cap = game.word(base + 12)?;
    if count > 104 || cap < count || cap > 256 {
        return None;
    }
    if count == 0 {
        return Some(String::new());
    }
    let list = game.ptr(base)?;
    let mut items = Vec::new();
    for i in 0..count {
        let item = game.ptr(list + 8 * u64::from(i))?;
        let entity = game.ptr(item + 8)?;
        if !game.typed(item, OBJECT) || !game.typed(entity, ENTITY) {
            return None;
        }
        let id = resource(game, entity)?;
        let id = crate::inventory::CATALOG
            .values()
            .find(|it| it.id.eq_ignore_ascii_case(&id))?
            .id
            .as_str();
        if items.iter().any(|&(_, previous)| previous == id) {
            return None;
        }
        items.push((item, id));
    }
    if header != game.bytes::<16>(base)?
        || items
            .iter()
            .enumerate()
            .any(|(i, (item, _))| game.ptr(list + 8 * i as u64) != Some(*item))
    {
        return None;
    }
    Some(
        items
            .into_iter()
            .map(|(_, id)| id)
            .collect::<Vec<_>>()
            .join("|"),
    )
}
