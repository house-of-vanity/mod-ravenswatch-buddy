use crate::{Result, library, paths::artwork};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

pub const ALL_DEVICES: &str = "all://";
const SYNC_INDEX: &str = ".synced-files";
const MAX_SSH_METADATA_BYTES: u64 = 16 << 20;
const MAX_SYNC_BYTES: u64 = 512 << 20;
const MAX_SYNC_FILES: usize = 128;
const MAX_LIBRARY_CACHE_BYTES: u64 = 8 << 30;
const MAX_ART_CACHE_BYTES: u64 = 128 << 20;
const MAX_ART_BATCH_BYTES: u64 = 64 << 20;

fn read_ssh_response(input: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(format!("SSH response exceeded its {limit}-byte limit").into());
    }
    Ok(bytes)
}

fn cached_bytes(dir: &Path) -> io::Result<u64> {
    let mut total = 0u64;
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        match dir.symlink_metadata() {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_file() {
                total = total.saturating_add(entry.metadata()?.len());
            } else if kind.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    Ok(total)
}

struct CacheLock(fs::File);

impl Drop for CacheLock {
    fn drop(&mut self) {
        // Release immediately, even if another thread just spawned a child.
        let _ = self.0.unlock();
    }
}

fn lock_cache(dir: &Path) -> Result<CacheLock> {
    fs::create_dir_all(dir)?;
    #[cfg(not(windows))]
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(".refresh.lock"))?;
    // Windows refuses to rename a directory containing an open lock file.
    #[cfg(windows)]
    let lock = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
        let path = dir.canonicalize()?;
        let key = blake3::hash(path.as_os_str().as_encoded_bytes());
        fs::File::options()
            .write(true)
            .create_new(true)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(path.with_file_name(format!(".{key}.lock")))?
    };
    lock.try_lock()
        .map_err(|error| format!("Cannot lock the remote library cache: {error}"))?;
    Ok(CacheLock(lock))
}

#[cfg(windows)]
fn system_ssh() -> Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::{
        Foundation::MAX_PATH, System::SystemInformation::GetSystemDirectoryW,
    };

    let mut buffer = [0; MAX_PATH as usize];
    // SAFETY: The buffer is writable for the supplied number of UTF-16 units.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), MAX_PATH) } as usize;
    if len == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if len >= buffer.len() {
        return Err("The Windows system directory path is too long".into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..len]))
        .join("OpenSSH")
        .join("ssh.exe"))
}

#[derive(Clone, Debug)]
pub struct Source {
    pub root: PathBuf,
    pub host: Option<String>,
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

#[derive(Clone, Default)]
pub struct Servers(pub Vec<String>);

impl Servers {
    pub fn load() -> Self {
        let mut servers = Self::default();
        if let Ok(settings) = crate::paths::current().and_then(|p| p.settings()) {
            for host in settings.desktop.servers.unwrap_or_default() {
                servers.add(&host);
            }
        }
        servers
    }

    pub fn forget(
        &mut self,
        paths: &crate::paths::Paths,
        host: &str,
        active: &Source,
    ) -> Result<()> {
        if !valid_host(host)
            || !self.0.iter().any(|entry| entry == host)
            || active.host.as_deref() == Some(host)
        {
            return Err("Select another library before forgetting this server".into());
        }
        let remote = paths.devices();
        let dir = remote.join(host);
        if remote.is_symlink() || dir.is_symlink() {
            return Err("Cannot remove a linked cache directory".into());
        }
        if dir.try_exists()? {
            let path = dir.canonicalize()?;
            if !dir.is_dir()
                || path.parent() != Some(remote.canonicalize()?.as_path())
                || active
                    .root
                    .canonicalize()
                    .is_ok_and(|p| p.starts_with(&path))
                || self.0.iter().any(|other| {
                    other != host && remote.join(other).canonicalize().is_ok_and(|p| p == path)
                })
            {
                return Err("Cache directory is shared or in use".into());
            }
            // A previous library worker may still be finishing an SSH refresh.
            let lock = lock_cache(&dir)?;
            let retired = remote.join(format!(".forget-{}", std::process::id()));
            if retired.try_exists()? {
                return Err("A previous cache cleanup is incomplete".into());
            }
            fs::rename(&dir, &retired)?;
            drop(lock);
            if let Err(e) = fs::remove_dir_all(&retired) {
                fs::rename(&retired, &dir)?;
                return Err(e.into());
            }
        }
        self.0.retain(|entry| entry != host);
        let mut settings = paths.settings()?;
        settings.desktop.servers = Some(self.0.clone());
        paths.save_settings(&settings)?;
        Ok(())
    }

