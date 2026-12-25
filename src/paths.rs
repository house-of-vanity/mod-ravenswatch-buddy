//! Storage belongs to the OS user. Game files have their own root.
use crate::{Result, library};
use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf, sync::OnceLock};
pub(crate) mod artwork;
mod migration;

#[derive(Clone, Debug, Serialize)]
pub struct Paths {
    pub data: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub logs: PathBuf,
    pub cache: PathBuf,
    #[serde(skip)]
    legacy: PathBuf,
}

static PATHS: OnceLock<Paths> = OnceLock::new();

pub fn current() -> Result<&'static Paths> {
    if let Some(paths) = PATHS.get() {
        return Ok(paths);
    }
    let paths = match env::var_os("RW_BUDDY_HOME").filter(|p| !p.is_empty()) {
        Some(p) if std::path::Path::new(&p).is_absolute() => Paths::isolated(p.into()),
        Some(_) => return Err("RW_BUDDY_HOME must be absolute".into()),
        None => native()?,
    };
    Ok(PATHS.get_or_init(|| paths))
}

#[cfg(all(windows, feature = "desktop"))]
pub fn portable() -> Result<bool> {
    let exe = env::current_exe()?;
    let Some(data) = portable_folder(exe.parent().ok_or("Missing application folder")?)? else {
        return Ok(false);
    };
    PATHS
        .set(Paths::isolated(data))
        .map_err(|_| "Library already initialized")?;
    Ok(true)
}

#[cfg(any(test, all(windows, feature = "desktop")))]
pub fn portable_folder(app: &std::path::Path) -> Result<Option<PathBuf>> {
    Ok(app
        .join("Buddy.portable.txt")
        .try_exists()?
        .then(|| app.join("Data")))
}

fn absolute(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

#[cfg(windows)]
fn native() -> Result<Paths> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath},
    };
    let mut raw = ptr::null_mut();
    // The shell allocates a terminated UTF-16 string for the current user's redirected folder.
    let local = unsafe {
        let hr = SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, ptr::null_mut(), &mut raw);
        let path = if hr >= 0 && !raw.is_null() {
            let mut n = 0;
            while *raw.add(n) != 0 {
                n += 1;
            }
            Some(PathBuf::from(OsString::from_wide(
                std::slice::from_raw_parts(raw, n),
            )))
        } else {
            None
        };
        CoTaskMemFree(raw.cast());
        path.ok_or_else(|| format!("Cannot locate LocalAppData ({hr:#x})"))?
    };
    let mut paths = Paths::isolated(local.join("Ravenswatch Buddy"));
    paths.legacy = absolute("XDG_STATE_HOME")
        .unwrap_or(local)
        .join("ravenswatch-overlay");
    Ok(paths)
}

#[cfg(target_os = "macos")]
fn native() -> Result<Paths> {
    use objc2_foundation::{
        NSFileManager, NSSearchPathDirectory as Dir, NSSearchPathDomainMask as Domain,
    };
    let manager = NSFileManager::defaultManager();
    let folder = |dir| {
        manager
            .URLsForDirectory_inDomains(dir, Domain::UserDomainMask)
            .firstObject()
            .and_then(|u| u.to_file_path())
            .ok_or("Missing user Library directory")
    };
    let base = folder(Dir::LibraryDirectory)?;
    let mut paths =
        Paths::isolated(folder(Dir::ApplicationSupportDirectory)?.join("Ravenswatch Buddy"));
    paths.cache = folder(Dir::CachesDirectory)?.join("Ravenswatch Buddy");
    paths.logs = base.join("Logs/Ravenswatch Buddy");
    let home = base.parent().ok_or("Missing user home directory")?;
    paths.legacy = absolute("XDG_STATE_HOME")
        .unwrap_or_else(|| home.join(".local/state"))
        .join("ravenswatch-overlay");
    Ok(paths)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn native() -> Result<Paths> {
    let home = absolute("HOME").ok_or("Missing home directory")?;
    let xdg = |key, default: &str| absolute(key).unwrap_or_else(|| home.join(default));
    let state = xdg("XDG_STATE_HOME", ".local/state");
    let mut paths = Paths::isolated(xdg("XDG_DATA_HOME", ".local/share").join("ravenswatch-buddy"));
    paths.config = xdg("XDG_CONFIG_HOME", ".config").join("ravenswatch-buddy");
    paths.cache = xdg("XDG_CACHE_HOME", ".cache").join("ravenswatch-buddy");
    paths.state = state.join("ravenswatch-buddy");
    paths.logs = paths.state.join("logs");
    paths.legacy = state.join("ravenswatch-overlay");
    Ok(paths)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub desktop: Desktop,
    pub overlay: Overlay,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Desktop {
    pub source: String,
    // None means no configured list yet. An explicitly empty list hides stale caches.
    pub servers: Option<Vec<String>>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Overlay {
    pub screenshots_directory: Option<PathBuf>,
}

impl Paths {
    pub fn isolated(root: PathBuf) -> Self {
        Self {
            config: root.join("config"),
            state: root.join("state"),
            logs: root.join("logs"),
            cache: root.join("cache"),
            legacy: root.clone(),
            data: root,
        }
    }
    pub fn library(&self) -> PathBuf {
        self.data.join("library")
    }
    #[cfg(any(feature = "desktop", feature = "report-index"))]
    pub fn resolve_import(&self, path: PathBuf) -> PathBuf {
        if path == self.legacy {
            self.library()
        } else {
            path
        }
    }
    #[cfg(feature = "desktop")]
    pub fn import_preferences(&self, root: &std::path::Path) -> PathBuf {
        let folder = |path: &std::path::Path| {
            let hash = blake3::hash(path.as_os_str().as_encoded_bytes());
            self.data.join("imports").join(hash.to_hex().as_str())
        };
        // Keep stars from read-only Steam shortcuts pointing at the old library.
        if root == self.library() && folder(&self.legacy).is_dir() {
            folder(&self.legacy)
        } else {
            folder(root)
        }
    }
    pub fn devices(&self) -> PathBuf {
        self.data.join("devices")
    }
    pub fn artwork(&self) -> PathBuf {
        self.cache.join("artwork")
    }
    fn settings_path(&self) -> PathBuf {
        self.config.join("settings.json")
    }
    pub fn settings(&self) -> Result<Settings> {
        match fs::read(self.settings_path()) {
            Ok(raw) => {
                let settings: Settings = serde_json::from_slice(&raw)?;
                if settings.version != 1 {
                    return Err("Unsupported Buddy settings version".into());
                }
                Ok(settings)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings {
                version: 1,
                ..Default::default()
            }),
            Err(e) => Err(e.into()),
        }
    }
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        fs::create_dir_all(&self.config)?;
        library::atomic(&self.settings_path(), &serde_json::to_vec_pretty(settings)?)
    }
}
