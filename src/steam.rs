use crate::Result;
#[cfg(unix)]
use std::process::Command;
use std::{env, path::PathBuf};

#[cfg(unix)]
pub const DISCOVER: &str = include_str!("steam.sh");

#[cfg(unix)]
fn game_dir(command: &mut Command) -> Result<PathBuf> {
    let output = command.args(["-c", DISCOVER]).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    Ok(String::from_utf8(output.stdout)?
        .trim_end_matches('\n')
        .into())
}

#[cfg(any(windows, test))]
fn installed_game(app: &std::path::Path) -> Option<PathBuf> {
    #[derive(serde::Deserialize)]
    struct Install {
        game: PathBuf,
    }

    let data = std::fs::read(app.join("overlay/install.json")).ok()?;
    let Install { game } = serde_json::from_slice(&data).ok()?;
    (game.is_absolute() && game.join("Ravenswatch.exe").is_file()).then_some(game)
}

#[cfg(any(windows, test))]
fn steam_library_game(steam: &std::path::Path) -> Result<PathBuf> {
    let mut libraries = vec![steam.to_owned()];
    for dir in ["steamapps", "config"] {
        let Ok(text) = std::fs::read_to_string(steam.join(dir).join("libraryfolders.vdf")) else {
            continue;
        };
        for line in text.lines() {
            let fields: Vec<_> = line.split('"').collect();
            if let [_, key, _, value, ..] = fields.as_slice()
                && (key.eq_ignore_ascii_case("path") || key.parse::<u32>().is_ok())
            {
                let root = PathBuf::from(value.replace("\\\\", "\\"));
                if root.is_absolute() {
                    libraries.push(root);
                }
            }
        }
    }
    let mut games = std::collections::BTreeMap::new();
    for root in libraries {
        let game = root.join("steamapps/common/Ravenswatch");
        if game.join("Ravenswatch.exe").is_file() {
            games.insert(game.canonicalize()?, game);
        }
    }
    match games.len() {
        0 => Err("Ravenswatch not found in Steam. Set RW_BUDDY_GAME_DIR.".into()),
        1 => Ok(games.into_values().next().unwrap()),
        _ => Err("Multiple Ravenswatch installations. Set RW_BUDDY_GAME_DIR.".into()),
    }
}

#[cfg(windows)]
pub fn windows_game(game: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(game) = game.or_else(|| {
        env::var_os("RW_BUDDY_GAME_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    }) {
        if game.join("Ravenswatch.exe").is_file() {
            return Ok(game);
        }
        return Err(format!("Missing Ravenswatch.exe in {}", game.display()).into());
    }
    if let Some(game) = env::current_exe()
        .ok()
        .and_then(|exe| installed_game(exe.parent()?))
    {
        return Ok(game);
    }
    let steam = windows_registry::CURRENT_USER
        .open(r"Software\Valve\Steam")
        .and_then(|key| key.get_string("SteamPath"))
        .map(PathBuf::from)
        .ok()
        .or_else(|| env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Steam")))
        .ok_or("Steam not found. Set RW_BUDDY_GAME_DIR.")?;
    steam_library_game(&steam)
}

pub fn state_path(path: Option<PathBuf>) -> Result<PathBuf> {
    let path = match path.or_else(|| {
        env::var_os("RW_BUDDY_STATE")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
    }) {
        Some(path) => path,
        #[cfg(unix)]
        None => game_dir(&mut Command::new("/bin/sh"))?.join("mods/RavenswatchOverlay/.rsmm_state"),
        #[cfg(windows)]
        None => windows_game(None)?.join("mods/RavenswatchOverlay/.rsmm_state"),
    };
    eprintln!("Reading {}", path.display());
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::Temp;
    use std::fs;

    #[test]
    fn viewer_uses_the_installed_game_only_while_it_exists() {
        let app = Temp::new();
        let game = app.0.join("Профиль 1/Game");
        let config = app.0.join("overlay/install.json");
        assert_eq!(installed_game(&app.0), None);
        fs::create_dir(app.0.join("overlay")).unwrap();
        fs::write(&config, "{").unwrap();
        assert_eq!(installed_game(&app.0), None);
        fs::write(&config, serde_json::json!({"game": game}).to_string()).unwrap();
        assert_eq!(installed_game(&app.0), None);
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("Ravenswatch.exe"), []).unwrap();
        assert_eq!(installed_game(&app.0), Some(game));
    }

    #[test]
    fn windows_discovery_checks_secondary_libraries_and_rejects_ambiguity() {
        let tmp = Temp::new();
        let steam = tmp.0.join("Steam");
        let lib = tmp.0.join("Игры 2");
        let suffix = "steamapps/common/Ravenswatch";
        std::fs::create_dir_all(steam.join("steamapps")).unwrap();
        std::fs::create_dir_all(lib.join(suffix)).unwrap();
        for key in ["path", "1"] {
            std::fs::write(
                steam.join("steamapps/libraryfolders.vdf"),
                format!(
                    "\t\"{key}\"\t\t\"{}\"\r\n",
                    lib.display().to_string().replace('\\', "\\\\")
                ),
            )
            .unwrap();
            std::fs::write(lib.join(suffix).join("Ravenswatch.exe"), []).unwrap();
            assert_eq!(steam_library_game(&steam).unwrap(), lib.join(suffix));
        }
        std::fs::create_dir_all(steam.join(suffix)).unwrap();
        std::fs::write(steam.join(suffix).join("Ravenswatch.exe"), []).unwrap();
        assert!(steam_library_game(&steam).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn discover_moved_games_without_guessing_between_installs() {
        use std::os::unix::fs::symlink;
        let home = Temp::new();
        let primary = home.0.join(".local/share/Steam");
        let primary_game = primary.join("steamapps/common/Ravenswatch");
        fs::create_dir_all(primary_game.join("_Save")).unwrap();
        fs::create_dir(home.0.join(".steam")).unwrap();
        symlink(&primary, home.0.join(".steam/root")).unwrap();
        let mut sh = Command::new("/bin/sh");
        sh.env_clear().env("HOME", &home.0);
        assert!(game_dir(&mut sh).is_err());
        let sd = home.0.join("Player's SD Card $1");
        let game = sd.join("steamapps/common/Ravenswatch");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("Ravenswatch.exe"), []).unwrap();
        let vdf = primary.join("steamapps/libraryfolders.vdf");
        for key in ["path", "1"] {
            fs::write(&vdf, format!("\t\"{key}\"\t\t\"{}\"\r\n", sd.display())).unwrap();
            assert_eq!(game_dir(&mut sh).unwrap(), game.canonicalize().unwrap());
        }
        fs::write(primary_game.join("Ravenswatch.exe"), []).unwrap();
        assert!(
            game_dir(&mut sh)
                .unwrap_err()
                .to_string()
                .contains("Multiple")
        );
        sh.env("STEAM_COMPAT_INSTALL_PATH", &primary_game);
        assert_eq!(game_dir(&mut sh).unwrap(), primary_game);
        sh.env("RW_BUDDY_GAME_DIR", &game);
        assert_eq!(game_dir(&mut sh).unwrap(), game);
    }
}
