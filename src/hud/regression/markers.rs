// Archived probes repeat a rolling window. Attribute a display transition
// only to the same tracked marker within one chapter generation.
use super::{BTreeMap, Row, number, text};

#[derive(Default)]
pub(super) struct Markers {
    generation: Option<(u64, u64)>,
    last: u64,
    pending: BTreeMap<u64, String>,
}

impl Markers {
    pub fn observe(&mut self, row: &Row, counts: &mut BTreeMap<&'static str, usize>) {
        let (Some(run), Some(map), Some(events)) = (
            number(row, "combat_run"),
            number(row, "map_generation"),
            text(row, "map_signals"),
        ) else {
            self.pending.clear();
            return;
        };
        if self.generation != Some((run, map)) {
            self.generation = Some((run, map));
            self.pending.clear();
            self.last = 0;
        }
        if ["map_probe_lost", "map_signal_drops"]
            .iter()
            .any(|k| number(row, k).is_some_and(|n| n > 0))
        {
            self.pending.clear();
            return;
        }
        for event in events.split('|').take(128) {
            let mut fields = event.split(':');
            let [
                Some(serial),
                Some(kind),
                Some(owner),
                Some(_),
                Some(_),
                Some(probe),
                Some(asset),
                Some(bits),
                Some(_),
                Some(_),
            ] = std::array::from_fn(|_| fields.next())
            else {
                continue;
            };
            let (Ok(serial), Ok(owner)) = (serial.parse::<u64>(), owner.parse::<u64>()) else {
                continue;
            };
            if serial <= self.last {
                continue;
            }
            if serial != self.last + 1 {
                self.pending.clear();
            }
            self.last = serial;
            if fields.next().is_some() || owner == 0 || asset.len() > 160 {
                self.pending.remove(&owner);
                continue;
            }
            match kind {
                "reveal" => {
                    self.pending.remove(&owner);
                    if probe == "tracking"
                        && asset != "-"
                        && !asset.is_empty()
                        && self.pending.len() < 128
                        && bits == "big-,small-,display-,detected-"
                    {
                        self.pending.insert(owner, asset.into());
                    }
                }
                "state" => {
                    let expected = self.pending.remove(&owner);
                    let label = match bits {
                        "big+,small+,display+,detected-" if expected.as_deref() == Some(asset) => {
                            if asset == "Thieves_Stashes_Mirror_Room_Minimap_Marker" {
                                *counts.entry("mirror_reveals").or_default() += 1;
                            }
                            "named_reveals"
                        }
                        "big-,small-,display-,detected-" if asset != "-" && !asset.is_empty() => {
                            "named_hidden"
                        }
                        _ => continue,
                    };
                    *counts.entry(label).or_default() += 1;
                }
                _ => {}
            }
        }
    }
}

#[test]
fn display_needs_matching_owner_asset_and_generation() {
    let mirror = "Thieves_Stashes_Mirror_Room_Minimap_Marker";
    let sample = |generation, events: String| serde_json::json!({"combat_run":2,"map_generation":generation,"map_signals":events});
    let reveal = sample(
        1,
        format!("10:reveal:7:79057:6:tracking:{mirror}:big-,small-,display-,detected-:-:-"),
    );
    let show = |generation, owner, asset| {
        sample(
            generation,
            format!("11:state:{owner}:-:-:-:{asset}:big+,small+,display+,detected-:-:-"),
        )
    };
    for (event, expected) in [
        (show(1, 7, mirror), 1),
        (show(2, 7, mirror), 0),
        (show(1, 8, mirror), 0),
        (show(1, 7, "Other"), 0),
    ] {
        let mut state = Markers::default();
        let mut counts = BTreeMap::new();
        for row in [&reveal, &event, &event] {
            state.observe(row.as_object().unwrap(), &mut counts);
        }
        assert_eq!(
            counts.get("mirror_reveals").copied().unwrap_or_default(),
            expected
        );
    }
}
