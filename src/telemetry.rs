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
    match fs::read_to_string(path) {
        Ok(text) => Ok(parse(&text, now).unwrap_or(Snapshot::Invalid)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Snapshot::Missing),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Ok(Snapshot::Invalid),
        Err(e) => Err(e),
    }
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

fn parse(text: &str, now: f64) -> Option<Snapshot> {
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
        return Some(Snapshot::Inactive);
    }
    let rows = rows?;
    let rows = rows.as_array()?;
    if rows.is_empty() {
        return Some(Snapshot::Inactive);
    }
    let row = rows.first()?.as_object()?;
    let age = now - meta?.get("heartbeat")?.as_f64()?;
    Some(if age < 0.0 {
        Snapshot::Future
    } else if age >= 8.0 {
        Snapshot::Stale
    } else {
        let mut first = row.clone();
        if rows.len() > 1 && rows.len() <= 4 && rows.iter().all(Value::is_object) {
            first.insert("party_rows".into(), Value::Array(rows.clone()));
        }
        Snapshot::Fresh(first)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn freshness_and_escaping() {
        let input = "s\toverlay.meta\t{\"heartbeat\":100}\ns\toverlay.rows\t[{\"hp\":42,\"name\":\"a\\\\tb\"}]";
        assert_eq!(parse(input, 99.), Some(Snapshot::Future));
        assert_eq!(parse(input, 108.), Some(Snapshot::Stale));
        for now in [100., 107.99] {
            let Some(Snapshot::Fresh(row)) = parse(input, now) else {
                panic!()
            };
            assert_eq!(row["hp"], 42);
            assert_eq!(row["name"], "a\tb");
        }
    }
    #[test]
    fn empty_and_incomplete() {
        for text in ["", "s\toverlay.rows\t[]"] {
            assert_eq!(parse(text, 0.), Some(Snapshot::Inactive));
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
