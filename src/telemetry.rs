use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{fs, io, path::Path};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum Snapshot {
    Missing,
    Inactive,
    Invalid,
    Future,
    Stale,
    Fresh(Map<String, Value>),
}

pub fn inspect(path: &Path, now: f64) -> io::Result<Snapshot> {
    Ok(read(path, now)?.0)
}

fn read(path: &Path, now: f64) -> io::Result<(Snapshot, Value)> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(parse(&text, now).unwrap_or((Snapshot::Invalid, Value::Null))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok((Snapshot::Missing, Value::Null)),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Ok((Snapshot::Invalid, Value::Null)),
        Err(e) => Err(e),
    }
}

pub fn diagnostics(path: &Path, now: f64) -> io::Result<String> {
    let (snapshot, meta) = read(path, now)?;
    Ok(report(&snapshot, &meta))
}

fn report(snapshot: &Snapshot, meta: &Value) -> String {
    match snapshot {
        Snapshot::Missing => {
            return "No telemetry file. Check that the Buddy mod is enabled and start a run."
                .into();
        }
        Snapshot::Inactive => {
            return "No active telemetry. Start a run and retry after loading.".into();
        }
        Snapshot::Invalid => {
            return "Unreadable telemetry. Check the state file and reapply the Buddy mod.".into();
        }
        Snapshot::Future => {
            return "Telemetry is dated in the future. Check the system clock.".into();
        }
        Snapshot::Stale => {
            return "Telemetry has stopped updating. Retry in a run and check the RSMM log.".into();
        }
        Snapshot::Fresh(_) => {}
    }

    let states = ["sdk_tier", "sdk_grant", "sdk_registration"].map(|key| {
        meta[key]
            .as_str()
            .filter(|s| {
                matches!(
                    *s,
                    "armed" | "restricted" | "unsupported" | "unavailable" | "error"
                )
            })
            .unwrap_or("unknown")
    });
    let advice = if states.contains(&"restricted") {
        "RSMM disabled native access. Recording, stats and starting talent advice still work.\n\
         For randomized talent and chest advice, enable enhanced telemetry only if you trust every loaded mod.\n\
         RSMM_ALLOW_RAW_NATIVE=1 grants native access to all of them."
    } else if states == ["armed"; 3] {
        "All observers registered. This does not confirm that the game has sent any events."
    } else if states.contains(&"unsupported") {
        "This SDK lacks the observer API. Check the installed RSMM version and reapply the mod."
    } else if states == ["unknown"; 3] {
        "This collector did not report observer capabilities. Update the Buddy mod and retry during a run."
    } else {
        "Some observers could not be verified. Check RSMM compatibility with this game build and review the Buddy entries in the RSMM log."
    };
    let [tier, grant, registration] = states;
    let probe = match snapshot {
        Snapshot::Fresh(row) => crate::inventory::probe::read(row)
            .map(|p| format!("{}\n", p.describe()))
            .unwrap_or_default(),
        _ => String::new(),
    };
    format!(
        "Live telemetry\nTalent tiers       {tier}\nItem grants        {grant}\nItem registration  {registration}\n{probe}{advice}"
    )
}

// Decode RSMM's string escaping before parsing the embedded JSON.
fn decode(raw: &str) -> Option<Value> {
    let mut chars = raw.chars();
    let mut json = String::new();
    while let Some(c) = chars.next() {
        json.push(if c == '\\' {
            match chars.next()? {
                'n' => '\n',
                't' => '\t',
                other => other,
            }
        } else {
            c
        });
    }
    serde_json::from_str(&json).ok()
}