    pub fn add(&mut self, host: &str) {
        if valid_host(host) && !self.0.iter().any(|entry| entry == host) {
            self.0.push(host.to_owned());
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct SyncReport {
    pub updated: usize,
    pub(super) oversized: usize,
    pub(super) full: usize,
    pub(super) deferred: usize,
    pub(super) changed: usize,
    pub(super) invalid: usize,
}

impl SyncReport {
    pub fn warning(&self) -> Option<String> {
        let parts = [
            (self.oversized, "over 512 MiB"),
            (self.full, "blocked by the 8 GiB cache limit"),
            (self.deferred, "deferred until the next refresh"),
            (self.changed, "changed during transfer"),
            (self.invalid, "invalid archives · retrying on refresh"),
        ]
        .into_iter()
        .filter(|(count, _)| *count != 0)
        .map(|(count, why)| format!("{count} {why}"))
        .collect::<Vec<_>>();
        (!parts.is_empty()).then(|| parts.join(" · "))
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
                host: None,
                local: value.is_empty(),
                all_devices: value == ALL_DEVICES,
            });
        }
        if value.starts_with("ssh://") || (valid_host(value) && !Path::new(value).is_dir()) {
            let host = value.strip_prefix("ssh://").unwrap_or(value);
            if !valid_host(host) {
                return Err("Enter a trusted SSH alias or user@host".into());
            }
            return Ok(Self {
                root: paths.devices().join(host),
                host: Some(host.to_owned()),
                local: false,
                all_devices: false,
            });
        }
        let root = selected_library(paths.resolve_import(PathBuf::from(value)));
        if !root.is_dir() {
            return Err("Library folder not found".into());
        }
        Ok(Self {
            root,
            host: None,
            local: false,
            all_devices: false,
        })
    }

    pub(super) fn ssh(host: &str, script: &str, limit: u64) -> Result<Vec<u8>> {
        #[cfg(not(windows))]
        let ssh = "ssh";
        #[cfg(windows)]
        let ssh = {
            let path = system_ssh()?;
            if !path.is_file() {
                return Err(
                    "Add server on Windows requires the Windows OpenSSH Client optional feature"
                        .into(),
                );
            }
            path
        };
        let mut command = Command::new(ssh);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let mut child = command
            .args([
                "-T",
                "-oBatchMode=yes",
                "-oStrictHostKeyChecking=yes",
                "-oConnectTimeout=6",
                "-oServerAliveInterval=5",
                "-oServerAliveCountMax=2",
                "-oForwardAgent=no",
                "-oClearAllForwardings=yes",
                "--",
                host,
            ])
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().expect("piped SSH output");
        let mut stderr = child.stderr.take().expect("piped SSH diagnostics");
        std::thread::scope(|scope| {
            let diagnostics = scope.spawn(move || -> io::Result<Vec<u8>> {
                let mut bytes = Vec::new();
                stderr.by_ref().take(4096).read_to_end(&mut bytes)?;
                io::copy(&mut stderr, &mut io::sink())?;
                Ok(bytes)
            });
            let response = read_ssh_response(stdout, limit);
            if response.is_err() {
                let _ = child.kill();
            }
            let status = child.wait()?;
            let bytes = response?;
            let diagnostics = diagnostics.join().map_err(|_| "SSH diagnostics failed")??;
            if !status.success() {
                let message = String::from_utf8_lossy(&diagnostics);
                let message: String = message.trim().chars().take(180).collect();
                return Err(format!("SSH: {message}").into());
            }
            Ok(bytes)
        })
    }

