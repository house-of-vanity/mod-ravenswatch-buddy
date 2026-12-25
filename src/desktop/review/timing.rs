use super::{Row, Run, num};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

// Recovered event streams may have a separate list of matched menu intervals.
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

#[derive(Default, Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Timing {
    #[default]
    Recorded,
    Estimated,
    Game,
}

#[derive(Clone)]
struct Sample {
    wall: u64,
    chapter: Option<u64>,
    game: Option<u64>,
    paused: bool,
}

#[derive(Default, Clone)]
pub(super) struct Clock {
    samples: Vec<Sample>,
    multiplayer: bool,
    native_clock: bool,
    serial: u64,
    open: HashMap<String, (u64, u64)>,
    pauses: Vec<(u64, u64)>,
    menu_snapshot: Option<(u64, Row)>,
}

impl Clock {
    pub fn record(&mut self, wall: u64, row: &Row) {
        self.native_clock |= row.get("bridge_provider").and_then(|v| v.as_str()) == Some("native")
            && num(row, "play_ms").is_some_and(|n| n <= 86_400_000);
        self.samples.push(Sample {
            wall,
            chapter: num(row, "chapter"),
            game: num(row, "play_ms").filter(|&ms| ms <= 86_400_000),
            paused: num(row, "paused") == Some(1),
        });
        self.multiplayer |= crate::coach::party(row);
        if self.multiplayer {
            return;
        }
        // The collector repeats the most recent 12 events in each snapshot.
        for choice in crate::telemetry::choices(row) {
            let serial = choice.serial;
            if serial <= self.serial {
                continue;
            }
            self.serial = serial;
            self.menu_snapshot = None;
            let name = choice.fields.text("class").unwrap_or_default();
            if !matches!(name, "EscapeGameMenu" | "SelectionMenu" | "InventoryMenu") {
                continue;
            }
            let Some(time) = choice.time else {
                continue;
            };
            match choice.event {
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
        let game = self.native_clock
            || self.samples.windows(2).any(|p| {
                let [a, b] = [&p[0], &p[1]];
                a.chapter == b.chapter
                    && matches!((a.game,b.game),(Some(x),Some(y)) if y>x && y-x<=b.wall-a.wall+1500)
            });
        let mut estimate = false;
        let mut total = 0;
        let mut elapsed_sum = 0;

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
                // Native frames carry the game's exact clock, including zero in
                // the starting area. Loading between levels is not played time.
                (Some(_), Some(y))
                    if self.native_clock && a.chapter != b.chapter && y <= delta + 1500 =>
                {
                    y
                }
                _ => {
                    if game || removed > 0 || a.paused {
                        estimate = true;
                    }
                    if a.paused && !self.multiplayer {
                        0
                    } else {
                        delta - removed
                    }
                }
            };
            // Preserve event order when several choices share one game tick.
            elapsed_sum += elapsed;
            total = if self.native_clock {
                // Repay tie-breaking milliseconds once the clock moves.
                elapsed_sum.max(total + 1)
            } else {
                total + elapsed.max(1)
            };
            points.push((b.wall, total));
        }
        let last = *points.last().unwrap();
        if last.0 < run.end()
            && self.native_clock
            && self
                .samples
                .last()
                .is_some_and(|s| s.paused && s.game.is_some())
            && run.frames.last().is_some_and(|f| f.gap)
        {
            points.push((run.end(), last.1 + 1));
        } else if last.0 < run.end() {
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

#[derive(Default)]
pub(super) struct BossSpan {
    last: Option<(u64, u64, u64, bool)>,
    start: Option<u64>,
}

impl BossSpan {
    pub fn observe(&mut self, row: &Row) -> Option<u64> {
        let previous = self.last.take();
        let start = self.start.take();
        let run = num(row, "combat_run")?;
        let chapter = num(row, "chapter")?;
        let now = num(row, "play_ms").filter(|n| *n <= 86_400_000)?;
        let fighting = match num(row, "is_in_boss_fighting")? {
            0 => false,
            1 => true,
            _ => return None,
        };
        self.last = Some((run, chapter, now, fighting));
        let (old_run, old_chapter, prior, active) = previous?;
        if run != old_run || chapter != old_chapter || now < prior {
            return None;
        }
        if fighting {
            self.start = if active { start } else { Some(now) };
        } else if active {
            return now.checked_sub(start?).filter(|ms| *ms >= 1000);
        }
        None
    }
}
