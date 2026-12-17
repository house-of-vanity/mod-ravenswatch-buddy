use crate::{Event, LiveProfile, Result, Snapshot, coach::Row, vault};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub fn root() -> Result<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
        .ok_or("Missing home directory")?;
    Ok(base.join("ravenswatch-overlay"))
}

pub fn reader(path: &Path) -> Result<Box<dyn BufRead>> {
    let file = File::open(path)?;
    if path.extension().is_some_and(|e| e == "zst") {
        Ok(Box::new(BufReader::new(zstd::Decoder::new(file)?)))
    } else {
        Ok(Box::new(BufReader::new(file)))
    }
}

pub fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S-%6f").to_string()
}

pub fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_file_name(format!(".buddy-{}-{}", std::process::id(), stamp()));
    let mut f = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| -> Result<()> {
        f.write_all(data)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        File::open(path.parent().ok_or("Missing directory")?)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub favorites: BTreeSet<String>,
    pub runs: usize,
    pub saves: usize,
}
impl Settings {
    pub fn read(root: &Path) -> Result<Self> {
        match fs::read(root.join("library.json")) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    #[cfg(feature = "desktop")]
    pub fn write(&self, root: &Path) -> Result<()> {
        fs::create_dir_all(root)?;
        atomic(
            &root.join("library.json"),
            &serde_json::to_vec_pretty(self)?,
        )
    }
}

pub fn trim(root: &Path) -> Result<()> {
    let settings = Settings::read(root)?;
    for (folder, limit) in [
        ("recordings", settings.runs),
        ("checkpoints", settings.saves),
    ] {
        if !matches!(limit, 10 | 50 | 100 | 500) {
            continue;
        }
        let dir = root.join(folder);
        if !dir.is_dir() {
            continue;
        }
        let mut entries = Vec::new();
        for entry in fs::read_dir(dir)? {
            let e = entry?;
            let ty = e.file_type()?;
            let name = e.file_name().to_string_lossy().to_string();
            let id = name.strip_suffix(".jsonl.zst").unwrap_or(&name);
            if settings.favorites.contains(id) {
                continue;
            }
            let run = folder == "recordings"
                && ty.is_file()
                && id.strip_prefix("run-").is_some_and(|s| {
                    chrono::NaiveDateTime::parse_from_str(s, "%Y%m%d-%H%M%S-%6f").is_ok()
                })
                && name.ends_with(".jsonl.zst");
            let checkpoint = folder == "checkpoints"
                && ty.is_dir()
                && name.starts_with("save-")
                && vault::managed(&e.path());
            if run || checkpoint {
                entries.push(e.path());
            }
        }
        entries.sort();
        for path in entries.into_iter().rev().skip(limit) {
            if folder == "recordings" {
                fs::remove_file(path)?;
            } else {
                vault::remove(&path)?;
            }
        }
    }
    Ok(())
}

fn compress(path: &Path) -> Result<()> {
    let output = path.with_extension("jsonl.zst");
    let tmp = path.with_extension("partial");
    let mut z = zstd::Encoder::new(File::create_new(&tmp)?, 6)?;
    z.include_checksum(true)?;
    let n = io::copy(&mut File::open(path)?, &mut z)?;
    z.finish()?.sync_all()?;
    if io::copy(&mut zstd::Decoder::new(File::open(&tmp)?)?, &mut io::sink())? != n {
        return Err("Compressed recording failed verification".into());
    }
    fs::hard_link(&tmp, &output)?;
    fs::remove_file(tmp)?;
    fs::remove_file(path)?;
    Ok(())
}

struct Session {
    path: PathBuf,
    file: File,
    start: Instant,
    last: Row,
}

impl Session {
    fn new(root: &Path) -> Result<Self> {
        let path = root
            .join("recordings")
            .join(format!("run-{}.jsonl", stamp()));
        let file = File::create_new(&path)?;
        Ok(Self {
            path,
            file,
            start: Instant::now(),
            last: Row::new(),
        })
    }
    fn finish(self) -> Result<()> {
        self.file.sync_all()?;
        drop(self.file);
        compress(&self.path)
    }
}

pub(crate) fn restarted(old: &Row, row: &Row) -> bool {
    let decreased = ["chapter", "level"].iter().any(|key| {
        let before = old.get(*key).and_then(|v| v.as_u64());
        let after = row.get(*key).and_then(|v| v.as_u64());
        matches!((before, after), (Some(a), Some(b)) if a > b)
    });
    decreased
        || ["hero_name", "combat_run"]
            .iter()
            .any(|key| matches!((old.get(*key),row.get(*key)),(Some(a),Some(b)) if a!=b))
}

pub fn capture(state: &Path) -> Result<()> {
    let root = root()?;
    fs::create_dir_all(root.join("recordings"))?;
    let lock = File::create(root.join("capture.lock"))?;
    lock.try_lock().map_err(|_| "Another recorder is active")?;
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    eprintln!("Automatic run recording ready");
    let mut profile = LiveProfile::default();
    let mut active: Option<Session> = None;
    let mut previous = None;
    let mut watcher = vault::Watcher::new(state);
    let mut last_seen = None;
    let (tx, rx) = std::sync::mpsc::channel::<Session>();
    let dest = root.clone();
    let worker = std::thread::spawn(move || {
        for session in rx {
            if let Err(e) = session.finish().and_then(|_| trim(&dest)) {
                eprintln!("Archive: {e}");
            }
        }
    });
    loop {
        let done = stop.load(Ordering::Relaxed);
        let sample = profile.sample(state).unwrap_or(Snapshot::Invalid);
        let fresh = match &sample {
            Snapshot::Fresh(r) => Some(r),
            _ => None,
        };
        let status = fresh.is_some_and(|r| r.contains_key("buddy_status"));
        if let Some(row) = fresh.filter(|r| r.contains_key("level") && !status) {
            if active.as_ref().is_some_and(|a| restarted(&a.last, row)) {
                tx.send(active.take().unwrap())?;
            }
            if active.is_none() {
                let session = Session::new(&root)?;
                eprintln!("Recording {}", session.path.display());
                active = Some(session);
                previous = None;
            }
            active.as_mut().unwrap().last = row.clone();
            last_seen = Some(Instant::now());
        }
        if let Some(row) = fresh {
            watcher.observe(row);
        }
        if let Some(a) = &mut active
            && previous.as_ref() != Some(&sample)
        {
            let ev = Event {
                version: 1,
                elapsed_ms: a.start.elapsed().as_millis() as u64,
                snapshot: sample,
            };
            writeln!(a.file, "{}", serde_json::to_string(&ev)?)?;
            previous = Some(ev.snapshot);
        }
        if let Err(e) = watcher.poll(&root, done) {
            eprintln!("Checkpoint: {e}");
        }
        if (done || status || last_seen.is_some_and(|t| t.elapsed() > Duration::from_secs(90)))
            && let Some(a) = active.take()
        {
            tx.send(a)?;
        }
        if done {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    drop(tx);
    worker.join().map_err(|_| "Archive worker failed")?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub struct Temp(pub PathBuf);
    impl Temp {
        pub fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "buddy-{}-{}-{}",
                std::process::id(),
                stamp(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn archive_reopens_and_keeps_unfinished_input_on_failure() {
        let tmp = Temp::new();
        let p = tmp.0.join("recording.jsonl");
        let body = "example recording\n".repeat(300);
        fs::write(&p, &body).unwrap();
        compress(&p).unwrap();
        assert!(!p.exists());
        let z = p.with_extension("jsonl.zst");
        assert_eq!(reader(&z).unwrap().lines().count(), 300);
        fs::write(&p, "another run").unwrap();
        assert!(compress(&p).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "another run");
    }

    #[test]
    fn retention_protects_manual_files_active_runs_and_favorites() {
        let tmp = Temp::new();
        let dir = tmp.0.join("recordings");
        fs::create_dir(&dir).unwrap();
        let id = |i| format!("run-20261217-120000-{i:06}");
        for i in 0..12 {
            fs::write(dir.join(format!("{}.jsonl.zst", id(i))), "").unwrap();
        }
        for f in ["run-manual.jsonl.zst", "run-20251001-120000-000000.jsonl"] {
            fs::write(dir.join(f), "").unwrap();
        }
        trim(&tmp.0).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 14);
        let settings = Settings {
            runs: 10,
            favorites: BTreeSet::from([id(0)]),
            ..Default::default()
        };
        atomic(
            &tmp.0.join("library.json"),
            &serde_json::to_vec(&settings).unwrap(),
        )
        .unwrap();
        trim(&tmp.0).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 13);
        assert!(!dir.join(format!("{}.jsonl.zst", id(1))).exists());
    }
}
