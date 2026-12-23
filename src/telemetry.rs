mod protocol;
pub use protocol::{Choice, choices, slots, supported};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{fs, io, path::Path};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum Snapshot {
    Missing,
    Inactive,
    Invalid,
    Future,
    Stale,
    Fresh(Map<String, Value>),
}

// Explicit JSON fixtures only. Live play samples the game directly.
pub fn inspect(path: &Path) -> io::Result<Snapshot> {
    match fs::read(path) {
        Ok(b) if b.is_empty() => Ok(Snapshot::Inactive),
        Ok(b) => Ok(match serde_json::from_slice(&b) {
            Ok(Snapshot::Fresh(row)) if !supported(&row) => Snapshot::Invalid,
            Ok(frame) => frame,
            Err(_) => Snapshot::Invalid,
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Snapshot::Missing),
        Err(e) => Err(e),
    }
}

pub fn diagnostics(path: &Path) -> io::Result<String> {
    let snapshot = inspect(path)?;
    let mut result = report(&snapshot);
    if let Snapshot::Fresh(row) = &snapshot {
        let version = row
            .get("buddy_protocol")
            .and_then(Value::as_u64)
            .map_or_else(|| "legacy".to_string(), |v| v.to_string());
        result.push_str(&format!("\nBuddy protocol     {version}"));
        if let Some(state) = crate::party::report::status(row) {
            result.push_str(&format!("\nCo-op              {state}"));
        }
        if row.get("catalog_miss") == Some(&Value::Bool(true)) {
            result.push_str("\nUnknown magical object. Check for an updated item catalog.");
        }
    }
    Ok(result)
}

#[cfg(any(windows, target_os = "linux"))]
const GAME_BUILD: &str = "e04db5c457dd301016e2f22d18bd780b368ae9e3a34653fa363457b42dd17a68";
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn verified(path: &Path) -> io::Result<bool> {
    use sha2::{Digest, Sha256};
    let mut exe = fs::File::open(path)?;
    if !exe.metadata()?.is_file() {
        return Ok(false);
    }
    let mut hash = Sha256::new();
    io::copy(&mut exe, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()) == GAME_BUILD)
}

fn report(snapshot: &Snapshot) -> String {
    match snapshot {
        Snapshot::Fresh(row) => crate::inventory::probe::read(row)
            .map(|p| p.describe())
            .unwrap_or_else(|| "Fresh snapshot".into()),
        Snapshot::Invalid => "Invalid or unsupported snapshot".into(),
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versioned_rows_require_complete_ordered_events() {
        let row = serde_json::json!({"buddy_protocol":1,"choice_count":1,"choice_1_event":"ui:open","choice_1_time":1,"choice_1_serial":5,"extension":true});
        assert!(protocol::valid(std::slice::from_ref(&row)));
        for (key, v) in [
            ("buddy_protocol", serde_json::json!(2)),
            ("choice_count", 0.into()),
            ("choice_count", 2.into()),
            ("choice_1_serial", "5".into()),
            ("choice_1_time", false.into()),
            ("grant_totals", 5.into()),
        ] {
            let mut bad = row.clone();
            bad[key] = v;
            assert!(!protocol::valid(&[row.clone(), bad]));
        }
    }
    #[test]
    fn inventory_diagnostics_accept_only_catalog_ids_and_bounded_values() {
        let mut row = serde_json::json!({"inventory_probe_status":"sampled",
            "inventory_probe":"Reduce_Primary_CD=2|Damage_Power=?"});
        let describe = |r: &Value| report(&Snapshot::Fresh(r.as_object().unwrap().clone()));
        let text = describe(&row);
        assert!(text.contains("Raven Claw = 2") && text.contains("King of Clubs Card = ?"));
        row["inventory_probe"] = "unknown_resource=0xfeed".into();
        let invalid = describe(&row);
        assert!(invalid.contains("invalid") && !invalid.contains("unknown_resource"));
    }
}
