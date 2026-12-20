use crate::coach::Row;
use serde::Deserialize;
use serde_json::Value;

const VERSION: u64 = 1;
const LIMIT: usize = 12;

// The RSMM transport supports flat scalars only. Additional scalar fields are additive.
#[derive(Deserialize)]
struct Header<'a> {
    buddy_protocol: u64,
    choice_count: usize,
    buddy_status: Option<&'a str>,
    play_ms: Option<u64>,
    grant_totals: Option<&'a str>,
    selection_screen: Option<&'a str>,
}

pub struct Choice<'a> {
    row: &'a Row,
    slot: usize,
    pub serial: u64,
    pub event: &'a str,
    pub time: Option<u64>,
}

impl<'a> Choice<'a> {
    pub fn field(&self, key: &str) -> Option<&'a Value> {
        self.row.get(&format!("choice_{}_{key}", self.slot))
    }
    pub fn text(&self, key: &str) -> Option<&'a str> {
        self.field(key)?.as_str()
    }
}

pub fn choices(row: &Row) -> impl DoubleEndedIterator<Item = Choice<'_>> {
    let count = row
        .get("choice_count")
        .and_then(Value::as_u64)
        .unwrap_or(LIMIT as u64);
    (1..=count.min(LIMIT as u64) as usize).filter_map(move |slot| {
        let field = |key| row.get(&format!("choice_{slot}_{key}"));
        Some(Choice {
            row,
            slot,
            serial: field("serial")?.as_u64()?,
            event: field("event")?.as_str()?,
            time: field("time").and_then(Value::as_u64),
        })
    })
}

pub fn supported(row: &Row) -> bool {
    row.get("buddy_protocol")
        .is_none_or(|v| v.as_u64() == Some(VERSION))
}

pub fn valid(rows: &[Value]) -> bool {
    if rows.iter().all(|r| r.get("buddy_protocol").is_none()) {
        return true;
    }
    if rows.len() > 4 {
        return false;
    }
    rows.iter().all(|value| {
        let Ok(h) = Header::deserialize(value) else {
            return false;
        };
        let Some(row) = value.as_object() else {
            return false;
        };
        if h.buddy_protocol != VERSION
            || h.choice_count > LIMIT
            || h.play_ms.is_some_and(|t| t > 86_400_000)
            || h.buddy_status
                .is_some_and(|s| s.is_empty() || h.choice_count != 0)
            || h.selection_screen == Some("")
            || h.grant_totals.is_some_and(|g| g.len() > 65536)
            || row
                .values()
                .any(|v| !matches!(v, Value::Number(_) | Value::String(_) | Value::Bool(_)))
            || row
                .keys()
                .filter_map(|k| k.strip_prefix("choice_"))
                .filter_map(|k| k.split_once('_'))
                .filter_map(|(slot, _)| slot.parse::<usize>().ok())
                .any(|n| !(1..=h.choice_count).contains(&n))
        {
            return false;
        }
        let mut last = 0;
        let mut seen = 0;
        choices(row).enumerate().all(|(i, c)| {
            let ok = i + 1 == c.slot && c.serial > last && !c.event.is_empty() && c.time.is_some();
            last = c.serial;
            seen += 1;
            ok
        }) && seen == h.choice_count
    })
}
