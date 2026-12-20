use crate::{Result, library};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

pub const ALL_DEVICES: &str = "all://";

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
        && ((path.starts_with("recordings/")
            && (path.ends_with(".jsonl")
                || path.ends_with(".jsonl.zst")
                || (path.starts_with("recordings/recovered-") && path.ends_with(".pauses.json"))))
            || (path.starts_with("checkpoints/")
                && (path.ends_with(".ob") || path.ends_with("/summary.json"))))
}

#[derive(Default)]
pub struct Servers(pub Vec<String>);

impl Servers {
    pub fn load() -> Self {
        let mut servers = Self::default();
        if let Ok(root) = library::root()
            && let Ok(text) = fs::read_to_string(root.join("desktop-servers"))
        {
            for host in text.lines() {
                servers.add(host);
            }
        }
        servers
    }

    pub fn add(&mut self, host: &str) {
        if valid_host(host) && !self.0.iter().any(|entry| entry == host) {
            self.0.push(host.to_owned());
        }
    }
}

impl Source {
    pub fn can_restore(&self) -> bool {
        self.local && cfg!(target_os = "linux")
    }

    pub fn new(value: Option<&str>) -> Result<Self> {
        let local = library::root()?;
        let value = value.map(str::trim).unwrap_or_default();
        if value.is_empty() || value == ALL_DEVICES {
            return Ok(Self {
                root: local,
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
                root: local.join("remote").join(host),
                host: Some(host.to_owned()),
                local: false,
                all_devices: false,
            });
        }
        let root = PathBuf::from(value);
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

    fn ssh(host: &str, script: &str) -> Result<Vec<u8>> {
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
        let out = Command::new(ssh)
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
            .output()?;
        if !out.status.success() {
            return Err(format!(
                "SSH: {}",
                String::from_utf8_lossy(&out.stderr)
                    .trim()
                    .chars()
                    .take(180)
                    .collect::<String>()
            )
            .into());
        }
        Ok(out.stdout)
    }

    pub fn art_ready(&self) -> bool {
        self.root.join(".art/asset_map.json").is_file()
            && self.root.join(".art/challenges-v1").is_file()
    }

    pub fn art(&self) -> Result<PathBuf> {
        use std::{
            collections::{BTreeMap, HashSet},
            io::Read,
        };
        let host = self.host.as_deref().ok_or("Missing SSH host")?;
        let root = self.root.join(".art");
        let map_file = root.join("asset_map.json");
        if self.art_ready() {
            return Ok(root);
        }
        let base = format!("game=$(\n{}) && cd \"$game\" && ", crate::steam::DISCOVER);
        let raw = Self::ssh(host, &format!("{base}cat asset_map.json"))?;
        let catalog: HashSet<_> = crate::hud::icons::catalog()
            .into_values()
            .chain([
                "HUD/Object_Frame_00_Power_Up".into(),
                "HUD/AstralBonus_Frame".into(),
            ])
            .collect();
        let map: BTreeMap<String, String> = serde_json::from_slice(&raw)?;
        let mut files = BTreeMap::new();
        for (encoded, original) in map {
            let original = original.replace('\\', "/");
            let path = encoded.replace('\\', "/");
            if original
                .strip_prefix("Ui/")
                .and_then(|v| v.strip_suffix(".png.Texture.dxt"))
                .is_some_and(|s| catalog.contains(s))
                && path.starts_with("Jd/")
                && path.len() < 240
                && !path.contains("..")
                && !path.contains(['\'', '\n', '\r'])
            {
                files.insert(path, original);
            }
        }
        if files.is_empty() {
            return Err("No compatible game art".into());
        }
        let cache = root.join("DarkTalesResources/_Cooking");
        let missing: Vec<_> = files
            .keys()
            .filter(|name| !cache.join(name).is_file())
            .collect();
        for group in missing.chunks(100) {
            let paths = group
                .iter()
                .map(|p| format!("'{p}'"))
                .collect::<Vec<_>>()
                .join(" ");
            let bytes = Self::ssh(
                host,
                &format!(
                    r#"{base}cd DarkTalesResources/_Cooking && for f in {paths}; do if test -f "$f"; then stat -c %s -- "$f"; cat -- "$f"; else echo 0; fi; done"#
                ),
            )?;
            let mut cursor = bytes.as_slice();
            for name in group {
                let end = cursor
                    .iter()
                    .position(|b| *b == 10)
                    .ok_or("Missing image header")?;
                let n = std::str::from_utf8(&cursor[..end])?.parse::<usize>()?;
                if n > 16 << 20 {
                    return Err("Icon exceeds limit".into());
                }
                cursor = &cursor[end + 1..];
                if n > 0 {
                    let p = cache.join(name);
                    fs::create_dir_all(p.parent().unwrap())?;
                    let mut pixels = vec![0; n];
                    cursor.read_exact(&mut pixels)?;
                    library::atomic(&p, &pixels)?;
                }
            }
        }
        library::atomic(&map_file, &serde_json::to_vec(&files)?)?;
        library::atomic(&root.join("challenges-v1"), b"1")?;
        Ok(root)
    }
    pub fn compact_cache(&self) -> Result<()> {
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
            if archive.is_file() && !archive.is_symlink() && archived_prefix(&path, &archive)? {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    pub fn sync(&self) -> Result<usize> {
        let Some(host) = &self.host else { return Ok(0) };
        let fetch = |script: &str| {
            Self::ssh(
                host,
                &format!(
                    r#"cd "${{XDG_STATE_HOME:-$HOME/.local/state}}/ravenswatch-overlay" && {script}"#
                ),
            )
        };
        let list = fetch(
            r#"for d in recordings checkpoints; do if test -d "$d"; then find "$d" -maxdepth 3 -type f -printf '%T@ %s %p\n'; fi; done"#,
        )?;
        let mut count = 0;
        for line in std::str::from_utf8(&list)?.lines() {
            let mut fields = line.splitn(3, ' ');
            let (Some(t), Some(size), Some(rel)) = (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if !valid_path(rel) {
                continue;
            }
            let size = size.parse::<u64>()?;
            if size > 512 << 20 {
                continue;
            }
            let modified = SystemTime::UNIX_EPOCH + Duration::try_from_secs_f64(t.parse()?)?;
            let path = self.root.join(rel);
            if path.metadata().is_ok_and(|m| {
                m.len() == size
                    && m.modified().is_ok_and(|old| {
                        old.duration_since(modified)
                            .or_else(|_| modified.duration_since(old))
                            .is_ok_and(|d| d < Duration::from_millis(1))
                    })
            }) {
                continue;
            }
            let data = fetch(&format!("head -c {size} -- '{rel}'"))?;
            if data.len() as u64 != size {
                continue;
            }
            fs::create_dir_all(path.parent().unwrap())?;
            library::atomic(&path, &data)?;
            fs::File::options()
                .write(true)
                .open(&path)?
                .set_modified(modified)?;
            count += 1;
        }
        Ok(count)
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
    let remote = root.join("remote");
    if remote.is_symlink() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(remote) else {
        return Vec::new();
    };
    let mut caches: Vec<_> = entries
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|ty| ty.is_dir())
                && e.file_name().to_str().is_some_and(valid_host)
        })
        .map(|e| e.path())
        .collect();
    caches.sort();
    caches
}

pub fn review_files(root: &Path, files: &mut Vec<PathBuf>) {
    for device in std::iter::once(root.to_owned()).chain(caches(root)) {
        for name in ["recordings", "checkpoints"] {
            let dir = device.join(name);
            if dir.is_symlink() {
                continue;
            }
            let mut found = Vec::new();
            if let Err(e) = collect(&dir, 3, &mut found) {
                eprintln!("Library in {}: {e}", dir.display());
            }
            files.extend(found.into_iter().filter(|p| {
                (name == "checkpoints") == p.extension().is_some_and(|ext| ext == "ob")
            }));
        }
    }
}

pub fn collect(dir: &Path, depth: u8, files: &mut Vec<PathBuf>) -> Result<()> {
    if depth == 0 || !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let e = entry?;
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || matches!(name.as_ref(), "remote" | "target" | "screenshots") {
            continue;
        }
        let ty = e.file_type()?;
        if ty.is_dir() {
            collect(&e.path(), depth - 1, files)?;
        }
        if ty.is_file()
            && ((name.ends_with(".jsonl") && !e.path().with_extension("jsonl.zst").is_file())
                || name.ends_with(".jsonl.zst")
                || (name.ends_with(".ob") && !name.ends_with("_Temp.ob")))
        {
            files.push(e.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
                library::root().unwrap().join("remote").join(&host)
            );
            servers.add(&host);
        }
        servers.add("-oInvalid");
        assert_eq!(servers.0, ["example-server", "deck@example-server"]);
        assert!(Source::new(Some(" ")).unwrap().local);
        let all = Source::new(Some(ALL_DEVICES)).unwrap();
        assert!(!all.local && all.all_devices && all.host.is_none() && !all.can_restore());
        assert_eq!(all.sync().unwrap(), 0);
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
        source.compact_cache().unwrap();
        assert!(raw.exists());
        source.host = Some("example".into());
        fs::write(&archive, &data[..data.len() - 1]).unwrap();
        source.compact_cache().unwrap();
        assert!(raw.exists());
        fs::write(&archive, &data).unwrap();
        fs::write(&raw, b"other").unwrap();
        source.compact_cache().unwrap();
        assert!(raw.exists());
        fs::write(&raw, b"first").unwrap();
        source.compact_cache().unwrap();
        assert!(!raw.exists());
        assert_eq!(fs::read(archive).unwrap(), data);
    }
}
