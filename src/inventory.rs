mod checkpoint;
pub(crate) mod probe;
pub use checkpoint::Checkpoint;
#[cfg(test)]
pub(crate) use checkpoint::tests::{chapter_profile, profile as test_profile};

use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

#[derive(Deserialize, Serialize)]
pub(crate) struct Item {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) rarity: String,
}
pub(crate) type Catalog = HashMap<String, Item>;
pub(crate) static CATALOG: std::sync::LazyLock<Catalog> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/items.json")).expect("embedded item catalog")
});
static SKILLS: std::sync::LazyLock<HashMap<String, String>> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/save_skills.json")).expect("embedded skill catalog")
});

#[derive(Serialize)]
struct Stack<'a> {
    item: &'a Item,
    quantity: u32,
}

fn word(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

fn lookup<'a>(catalog: &'a Catalog, bytes: &[u8]) -> Option<&'a Item> {
    let id = u128::from_be_bytes(bytes.get(..16)?.try_into().ok()?);
    catalog.get(&format!("{id:032x}"))
}

// Two parallel counted arrays of item IDs and quantities. Reject partial matches.
fn stacks<'a>(buf: &[u8], catalog: &'a Catalog) -> Option<Vec<Stack<'a>>> {
    let n = word(buf)? as usize;
    if !(1..=catalog.len()).contains(&n) {
        return None;
    }
    let counts = buf.get(4 + 16 * n..)?;
    if word(counts)? as usize != n {
        return None;
    }
    let mut result = Vec::new();
    for i in 0..n {
        let item = lookup(catalog, &buf[4 + 16 * i..])?;
        let quantity = word(counts.get(4 + 4 * i..)?)?;
        if item.rarity == "Powerups"
            || quantity == 0
            || result.iter().any(|s: &Stack| s.item.id == item.id)
        {
            return None;
        }
        result.push(Stack { item, quantity });
    }
    Some(result)
}

// The class registry is per save. Class indices change with the objects present.
fn class_index(buf: &[u8], name: &str) -> Option<u32> {
    if word(buf.get(16..)?)? != 0xaabb1111 {
        return None;
    }
    let count = word(buf.get(20..)?)?;
    let mut rest = buf.get(24..)?;
    for index in 0..count {
        let n = word(rest)? as usize;
        if rest.get(4..4 + n)? == name.as_bytes() {
            return Some(index);
        }
        rest = rest.get(20 + n..)?;
    }
    None
}

pub(crate) fn saved_skills(buf: &[u8]) -> Option<(Vec<serde_json::Value>, Vec<serde_json::Value>)> {
    let (mut held, mut pending) = skills(buf, &SKILLS)?;
    let row = Checkpoint::parse(buf)
        .map(|c| c.summary())
        .unwrap_or_default();
    for entry in held.iter_mut().chain(&mut pending) {
        let id = entry["name"].as_str()?;
        entry["name"] = crate::heroes::display(&row, id)
            .unwrap_or(id.trim_start_matches("Skill Controller "))
            .into();
    }
    Some((held, pending))
}

fn skills(
    buf: &[u8],
    catalog: &HashMap<String, String>,
) -> Option<(Vec<serde_json::Value>, Vec<serde_json::Value>)> {
    let class = class_index(buf, "oCDtEntityCpntSkillControllerPersistentData")?;
    let mut controllers = HashMap::new();
    for r in buf.windows(33) {
        if word(r)? != 0xaabb1111 || word(&r[4..])? != class || word(&r[29..])? != 0xaabb2222 {
            continue;
        }
        let id = u128::from_be_bytes(r[8..24].try_into().ok()?);
        if let Some(name) = catalog.get(&format!("{id:032x}")) {
            controllers.insert(id, (name, word(&r[25..])?));
        }
    }
    let read = |i: usize| {
        let n = word(&buf[i..])? as usize;
        if n > 12 {
            return None;
        }
        let mut rows = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for raw in buf.get(i + 4..i + 4 + 16 * n)?.as_chunks::<16>().0 {
            let id = u128::from_be_bytes(*raw);
            let (name, tier) = controllers.get(&id)?;
            if *tier > 4 || !seen.insert(id) {
                return None;
            }
            rows.push(serde_json::json!({"name":name,"tier":tier}));
        }
        Some(rows)
    };
    let mut matches = (0..buf.len()).filter_map(|i| {
        let held = read(i)?;
        if held.is_empty() {
            return None;
        }
        let pending = read(i + 4 + 16 * held.len())?;
        if pending.len() > 4 || pending.iter().any(|entry| held.contains(entry)) {
            return None;
        }
        Some((held, pending))
    });
    let group = matches.next()?;
    if matches.next().is_some() {
        None
    } else {
        Some(group)
    }
}

