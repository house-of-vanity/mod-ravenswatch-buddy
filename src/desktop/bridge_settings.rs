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

const CONFIG: &str = r#"set -eu
case "${RW_BUDDY_HOME:-}" in
 /*) dir="$RW_BUDDY_HOME/config";;
 *) case "${XDG_CONFIG_HOME:-}" in
    /*) dir="$XDG_CONFIG_HOME/ravenswatch-buddy";;
    *) dir="$HOME/.config/ravenswatch-buddy";;
    esac;;
esac
file="$dir/bridge.json"
"#;

fn script(change: Option<Preferences>) -> Result<String> {
    let mut command = CONFIG.to_string();
    if let Some(value) = change {
        let data = serde_json::to_string(&value)?;
        // Only numeric limits and boolean switches can be serialized here.
        if data.contains('\'') {
            return Err("Invalid Bridge settings".into());
        }
        command.push_str(&format!(
            r#"umask 077
mkdir -p "$dir"
tmp=$(mktemp "$dir/.bridge.XXXXXXXX")
trap 'rm -f -- "$tmp"' EXIT
printf '%s' '{data}' > "$tmp"
test ! -d "$file"
mv -f "$tmp" "$file"
"#
        ));
    }
    command.push_str(
        r#"marker="$dir/bridge-compatibility"
if [ -f "$marker" ]; then
    case "$(head -c 16 "$marker" 2>/dev/null || :)" in
        unsupported) printf 'unsupported\n';;
        unreadable) printf 'unreadable\n';;
    esac
fi
if [ -f "$file" ]; then cat "$file"; elif [ ! -e "$file" ]; then printf missing; else exit 1; fi"#,
    );
    Ok(command)
}

fn split_notice(data: &[u8]) -> (&[u8], Option<&'static str>) {
    if let Some(i) = data.iter().position(|&b| b == b'\n')
        && let Some(message) = notice(&data[..i])
    {
        return (&data[i + 1..], Some(message));
    }
    (data, None)
}

impl Source {
    pub(super) fn configurable(&self) -> bool {
        !self.all_devices && (self.host.is_some() || (self.local && !cfg!(target_os = "macos")))
    }
    pub(super) fn bridge_settings(
        &self,
        change: Option<Preferences>,
    ) -> Result<(Preferences, Option<&'static str>)> {
        if !self.configurable() {
            return Err("Select a gaming device first".into());
        }
        let (result, warning) = if let Some(host) = &self.host {
            let data = Self::ssh(host, &script(change)?, 4096)?;
            let (data, warning) = split_notice(&data);
            let value = if data == b"missing" && change.is_none() {
                Preferences::default()
            } else {
                Preferences::decode(data)?
            };
            (value, warning)
        } else {
            let dir = &crate::paths::current()?.config;
            if let Some(value) = change {
                value.write(dir)?
            }
            let marker = std::fs::read(dir.join("bridge-compatibility")).unwrap_or_default();
            (Preferences::read(dir)?, notice(&marker))
        };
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

#[cfg(all(test, unix))]
#[test]
fn remote_apply_matches_local_and_leaves_desktop_configuration_alone() {
    let tmp = crate::library::tests::Temp::new();
    let dir = tmp.0.join("config");
    let run = |value| {
        let output = std::process::Command::new("sh")
            .env("RW_BUDDY_HOME", &tmp.0)
            .args(["-c", &script(value).unwrap()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    assert_eq!(run(None), b"missing");
    assert!(!dir.exists());
    let value = Preferences {
        backup_saves: true,
        keep_runs: 20,
        keep_saves: 50,
        hide_overlay: true,
        screenshots: Some(true),
    };
    assert_eq!(Preferences::decode(&run(Some(value))).unwrap(), value);
    assert_eq!(Preferences::read(&dir).unwrap(), value);
    let marker = dir.join("bridge-compatibility");
    std::fs::write(&marker, "unsupported").unwrap();
    let data = run(Some(value));
    let (settings, warning) = split_notice(&data);
    assert_eq!(Preferences::decode(settings).unwrap(), value);
    assert!(warning.unwrap().contains("Unsupported"));
    std::fs::remove_file(marker).unwrap();
    std::fs::write(dir.join("settings.json"), "desktop").unwrap();
    Preferences::default().write(&dir).unwrap();
    assert_eq!(
        Preferences::decode(&run(None)).unwrap(),
        Preferences::default()
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("settings.json")).unwrap(),
        "desktop"
    );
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

const MARKER: &str = r#"
if [ -f "$dir/bridge-compatibility" ]; then
    head -c 16 "$dir/bridge-compatibility"
fi
printf '\n'
"#;

const HEALTH: &str = r#"
if [ -f .bridge-status ]; then
    age=$(($(date +%s) - $(stat -c %Y .bridge-status || echo 0)))
    if [ "$age" -ge 0 ] && [ "$age" -lt 10 ]; then head -c 512 .bridge-status; fi
fi
"#;

// An unsupported first launch can write a warning before a library exists.
fn remote_health() -> String {
    format!(
        "{CONFIG}\n{MARKER}\n(\n{}\n{HEALTH}\n) || test -f \"$dir/bridge-compatibility\"",
        include_str!("remote.sh")
    )
}

#[cfg(unix)]
#[test]
fn first_launch_warning_survives_missing_remote_library() {
    let tmp = crate::library::tests::Temp::new();
    let dir = tmp.0.join("config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bridge-compatibility"), "unsupported").unwrap();
    let output = std::process::Command::new("sh")
        .env("RW_BUDDY_HOME", &tmp.0)
        .args(["-c", &remote_health()])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"unsupported\n");
    assert!(!tmp.0.join("library").exists());
}

impl Source {
    pub(super) fn runtime(&self) -> Result<Runtime> {
        use std::{fs, time::Duration};
        let mut status = Runtime::default();
        if let Some(host) = &self.host {
            let cmd = remote_health();
            let bytes = Self::ssh(host, &cmd, 532)?;
            let (marker, text) = std::str::from_utf8(&bytes)?
                .split_once('\n')
                .ok_or("Missing Bridge status")?;
            status.warning = notice(marker.as_bytes());
            status.text = text.chars().filter(|c| !c.is_control()).collect();
        } else {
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
        }
        status.active = !status.text.is_empty();
        if !status.active {
            status.text = "No active Bridge session".into();
        }
        Ok(status)
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn remote_status_uses_device_clock_and_expires() {
    let tmp = crate::library::tests::Temp::new();
    let path = tmp.0.join(".bridge-status");
    std::fs::write(&path, "Recording").unwrap();
    let read = || {
        std::process::Command::new("sh")
            .current_dir(&tmp.0)
            .args(["-c", &format!("{MARKER}\n{HEALTH}")])
            .output()
            .unwrap()
            .stdout
    };
    assert_eq!(read(), b"\nRecording");
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    assert_eq!(read(), b"\n");
}
