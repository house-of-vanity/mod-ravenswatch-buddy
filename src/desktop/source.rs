//! Library discovery is strictly local. Buddy syncs completed recordings into paired/.
use crate::{Result, library};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
pub const ALL_DEVICES: &str = "all://";
const SYNC_INDEX: &str = ".synced-files";
#[derive(Clone, Debug)]
pub struct Source {
    pub root: PathBuf,
    pub local: bool,
    pub all_devices: bool,
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() < 256
        && !host.starts_with('-')
        && !host.contains("..")
        && host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.@-".contains(&c))
        && host.split('@').count() <= 2
        && host
            .split('@')
            .all(|s| s.starts_with(|c: char| c.is_ascii_alphanumeric()))
}

fn valid_path(path: &str) -> bool {
    path.len() < 512
        && path.split('/').all(|part| {
            !part.starts_with(['.', '-'])
                && !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
        && match path.split('/').collect::<Vec<_>>().as_slice() {
            ["recordings", name] => {
                name.ends_with(".jsonl")
                    || name.ends_with(".jsonl.zst")
                    || (name.starts_with("recovered-") && name.ends_with(".pauses.json"))
            }
            ["checkpoints", _, file] => file.ends_with(".ob") || *file == "summary.json",
            _ => false,
        }
}

// Normalize only explicit folder picks. Never search for other libraries.
fn selected_library(root: PathBuf) -> PathBuf {
    if root.ends_with("recordings")
        && root.is_dir()
        && !root.is_symlink()
        && let Some(parent) = root.parent().filter(|p| !p.as_os_str().is_empty())
    {
        return parent.to_owned();
    }
    for candidate in [
        root.clone(),
        root.join("library"),
        root.join("Data/library"),
    ] {
        if !candidate.is_symlink()
            && ["recordings", "checkpoints"]
                .iter()
                .any(|name| candidate.join(name).is_dir())
        {
            return candidate;
        }
    }
    root
}

#[test]
fn explicit_folder_accepts_portable_data_and_recordings() {
    let tmp = library::tests::Temp::new();
    let lib = tmp.0.join("Data/library");
    fs::create_dir_all(lib.join("recordings")).unwrap();
    for dir in [
        tmp.0.clone(),
        tmp.0.join("Data"),
        lib.clone(),
        lib.join("recordings"),
    ] {
        assert_eq!(selected_library(dir), lib);
    }
    fs::create_dir(tmp.0.join("recordings")).unwrap();
    assert_eq!(selected_library(tmp.0.clone()), tmp.0);
}

impl Source {
    pub fn can_restore(&self) -> bool {
        self.local && cfg!(target_os = "linux")
    }

    pub fn new(value: Option<&str>) -> Result<Self> {
        let paths = crate::paths::current()?;
        let value = value.map(str::trim).unwrap_or_default();
        if value.is_empty() || value == ALL_DEVICES {
            return Ok(Self {
                root: if value.is_empty() {
                    paths.library()
                } else {
                    paths.data.clone()
                },
                local: value.is_empty(),
                all_devices: value == ALL_DEVICES,
            });
        }
        if value.contains("://") {
            return Err("Choose a local folder or All Devices".into());
        }
        let root = selected_library(paths.resolve_import(PathBuf::from(value)));
        if !root.is_dir() {
            return Err("Library folder not found".into());
        }
        Ok(Self {
            root,
            local: false,
            all_devices: false,
        })
    }
}
// A live cache entry can end in the middle of the final JSON line.
pub(super) fn archived_prefix(raw: &Path, archive: &Path) -> Result<bool> {
    use std::io::{self, Read};
    let mut plain = library::reader(raw)?;
    let mut decoded = library::reader(archive)?.take((512 << 20) + 1);
    let mut buf = [0; 16384];
    let mut other = [0; 16384];
    loop {
        let n = plain.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if decoded.read_exact(&mut other[..n]).is_err() || buf[..n] != other[..n] {
            return Ok(false);
        }
    }
    // Read through the checksum before discarding the partial copy.
    let tail = io::copy(&mut decoded, &mut io::sink());
    Ok(decoded.limit() > 0
        && tail.is_ok_and(|rest| rest == 0 || raw.extension().is_some_and(|ext| ext == "jsonl")))
}

pub fn caches(root: &Path) -> Vec<PathBuf> {
    let Ok(paths) = crate::paths::current() else {
        return Vec::new();
    };
    if paths.data == root {
        device_dirs(paths)
    } else {
        device_dirs(&crate::paths::Paths::isolated(root.to_owned()))
    }
}
fn device_dirs(paths: &crate::paths::Paths) -> Vec<PathBuf> {
    let remote = paths.devices();
    if remote.is_symlink() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(remote) else {
        return Vec::new();
    };
    // With no saved list, CLI-only libraries still discover their downloaded hosts.
    let saved = paths.settings().ok().and_then(|s| s.desktop.servers);
    let mut caches: Vec<_> = entries
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|ty| ty.is_dir())
                && e.file_name().to_str().is_some_and(|host| {
                    valid_host(host)
                        && saved
                            .as_ref()
                            .is_none_or(|list| list.iter().any(|h| h == host))
                })
        })
        .map(|e| e.path())
        .collect();
    caches.sort();
    caches
}