fn melodies(buf: &[u8]) -> Option<Vec<&'static str>> {
    let class = class_index(buf, "HeroMelodyPersistentData")?;
    let mut found = Vec::new();
    for r in buf.windows(32) {
        if word(r)? != 0xaabb1111 || word(&r[4..])? != class || word(&r[28..])? != 0xaabb2222 {
            continue;
        }
        let guid = u128::from_be_bytes(r[8..24].try_into().ok()?);
        found.push(
            crate::melodies::RESOURCES
                .iter()
                .find(|r| r.0 == guid)
                .and_then(|r| crate::melodies::Melody::parse(r.2))
                .map_or("Unknown melody", |m| m.info().name),
        );
    }
    Some(found)
}

fn registrations<'a>(buf: &[u8], catalog: &'a Catalog, class: u32) -> Option<Vec<&'a Item>> {
    let n = word(buf)? as usize;
    if !(1..=1024).contains(&n) {
        return None;
    }
    let records = buf.get(4..4 + 32 * n)?;
    let mut items = Vec::new();
    for record in records.as_chunks::<32>().0 {
        if word(record)? != 0xaabb1111
            || word(&record[4..])? != class
            || word(&record[28..])? != 0xaabb2222
        {
            return None;
        }
        items.push(lookup(catalog, &record[8..])?);
    }
    Some(items)
}

fn saved_stacks<'a>(buf: &[u8], catalog: &'a Catalog) -> super::Result<Vec<Stack<'a>>> {
    let mut candidates = (0..buf.len()).filter_map(|i| stacks(&buf[i..], catalog));
    let owned = candidates.next().ok_or("No recognized saved inventory")?;
    if candidates.next().is_some() {
        return Err("Ambiguous saved inventory".into());
    }
    Ok(owned)
}

// A registration is evidence for an ID, not for the number of copies.
// Require the same object set in both directions before attributing services.
fn registered_items<'a>(
    buf: &[u8],
    catalog: &'a Catalog,
    owned: &[Stack<'_>],
) -> Option<Vec<&'a Item>> {
    let class = class_index(buf, "HeroMOPersistentData")?;
    let mut groups = (0..buf.len()).filter_map(|i| registrations(&buf[i..], catalog, class));
    let items = groups.next()?;
    if groups.next().is_some()
        || owned
            .iter()
            .any(|s| !items.iter().any(|i| i.id == s.item.id))
        || items
            .iter()
            .any(|i| i.rarity != "Powerups" && !owned.iter().any(|s| s.item.id == i.id))
    {
        return None;
    }
    Some(items)
}

