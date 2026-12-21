// e04d inventory readings are diagnostic only. A matching value on a singleton
// cannot distinguish a copy count from other per-object counters.
use crate::{coach::Row, items};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) enum Probe {
    State(&'static str),
    Sample(BTreeMap<&'static str, Option<u8>>),
}

pub(crate) fn read(row: &Row) -> Option<Probe> {
    let state = row.get("inventory_probe_status")?.as_str()?;
    if state != "sampled" {
        let known = [
            "inactive",
            "build",
            "unsupported",
            "session",
            "owner",
            "bounds",
            "empty",
            "array",
            "component",
            "entity",
            "resource",
            "duplicate",
            "changed",
            "unreadable",
            "pending",
        ];
        return Some(Probe::State(
            known.into_iter().find(|&s| s == state).unwrap_or("invalid"),
        ));
    }
    let valid = || {
        let mut values = BTreeMap::new();
        let data = row.get("inventory_probe")?.as_str()?;
        for entry in data.split('|') {
            let (id, value) = entry.split_once('=')?;
            let item = items::catalog_item(id)?;
            let n = if value == "?" {
                None
            } else {
                Some(value.parse::<u8>().ok()?)
            };
            if values.insert(item.id.as_str(), n).is_some() || values.len() > 104 {
                return None;
            }
        }
        Some(Probe::Sample(values))
    };
    Some(valid().unwrap_or(Probe::State("invalid")))
}

impl Probe {
    pub(crate) fn agrees(&self, stacks: &BTreeMap<&str, u32>) -> bool {
        matches!(self, Self::Sample(values) if !values.is_empty()
            && values.len() == stacks.len()
            && values.iter().all(|(id, v)| v.is_some() && stacks.get(id).copied() == v.map(u32::from)))
    }

    pub(crate) fn describe(&self) -> String {
        match self {
            Self::State(status) => format!("Inventory probe    {status}"),
            Self::Sample(entries) => {
                let list = entries
                    .iter()
                    .map(|(id, n)| {
                        let value = n.map_or_else(|| "?".to_owned(), |v| v.to_string());
                        format!("{} = {value}", items::name(id))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "Inventory probe    {list}\nExperimental values may represent remaining capacity."
                )
            }
        }
    }

    pub(crate) fn compare(&self, row: &Row) -> &'static str {
        let values = match self {
            Self::State(s) => return s,
            Self::Sample(v) => v,
        };
        if row.contains_key("hero_binding_lost")
            || row.contains_key("transformed_hero")
            || row.contains_key("hero_unresolved")
            || crate::coach::party(row)
            || row.get("hero_count").and_then(Value::as_u64) != Some(1)
            || row.get("game_session_size").and_then(Value::as_u64) != Some(1)
        {
            return "no_reference";
        }
        let status = row.get("inventory_status").and_then(Value::as_str);
        // A resumed chapter can re-register components without issuing grants.
        // Compare both observations without promoting either to verified inventory.
        if status == Some("registration_mismatch")
            && row.get("grant_history").and_then(Value::as_str) == Some("resumed")
            && let Ok(grants) = crate::grants::parse(row)
            && !values.is_empty()
            && values.values().all(Option::is_some)
        {
            return if self.agrees(&grants.stacks) {
                "matches_resumed_grants"
            } else {
                "differs_from_resumed_grants"
            };
        }
        let Some(stacks) = row
            .get("item_stacks")
            .and_then(Value::as_object)
            .filter(|_| status == Some("reconciled"))
        else {
            return "no_reference";
        };
        if stacks.len() != values.len() || values.keys().any(|&id| !stacks.contains_key(id)) {
            return "different_objects";
        }
        let mut repeated = false;
        let mut missing = false;
        for (&id, &value) in values {
            let Some(count) = stacks[id].as_u64().filter(|n| *n > 0) else {
                return "no_reference";
            };
            match value {
                None => missing = true,
                Some(n) if u64::from(n) != count => return "different_values",
                _ => repeated |= count > 1,
            }
        }
        if missing {
            "missing_values"
        } else if repeated {
            "matches_stacks"
        } else {
            "matches_singletons"
        }
    }
}
