use super::source::Source;
use crate::{Result, bridge::preferences::Preferences};

fn notice(marker: &[u8]) -> Option<&'static str> {
    match marker {
        b"unsupported" => Some(
            "Last launch · Unsupported game build. Overlay, recording and automatic backups paused. Update Buddy and relaunch Ravenswatch.",
        ),
        b"unreadable" => Some(
            "Last launch · Could not verify Ravenswatch.exe. Check the game folder and relaunch Ravenswatch.",
        ),
        _ => None,
    }
}

impl Source {
    pub(super) fn configurable(&self) -> bool {
        !self.all_devices && self.local && !cfg!(target_os = "macos")
    }
    pub(super) fn bridge_settings(
        &self,
        change: Option<Preferences>,
    ) -> Result<(Preferences, Option<&'static str>)> {
        if !self.configurable() {
            return Err("Select this device first".into());
        }
        let dir = &crate::paths::current()?.config;
        if let Some(value) = change {
            value.write(dir)?
        }
        let marker = std::fs::read(dir.join("bridge-compatibility")).unwrap_or_default();
        let (result, warning) = (Preferences::read(dir)?, notice(&marker));
        if change.is_some_and(|v| v != result) {
            return Err("Bridge settings could not be verified".into());
        }
        Ok((result, warning))
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub runtime: Runtime,
    pub checked: Option<std::time::Instant>,
    pub devices: bool,
    pub compatibility: Option<&'static str>,
    pub saved: Option<Preferences>,
    pub draft: Preferences,
    pub busy: bool,
    pub error: Option<String>,
}

#[cfg(any(test, windows))]
fn launch_log(logs: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::fs;
    fs::create_dir_all(logs)?;
    let path = logs.join("bridge.log");
    if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() >= 1024 * 1024) {
        // Keep launch available even if a running Bridge still owns the file.
        let _ = fs::rename(&path, logs.join("bridge.previous.log"));
    }
    fs::OpenOptions::new().create(true).append(true).open(path)
}

#[test]
fn keep_only_one_previous_launch_log() {
    use std::fs;
    let tmp = crate::library::tests::Temp::new();
    let dir = tmp.0.join("logs");
    use std::io::Write;
    launch_log(&dir)
        .unwrap()
        .write_all(&vec![0; 1024 * 1024])
        .unwrap();
    let old = dir.join("bridge.previous.log");
    fs::write(&old, "older").unwrap();
    assert_eq!(launch_log(&dir).unwrap().metadata().unwrap().len(), 0);
    assert_eq!(fs::metadata(&old).unwrap().len(), 1024 * 1024);
    fs::write(dir.join("bridge.log"), "latest").unwrap();
    assert_eq!(launch_log(&dir).unwrap().metadata().unwrap().len(), 6);
}

#[cfg(windows)]
pub(super) fn start() -> Result<()> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let log = launch_log(&crate::paths::current()?.logs)?;
    let mut child = Command::new(std::env::current_exe()?)
        .args(["play", "--launch"])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[derive(Default)]
pub(super) struct Runtime {
    pub text: String,
    pub active: bool,
    #[cfg(windows)]
    pub game: bool,
    pub warning: Option<&'static str>,
}

impl Source {
    pub(super) fn runtime(&self) -> Result<Runtime> {
        use std::{fs, time::Duration};
        let mut status = Runtime::default();
        let paths = crate::paths::current()?;
        status.warning =
            notice(&fs::read(paths.config.join("bridge-compatibility")).unwrap_or_default());
        let file = self.root.join(".bridge-status");
        if let Ok(meta) = file.metadata()
            && meta.len() <= 512
            && meta
                .modified()?
                .elapsed()
                .is_ok_and(|age| age < Duration::from_secs(10))
        {
            status.text = fs::read_to_string(file).unwrap_or_default();
        }
        #[cfg(windows)]
        if status.text.is_empty() {
            use std::fs::TryLockError;
            if let Ok(file) = fs::File::options()
                .read(true)
                .write(true)
                .open(paths.state.join("launch.lock"))
                && matches!(file.try_lock(), Err(TryLockError::WouldBlock))
            {
                status.text = "Waiting for Ravenswatch".into();
            } else {
                status.game = crate::steam::windows_game(None)
                    .ok()
                    .and_then(|path| path.join("Ravenswatch.exe").canonicalize().ok())
                    .is_some_and(|exe| crate::hud::windows::find_game(&exe).is_some());
            }
        }
        status.active = !status.text.is_empty();
        if !status.active {
            status.text = "No active Bridge session".into();
        }
        Ok(status)
    }
}
