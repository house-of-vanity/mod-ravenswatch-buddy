//! One live observation stream for recording and rendering.
#[cfg(any(windows, target_os = "linux", all(test, feature = "desktop")))]
pub(crate) mod compatibility;
#[cfg(any(test, windows, target_os = "linux"))]
mod game;
#[cfg(any(test, windows, target_os = "linux"))]
mod lifecycle;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, target_os = "linux"))]
mod native;
#[cfg(target_os = "linux")]
mod play;
#[cfg(any(feature = "desktop", windows, target_os = "linux", test))]
pub(crate) mod preferences;
pub(crate) mod runtime;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
pub(crate) use play::play;

use crate::{Result, Snapshot, heroes, inventory, telemetry::inspect};

#[derive(Default)]
pub(crate) struct LiveProfile {
    #[cfg(any(windows, target_os = "linux"))]
    native: Option<Box<native::Collector>>,

    player: heroes::Player,
    ranks: Option<inventory::Ranks>,
    checkpoint: std::cell::OnceCell<Option<inventory::Checkpoint>>,
    invalid_recording_poll: bool,
}

impl LiveProfile {
    #[cfg(windows)]
    pub(crate) fn independent(
        game: &std::path::Path,
        preferences: preferences::Preferences,
    ) -> Result<Self> {
        Ok(Self {
            native: Some(Box::new(native::Collector::new(game, preferences)?)),
            ..Default::default()
        })
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn startup_delay(&self) -> Option<std::time::Duration> {
        self.native.as_ref()?.startup_delay()
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn menu_changed(&self) -> bool {
        self.native
            .as_ref()
            .is_some_and(|provider| provider.menu_changed())
    }

    fn read(path: &std::path::Path) -> Result<Snapshot> {
        Ok(inspect(path)?)
    }

    pub fn sample(&mut self, path: &std::path::Path) -> Result<Snapshot> {
        Ok(self.enrich(Self::read(path)?, path))
    }

    pub fn wait_reason(&self) -> &'static str {
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(native) = &self.native {
            return native.waiting;
        }
        "Waiting for game data"
    }
    pub fn sample_recording(
        &mut self,
        path: &std::path::Path,
        tolerate_io_errors: bool,
    ) -> Result<Option<Snapshot>> {
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(provider) = &mut self.native {
            let frame = provider.sample(path)?;
            return Ok(Some(self.enrich(frame, path)));
        }
        let snapshot = match Self::read(path) {
            Ok(snapshot) => snapshot,
            Err(_) if tolerate_io_errors => Snapshot::Invalid,
            Err(error) => return Err(error),
        };
        let invalid = matches!(snapshot, Snapshot::Invalid);
        let was_invalid = std::mem::replace(&mut self.invalid_recording_poll, invalid);
        if invalid && !was_invalid {
            // A poll can catch a partial fixture write.
            return Ok(None);
        }
        Ok(Some(self.enrich(snapshot, path)))
    }

    fn enrich(&mut self, mut snapshot: Snapshot, path: &std::path::Path) -> Snapshot {
        if let Snapshot::Fresh(row) = &mut snapshot {
            heroes::annotate(row);
            heroes::attach_rank(
                row,
                self.ranks
                    .get_or_insert_with(|| inventory::local_ranks(path)),
            );
            self.player.observe(row);
            if row.get("grant_history").and_then(|v| v.as_str()) == Some("resumed") {
                if let Some(checkpoint) = self
                    .checkpoint
                    .get_or_init(|| inventory::Checkpoint::local(path))
                {
                    checkpoint.attach(row);
                }
            } else {
                self.checkpoint.take();
            }
            self.player.reconcile(row);
        } else {
            self.player.gap(&snapshot);
            self.ranks = None;
            self.checkpoint.take();
        }
        snapshot
    }
}

#[cfg(any(target_os = "linux", windows, test))]
mod session {
    use super::*;
    use std::{
        path::Path,
        sync::{
            Condvar, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    // Drawing must never block the archive writer. Only the newest frame is needed.
    #[derive(Default)]
    struct Latest {
        slot: Mutex<Slot>,
        changed: Condvar,
    }
    #[derive(Default)]
    struct Slot {
        frame: Option<(Instant, Snapshot)>,
        unread: bool,
    }

    impl Latest {
        fn publish(&self, snapshot: &Snapshot) {
            let frame = snapshot.clone();
            let mut slot = self.slot.lock().unwrap();
            let changed = slot.frame.as_ref().is_none_or(|(_, old)| old != snapshot);
            slot.frame = Some((Instant::now(), frame));
            if changed {
                slot.unread = true;
                self.changed.notify_one();
            }
        }
        fn read(&self) -> Snapshot {
            let mut slot = self.slot.lock().unwrap();
            slot.unread = false;
            match &slot.frame {
                Some((time, _)) if time.elapsed() >= Duration::from_secs(8) => Snapshot::Stale,
                Some((_, frame)) => frame.clone(),
                None => Snapshot::Missing,
            }
        }
        fn wait(&self, timeout: Duration) -> bool {
            let (slot, _) = self
                .changed
                .wait_timeout_while(self.slot.lock().unwrap(), timeout, |s| !s.unread)
                .unwrap();
            slot.unread
        }
    }

    pub(crate) struct Feed<'a> {
        latest: Option<&'a Latest>,
        direct: &'a mut dyn FnMut() -> Snapshot,
        fallback: Option<&'a AtomicBool>,
    }
    impl<'a> Feed<'a> {
        #[cfg(all(test, windows))]
        pub(crate) fn for_test(direct: &'a mut dyn FnMut() -> Snapshot) -> Self {
            Self {
                latest: None,
                direct,
                fallback: None,
            }
        }

        fn live(&self) -> Option<&Latest> {
            self.latest.filter(|_| {
                !self
                    .fallback
                    .is_some_and(|failed| failed.load(Ordering::Acquire))
            })
        }
        pub fn read(&mut self) -> Snapshot {
            if let Some(latest) = self.live() {
                latest.read()
            } else {
                (self.direct)()
            }
        }
        pub fn wait(&self, timeout: Duration) -> bool {
            if let Some(latest) = self.live() {
                latest.wait(timeout)
            } else {
                std::thread::sleep(timeout);
                false
            }
        }
    }

    struct Shutdown<'a>(&'a AtomicBool);
    impl Drop for Shutdown<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    pub fn session(
        state: &Path,
        record: bool,
        stop: &AtomicBool,
        display: impl FnOnce(&mut Feed<'_>) -> Result<()>,
    ) -> Result<()> {
        with_profile(state, record, stop, LiveProfile::default(), display)
    }

    pub fn with_profile(
        state: &Path,
        record: bool,
        stop: &AtomicBool,
        profile: LiveProfile,
        display: impl FnOnce(&mut Feed<'_>) -> Result<()>,
    ) -> Result<()> {
        #[cfg(any(windows, target_os = "linux"))]
        let external = profile.native.is_some();
        #[cfg(not(any(windows, target_os = "linux")))]
        let external = false;
        let mut fallback = LiveProfile::default();
        let mut direct = || fallback.sample(state).unwrap_or(Snapshot::Invalid);
        if !record {
            return display(&mut Feed {
                latest: None,
                direct: &mut direct,
                fallback: None,
            });
        }
        // Claim the recorder before creating any HUD. A losing writer must
        // never leave a second, permanently empty renderer running.
        let claim = crate::library::claim_capture()?;
        let latest = Latest::default();
        let failed = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                crate::library::capture_until(
                    state,
                    stop,
                    profile,
                    |frame| latest.publish(frame),
                    claim,
                )
                .map_err(|error| {
                    eprintln!("Recording failed: {error}");
                    failed.store(true, Ordering::Release);
                    error.to_string()
                })
            });
            let shutdown = Shutdown(stop);
            let result = display(&mut Feed {
                latest: Some(&latest),
                direct: &mut direct,
                fallback: (!external).then_some(&failed),
            });
            drop(shutdown);
            let archived = writer.join().map_err(|_| "Recording thread failed")?;
            result?;
            Ok(archived?)
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn latest_is_bounded_and_isolated_from_journal_annotations() {
            let feed = Latest::default();
            assert_eq!(feed.read(), Snapshot::Missing);
            let mut row = Snapshot::Fresh(Default::default());
            feed.publish(&row);
            if let Snapshot::Fresh(data) = &mut row {
                data.insert("recording_parent".into(), "only in archive".into());
            }
            assert_ne!(feed.read(), row);
            feed.slot.lock().unwrap().frame.as_mut().unwrap().0 -= Duration::from_secs(9);
            assert_eq!(feed.read(), Snapshot::Stale);
            feed.publish(&Snapshot::Inactive);
            assert_eq!(feed.read(), Snapshot::Inactive);
        }
        #[test]
        fn wakeups_coalesce_without_missing_a_change_before_wait() {
            let latest = Latest::default();
            latest.publish(&Snapshot::Inactive);
            latest.publish(&Snapshot::Fresh(Default::default()));
            assert!(latest.wait(Duration::ZERO));
            assert_eq!(latest.read(), Snapshot::Fresh(Default::default()));
            latest.publish(&Snapshot::Fresh(Default::default()));
            assert!(!latest.wait(Duration::ZERO));
            std::thread::scope(|s| {
                s.spawn(|| latest.publish(&Snapshot::Inactive));
                assert!(latest.wait(Duration::from_secs(2)));
                assert_eq!(latest.read(), Snapshot::Inactive);
                assert!(!latest.wait(Duration::ZERO));
            });
        }
        #[test]
        fn standalone_renderer_does_not_start_a_recorder() {
            let tmp = crate::library::tests::Temp::new();
            let stop = AtomicBool::new(false);
            session(&tmp.0.join("missing"), false, &stop, |feed| {
                assert_eq!(feed.read(), Snapshot::Missing);
                assert!(!feed.wait(Duration::ZERO));
                Ok(())
            })
            .unwrap();
            assert!(!stop.load(Ordering::Relaxed));
        }
    }
}

#[cfg(any(target_os = "linux", windows))]
pub(crate) use session::Feed;
#[cfg(any(target_os = "linux", windows))]
pub use session::session;

#[cfg(any(windows, target_os = "linux"))]
pub(crate) use session::with_profile;
