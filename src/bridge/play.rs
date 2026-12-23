//! Steam launch option. Keep the original argument vector and game environment.
use crate::{Result, bridge::LiveProfile};
use std::{
    ffi::OsString,
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub(crate) fn play(game: &Path, command: Vec<OsString>, headless: bool) -> Result<i32> {
    use std::os::unix::process::ExitStatusExt;
    let (program, args) = command
        .split_first()
        .ok_or("Expected a Steam command after --")?;
    let source = super::native::Collector::new(game);
    // Wine detaches its game process. Keep orphaned children in our launch tree.
    if source.is_ok() {
        rustix::process::set_child_subreaper(Some(rustix::process::Pid::INIT))?;
    }
    let mut child = Command::new(program).args(args).spawn()?;
    let source = match source {
        Ok(source) => source,
        Err(e) => {
            eprintln!("Bridge disabled: {e}");
            return Ok(child.wait()?.code().unwrap_or(1));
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
    let result = if headless {
        crate::library::capture_until(&anchor, &stop, profile, |_| {})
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
