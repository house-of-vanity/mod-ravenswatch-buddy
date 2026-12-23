//! Ephemeral health of the current recorder, separate from replay events.
use crate::Snapshot;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};

static HUD: AtomicU8 = AtomicU8::new(0);

#[cfg(any(windows, target_os = "linux", test))]
pub(crate) struct Display;
#[cfg(any(windows, target_os = "linux", test))]
impl Display {
    pub fn report(&self, shown: bool) {
        HUD.store(if shown { 2 } else { 1 }, Ordering::Relaxed);
    }
}
#[cfg(any(windows, target_os = "linux", test))]
impl Drop for Display {
    fn drop(&mut self) {
        HUD.store(0, Ordering::Relaxed);
    }
}

pub(crate) struct Heartbeat {
    file: PathBuf,
    next: Instant,
    last: Option<Instant>,
}

impl Heartbeat {
    pub fn new(root: &std::path::Path) -> Self {
        Self {
            file: root.join(".bridge-status"),
            next: Instant::now(),
            last: None,
        }
    }

    pub fn update(&mut self, sample: Option<&Snapshot>, recording: bool, reason: &str) {
        let now = Instant::now();
        if matches!(sample, Some(Snapshot::Fresh(_) | Snapshot::Inactive)) {
            self.last = Some(now);
        }
        if now < self.next {
            return;
        }
        self.next = now + Duration::from_secs(2);
        let mut text = match sample {
            Some(Snapshot::Fresh(row)) => {
                let mut s = if recording {
                    "Recording".to_owned()
                } else {
                    "Receiving data".to_owned()
                };
                if let Some(name) = row.get("hero_name").and_then(|v| v.as_str()) {
                    s.push_str(" · ");
                    s.extend(name.chars().filter(|c| !c.is_control()).take(32));
                }
                if let Some(n) = row.get("chapter").and_then(|v| v.as_u64()) {
                    if n == 3 {
                        s.push_str(" · Epilogue");
                    } else {
                        s.push_str(&format!(" · Ch. {}", n.saturating_add(1)));
                    }
                }
                if let Some(wait) = row.get("menu_wait").and_then(|v| v.as_str()) {
                    s.push_str(match wait {
                        "unverified" => " · Verifying choices",
                        "retry" => " · Retrying menu",
                        "confirming" => " · Confirming choices",
                        _ => " · Looking for choices",
                    });
                } else if row.contains_key("selection_kind") {
                    s.push_str(" · Menu detected");
                }
                s
            }
            Some(Snapshot::Inactive) => "No active run".into(),
            Some(Snapshot::Missing) => reason.into(),
            _ => "Telemetry unavailable".into(),
        };
        if let Some(last) = self.last
            && last != now
        {
            text.push_str(&format!(
                " · Last data {}s ago",
                now.duration_since(last).as_secs()
            ));
        }
        text.push_str(match HUD.load(Ordering::Relaxed) {
            2 => " · Overlay drawn",
            1 => " · Overlay hidden",
            _ => " · Overlay offline",
        });
        // Transient status needs no fsync on the gameplay thread.
        let tmp = self.file.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(tmp, &self.file);
        }
    }
}
impl Drop for Heartbeat {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

#[test]
fn status_expires_on_exit_and_distinguishes_display_from_capture() {
    let tmp = crate::library::tests::Temp::new();
    let mut pulse = Heartbeat::new(&tmp.0);
    let hud = Display;
    hud.report(false);
    let mut row = crate::coach::Row::new();
    row.insert("menu_wait".into(), "confirming".into());
    pulse.update(Some(&Snapshot::Fresh(row)), true, "");
    let path = tmp.0.join(".bridge-status");
    let status = std::fs::read_to_string(&path).unwrap();
    assert!(status.contains("Recording") && status.contains("Confirming choices"));
    drop(pulse);
    assert!(!path.exists());
}
