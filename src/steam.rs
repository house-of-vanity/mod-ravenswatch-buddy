#[cfg(any(feature = "desktop", unix, windows, test))]
use crate::Result;
#[cfg(windows)]
use std::env;
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;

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
    let data = std::fs::read_to_string(app.join("game.txt")).ok()?;
    let game = PathBuf::from(data.trim_start_matches('\u{feff}').trim_end());
    (game.is_absolute() && game.join("Ravenswatch.exe").is_file()).then_some(game)
}

#[cfg(all(feature = "desktop", target_arch = "wasm32"))]
pub fn game_anchor() -> Result<PathBuf> { Err("No local game in browser".into()) }
#[cfg(all(feature = "desktop", not(target_arch = "wasm32")))]
pub fn game_anchor() -> Result<PathBuf> {
    #[cfg(unix)]
    let game = game_dir(&mut Command::new("/bin/sh"))?;
    #[cfg(windows)]
    let game = windows_game(None)?;
    Ok(game.join("_Logs/Buddy/native"))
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
        let config = app.0.join("game.txt");
        assert_eq!(installed_game(&app.0), None);
        fs::write(&config, "{").unwrap();
        assert_eq!(installed_game(&app.0), None);
        fs::write(&config, format!("\u{feff}{}\r\n", game.display())).unwrap();
        assert_eq!(installed_game(&app.0), None);
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("Ravenswatch.exe"), []).unwrap();
        assert_eq!(installed_game(&app.0), Some(game));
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

#[cfg(any(windows, test))]
fn steam_install(steam: &std::path::Path) -> Result<PathBuf> {
    fn fields(line: &str) -> Option<(&str, &str)> {
        let mut parts = line.split('"');
        Some((parts.nth(1)?, parts.nth(1)?))
    }
    let mut roots = vec![steam.to_owned()];
    for dir in ["steamapps", "config"] {
        if let Ok(text) = std::fs::read_to_string(steam.join(dir).join("libraryfolders.vdf")) {
            for (key, value) in text.lines().filter_map(fields) {
                if key.eq_ignore_ascii_case("path") || key.parse::<usize>().is_ok() {
                    let path = PathBuf::from(value.replace(r"\\", r"\"));
                    if path.is_absolute() {
                        roots.push(path);
                    }
                }
            }
        }
    }
    let mut games = std::collections::BTreeMap::new();
    for root in roots {
        let apps = root.join("steamapps");
        let text =
            std::fs::read_to_string(apps.join("appmanifest_2071280.acf")).unwrap_or_default();
        let name = text
            .lines()
            .filter_map(fields)
            .find(|(k, _)| k.eq_ignore_ascii_case("installdir"))
            .map_or("Ravenswatch", |(_, v)| v);
        if name.contains(['/', '\\', ':']) || matches!(name, "" | "." | "..") {
            continue;
        }
        let game = apps.join("common").join(name);
        if game.join("Ravenswatch.exe").is_file() {
            games.insert(game.canonicalize()?, game);
        }
    }
    match games.len() {
        1 => Ok(games.into_values().next().unwrap()),
        0 => Err(
            "Ravenswatch not found. Connect the Steam drive or select its folder in Setup.".into(),
        ),
        _ => {
            Err("Multiple Ravenswatch installations found. Select the game folder in Setup.".into())
        }
    }
}

#[cfg(windows)]
pub fn windows_game(selected: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(game) = selected.or_else(|| {
        env::var_os("RW_BUDDY_GAME_DIR")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
    }) {
        if game.join("Ravenswatch.exe").is_file() {
            return Ok(game);
        }
        return Err(format!("Missing Ravenswatch.exe in {}", game.display()).into());
    }
    if let Some(game) = env::current_exe()?.parent().and_then(installed_game) {
        return Ok(game);
    }
    let steam = windows_registry::CURRENT_USER
        .open(r"Software\Valve\Steam")
        .and_then(|k| k.get_string("SteamPath"))
        .ok()
        .map(PathBuf::from)
        .or_else(|| env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Steam")))
        .ok_or("Steam installation not found")?;
    steam_install(&steam)
}

#[test]
fn moved_library_uses_manifest_and_rejects_multiple_copies() {
    let tmp = crate::library::tests::Temp::new();
    let lib = tmp.0.join("Игры 2");
    let game = lib.join("steamapps/common/Custom Game");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::create_dir_all(tmp.0.join("config")).unwrap();
    std::fs::write(game.join("Ravenswatch.exe"), []).unwrap();
    std::fs::write(
        lib.join("steamapps/appmanifest_2071280.acf"),
        r#""installdir" "Custom Game""#,
    )
    .unwrap();
    for key in ["path", "2"] {
        std::fs::write(
            tmp.0.join("config/libraryfolders.vdf"),
            format!(
                r#""{key}" "{}""#,
                lib.display().to_string().replace(r"\", r"\\")
            ),
        )
        .unwrap();
        assert_eq!(steam_install(&tmp.0).unwrap(), game);
    }
    let other = tmp.0.join("steamapps/common/Ravenswatch");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("Ravenswatch.exe"), []).unwrap();
    assert!(steam_install(&tmp.0).is_err());
}
