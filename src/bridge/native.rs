use super::{game::Reader, lifecycle::Journal, linux::Game};
use crate::{Result, Snapshot};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) struct Collector {
    exe: PathBuf,
    journal: Journal,
    game: Option<Game>,
    reader: Reader,
    generation: u64,
    attempts: u32,
}

impl Collector {
    pub fn new(game: &Path) -> Result<Self> {
        let exe = game.join("Ravenswatch.exe");
        if !crate::telemetry::verified(&exe)? {
            return Err("Unsupported Ravenswatch build. Independent recording is disabled.".into());
        }
        Ok(Self {
            exe,
            journal: Journal::new(game, SystemTime::now()),
            game: None,
            reader: Reader::default(),
            generation: 0,
            attempts: 0,
        })
    }

    pub fn sample(&mut self) -> Result<Snapshot> {
        if let Err(e) = self.journal.poll() {
            if e.kind() == std::io::ErrorKind::NotFound {
                return Ok(Snapshot::Missing);
            }
            return Err(e.into());
        }
        let phase = &self.journal.phase;
        if phase.generation != self.generation {
            self.generation = phase.generation;
            self.reader = Reader::default();
            self.attempts = 0;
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
        if !phase.playing {
            return Ok(Snapshot::Inactive);
        }
        let Some(game) = &self.game else {
            return Ok(Snapshot::Missing);
        };
        let Some(hero) = self.reader.poll(game) else {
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
        Ok(Snapshot::Fresh(row))
    }
}
