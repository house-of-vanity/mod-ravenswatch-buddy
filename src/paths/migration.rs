use super::*;
use std::{io, path::Path};

// Publish only complete files. A retry must distinguish our earlier copies from conflicts.
fn digest(file: &Path) -> Result<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    io::copy(&mut fs::File::open(file)?, &mut hash)?;
    Ok(hash.finalize())
}

fn directory(path: &Path) -> Result<()> {
    if path.is_symlink() {
        return Err(format!("Linked migration directory: {}", path.display()).into());
    }
    fs::create_dir_all(path)?;
    Ok(())
}

fn copy(src: &Path, dst: &Path) -> Result<()> {
    if src.is_symlink() || dst.is_symlink() {
        return Err(format!("Cannot migrate linked path {}", src.display()).into());
    }
    if !src.try_exists()? {
        return Ok(());
    }
    if src.is_dir() {
        directory(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy(&entry.path(), &dst.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if !src.is_file() {
        return Err(format!("Unexpected file {}", src.display()).into());
    }
    let expected = digest(src)?;
    if dst.try_exists()? {
        if dst.is_file() && digest(dst)? == expected {
            return Ok(());
        }
        return Err(format!(
            "Migration conflict at {}. Both copies preserved.",
            dst.display()
        )
        .into());
    }
    let tmp = dst.with_file_name(format!(
        ".migrate-{}-{}",
        std::process::id(),
        library::stamp()
    ));
    let result = (|| -> Result<()> {
        let mut source = fs::File::open(src)?;
        let mut options = fs::File::options();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut target = options.open(&tmp)?;
        io::copy(&mut source, &mut target)?;
        target.set_modified(source.metadata()?.modified()?)?;
        target.sync_all()?;
        drop(target);
        if digest(&tmp)? != expected {
            return Err(format!("Migration verification failed for {}", src.display()).into());
        }
        fs::rename(&tmp, dst)?;
        #[cfg(unix)]
        fs::File::open(dst.parent().ok_or("Missing destination directory")?)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn text(path: &Path) -> Result<Option<String>> {
    if path.is_symlink() {
        return Err("Cannot migrate linked settings".into());
    }
    match fs::read_to_string(path) {
        Ok(value) => Ok(Some(value.trim().to_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl Paths {
    pub fn prepare(&self) -> Result<()> {
        let marker = self.data.join(".layout-v1");
        if marker.try_exists()? {
            return Ok(());
        }
        directory(&self.data)?;
        // The launcher, recorder and viewer can all arrive during the first launch.
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.data.join(".migration.lock"))?;
        lock.lock()?;
        if marker.try_exists()? {
            return Ok(());
        }
        let old = &self.legacy;
        if old.is_symlink() {
            return Err("Legacy library is linked. Check its location before migration.".into());
        }
        let legacy_lock = match fs::File::options()
            .read(true)
            .write(true)
            .open(old.join("capture.lock"))
        {
            Ok(f) => Some(f),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        if let Some(lock) = legacy_lock.as_ref() {
            lock.try_lock()
                .map_err(|_| "Close the previous Buddy recorder before migration")?;
        }
        if old.join("restore-pending.json").try_exists()? {
            return Err(
                "Finish the interrupted restore in the previous Buddy version first".into(),
            );
        }
        #[cfg(unix)]
        let mut remote_locks = Vec::new();
        let mut retired = Vec::new();
        let mut empty = Vec::new();
        let mut staged = Vec::new();
        let mut stage = |from: &Path, to: &Path| -> Result<()> {
            if to.starts_with(from) || from.starts_with(to) {
                return Err("Overlapping Buddy migration folders".into());
            }
            copy(from, to)?;
            if from.try_exists()? {
                staged.push((from.to_owned(), to.to_owned()));
            }
            Ok(())
        };
        if old.join("launch.log").is_file() {
            directory(&self.logs)?;
            stage(
                &old.join("launch.log"),
                &self.logs.join("previous-launch.log"),
            )?;
        }
        let dest = self.library();
        directory(&dest)?;
        for name in [
            "recordings",
            "checkpoints",
            "favorites.json",
            "library.json",
            "continuation",
            "restored-save",
        ] {
            stage(&old.join(name), &dest.join(name))?;
        }
        if old != &self.data {
            for name in ["imports", "all-devices"] {
                stage(&old.join(name), &self.data.join(name))?;
            }
        }
        if old.is_dir() {
            for entry in fs::read_dir(old)? {
                let entry = entry?;
                let name = entry.file_name();
                let file = name.to_string_lossy();
                if file.starts_with("position-") && file.ends_with(".json") {
                    let dir = self.state.join("positions");
                    directory(&dir)?;
                    stage(&entry.path(), &dir.join(name))?;
                }
            }
        }
        let remote = old.join("remote");
        if remote.is_symlink() {
            return Err("Legacy devices directory is linked".into());
        }
        if remote.is_dir() {
            directory(&self.devices())?;
            for host in fs::read_dir(&remote)? {
                let host = host?;
                if !host.file_type()?.is_dir()
                    || host.file_name().to_string_lossy().starts_with('.')
                {
                    continue;
                }
                #[cfg(unix)]
                if let Ok(file) = fs::File::options()
                    .write(true)
                    .open(host.path().join(".refresh.lock"))
                {
                    file.try_lock()
                        .map_err(|_| "Close the previous Buddy viewer before migration")?;
                    remote_locks.push(file);
                }
                let device = self.devices().join(host.file_name());
                directory(&device)?;
                for name in [
                    "recordings",
                    "checkpoints",
                    ".synced-files",
                    "favorites.json",
                    "library.json",
                ] {
                    stage(&host.path().join(name), &device.join(name))?;
                }
                let art = host.path().join(".art");
                if art.is_dir() && !art.is_symlink() {
                    artwork::import(&art, &self.artwork())?;
                    retired.push(art);
                }
                empty.push(host.path());
            }
            empty.push(remote);
        }
        if !self.settings_path().try_exists()? {
            let mut s = self.settings()?;
            s.desktop.source = text(&old.join("desktop-source"))?.unwrap_or_default();
            s.desktop.servers =
                text(&old.join("desktop-servers"))?.map(|t| t.lines().map(String::from).collect());
            s.overlay.screenshots_directory = text(&self.config.join("screenshots-dir"))?
                .filter(|x| !x.is_empty())
                .map(PathBuf::from);
            if !s.desktop.source.is_empty()
                || s.desktop.servers.is_some()
                || s.overlay.screenshots_directory.is_some()
            {
                self.save_settings(&s)?;
                for path in [
                    old.join("desktop-source"),
                    old.join("desktop-servers"),
                    self.config.join("screenshots-dir"),
                ] {
                    if path.is_file() {
                        retired.push(path);
                    }
                }
            }
        }
        // Publish the complete layout before retiring old files. Never adopt it twice.
        library::atomic(&marker, b"1\n")?;
        for (src, dst) in staged {
            if let Err(e) = retire(&src, &dst) {
                eprintln!("Kept legacy data in {}: {e}", src.display());
            }
        }
        for path in retired {
            let result = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
            if let Err(e) = result {
                eprintln!("Could not retire {}: {e}", path.display());
            }
        }
        #[cfg(unix)]
        drop(remote_locks);
        for dir in empty {
            let _ = fs::remove_file(dir.join(".refresh.lock"));
            let _ = fs::remove_dir(dir);
        }
        drop(legacy_lock);
        let _ = fs::remove_file(old.join("capture.lock"));
        if old != &self.data {
            let _ = fs::remove_dir(old);
        }
        Ok(())
    }
}

// Recheck each source before removing it, including on a retry after an interrupted copy.
fn retire(src: &Path, dst: &Path) -> Result<()> {
    if src.is_symlink() || dst.is_symlink() {
        return Err("Linked path".into());
    }
    if src.is_dir() {
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            retire(&entry.path(), &dst.join(entry.file_name()))?;
        }
        fs::remove_dir(src)?;
    } else if src.is_file() && dst.is_file() && digest(src)? == digest(dst)? {
        fs::remove_file(src)?;
    } else {
        return Err("File changed during migration".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::Temp;

    fn put(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn move_once_keep_dates_settings_and_unmanaged_files() {
        let tmp = Temp::new();
        let mut paths = Paths::isolated(tmp.0.join("New home"));
        paths.legacy = tmp.0.join("Old");
        let old = &paths.legacy;
        for (src, dst) in [
            ("recordings/run.jsonl", "library/recordings/run.jsonl"),
            (
                "checkpoints/1/profile.ob",
                "library/checkpoints/1/profile.ob",
            ),
            ("favorites.json", "library/favorites.json"),
            ("continuation", "library/continuation"),
            ("restored-save", "library/restored-save"),
            ("all-devices/favorites.json", "all-devices/favorites.json"),
            ("imports/key/favorites.json", "imports/key/favorites.json"),
            ("remote/a/.synced-files", "devices/a/.synced-files"),
            ("remote/a/favorites.json", "devices/a/favorites.json"),
            (
                "remote/a/recordings/1.jsonl.zst",
                "devices/a/recordings/1.jsonl.zst",
            ),
            ("position-1.json", "state/positions/position-1.json"),
            ("launch.log", "logs/previous-launch.log"),
        ] {
            put(&old.join(src), dst.as_bytes());
        }
        let date = old
            .join("recordings/run.jsonl")
            .metadata()
            .unwrap()
            .modified()
            .unwrap();
        put(&old.join("desktop-source"), b"ssh://a");
        put(&old.join("desktop-servers"), b"a\nb\n");
        put(&old.join("preserved/run"), b"manual");
        put(&paths.config.join("screenshots-dir"), b"/my shots\n");
        paths.prepare().unwrap();
        assert_eq!(fs::read_dir(old).unwrap().count(), 1);
        assert!(old.join("preserved/run").is_file());
        assert_eq!(
            paths
                .library()
                .join("recordings/run.jsonl")
                .metadata()
                .unwrap()
                .modified()
                .unwrap(),
            date
        );
        let settings = paths.settings().unwrap();
        assert_eq!(settings.desktop.servers.unwrap(), ["a", "b"]);
        assert_eq!(settings.desktop.source, "ssh://a");
        assert_eq!(
            settings.overlay.screenshots_directory.unwrap(),
            PathBuf::from("/my shots")
        );
        let device = paths.devices().join("a");
        assert!(device.join(".synced-files").exists());
        assert!(device.join("favorites.json").exists());
        assert!(paths.library().join("checkpoints/1/profile.ob").exists());
        fs::remove_dir_all(&device).unwrap();
        put(&old.join("remote/a/recordings/later.jsonl"), b"stale");
        paths.prepare().unwrap();
        assert!(!device.exists());
    }

    #[test]
    fn portable_migration_retries_without_overwriting_a_different_recording() {
        let tmp = Temp::new();
        let paths = Paths::isolated(tmp.0.clone());
        let old = tmp.0.join("recordings/one.jsonl");
        let new = paths.library().join("recordings/one.jsonl");
        put(&old, b"old");
        put(&new, b"new");
        assert!(paths.prepare().is_err());
        assert_eq!(fs::read(&old).unwrap(), b"old");
        assert_eq!(fs::read(&new).unwrap(), b"new");
        assert!(!paths.data.join(".layout-v1").exists());
        put(&new, b"old");
        paths.prepare().unwrap();
        assert!(!old.exists());
        assert_eq!(fs::read(new).unwrap(), b"old");
    }

    #[test]
    fn busy_recorder_and_unfinished_restore_block_migration() {
        let tmp = Temp::new();
        let paths = Paths::isolated(tmp.0.clone());
        let lock = fs::File::create(tmp.0.join("capture.lock")).unwrap();
        lock.lock().unwrap();
        assert!(paths.prepare().is_err());
        drop(lock);
        put(&tmp.0.join("restore-pending.json"), b"pending");
        assert!(paths.prepare().is_err());
        assert!(!paths.data.join(".layout-v1").exists());
        fs::remove_file(tmp.0.join("restore-pending.json")).unwrap();
        paths.prepare().unwrap();
    }

    #[test]
    fn devices_share_art_and_can_repair_missing_or_broken_icons() {
        let tmp = Temp::new();
        let paths = Paths::isolated(tmp.0.clone());
        let mut texture = vec![0u8; 1800];
        texture[20..29].copy_from_slice(b"oCTexture");
        for (i, n) in [
            (137, 40u32),
            (141, 40),
            (149, 5),
            (153, 1600),
            (157, 1600),
            (1796, 0xaabb2222),
        ] {
            texture[i..i + 4].copy_from_slice(&n.to_le_bytes());
        }
        for host in ["a", "b"] {
            let art = tmp.0.join("remote").join(host).join(".art");
            let mut map = artwork::Map::new();
            for name in ["shared", host] {
                let key = format!("Jd/{host}-{name}");
                put(&artwork::textures(&art).join(&key), &texture);
                map.insert(key, format!("Ui/{name}.png.Texture.dxt"));
            }
            artwork::publish(&art, &map).unwrap();
        }
        paths.prepare().unwrap();
        let root = paths.artwork();
        assert_eq!(artwork::index(&root).len(), 3);
        let files = artwork::textures(&root).join("Jd");
        assert_eq!(fs::read_dir(&files).unwrap().count(), 3);
        let shared = artwork::textures(&root).join(artwork::key("Ui/shared.png.Texture.dxt"));
        put(&shared, b"bad");
        assert_eq!(artwork::index(&root).len(), 2);
        fs::remove_file(shared).unwrap();
        assert_eq!(artwork::index(&root).len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn ssh_uses_exactly_one_root_even_if_old_files_are_preserved() {
        let tmp = Temp::new();
        let old = tmp.0.join(".local/state/ravenswatch-overlay");
        let new = tmp.0.join("Custom Data/ravenswatch-buddy");
        put(&old.join("sample"), b"old");
        put(&new.join("library/sample"), b"new");
        let read = || {
            let output = std::process::Command::new("/bin/sh")
                .env_clear()
                .env("HOME", &tmp.0)
                .env("XDG_DATA_HOME", tmp.0.join("Custom Data"))
                .env("XDG_STATE_HOME", "relative")
                .args([
                    "-c",
                    concat!(include_str!("../desktop/remote.sh"), "\ncat sample"),
                ])
                .output()
                .unwrap();
            assert!(output.status.success());
            output.stdout
        };
        assert_eq!(read(), b"old");
        put(&new.join(".layout-v1"), b"1");
        assert_eq!(read(), b"new");
    }
}
