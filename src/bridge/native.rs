#[cfg(target_os = "linux")]
use super::linux::Game;
#[cfg(windows)]
use super::windows::Game;
use super::{game::Reader, lifecycle::Journal};
use crate::{Result, Snapshot};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) struct Collector {
    pub(super) waiting: &'static str,
    exe: PathBuf,
    journal: Journal,
    game: Option<Game>,
    reader: Reader,
    generation: u64,
    attempts: u32,
    first: bool,
    startup: super::lifecycle::Startup,
    hourglass: super::lifecycle::Hourglass,
    opening: super::lifecycle::Opening,
    ending: super::lifecycle::Ending,
    resume: Option<crate::inventory::Checkpoint>,
    preferences: super::preferences::Preferences,
}

impl Collector {
    pub fn new(game: &Path, preferences: super::preferences::Preferences) -> Result<Self> {
        let exe = game.join("Ravenswatch.exe");
        super::compatibility::require_supported(&exe)?;
        Ok(Self {
            waiting: "Waiting for game data",
            exe,
            journal: Journal::new(game, SystemTime::now()),
            game: None,
            reader: Reader::default(),
            generation: 0,
            attempts: 0,
            first: true,
            startup: Default::default(),
            hourglass: Default::default(),
            opening: Default::default(),
            ending: Default::default(),
            resume: None,
            preferences,
        })
    }

    pub fn startup_delay(&self) -> Option<std::time::Duration> {
        if !self.first || self.game.is_none() {
            return None;
        }
        let phase = &self.journal.phase;
        self.startup
            .delay(std::time::Instant::now(), phase.loading, phase.playing)
    }

    pub fn menu_changed(&self) -> bool {
        self.game
            .as_ref()
            .is_some_and(|game| self.reader.menu_changed(game))
    }

    pub fn sample(&mut self, anchor: &Path) -> Result<Snapshot> {
        if let Err(e) = self.journal.poll() {
            if e.kind() == std::io::ErrorKind::NotFound {
                self.waiting = "Waiting for game journal";
                return Ok(Snapshot::Missing);
            }
            return Err(e.into());
        }
        let phase = &self.journal.phase;
        if phase.generation != self.generation {
            self.generation = phase.generation;
            self.reader = Reader::chapter(phase.chapter);
            self.startup.load(std::time::Instant::now());
            self.attempts = 0;
            self.first = true;
            self.hourglass = Default::default();
            self.opening = Default::default();
            self.ending = Default::default();
            self.resume = None;
            if let Some(chapter) = phase.chapter {
                eprintln!("Bridge: loading chapter {}", chapter + 1);
            }
        }
        if self.game.is_none() {
            if self.attempts.is_multiple_of(16) {
                self.game = Game::open(&self.exe)?;
                if self.game.is_some() {
                    eprintln!("Bridge: verified game detected")
                } else if self.attempts == 0 {
                    eprintln!("Bridge: waiting for the selected game process")
                }
            }
            self.attempts = self.attempts.saturating_add(1);
        }
        if phase.exited || (phase.in_lobby() && self.game.is_some()) {
            let mut row = crate::coach::Row::new();
            if !phase.in_lobby()
                && let Some(source) = self.ending.victory_source()
            {
                row.insert("buddy_status".into(), "victory".into());
                row.insert("final_run".into(), phase.run.into());
                row.insert("result_source".into(), source.into());
            } else if !phase.in_lobby()
                && let Some(source) = self.ending.defeat_source()
            {
                row.insert("buddy_status".into(), "defeat".into());
                row.insert("final_run".into(), phase.run.into());
                row.insert("result_source".into(), source.into());
            } else {
                row.insert("buddy_status".into(), "ready".into());
            }
            self.preferences.attach(&mut row);
            return Ok(Snapshot::Fresh(row));
        }
        if !phase.playing {
            if phase.loading
                && phase.chapter.is_some()
                && self.startup_delay().is_some()
                && let Some(game) = &self.game
            {
                self.reader.prepare(game);
            }
            return Ok(Snapshot::Inactive);
        }
        let Some(game) = &self.game else {
            self.waiting = "Waiting for game process";
            return Ok(Snapshot::Missing);
        };
        if self.first && self.startup.enter(std::time::Instant::now()) {
            self.reader.enter(game);
        }
        let Some(hero) = self.reader.poll(game) else {
            self.waiting = "Waiting for hero data";
            return Ok(Snapshot::Missing);
        };
        let serde_json::Value::Object(mut row) = serde_json::to_value(hero)? else {
            unreachable!()
        };
        row.insert("bridge_provider".into(), "native".into());
        row.insert("game_build".into(), "verified".into());
        row.insert("combat_run".into(), phase.run.into());
        if let Some(chapter) = phase.chapter {
            row.insert("chapter".into(), chapter.into());
        }
        if let Some(seed) = phase.seed {
            row.insert("random_seed".into(), seed.into());
        }
        self.reader.enrich(game, &mut row);
        // Wait for the scene before assigning a session to a solo checkpoint.
        if self.first {
            if !["game_session_size", "hero_count"]
                .iter()
                .all(|&k| matches!(row.get(k).and_then(|v| v.as_u64()), Some(1..=4)))
            {
                self.waiting = "Checking party size";
                return Ok(Snapshot::Missing);
            }
            let resumed = phase.opening && matches!(phase.chapter, Some(1..=3));
            if resumed && self.opening.wait(&row) {
                self.waiting = "Checking resumed chapter";
                return Ok(Snapshot::Missing);
            }
            self.first = false;
            if resumed {
                self.resume = crate::inventory::Checkpoint::local(anchor)
                    .filter(|cp| cp.native_opening(&row));
            }
        }
        if let Some(cp) = &self.resume
            && !crate::coach::party(&row)
        {
            cp.mark_resume(&mut row);
        }
        self.preferences.attach(&mut row);
        self.hourglass.observe(&mut row, std::time::Instant::now());
        self.ending.observe(&row);
        Ok(Snapshot::Fresh(row))
    }
}
