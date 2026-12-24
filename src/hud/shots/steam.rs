use std::{
    fs,
    path::{Path, PathBuf},
};

fn png_path(config: &str) -> Option<PathBuf> {
    let value = |key: &str| {
        config.lines().find_map(|line| {
            let line = line.trim().strip_prefix('"')?;
            let (name, rest) = line.split_once('"')?;
            name.eq_ignore_ascii_case(key)
                .then_some(rest.trim())?
                .strip_prefix('"')?
                .strip_suffix('"')
        })
    };
    if value("InGameOverlayScreenshotSaveUncompressed")? != "1" {
        return None;
    }
    let path = PathBuf::from(value("InGameOverlayScreenshotSaveUncompressedPath")?);
    path.is_absolute().then_some(path)
}

// Never guess between accounts that save screenshots in different places.
pub(super) fn directory(home: &Path) -> Option<PathBuf> {
    let mut found = None;
    for root in [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/root",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ] {
        let Ok(users) = fs::read_dir(home.join(root).join("userdata")) else {
            continue;
        };
        for user in users.flatten() {
            if user.file_name().to_string_lossy().parse::<u64>().is_err() {
                continue;
            }
            let file = user.path().join("config/localconfig.vdf");
            let Ok(config) = fs::read_to_string(file) else {
                continue;
            };
            if let Some(dir) = png_path(&config).filter(|p| p.is_dir()) {
                if found.as_ref().is_some_and(|prev| prev != &dir) {
                    return None;
                }
                found = Some(dir);
            }
        }
        if found.is_some() {
            break;
        }
    }
    found
}

#[test]
fn steam_png_preference_requires_enabled_absolute_directory() {
    let home = crate::library::tests::Temp::new();
    let config = home.0.join(".local/share/Steam/userdata/42/config");
    fs::create_dir_all(&config).unwrap();
    let folder = home.0.join("My shots");
    let vdf = format!(
        r#"
        "InGameOverlayScreenshotSaveUncompressed"        "1"
        "InGameOverlayScreenshotSaveUncompressedPath"       "{}/"
    "#,
        folder.display()
    );
    assert_eq!(png_path(&vdf.replace("\"1\"", "\"0\"")), None);
    assert_eq!(
        png_path(&vdf.replace(&*folder.to_string_lossy(), "relative")),
        None
    );
    fs::write(config.join("localconfig.vdf"), &vdf).unwrap();
    assert_eq!(directory(&home.0), None);
    fs::create_dir(&folder).unwrap();
    assert_eq!(directory(&home.0), Some(folder.clone()));
    let other = home.0.join(".local/share/Steam/userdata/43/config");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("localconfig.vdf"), vdf.replace("My shots", "")).unwrap();
    assert_eq!(directory(&home.0), None);
}