fn parse(text: &str, now: f64) -> Option<(Snapshot, Value)> {
    let mut rows = None;
    let mut meta = None;
    for line in text.lines() {
        if let Some(raw) = line.strip_prefix("s\toverlay.rows\t") {
            rows = Some(decode(raw)?);
        }
        if let Some(raw) = line.strip_prefix("s\toverlay.meta\t") {
            meta = Some(decode(raw)?);
        }
    }
    if rows.is_none() && meta.is_none() {
        return Some((Snapshot::Inactive, Value::Null));
    }
    let rows = rows?;
    let rows = rows.as_array()?;
    if rows.is_empty() {
        return Some((Snapshot::Inactive, Value::Null));
    }
    let row = rows.first()?.as_object()?;
    let meta = meta?;
    let age = now - meta.get("heartbeat")?.as_f64()?;
    let snapshot = if age < 0.0 {
        Snapshot::Future
    } else if age >= 8.0 {
        Snapshot::Stale
    } else {
        let mut first = row.clone();
        if rows.len() > 1 && rows.len() <= 4 && rows.iter().all(Value::is_object) {
            first.insert("party_rows".into(), Value::Array(rows.clone()));
        }
        Snapshot::Fresh(first)
    };
    Some((snapshot, meta))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn freshness_and_escaping() {
        let input = "s\toverlay.meta\t{\"heartbeat\":100}\ns\toverlay.rows\t[{\"hp\":42,\"name\":\"a\\\\tb\"}]";
        assert_eq!(parse(input, 99.).unwrap().0, Snapshot::Future);
        assert_eq!(parse(input, 108.).unwrap().0, Snapshot::Stale);
        for now in [100., 107.99] {
            let Some((Snapshot::Fresh(row), _)) = parse(input, now) else {
                panic!()
            };
            assert_eq!(row["hp"], 42);
            assert_eq!(row["name"], "a\tb");
        }
    }
    #[test]
    fn inventory_diagnostics_accept_only_catalog_ids_and_bounded_values() {
        let mut row = serde_json::json!({"inventory_probe_status":"sampled",
            "inventory_probe":"Reduce_Primary_CD=2|Damage_Power=?"});
        let describe = |r: &Value| {
            report(
                &Snapshot::Fresh(r.as_object().unwrap().clone()),
                &Value::Null,
            )
        };
        let text = describe(&row);
        assert!(text.contains("Raven Claw = 2") && text.contains("King of Clubs Card = ?"));
        row["inventory_probe"] = "unknown_resource=0xfeed".into();
        let invalid = describe(&row);
        assert!(invalid.contains("invalid") && !invalid.contains("unknown_resource"));
    }

    #[test]
    fn diagnostics_only_use_fresh_metadata() {
        let input = "s\toverlay.meta\t{\"heartbeat\":100,\"sdk_tier\":\"restricted\",\"sdk_grant\":\"armed\",\"sdk_registration\":\"unavailable\"}\ns\toverlay.rows\t[{\"hp\":42}]";
        let (snapshot, meta) = parse(input, 101.).unwrap();
        assert_eq!(
            serde_json::to_value(&snapshot).unwrap(),
            serde_json::json!({"status":"fresh","data":{"hp":42}})
        );
        let diagnosis = report(&snapshot, &meta);
        assert!(
            diagnosis.contains("RSMM_ALLOW_RAW_NATIVE=1") && diagnosis.contains("every loaded mod")
        );
        let (stale, meta) = parse(input, 108.).unwrap();
        assert!(!report(&stale, &meta).contains("RSMM_ALLOW_RAW_NATIVE"));
        for (status, advice) in [
            ("unavailable", "compatibility"),
            ("error", "compatibility"),
            ("unsupported", "lacks"),
            ("armed", "registered"),
            ("unexpected", "did not report"),
        ] {
            let meta =
                serde_json::json!({"sdk_tier":status,"sdk_grant":status,"sdk_registration":status});
            let diagnosis = report(&snapshot, &meta);
            assert!(diagnosis.contains(advice));
            assert!(
                !diagnosis.contains("unexpected") && !diagnosis.contains("RSMM_ALLOW_RAW_NATIVE")
            );
        }
    }

    #[test]
    fn empty_and_incomplete() {
        for text in ["", "s\toverlay.rows\t[]"] {
            assert_eq!(parse(text, 0.).unwrap().0, Snapshot::Inactive);
        }
        for text in [
            "s\toverlay.rows\t[",
            "s\toverlay.rows\t[{}]",
            "s\toverlay.meta\t{}",
        ] {
            assert_eq!(parse(text, 0.), None);
        }
    }
}
