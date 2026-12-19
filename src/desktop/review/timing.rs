use super::{Row, Run, num, text};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

// Recovered event streams may have a separate list of matched RSMM menu intervals.
#[derive(serde::Deserialize)]
struct PauseLog {
    wall_ms: u64,
    pauses: Vec<(u64, u64)>,
}

pub(super) fn pause_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let id = name
        .strip_suffix(".jsonl.zst")
        .or_else(|| name.strip_suffix(".jsonl"))?;
    id.starts_with("recovered-")
        .then(|| path.with_file_name(format!("{id}.pauses.json")))
}

pub(super) fn load_pauses(run: &Run) -> Option<Vec<(u64, u64)>> {
    let path = pause_path(&run.file)?;
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_file() || metadata.len() > 1024 * 1024 || run.offset != 0 {
        return None;
    }
    let log: PauseLog = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (log.wall_ms == run.wall_ms && log.pauses.iter().all(|&(a, b)| a < b && b <= run.wall_ms))
        .then_some(log.pauses)
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Timing {
    #[default]
    Recorded,
    Estimated,
    Game,
}

struct Sample {
    wall: u64,
    chapter: Option<u64>,
    game: Option<u64>,
    paused: bool,
}

#[derive(Default)]
pub(super) struct Clock {
    samples: Vec<Sample>,
    multiplayer: bool,
    serial: u64,
    open: HashMap<String, (u64, u64)>,
    pauses: Vec<(u64, u64)>,
    menu_snapshot: Option<(u64, Row)>,
}

impl Clock {
    pub fn record(&mut self, wall: u64, row: &Row) {
        self.samples.push(Sample {
            wall,
            chapter: num(row, "chapter"),
            game: num(row, "play_ms").filter(|&ms| ms <= 86_400_000),
            paused: num(row, "paused") == Some(1),
        });
        self.multiplayer |= num(row, "hero_count").unwrap_or(0) > 1
            || row.contains_key("party_1_label")
            || row
                .get("party_rows")
                .and_then(|v| v.as_array())
                .is_some_and(|p| !p.is_empty());
        if self.multiplayer {
            return;
        }
        // The collector repeats the most recent 12 events in each snapshot.
        for i in 1..=12 {
            let Some(serial) = num(row, &format!("choice_{i}_serial")) else {
                break;
            };
            if serial <= self.serial {
                continue;
            }
            self.serial = serial;
            self.menu_snapshot = None;
            let name = text(row, &format!("choice_{i}_class"));
            if !matches!(name, "EscapeGameMenu" | "SelectionMenu" | "InventoryMenu") {
                continue;
            }
            let Some(time) = num(row, &format!("choice_{i}_time")) else {
                continue;
            };
            match text(row, &format!("choice_{i}_event")) {
                "ui:open" => {
                    self.open.insert(name.to_owned(), (wall, time));
                    self.menu_snapshot = Some((wall, row.clone()));
                }
                "ui:close" => {
                    if let Some((start, opened)) = self.open.remove(name) {
                        let duration = time.saturating_sub(opened).saturating_mul(1000);
                        self.pauses
                            .push((start, wall.min(start.saturating_add(duration))));
                    }
                }
                _ => {}
            }
        }
        // A stale-to-fresh transition can replay an open menu before its close arrives.
        if let Some((start, original)) = &mut self.menu_snapshot {
            if original != row {
                self.menu_snapshot = None;
            } else if *start < wall {
                self.pauses.push((*start, wall));
                *start = wall;
            }
        }
    }

    pub fn finish(mut self, run: &mut Run) {
        run.wall_ms = run.end();
        if run.frames.is_empty() {
            return;
        }
        if run.result == "Recovered" && !self.multiplayer {
            if let Some(intervals) = load_pauses(run) {
                self.pauses.extend(intervals);
            }
            let mut closed = None;
            for mark in &run.marks {
                match mark.label.as_str() {
                    "Chapter closed" => closed = Some(mark.ms),
                    "Chapter opened" => {
                        if let Some(start) = closed.take() {
                            self.pauses.push((start, mark.ms));
                        }
                    }
                    _ => {}
                }
            }
        }
        if self.multiplayer {
            self.pauses.clear();
        }
        self.pauses.sort_unstable();
        let mut pause = 0;
        let game = self.samples.windows(2).any(|p| {
            let [a, b] = [&p[0], &p[1]];
            a.chapter == b.chapter
                && matches!((a.game,b.game),(Some(x),Some(y)) if y>x && y-x<=b.wall-a.wall+1500)
        });
        let mut estimate = false;
        let mut total = 0;

        let mut points = vec![(0, 0)];
        for pair in self.samples.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let delta = b.wall - a.wall;
            if delta == 0 {
                continue;
            }
            // Merge nested menus without removing the same interval twice.
            let mut cursor = a.wall;
            let mut removed = 0;
            while let Some(&(start, stop)) = self.pauses.get(pause) {
                if start >= b.wall {
                    break;
                }
                removed += stop.min(b.wall).saturating_sub(cursor.max(start));
                cursor = cursor.max(stop);
                if stop > b.wall {
                    break;
                }
                pause += 1;
            }
            let elapsed = match (a.game, b.game) {
                (Some(x), Some(y))
                    if game && a.chapter == b.chapter && y >= x && y - x <= delta + 1500 =>
                {
                    y - x
                }
                _ => {
                    if game || removed > 0 || a.paused {
                        estimate = true;
                    }
                    if a.paused { 0 } else { delta - removed }
                }
            };
            // Preserve event order when several choices share one game tick.
            total += elapsed.max(1);
            points.push((b.wall, total));
        }
        let last = *points.last().unwrap();
        if last.0 < run.end() {
            estimate |= game && run.end() - last.0 > 1500;
            points.push((run.end(), last.1 + run.end() - last.0));
        }
        let adjusted = |ms: u64| {
            let i = points.partition_point(|&(wall, _)| wall <= ms);
            let (x, y) = points[i - 1];
            let Some(&(end, target)) = points.get(i) else {
                return y;
            };
            y + ((ms - x) as u128 * (target - y) as u128 / (end - x) as u128) as u64
        };

        run.timing = if estimate {
            Timing::Estimated
        } else if game {
            Timing::Game
        } else {
            Timing::Recorded
        };
        for frame in &mut run.frames {
            frame.ms = adjusted(frame.ms);
        }
        for mark in &mut run.marks {
            mark.ms = adjusted(mark.ms);
        }
    }
}
