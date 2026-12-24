//! Steam launch option. Keep the original argument vector and game environment.
use crate::{Result, bridge::LiveProfile};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

// Prefer the actual launch over a Steam library search. A removable drive
// and a second Steam install may both contain a valid copy of the game.
fn directory(explicit: Option<&Path>, command: &[OsString]) -> Option<PathBuf> {
    if let Some(path) = explicit {
        return Some(path.to_owned());
    }
    command
        .iter()
        .rev()
        .map(Path::new)
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("Ravenswatch.exe"))
        })
        .filter_map(|p| p.canonicalize().ok()?.parent().map(Path::to_owned))
        .chain(
            ["RW_BUDDY_GAME_DIR", "STEAM_COMPAT_INSTALL_PATH"]
                .into_iter()
                .filter_map(std::env::var_os)
                .map(PathBuf::from),
        )
        .chain(std::env::current_dir().ok())
        .find(|dir| dir.join("Ravenswatch.exe").is_file())
}

pub(crate) fn play(game: Option<&Path>, command: Vec<OsString>, headless: bool) -> Result<i32> {
    use std::os::unix::process::ExitStatusExt;
    let (program, args) = command
        .split_first()
        .ok_or("Expected a Steam command after --")?;
    let preferences = super::preferences::Preferences::launch();
    let source = (|| -> Result<_> {
        let game = directory(game, &command).ok_or("Cannot locate Ravenswatch.exe")?;
        let source = super::native::Collector::new(&game, preferences)?;
        // Wine detaches its game process. Keep orphaned children in our launch tree.
        rustix::process::set_child_subreaper(Some(rustix::process::Pid::INIT))?;
        Ok((game, source))
    })();
    let mut child = Command::new(program).args(args).spawn()?;
    let (game, source) = match source {
        Ok(source) => source,
        Err(e) => {
            eprintln!("Bridge disabled: {e}");
            let status = child.wait()?;
            return Ok(status
                .code()
                .unwrap_or_else(|| 128 + status.signal().unwrap_or_default()));
        }
    };
    let stop = Arc::new(AtomicBool::new(false));
    let interrupted = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, interrupted.clone())?;
    }
    let halt = stop.clone();
    let waiter = std::thread::spawn(move || {
        let result = loop {
            if interrupted.load(Ordering::Acquire) {
                if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
                    let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
                }
                break child.wait();
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Err(e) => break Err(e),
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        halt.store(true, Ordering::Release);
        result
    });
    let gamescope = std::env::var_os("STEAM_GAME_DISPLAY_0").is_some()
        || ["XDG_SESSION_DESKTOP", "XDG_CURRENT_DESKTOP"]
            .iter()
            .any(|k| std::env::var(k).as_deref() == Ok("gamescope"));
    let profile = LiveProfile {
        native: Some(Box::new(source)),
        ..Default::default()
    };
    // Profile and art readers currently resolve the game root three parents up.
    let anchor = game.join("_Logs/Buddy/native");
    let result = if headless || preferences.hide_overlay {
        crate::library::claim_capture()
            .and_then(|claim| crate::library::capture_until(&anchor, &stop, profile, |_| {}, claim))
    } else {
        crate::hud::independent(&anchor, gamescope, &stop, profile)
    };
    if let Err(error) = result {
        eprintln!("Bridge error: {error}")
    }
    let status = waiter.join().map_err(|_| "Game waiter stopped")??;
    Ok(status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn use_launch_path_even_if_game_directory_contains_spaces() {
        let tmp = crate::library::tests::Temp::new();
        let game = tmp.0.join("SD Card");
        std::fs::create_dir_all(&game).unwrap();
        let exe = game.join("Ravenswatch.exe");
        std::fs::write(&exe, b"wrong build").unwrap();
        let command = ["proton".into(), exe.into_os_string(), "-some-option".into()];
        assert_eq!(
            directory(None, &command),
            Some(game.canonicalize().unwrap())
        );
        assert_eq!(directory(Some(&tmp.0), &command), Some(tmp.0.clone()));
        let pass = [
            "/bin/sh",
            "-c",
            "test \"$1\" = 'two words' && exit 37",
            "test",
            "two words",
        ]
        .map(OsString::from);
        assert_eq!(play(Some(&game), pass.to_vec(), true).unwrap(), 37);
    }
}
