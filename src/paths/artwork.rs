// Keep one texture per logical UI name, even if a game update changes its cooked path.
use super::*;
use std::{collections::BTreeMap, path::Path};

pub(crate) type Map = BTreeMap<String, String>;

pub(crate) fn key(name: &str) -> String {
    format!("Jd/{}", blake3::hash(name.as_bytes()).to_hex())
}

pub(crate) fn textures(root: &Path) -> PathBuf {
    root.join("DarkTalesResources/_Cooking")
}

pub(crate) fn index(root: &Path) -> Map {
    let path = root.join("asset_map.json");
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Map>(&b).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|(p, name)| *p == key(name) && valid(&textures(root).join(p)))
        .collect()
}

fn valid(file: &Path) -> bool {
    file.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 512 * 1024 + 200)
        && fs::read(file).is_ok_and(|raw| crate::hud::icons::valid_texture(&raw))
}

pub(crate) fn publish(root: &Path, map: &Map) -> Result<()> {
    library::atomic(&root.join("asset_map.json"), &serde_json::to_vec(map)?)
}

pub(crate) fn safe(path: &str) -> bool {
    path.starts_with("Jd/")
        && path.len() < 240
        && !path.contains("..")
        && !path.contains(['\'', '\n', '\r', ':', '\0', '\\'])
        && path.split('/').all(|c| !c.is_empty() && c != ".")
}

pub(super) fn import(src: &Path, root: &Path) -> Result<()> {
    let Ok(bytes) = fs::read(src.join("asset_map.json")) else {
        return Ok(());
    };
    let Ok(old) = serde_json::from_slice::<Map>(&bytes) else {
        return Ok(());
    };
    let mut map = index(root);
    fs::create_dir_all(textures(root).join("Jd"))?;
    for (path, name) in old {
        if !safe(&path) || !name.starts_with("Ui/") || !name.ends_with(".png.Texture.dxt") {
            continue;
        }
        let id = key(&name);
        if map.contains_key(&id) {
            continue;
        }
        let file = textures(src).join(&path);
        if !file.is_file() || file.is_symlink() || file.metadata()?.len() > 512 * 1024 + 200 {
            continue;
        }
        let bytes = fs::read(file)?;
        if crate::hud::icons::valid_texture(&bytes) {
            library::atomic(&textures(root).join(&id), &bytes)?;
            map.insert(id, name);
        }
    }
    publish(root, &map)
}
