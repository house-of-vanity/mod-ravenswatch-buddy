//! SteamOS. Only follow the selected game's executable mapped by our Proton child.
//! No ptrace attach, writes, privilege changes, or probing unrelated processes.
use super::game::{Image, Region};
use std::{
    fs::{self, File},
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::{FileExt, MetadataExt},
    },
    path::{Path, PathBuf},
};

pub(super) struct Game {
    memory: File,
    maps: PathBuf,
    base: u64,
}

fn descendants(pid: u32, depth: usize, out: &mut Vec<u32>) {
    if depth == 0 || out.len() >= 256 {
        return;
    }
    let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return;
    };
    for task in tasks.flatten() {
        let Ok(ids) = fs::read_to_string(task.path().join("children")) else {
            continue;
        };
        for id in ids.split_whitespace().filter_map(|s| s.parse().ok()) {
            if out.len() >= 256 || out.contains(&id) {
                continue;
            }
            out.push(id);
            descendants(id, depth - 1, out);
        }
    }
}

fn range(s: &str) -> Option<Region> {
    let (a, b) = s.split_once('-')?;
    let start = u64::from_str_radix(a, 16).ok()?;
    let end = u64::from_str_radix(b, 16).ok()?;
    (end > start).then_some(start..end)
}

impl Game {
    pub fn open(exe: &Path) -> io::Result<Option<Self>> {
        let exe = exe.canonicalize()?;
        let meta = exe.metadata()?;
        let mut children = vec![];
        descendants(std::process::id(), 16, &mut children);
        for id in children {
            let dir = PathBuf::from(format!("/proc/{id}"));
            let Ok(command) = fs::read(dir.join("cmdline")) else {
                continue;
            };
            let first = command.split(|&b| b == 0).next().unwrap_or_default();
            if !first
                .rsplit(|&b| b == b'/' || b == b'\\')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(b"Ravenswatch.exe"))
            {
                continue;
            }
            let maps = dir.join("maps");
            let Ok(lines) = fs::read_to_string(&maps) else {
                continue;
            };
            let Some(base) = lines.lines().find_map(|s| {
                let mut it = s.split_ascii_whitespace();
                let region = range(it.next()?)?;
                let perms = it.next()?;
                let offset = it.next()?;
                it.next()?;
                let inode = it.next()?.parse::<u64>().ok()?;
                let path = s.get(s.find('/')?..)?;
                (perms.starts_with('r')
                    && offset == "00000000"
                    && inode == meta.ino()
                    && path.as_bytes() == exe.as_os_str().as_bytes())
                .then_some(region.start)
            }) else {
                continue;
            };
            super::compatibility::require_supported(&exe)?;
            let game = Self {
                memory: File::open(dir.join("mem"))?,
                maps,
                base,
            };
            if game.bytes::<2>(base) == Some(*b"MZ") {
                return Ok(Some(game));
            }
        }
        Ok(None)
    }
}

impl Image for Game {
    fn base(&self) -> u64 {
        self.base
    }
    fn copy(&self, address: u64, buf: &mut [u8]) -> bool {
        self.memory.read_exact_at(buf, address).is_ok()
    }
    fn regions(&self) -> Vec<Region> {
        let Ok(lines) = fs::read_to_string(&self.maps) else {
            return vec![];
        };
        lines
            .lines()
            .filter_map(|s| {
                let mut fields = s.split_ascii_whitespace();
                let r = range(fields.next()?)?;
                let mode = fields.next()?;
                if mode != "rw-p"
                    || r.start < 0x10000
                    || r.end > 0x8000_0000_0000
                    || r.end - r.start < 0x2000
                {
                    return None;
                }
                let name = fields.nth(3);
                (name.is_none()
                    || name == Some("[heap]")
                    || name.is_some_and(|n| n.starts_with("[anon:")))
                .then_some(r)
            })
            .collect()
    }
}
