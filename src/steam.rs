use crate::Result;
#[cfg(unix)]
use std::process::Command;
use std::{env, path::PathBuf};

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
        None => env::var_os("RW_BUDDY_GAME_DIR")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| installed_game(env::current_exe().ok()?.parent()?))
            .ok_or("Set RW_BUDDY_GAME_DIR or pass --state")?
            .join("mods/RavenswatchOverlay/.rsmm_state"),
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
