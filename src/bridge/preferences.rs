//! Per-device settings. Capture one policy at game launch so cleanup cannot
//! change underneath a running session.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preferences {
    pub backup_saves: bool,
    pub keep_runs: u8,
    pub keep_saves: u8,
    #[serde(default)]
    pub hide_overlay: bool,
    #[serde(default)]
    pub screenshots: Option<bool>,
}

impl Preferences {
    #[cfg(any(windows, target_os = "linux"))]
    pub fn launch() -> Self {
        crate::paths::current()
            .and_then(|p| Self::read(&p.config))
            .unwrap_or_else(|e| {
                eprintln!(
                    "Bridge settings unavailable, keeping all recordings and disabling backups. {e}"
                );
                Self::default()
            })
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let value: Self = serde_json::from_slice(bytes)?;
        if ![value.keep_runs, value.keep_saves]
            .iter()
            .all(|n| matches!(n, 0 | 5 | 20 | 50))
        {
            return Err("Invalid Bridge retention limit".into());
        }
        Ok(value)
    }

    pub fn read(dir: &Path) -> Result<Self> {
        match std::fs::read(dir.join("bridge.json")) {
            Ok(bytes) => Self::decode(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    #[cfg(feature = "desktop")]
    pub fn write(self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        crate::library::atomic(&dir.join("bridge.json"), &serde_json::to_vec(&self)?)
    }

    #[cfg(any(windows, target_os = "linux", test))]
    pub fn attach(self, row: &mut crate::coach::Row) {
        let solo = ["hero_count", "game_session_size"]
            .iter()
            .all(|key| row.get(*key).and_then(|v| v.as_u64()) == Some(1));
        row.insert(
            "backup_enabled".into(),
            (self.backup_saves && (solo || row.contains_key("buddy_status"))).into(),
        );
        row.insert("keep_runs".into(), self.keep_runs.into());
        row.insert("keep_saves".into(), self.keep_saves.into());
    }
}

#[cfg(test)]
#[test]
fn limits_and_backup_require_valid_policy_and_solo() {
    let mut row = crate::coach::Row::new();
    let settings = Preferences {
        backup_saves: true,
        keep_runs: 20,
        keep_saves: 5,
        hide_overlay: false,
        screenshots: None,
    };
    settings.attach(&mut row);
    assert_eq!(row["backup_enabled"], false);
    row.insert("hero_count".into(), 1.into());
    row.insert("game_session_size".into(), 1.into());
    settings.attach(&mut row);
    assert_eq!(row["backup_enabled"], true);
    assert_eq!(row["keep_runs"], 20);
    assert_eq!(row["keep_saves"], 5);
    row.insert("game_session_size".into(), 2.into());
    settings.attach(&mut row);
    assert_eq!(row["backup_enabled"], false);
    assert!(Preferences::decode(br#"{"backup_saves":true,"keep_runs":1,"keep_saves":5}"#).is_err());
}