fn counts(owned: &[Stack<'_>], registered: Option<&[&Item]>) -> serde_json::Value {
    let object_rows =
        registered.map(|items| items.iter().filter(|i| i.rarity != "Powerups").count());
    serde_json::json!({
        "object_types":owned.len(),
        "object_copies":owned.iter().map(|s| u64::from(s.quantity)).sum::<u64>(),
        "registered_object_rows":object_rows,
        "registered_rows":registered.map(<[_]>::len),
    })
}

pub fn inspect(path: &Path) -> super::Result<()> {
    let buf = std::fs::read(path)?;
    let owned = saved_stacks(&buf, &CATALOG)?;
    let registered = registered_items(&buf, &CATALOG, &owned);
    let summary = counts(&owned, registered.as_deref());
    let powerups = registered.map(|items| {
        items
            .into_iter()
            .filter(|i| i.rarity == "Powerups")
            .collect::<Vec<_>>()
    });
    let (held, pending) = saved_skills(&buf).unzip();
    println!(
        "{}",
        serde_json::json!({"saved_inventory":owned,"inventory_counts":summary,
            "registered_powerups":powerups,"saved_talents":held,
            "possible_pending_talents":pending,"registered_melodies":melodies(&buf)})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collector_powerup_prefix_matches_catalog() {
        let catalog: Catalog = serde_json::from_str(include_str!("../data/items.json")).unwrap();
        for item in catalog.values() {
            assert_eq!(
                item.id.starts_with("Power_Up_"),
                item.rarity == "Powerups",
                "{}",
                item.id
            );
        }
    }

    #[test]
    fn inventory_counts_separate_stacks_from_registered_rows() {
        let catalog: Catalog = serde_json::from_str(include_str!("../data/items.json")).unwrap();
        let data = test_profile();
        let owned = saved_stacks(&data, &catalog).unwrap();
        let registered = registered_items(&data, &catalog, &owned).unwrap();
        assert_eq!(
            counts(&owned, Some(&registered)),
            serde_json::json!({
                "object_types":1, "object_copies":3, "registered_object_rows":1, "registered_rows":1
            })
        );
        let other = catalog.values().find(|i| i.id == "Damage_Attack").unwrap();
        let mismatched = [Stack {
            item: other,
            quantity: 3,
        }];
        assert!(registered_items(&data, &catalog, &mismatched).is_none());
        assert!(registered_items(&data, &catalog, &[]).is_none());
        assert_eq!(
            counts(&owned, None)["registered_rows"],
            serde_json::Value::Null
        );
    }

    #[test]
    fn counts_and_truncation() {
        let mut catalog = Catalog::new();
        catalog.insert(
            "01".repeat(16),
            Item {
                id: "A".into(),
                name: None,
                rarity: "Rare".into(),
            },
        );
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.extend([1; 16]);
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(3u32.to_le_bytes());
        assert_eq!(stacks(&bytes, &catalog).unwrap()[0].quantity, 3);
        for i in 0..bytes.len() {
            assert!(stacks(&bytes[..i], &catalog).is_none())
        }
        bytes[20] = 2;
        assert!(stacks(&bytes, &catalog).is_none());
    }
    #[test]
    fn separate_pending_pair_and_dynamic_class_index() {
        let mut buf = vec![0; 16];
        buf.extend(0xaabb1111u32.to_le_bytes());
        buf.extend(2u32.to_le_bytes());
        for name in ["Other", "oCDtEntityCpntSkillControllerPersistentData"] {
            buf.extend((name.len() as u32).to_le_bytes());
            buf.extend(name.as_bytes());
            buf.extend([0; 16]);
        }
        let mut catalog = HashMap::new();
        for n in 1u8..=3 {
            catalog.insert(format!("{n:02x}").repeat(16), format!("card {n}"));
            buf.extend(0xaabb1111u32.to_le_bytes());
            buf.extend(1u32.to_le_bytes());
            buf.extend([n; 16]);
            buf.push(1);
            buf.extend(0u32.to_le_bytes());
            buf.extend(0xaabb2222u32.to_le_bytes());
        }
        buf.extend(1u32.to_le_bytes());
        buf.extend([1; 16]);
        buf.extend(2u32.to_le_bytes());
        buf.extend([2; 16]);
        buf.extend([3; 16]);
        let (held, pending) = skills(&buf, &catalog).unwrap();
        assert_eq!(held.len(), 1);
        assert_eq!(pending[1]["name"], "card 3");
        buf.pop();
        assert!(skills(&buf, &catalog).is_none());
    }
    #[test]
    fn tagged_records() {
        let mut catalog = Catalog::new();
        catalog.insert(
            "02".repeat(16),
            Item {
                id: "B".into(),
                name: None,
                rarity: "Powerups".into(),
            },
        );
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.extend(0xaabb1111u32.to_le_bytes());
        bytes.extend(31u32.to_le_bytes());
        bytes.extend([2; 16]);
        bytes.extend(7u32.to_le_bytes());
        bytes.extend(0xaabb2222u32.to_le_bytes());
        assert_eq!(registrations(&bytes, &catalog, 31).unwrap()[0].id, "B");
        bytes.pop();
        assert!(registrations(&bytes, &catalog, 31).is_none());
    }
}

pub type Ranks = std::collections::BTreeMap<String, u8>;

pub(crate) fn single_profile(state: &Path) -> Option<std::path::PathBuf> {
    let dir = state.ancestors().nth(3)?.join("_Save");
    let mut profiles = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|ext| ext == "ob")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.strip_prefix("Profile_"))
                    .is_some_and(|s| s.parse::<u32>().is_ok())
        });
    let first = profiles.next()?;
    profiles.next().is_none().then_some(first)
}

pub fn local_ranks(state: &Path) -> Ranks {
    single_profile(state)
        .and_then(|p| ranks(&p).ok())
        .unwrap_or_default()
}

pub fn ranks(path: &Path) -> super::Result<Ranks> {
    let buf = std::fs::read(path)?;
    let class = class_index(&buf, "oCDtHeroProfileData").ok_or("Missing hero profile class")?;
    let heroes: HashMap<String, String> =
        serde_json::from_str(include_str!("../data/heroes.json"))?;
    let mut ranks = Ranks::new();
    for r in buf.windows(32) {
        if word(r) != Some(0xaabb1111) || word(&r[4..]) != Some(class) {
            continue;
        }
        let id = u128::from_be_bytes(r[8..24].try_into()?);
        let Some(name) = heroes.get(&format!("{id:032x}")) else {
            continue;
        };
        let progress = f32::from_le_bytes(r[28..32].try_into()?);
        // Profile progress is zero-based, with fractional progress into the rank.
        if !(0.0..10.0).contains(&progress)
            || ranks.insert(name.clone(), progress as u8 + 1).is_some()
        {
            return Err("Invalid or duplicate hero progress".into());
        }
    }
    if ranks.is_empty() {
        return Err("No known hero records".into());
    }
    Ok(ranks)
}

#[cfg(test)]
mod rank_tests {
    #[test]
    fn read_fractional_rank() {
        let name = b"oCDtHeroProfileData";
        let mut bytes = vec![0; 16];
        for n in [0xaabb1111u32, 1, name.len() as u32] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend(name);
        bytes.extend([0; 16]);
        bytes.extend(0xaabb1111u32.to_le_bytes());
        bytes.extend([0; 4]);
        bytes.extend(0xb826bc241a33fc4597ba6805b7b81d12u128.to_be_bytes());
        bytes.extend([0; 4]);
        bytes.extend(2.057f32.to_le_bytes());
        let path = std::env::temp_dir().join(format!("buddy-ranks-{}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let result = super::ranks(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(result.unwrap()["Romeo"], 3);
    }
}
