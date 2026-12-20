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

// Legacy slots without a serial can describe a menu but cannot confirm a pickup.
#[derive(Clone, Copy)]
pub struct Slot<'a> {
    row: &'a Row,
    slot: usize,
}
impl<'a> Slot<'a> {
    pub fn field(&self, key: &str) -> Option<&'a Value> {
        self.row.get(&format!("choice_{}_{key}", self.slot))
    }
    pub fn text(&self, key: &str) -> Option<&'a str> {
        self.field(key)?.as_str()
    }
    pub fn number(&self, key: &str) -> Option<u64> {
        self.field(key)?.as_u64()
    }
}

pub fn slots(row: &Row) -> impl DoubleEndedIterator<Item = Slot<'_>> {
    let count = row
        .get("choice_count")
        .and_then(Value::as_u64)
        .unwrap_or(LIMIT as u64);
    (1..=count.min(LIMIT as u64) as usize).map(move |slot| Slot { row, slot })
}

pub struct Choice<'a> {
    pub fields: Slot<'a>,
    pub serial: u64,
    pub event: &'a str,
    pub time: Option<u64>,
}

pub fn choices(row: &Row) -> impl DoubleEndedIterator<Item = Choice<'_>> {
    slots(row).filter_map(|fields| {
        Some(Choice {
            serial: fields.number("serial")?,
            event: fields.text("event")?,
            time: fields.number("time"),
            fields,
        })
    })
}

pub fn supported(row: &Row) -> bool {
    // Recorded rows may include nested enrichment, unlike live RSMM scalars.
    let Some(version) = row.get("buddy_protocol") else {
        return true;
    };
    version.as_u64() == Some(VERSION)
        && row
            .get("choice_count")
            .and_then(Value::as_u64)
            .is_some_and(|count| count <= LIMIT as u64 && valid_window(row, count as usize))
        && row.get("party_rows").is_none_or(|party| {
            party.as_array().is_some_and(|rows| {
                !rows.is_empty() && rows[0].get("buddy_protocol").is_some() && valid(rows)
            })
        })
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
        {
            return false;
        }
        valid_window(row, h.choice_count)
    })
}

fn valid_window(row: &Row, count: usize) -> bool {
    if row
        .keys()
        .filter_map(|k| k.strip_prefix("choice_"))
        .filter_map(|k| k.split_once('_'))
        .filter_map(|(slot, _)| slot.parse::<usize>().ok())
        .any(|n| !(1..=count).contains(&n))
    {
        return false;
    }
    let mut last = 0;
    let mut seen = 0;
    choices(row).enumerate().all(|(i, c)| {
        let ok =
            i + 1 == c.fields.slot && c.serial > last && !c.event.is_empty() && c.time.is_some();
        last = c.serial;
        seen += 1;
        ok
    }) && seen == count
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sparse_legacy_window_distinguishes_menu_from_confirmed_pick() {
        let legacy = json!({"choice_2_event":"ui:open","choice_3_event":"object_selected","choice_3_serial":5});
        let row = legacy.as_object().unwrap();
        assert!(supported(row));
        assert_eq!(slots(row).find_map(|s| s.text("event")), Some("ui:open"));
        assert_eq!(choices(row).map(|c| c.serial).collect::<Vec<_>>(), [5]);
    }

    #[test]
    fn replay_checks_each_party_window_and_allows_enrichment() {
        let base = json!({"buddy_protocol":1,"choice_count":1,"choice_1_event":"ui:open","choice_1_serial":5,"choice_1_time":42});
        let mut value = base.clone();
        value["party_rows"] = json!([base, base]);
        value["extra"] = json!({"stats":[1,2]});
        assert!(supported(value.as_object().unwrap()));
        value["party_rows"][1]["choice_1_time"] = Value::Null;
        assert!(!supported(value.as_object().unwrap()));
        value.as_object_mut().unwrap().remove("party_rows");
        value["choice_count"] = json!(0);
        assert!(!supported(value.as_object().unwrap()));
    }
}