pub fn review_files(root: &Path, all_devices: bool) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if all_devices {
        collect_library(&root.join("library"), &mut files)?;
        let paired = root.join("paired");
        if !paired.is_symlink()
            && let Ok(entries) = fs::read_dir(&paired)
        {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|t| t.is_dir())
                    && entry.file_name().to_str().is_some_and(|id| {
                        id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                {
                    collect_library(&entry.path(), &mut files)?;
                }
            }
        }
        for device in caches(root) {
            if let Err(e) = collect_library(&device, &mut files) {
                eprintln!("Library in {}: {e}", device.display());
            }
        }
    } else {
        collect_library(root, &mut files)?;
    }
    Ok(files)
}

fn collect_library(root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let listing = match fs::read_to_string(root.join(SYNC_INDEX)) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let listed = listing
        .as_ref()
        .map(|s| s.lines().collect::<std::collections::HashSet<_>>());
    let mut add = |dir: &str, file: fs::DirEntry| -> Result<()> {
        let name = file.file_name();
        let Some(name) = name.to_str() else {
            return Ok(());
        };
        let rel = format!("{dir}/{name}");
        if valid_path(&rel)
            && !name.ends_with(".json")
            && !name.ends_with("_Temp.ob")
            && listed
                .as_ref()
                .is_none_or(|names| names.contains(rel.as_str()))
            && file.file_type()?.is_file()
        {
            files.push(file.path());
        }
        Ok(())
    };
    for name in ["recordings", "checkpoints"] {
        let dir = root.join(name);
        if dir.is_symlink() || !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if name == "recordings" {
                add(name, entry)?;
            } else if entry.file_type()?.is_dir() {
                let folder = entry.file_name();
                let Some(folder) = folder.to_str() else {
                    continue;
                };
                if folder.starts_with(['.', '-']) {
                    continue;
                }
                let prefix = format!("{name}/{folder}");
                for profile in fs::read_dir(entry.path())? {
                    add(&prefix, profile?)?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_recordings_folder_or_portable_root_and_lists_paired_devices() {
        let tmp = crate::library::tests::Temp::new();
        let lib = tmp.0.join("Data/library");
        fs::create_dir_all(lib.join("recordings")).unwrap();
        for root in [&tmp.0, &tmp.0.join("Data"), &lib, &lib.join("recordings")] {
            assert_eq!(selected_library(root.clone()), lib);
        }
        let peer = tmp.0.join("paired").join("a".repeat(64)).join("recordings");
        fs::create_dir_all(&peer).unwrap();
        let run = peer.join("run-20261223-013000-123456.jsonl.zst");
        fs::write(&run, []).unwrap();
        assert_eq!(review_files(&tmp.0, true).unwrap(), [run]);
        assert!(review_files(&tmp.0, false).unwrap().is_empty());
    }

    #[test]
    fn legacy_sources_cannot_initiate_connections() {
        assert!(Source::new(Some("ssh://player@box")).is_err());
        assert!(Source::new(Some("player@unknown-host")).is_err());
        let all = Source::new(Some(ALL_DEVICES)).unwrap();
        assert!(all.all_devices && !all.can_restore());
        assert!(!valid_path("recordings/../../key.jsonl"));
    }

    #[test]
    fn historical_cache_stays_readable_offline() {
        let tmp = crate::library::tests::Temp::new();
        let paths = crate::paths::Paths::isolated(tmp.0.clone());
        let folder = paths.devices().join("old/recordings");
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("run-20261223-013000-123456.jsonl.zst");
        fs::write(&file, []).unwrap();
        assert_eq!(review_files(&tmp.0, true).unwrap(), [file]);
    }
    #[cfg(unix)]
    #[test]
    fn discovery_never_follows_archive_links() {
        use std::os::unix::fs::symlink;
        let temp = library::tests::Temp::new();
        let archive = temp.0.join("archive");
        fs::create_dir(&archive).unwrap();
        fs::write(archive.join("old.jsonl"), b"old").unwrap();
        fs::write(archive.join("Profile_1.ob"), b"old").unwrap();
        symlink(&archive, temp.0.join("recordings")).unwrap();
        let checkpoints = temp.0.join("checkpoints");
        fs::create_dir(&checkpoints).unwrap();
        symlink(&archive, checkpoints.join("save")).unwrap();
        assert!(review_files(&temp.0, false).unwrap().is_empty());
    }
}