    pub fn art(&self) -> Result<PathBuf> {
        use sha2::{Digest, Sha256};
        use std::collections::{BTreeMap, HashSet};
        let host = self.host.as_deref().ok_or("Missing SSH host")?;
        let root = crate::paths::current()?.artwork();
        let base = format!("game=$(\n{}) && cd \"$game\" && ", crate::steam::DISCOVER);
        let _lock = lock_cache(&root)?;
        let mut shared = artwork::index(&root);
        let marker = root.join("manifest");
        let catalog: HashSet<_> = crate::hud::icons::catalog()
            .into_values()
            .chain([
                "HUD/Object_Frame_00_Power_Up".into(),
                "HUD/AstralBonus_Frame".into(),
            ])
            .collect();
        // A matching asset map lets a second device skip the map and every texture.
        let mut names: Vec<_> = catalog.iter().collect();
        names.sort_unstable();
        let fingerprint = blake3::hash(&serde_json::to_vec(&names)?);
        let stock = r#"if test ! -f asset_map.json && test -f Ravenswatch.exe; then printf stock; exit; fi; "#;
        let mut cmd = format!("{base}{{ {stock}cat asset_map.json; }}");
        if let Ok(saved) = fs::read_to_string(&marker)
            && let Some((hash, stamp)) = saved.split_once(' ')
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && stamp == format!("{fingerprint} {}", shared.len())
            && !shared.is_empty()
        {
            cmd = format!(
                r#"{base}{{ {stock}if test "$(sha256sum asset_map.json)" != "{hash}  asset_map.json"; then cat asset_map.json; fi; }}"#
            );
        }
        let raw = Self::ssh(host, &cmd, MAX_SSH_METADATA_BYTES)?;
        if raw.is_empty() && !shared.is_empty() {
            return Ok(root);
        }
        let map: BTreeMap<String, String> = if raw == b"stock" {
            crate::hud::icons::stock_paths().into_iter().collect()
        } else {
            serde_json::from_slice(&raw)?
        };
        let mut files = BTreeMap::new();
        for (encoded, original) in map {
            let original = original.replace('\\', "/");
            let path = encoded.replace('\\', "/");
            if original
                .strip_prefix("Ui/")
                .and_then(|v| v.strip_suffix(".png.Texture.dxt"))
                .is_some_and(|s| catalog.contains(s))
                && artwork::safe(&path)
            {
                files.entry(original).or_insert(path);
            }
        }
        if files.is_empty() {
            return Err("No compatible game art".into());
        }
        let cache = artwork::textures(&root);
        fs::create_dir_all(cache.join("Jd"))?;
        let mut remaining = MAX_ART_CACHE_BYTES.saturating_sub(cached_bytes(&cache)?);
        let missing: Vec<_> = files
            .iter()
            .filter(|(name, _)| !shared.contains_key(&artwork::key(name)))
            .collect();
        for group in missing.chunks(100) {
            let paths = group
                .iter()
                .map(|(_, p)| format!("'{p}'"))
                .collect::<Vec<_>>()
                .join(" ");
            let bytes = Self::ssh(
                host,
                &format!(
                    r#"{base}cd DarkTalesResources/_Cooking && for f in {paths}; do if test -f "$f"; then stat -c %s -- "$f"; cat -- "$f"; else echo 0; fi; done"#
                ),
                MAX_ART_BATCH_BYTES.min(remaining),
            )?;
            remaining -= bytes.len() as u64;
            let mut cursor = bytes.as_slice();
            for &(name, _) in group {
                let end = cursor
                    .iter()
                    .position(|b| *b == 10)
                    .ok_or("Missing image header")?;
                let n = std::str::from_utf8(&cursor[..end])?.parse::<usize>()?;
                if n > 16 << 20 {
                    return Err("Icon exceeds limit".into());
                }
                let (pixels, rest) = cursor[end + 1..]
                    .split_at_checked(n)
                    .ok_or("Incomplete image data")?;
                cursor = rest;
                if crate::hud::icons::valid_texture(pixels) {
                    let key = artwork::key(name);
                    library::atomic(&cache.join(&key), pixels)?;
                    shared.insert(key, name.clone());
                }
            }
            artwork::publish(&root, &shared)?;
        }
        if files
            .keys()
            .all(|name| shared.contains_key(&artwork::key(name)))
        {
            let hash = Sha256::digest(&raw);
            library::atomic(
                &marker,
                format!("{hash:x} {fingerprint} {}", shared.len()).as_bytes(),
            )?;
        }
        Ok(root)
    }
    pub fn compact_cache(&self, verified: impl Fn(&Path) -> bool) -> Result<()> {
        if self.host.is_none() {
            return Ok(());
        }
        let dir = self.root.join("recordings");
        if !dir.is_dir() || dir.is_symlink() {
            return Ok(());
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            let Some(stamp) = name
                .to_str()
                .and_then(|n| n.strip_prefix("run-"))
                .and_then(|n| n.strip_suffix(".jsonl"))
            else {
                continue;
            };
            if !entry.file_type()?.is_file()
                || chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S-%6f").is_err()
            {
                continue;
            }
            let archive = path.with_extension("jsonl.zst");
            if archive.is_file()
                && !archive.is_symlink()
                && verified(&archive)
                && archived_prefix(&path, &archive)?
            {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    pub fn sync(&self) -> Result<SyncReport> {
        let Some(host) = &self.host else {
            return Ok(SyncReport::default());
        };
        let _lock = lock_cache(&self.root)?;
        let fetch = |script: &str, limit: u64| {
            Self::ssh(
                host,
                &format!(
                    r#"{}
{script}"#,
                    include_str!("remote.sh")
                ),
                limit,
            )
        };
        let list = fetch(
            r#"for d in recordings checkpoints; do
                depth=1
                if test "$d" = checkpoints; then depth=2; fi
                if test -d "$d"; then
                    find "$d" -mindepth "$depth" -maxdepth "$depth" -type f -printf '%T@ %s %p\n' || exit 1
                fi
            done"#,
            MAX_SSH_METADATA_BYTES,
        )?;
        self.download(&list, fetch)
    }

    fn download(
        &self,
        list: &[u8],
        fetch: impl Fn(&str, u64) -> Result<Vec<u8>>,
    ) -> Result<SyncReport> {
        let mut report = SyncReport::default();
        let mut attempts = 0;
        let mut remaining = MAX_SYNC_BYTES;
        let mut cached = cached_bytes(&self.root.join("recordings"))?
            .saturating_add(cached_bytes(&self.root.join("checkpoints"))?);
        let mut listed = Vec::new();
        for line in std::str::from_utf8(list)?.lines() {
            let mut fields = line.splitn(3, ' ');
            let (Some(t), Some(size), Some(rel)) = (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if !valid_path(rel) {
                continue;
            }
            listed.push(rel);
            let size = size.parse::<u64>()?;
            let modified = SystemTime::UNIX_EPOCH
                .checked_add(Duration::try_from_secs_f64(t.parse()?)?)
                .ok_or("Remote file modification time is out of range")?;
            let path = self.root.join(rel);
            let existing = path.symlink_metadata().ok().filter(|m| m.is_file());
            if existing.as_ref().is_some_and(|m| {
                m.len() == size
                    && m.modified().is_ok_and(|old| {
                        old.duration_since(modified)
                            .or_else(|_| modified.duration_since(old))
                            .is_ok_and(|d| d < Duration::from_millis(1))
                    })
            }) {
                continue;
            }
            // While a final archive is unavailable, keep the live copy in the index.
            let fallback = rel
                .strip_suffix(".jsonl.zst")
                .and_then(|_| rel.strip_suffix(".zst"))
                .filter(|raw| {
                    self.root
                        .join(raw)
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file())
                });
            if let Some(raw) = fallback {
                listed.push(raw);
            }
            if size > MAX_SYNC_BYTES {
                report.oversized += 1;
                continue;
            }
            if attempts == MAX_SYNC_FILES || size > remaining {
                report.deferred += 1;
                continue;
            }
            let projected = cached
                .saturating_sub(existing.map_or(0, |m| m.len()))
                .saturating_add(size);
            if projected > MAX_LIBRARY_CACHE_BYTES && projected > cached {
                report.full += 1;
                continue;
            }
            attempts += 1;
            remaining -= size;
            let data = fetch(&format!("head -c {size} -- '{rel}'"), size)?;
            if data.len() as u64 != size {
                report.changed += 1;
                continue;
            }
            if rel.ends_with(".jsonl.zst") {
                if let Err(e) = super::review::validate_archive(&data, &path.with_extension("")) {
                    report.invalid += 1;
                    eprintln!("Rejected recording {rel}: {e}");
                    continue;
                }
                if fallback.is_some() {
                    listed.pop();
                }
            }
            fs::create_dir_all(path.parent().unwrap())?;
            library::atomic(&path, &data)?;
            fs::File::options()
                .write(true)
                .open(&path)?
                .set_modified(modified)?;
            report.updated += 1;
            cached = projected;
        }
        // A moved file may still be cached. Keep the last host listing for offline scans.
        listed.sort_unstable();
        listed.dedup();
        let names = listed.join("\n");
        let index = self.root.join(SYNC_INDEX);
        if fs::read_to_string(&index).as_ref().ok() != Some(&names) {
            library::atomic(&index, names.as_bytes())?;
        }
        Ok(report)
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
    fn ssh_responses_stop_at_one_byte_past_the_limit() {
        let mut input = io::Cursor::new(b"123456");
        assert!(read_ssh_response(&mut input, 3).is_err());
        assert_eq!(input.position(), 4);
        assert_eq!(read_ssh_response(&mut input, 2).unwrap(), b"56");
    }

    #[test]
    fn cache_accounting_includes_nested_files() {
        let temp = library::tests::Temp::new();
        assert_eq!(cached_bytes(&temp.0.join("missing")).unwrap(), 0);
        let checkpoint = temp.0.join("checkpoints/save-test");
        fs::create_dir_all(&checkpoint).unwrap();
        fs::write(checkpoint.join("summary.json"), b"metadata").unwrap();
        fs::write(temp.0.join("run.jsonl"), b"recording").unwrap();
        assert_eq!(cached_bytes(&temp.0).unwrap(), 17);
    }

    #[cfg(windows)]
    #[test]
    fn windows_ssh_uses_an_absolute_system_path() {
        let path = system_ssh().unwrap();
        assert!(path.is_absolute());
        assert!(path.ends_with(Path::new("OpenSSH").join("ssh.exe")));
    }

    #[test]
    fn aliases_and_saved_servers() {
        let mut servers = Servers::default();
        for address in [
            "example-server",
            "ssh://example-server",
            " example-server ",
            "deck@example-server",
        ] {
            let src = Source::new(Some(address)).unwrap();
            let host = src.host.unwrap();
            assert_eq!(
                src.root,
                crate::paths::current().unwrap().devices().join(&host)
            );
            servers.add(&host);
        }
        servers.add("-oInvalid");
        assert_eq!(servers.0, ["example-server", "deck@example-server"]);
        assert!(Source::new(Some(" ")).unwrap().local);
        let all = Source::new(Some(ALL_DEVICES)).unwrap();
        assert!(!all.local && all.all_devices && all.host.is_none() && !all.can_restore());
        assert_eq!(all.sync().unwrap(), SyncReport::default());
        assert!(Source::new(Some(".")).unwrap().host.is_none());
        assert!(Source::new(Some("ssh://-V")).is_err());
    }
    #[test]
    fn ssh_arguments() {
        for value in [
            "-V",
            "host;echo",
            "user@-oProxyCommand",
            "../escape",
            "a/b",
            "a@b@c",
            "",
        ] {
            assert!(!valid_host(value));
        }
        assert!(valid_host("player@game-box"));
        assert!(!valid_path("recordings/../../key.jsonl"));
        assert!(!valid_path("recordings/a'file.jsonl"));
        assert!(valid_path("checkpoints/save-12/Profile_1.ob"));
        assert!(valid_path("recordings/recovered-test.pauses.json"));
    }

    #[test]
    fn forgetting_removes_only_the_selected_cache_and_excludes_stale_hosts() {
        let tmp = library::tests::Temp::new();
        let root = &tmp.0;
        let active = Source {
            root: root.clone(),
            host: None,
            local: false,
            all_devices: true,
        };
        let paths = crate::paths::Paths::isolated(root.clone());
        let remote = paths.devices();
        fs::create_dir_all(paths.artwork()).unwrap();
        let dir = remote.join("old");
        let mut servers = Servers(vec!["old".into(), "other".into(), "empty".into()]);
        for host in ["old", "other", "stale"] {
            for file in [
                "recordings/test.jsonl",
                "checkpoints/test.ob",
                ".art/asset_map.json",
                "favorites",
            ] {
                let path = remote.join(host).join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, b"keep").unwrap();
            }
        }
        let lock = lock_cache(&dir).unwrap();
        assert!(servers.forget(&paths, "old", &active).is_err());
        drop(lock);
        assert!(
            servers
                .forget(
                    &paths,
                    "old",
                    &Source {
                        host: Some("old".into()),
                        ..active.clone()
                    }
                )
                .is_err()
        );
        assert!(servers.forget(&paths, "../other", &active).is_err());
        assert!(dir.join("favorites").is_file());
        servers.forget(&paths, "old", &active).unwrap();
        servers.forget(&paths, "empty", &active).unwrap();
        assert!(!dir.exists());
        assert!(paths.artwork().is_dir());
        assert_eq!(
            paths.settings().unwrap().desktop.servers.unwrap(),
            ["other"]
        );
        assert_eq!(caches(root), [remote.join("other")]);
        assert!(remote.join("other/favorites").is_file());
        assert!(remote.join("stale/recordings/test.jsonl").is_file());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(remote.join("other"), &dir).unwrap();
            servers.add("old");
            assert!(servers.forget(&paths, "old", &active).is_err());
            assert!(remote.join("other/favorites").is_file());
        }
    }

    const ROW:&[u8]=b"{\"version\":1,\"elapsed_ms\":1,\"snapshot\":{\"status\":\"fresh\",\"data\":{\"level\":2}}}\n";
    fn sample_archive() -> Vec<u8> {
        zstd::encode_all(ROW, 1).unwrap()
    }

    #[test]
    fn damaged_transfer_keeps_live_and_completed_history_until_retry() {
        let tmp = library::tests::Temp::new();
        let remote = Source {
            root: tmp.0.clone(),
            host: Some("deck".into()),
            local: false,
            all_devices: false,
        };
        let raw = tmp.0.join("recordings/game.jsonl");
        fs::create_dir_all(raw.parent().unwrap()).unwrap();
        fs::write(&raw, ROW).unwrap();
        let archive = sample_archive();
        let download = |bytes: &[u8], time| {
            remote
                .download(
                    format!("{time} {} recordings/game.jsonl.zst", bytes.len()).as_bytes(),
                    |_, _| Ok(bytes.to_vec()),
                )
                .unwrap()
        };
        for bad in [
            &archive[..archive.len() - 1],
            &zstd::encode_all(&ROW[..ROW.len() - 1], 1).unwrap(),
            &zstd::encode_all(b"{}\n".as_slice(), 1).unwrap(),
        ] {
            assert_eq!(download(bad, 1).invalid, 1);
            assert_eq!(
                review_files(&tmp.0, false).unwrap(),
                std::slice::from_ref(&raw)
            );
        }
        assert_eq!(download(&archive, 1).updated, 1);
        let final_path = raw.with_extension("jsonl.zst");
        assert_eq!(
            review_files(&tmp.0, false).unwrap(),
            std::slice::from_ref(&final_path)
        );
        assert_eq!(download(b"broken", 2).invalid, 1);
        assert_eq!(fs::read(final_path).unwrap(), archive);
    }

    #[test]
    fn local_remote_and_all_devices_only_list_active_library_files() {
        let local = library::tests::Temp::new();
        let viewer = library::tests::Temp::new();
        let remote = Source {
            root: viewer.0.join("devices/host"),
            host: Some("host".into()),
            local: false,
            all_devices: false,
        };
        let mut list = String::new();
        let library = local.0.join("library");
        let archive = sample_archive();
        for rel in [
            "recordings/run.jsonl.zst",
            "recordings/recovered-test.jsonl",
            "recordings/recovered-test.pauses.json",
            "checkpoints/save/Profile_1.ob",
            "checkpoints/save/Profile_1_Temp.ob",
            "checkpoints/save/summary.json",
            "preserved/originals/run.jsonl.zst",
            "recordings/archive/run.jsonl.zst",
            "recordings/.hidden.jsonl",
            "checkpoints/save/archive/Profile_1.ob",
            "checkpoints/save/run.jsonl",
            "recordings/Profile_1.ob",
            "run.jsonl",
        ] {
            let path = library.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let bytes: &[u8] = if rel.ends_with(".zst") {
                &archive
            } else {
                b"x"
            };
            fs::write(path, bytes).unwrap();
            list.push_str(&format!("1 {} {rel}\n", bytes.len()));
        }
        let report = remote
            .download(list.as_bytes(), |_, size| {
                if size == 1 {
                    Ok(vec![b'x'])
                } else {
                    Ok(archive.clone())
                }
            })
            .unwrap();
        assert_eq!(report.updated, 6);
        let mut expected = vec![
            "checkpoints/save/Profile_1.ob",
            "recordings/recovered-test.jsonl",
            "recordings/run.jsonl.zst",
        ];
        let check = |names: &[&str]| {
            for (root, all, device) in [
                (&library, false, &library),
                (&local.0, true, &library),
                (&remote.root, false, &remote.root),
                (&viewer.0, true, &remote.root),
            ] {
                let mut files = review_files(root, all).unwrap();
                files.sort();
                assert_eq!(
                    files,
                    names.iter().map(|n| device.join(n)).collect::<Vec<_>>()
                );
            }
        };
        check(&expected);
        // Failed refreshes keep the last listing. A completed refresh retires moved copies.
        assert!(
            remote
                .download(b"2 1 recordings/new.jsonl", |_, _| Err("offline".into()))
                .is_err()
        );
        check(&expected);
        let moved = expected.pop().unwrap();
        fs::rename(library.join(moved), library.join("preserved/run.jsonl.zst")).unwrap();
        let list = list.replace(&format!("1 {} {moved}\n", archive.len()), "");
        remote.download(list.as_bytes(), |_, _| panic!()).unwrap();
        check(&expected);
        assert!(remote.root.join(moved).is_file());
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

    #[test]
    fn transfer_limits_are_partial_syncs_even_when_no_files_fit() {
        let tmp = library::tests::Temp::new();
        let source = Source {
            root: tmp.0.clone(),
            host: Some("example".into()),
            local: false,
            all_devices: false,
        };
        let list = format!(
            "1 {} recordings/large.jsonl\n1 1 recordings/ok.jsonl\n1 3 recordings/short.jsonl",
            MAX_SYNC_BYTES + 1
        );
        let report = source
            .download(list.as_bytes(), |_, size| {
                assert!(size <= 3);
                Ok(vec![42])
            })
            .unwrap();
        assert_eq!(
            (report.updated, report.oversized, report.changed),
            (1, 1, 1)
        );
        assert!(report.warning().unwrap().contains("512 MiB"));
        let report = source
            .download(b"1 1 recordings/ok.jsonl", |_, _| panic!())
            .unwrap();
        assert_eq!(report.warning(), None);
        let full = SyncReport {
            full: 1,
            ..Default::default()
        };
        assert!(full.warning().unwrap().contains("8 GiB"));
    }
    #[test]
    fn compact_only_verified_live_prefixes_in_remote_cache() {
        let tmp = library::tests::Temp::new();
        let dir = tmp.0.join("recordings");
        fs::create_dir(&dir).unwrap();
        let raw = dir.join("run-20261217-120000-000123.jsonl");
        let archive = raw.with_extension("jsonl.zst");
        let mut source = Source {
            root: tmp.0.clone(),
            host: None,
            local: false,
            all_devices: false,
        };
        let data = zstd::encode_all(&b"first second"[..], 1).unwrap();
        fs::write(&raw, b"first").unwrap();
        fs::write(&archive, &data).unwrap();
        source.compact_cache(|_| true).unwrap();
        assert!(raw.exists());
        source.host = Some("example".into());
        fs::write(&archive, &data[..data.len() - 1]).unwrap();
        source.compact_cache(|_| true).unwrap();
        assert!(raw.exists());
        fs::write(&archive, &data).unwrap();
        fs::write(&raw, b"other").unwrap();
        source.compact_cache(|_| true).unwrap();
        assert!(raw.exists());
        fs::write(&raw, b"first").unwrap();
        source.compact_cache(|_| false).unwrap();
        assert!(raw.exists());
        source.compact_cache(|_| true).unwrap();
        assert!(!raw.exists());
        assert_eq!(fs::read(archive).unwrap(), data);
    }
}
