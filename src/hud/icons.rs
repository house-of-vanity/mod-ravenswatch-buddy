use crate::Result;
use image::RgbaImage;
use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct Icons {
    paths: HashMap<String, (PathBuf, Option<Round>)>,
    #[cfg(feature = "desktop")]
    alternatives: HashMap<String, Vec<PathBuf>>,
    bonus: Option<RgbaImage>,
    astral: Option<RgbaImage>,
    cache: HashMap<String, Option<RgbaImage>>,
}

pub(super) fn icon_name(title: &str) -> &str {
    title
        .strip_prefix("Consider ")
        .or_else(|| title.strip_prefix("Or keep "))
        .unwrap_or(title)
}

#[derive(Clone, Copy)]
enum Round {
    Bonus,
    Astral,
}

fn style(path: &str) -> Option<Round> {
    if path.starts_with("Objects/Icon_AstralBonus_") {
        Some(Round::Astral)
    } else if path.starts_with("Objects/Icon_Read_") || path.starts_with("Objects/Icon_PowerUp") {
        Some(Round::Bonus)
    } else {
        None
    }
}

// Lookup paths only. The pixels always come from the player’s installation.
pub(crate) fn stock_paths() -> HashMap<String, String> {
    let names: HashMap<String, String> =
        serde_json::from_str(include_str!("../../data/texture_paths.json"))
            .expect("embedded texture paths");
    names
        .into_iter()
        .map(|(path, stem)| (path, format!("Ui/{stem}.png.Texture.dxt")))
        .collect()
}

impl Icons {
    pub fn load(game: &Path) -> Result<Self> {
        let map: HashMap<String, String> = match std::fs::File::open(game.join("asset_map.json")) {
            Ok(f) => serde_json::from_reader(f)?,
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && game.join("Ravenswatch.exe").is_file() =>
            {
                stock_paths()
            }
            Err(e) => return Err(e.into()),
        };
        let root = game.join("DarkTalesResources/_Cooking");
        let files: HashMap<_, _> = map
            .into_iter()
            .filter_map(|(encoded, original)| {
                let path = original.replace('\\', "/");
                let name = path.strip_prefix("Ui/")?.strip_suffix(".png.Texture.dxt")?;
                let relative = encoded.replace('\\', "/");
                if !Path::new(&relative)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
                {
                    return None;
                }
                Some((name.to_owned(), root.join(relative)))
            })
            .collect();
        let paths = catalog()
            .into_iter()
            .filter_map(|(key, name)| Some((key, (files.get(&name)?.clone(), style(&name)))))
            .collect();
        Ok(Self {
            paths,
            bonus: files
                .get("HUD/Object_Frame_00_Power_Up")
                .and_then(|p| load_texture(p)),
            astral: files
                .get("HUD/AstralBonus_Frame")
                .and_then(|p| load_texture(p)),
            ..Self::default()
        })
    }

    #[cfg(feature = "desktop")]
    pub fn combined(games: impl Iterator<Item = PathBuf>) -> Self {
        let mut sources = games.filter_map(|game| Self::load(&game).ok());
        let mut icons = sources.next().unwrap_or_default();
        for other in sources {
            icons.bonus = icons.bonus.or(other.bonus);
            icons.astral = icons.astral.or(other.astral);
            for (key, (path, round)) in other.paths {
                use std::collections::hash_map::Entry;
                match icons.paths.entry(key) {
                    Entry::Vacant(slot) => {
                        slot.insert((path, round));
                    }
                    Entry::Occupied(slot) => {
                        icons
                            .alternatives
                            .entry(slot.key().clone())
                            .or_default()
                            .push(path);
                    }
                }
            }
        }
        icons
    }

    pub fn get(&mut self, hero: &str, title: &str) -> Option<(&RgbaImage, bool)> {
        let label = icon_name(title);
        let mut key = format!("{hero}/{label}");
        if !self.paths.contains_key(&key) {
            key = label.to_owned();
        }
        let (path, round) = self.paths.get(&key)?;
        #[cfg(feature = "desktop")]
        let alternatives = self.alternatives.get(&key);
        self.cache
            .entry(key)
            .or_insert_with(|| {
                let art = load_texture(path);
                #[cfg(feature = "desktop")]
                let art = art.or_else(|| alternatives?.iter().find_map(|p| load_texture(p)));
                let art = art?;
                let ring = match round {
                    Some(Round::Bonus) => self.bonus.as_ref(),
                    Some(Round::Astral) => self.astral.as_ref(),
                    None => return Some(art),
                };
                Some(frame::round(
                    &art,
                    ring,
                    matches!(round, Some(Round::Astral)),
                ))
            })
            .as_ref()
            .map(|art| (art, round.is_some()))
    }
}

// Display names mapped to installed texture paths. No artwork is bundled.
pub(crate) fn catalog() -> HashMap<String, String> {
    let mut art: HashMap<String, String> =
        serde_json::from_str(include_str!("../../data/icons.json")).expect("embedded icon paths");
    #[cfg(feature = "desktop")]
    crate::desktop::challenges::add_icons(&mut art);
    for (key, file) in [
        ("@ButtonsPC", "Controls/ButtonControlsPcMouseKeyboard"),
        ("@ButtonsPS4", "Controls/ButtonControlsPs4"),
        ("@ButtonsPS5", "Controls/ButtonControlsPs5"),
        ("@ButtonsXbox", "Controls/ButtonControlsXOne"),
        ("@ButtonsSwitch", "Controls/ButtonControlsSwitch2"),
    ] {
        art.insert(key.into(), file.into());
    }
    for (name, folder, id) in [
        ("Sun Wukong", "SunWukong", "SunWukong"),
        ("The Snow Queen", "SnowQueen", "Snow_Queen"),
        ("Pied Piper", "Piper", "Piper"),
        ("Scarlet", "Red", "RED"),
        ("Juliet", "Juliet", "Juliet"),
        ("Romeo", "Romeo", "Romeo"),
        ("Aladdin", "Aladdin", "Aladdin"),
        ("Merlin", "Merlin", "Merlin"),
        ("Carmilla", "Carmilla", "Carmilla"),
        ("Kintaro", "Kintaro", "Kintaro"),
        ("Melusine", "Melusine", "Melusine"),
        ("Beowulf", "Beowulf", "Beowulf"),
        ("Geppetto", "Geppetto", "Geppetto"),
    ] {
        art.insert(
            format!("{name}/@Portrait"),
            format!("Heroes/{folder}/Portrait_{id}_01"),
        );
    }
    art
}

pub(crate) fn check(game: &Path) -> Result<()> {
    let icons = Icons::load(game)?;
    let total = catalog().len();
    let decoded = icons
        .paths
        .values()
        .filter(|(p, _)| load_texture(p).is_some())
        .count();
    println!("{decoded}/{total} item, talent, ability and reward icons decoded");
    if decoded != total || icons.bonus.is_none() || icons.astral.is_none() {
        return Err("Some icons are unavailable".into());
    }
    Ok(())
}

fn load_texture(path: &Path) -> Option<RgbaImage> {
    if std::fs::metadata(path).ok()?.len() > 1024 * 512 + 200 {
        return None;
    }
    decode(&std::fs::read(path).ok()?)
}

// Cooked oCTexture, one mip level. Reject changed layouts and truncated blocks.
fn layout(data: &[u8]) -> Option<(u32, u32, u32, usize, usize)> {
    let word = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
    if data.get(20..29)? != b"oCTexture" || !data.ends_with(&0xaabb2222u32.to_le_bytes()) {
        return None;
    }
    let (w, h, format) = (word(137)?, word(141)?, word(149)?);
    let stride =
        match (w, h, format) {
            (114, 114, 0) => 4,   // Uncompressed HUD frames.
            (1024, 512, 5) => 16, // Controller sheets.
            (40 | 100 | 128 | 132 | 164 | 192 | 232 | 256 | 384, _, 4 | 5) if w == h => {
                if format == 4 { 8 } else { 16 }
            }
            _ => return None,
        };
    let size = if format == 0 {
        (w * h * 4) as usize
    } else {
        (w * h / 16) as usize * stride
    };
    if data.len() != size + 200 || word(153)? as usize != size || word(157)? as usize != size {
        return None;
    }
    Some((w, h, format, stride, size))
}

pub(crate) fn valid_texture(data: &[u8]) -> bool {
    layout(data).is_some()
}

fn decode(data: &[u8]) -> Option<RgbaImage> {
    let (w, h, format, stride, size) = layout(data)?;
    if format == 0 {
        return RgbaImage::from_raw(w, h, data[161..161 + size].to_vec());
    }
    let mut image = RgbaImage::new(w, h);
    let mut pixels = [0u8; 64];
    for (i, block) in data[161..161 + size].chunks_exact(stride).enumerate() {
        if stride == 8 {
            bcdec_rs::bc1(block, &mut pixels, 16)
        } else {
            bcdec_rs::bc3(block, &mut pixels, 16)
        }
        let x = i as u32 % (w / 4) * 4;
        let y = i as u32 / (w / 4) * 4;
        for (j, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
            image.put_pixel(x + j as u32 % 4, y + j as u32 / 4, image::Rgba(*p));
        }
    }
    Some(image)
}

mod frame;
pub(super) use frame::paint;

#[cfg(test)]
mod tests {
    #[cfg(feature = "desktop")]
    #[test]
    fn combined_icons_survive_an_incomplete_or_corrupt_first_library() {
        use std::fs;
        let tmp = crate::library::tests::Temp::new();
        let roots = ["invalid", "partial", "other"].map(|name| tmp.0.join(name));
        let mut texture = vec![0u8; 1800];
        texture[20..29].copy_from_slice(b"oCTexture");
        for (offset, value) in [
            (137, 40u32),
            (141, 40),
            (149, 5),
            (153, 1600),
            (157, 1600),
            (1796, 0xaabb2222),
        ] {
            texture[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let map = serde_json::json!({
            "Jd/a":"Ui/Common/Difficulty Icons/Icon_NewDifficulty_1.png.Texture.dxt",
            "Jd/b":"Ui/Challenges/UI_Icon_Modifier_FastWalker.png.Texture.dxt"
        });
        for (i, root) in roots.iter().enumerate() {
            let files = root.join("DarkTalesResources/_Cooking/Jd");
            fs::create_dir_all(&files).unwrap();
            let mut entries = map.clone();
            if i == 1 {
                entries.as_object_mut().unwrap().remove("Jd/b");
                fs::write(files.join("a"), b"truncated").unwrap();
            } else if i == 2 {
                fs::write(files.join("a"), &texture).unwrap();
                fs::write(files.join("b"), &texture).unwrap();
            }
            fs::write(
                root.join("asset_map.json"),
                if i == 0 {
                    "{".into()
                } else {
                    entries.to_string()
                },
            )
            .unwrap();
        }
        let mut icons = super::Icons::combined(roots.into_iter());
        for id in ["Twilight", "DashLowCooldown"] {
            assert!(icons.get("@Challenge", id).is_some());
        }
    }

    use super::*;

    #[test]
    fn verified_items_stay_in_order_without_a_bound_actor() {
        use crate::hud::{Panel, Renderer};
        let row = serde_json::json!({"hero_name":"Pied Piper","hero_binding_lost":true,
            "selection_screen":"SelectionMenu","item_menu":1,"selection_kind":"item_or_reward",
            "stock_probe":"Defensive_Gain_Charge|Reduce_CD_And_Buff_Ultimate|Copy_Card",
            "stock_sources":"owner_resource|owner_resource|owner_resource"});
        let panel = Panel::for_row(row.as_object().unwrap()).unwrap();
        assert_eq!(panel.wording().heading, "AVAILABLE");
        assert!(!panel.highlight);
        assert_eq!(panel.detail, "Adder Stone / Raven Eye / Joker Card");
        assert_eq!(
            panel.rarities,
            [
                ("Adder Stone", "Epic"),
                ("Raven Eye", "Epic"),
                ("Joker Card", "Epic")
            ]
        );
        let font = Path::new("data/germania-one/GermaniaOne-Regular.ttf");
        for width in [1280, 1920, 3840] {
            let mut renderer = Renderer::new(width, Some(font)).unwrap();
            for &(name, _) in &panel.rarities {
                assert!(catalog().contains_key(name));
                assert!(renderer.cards(&panel, &panel.wording()).is_none());
                renderer
                    .icons
                    .paths
                    .insert(name.into(), (PathBuf::new(), None));
                renderer
                    .icons
                    .cache
                    .insert(name.into(), Some(RgbaImage::new(64, 64)));
            }
            let image = renderer.cards(&panel, &panel.wording()).unwrap();
            let (w, h) = renderer.dimensions();
            assert!(image.width() <= w && image.height() <= h);
        }
        for delta in [
            serde_json::json!({"selection_blocked":true}),
            serde_json::json!({"stock_probe_status":"awaiting_reroll"}),
            serde_json::json!({"choice_1_event":"ui:open","choice_1_class":"InventoryMenu"}),
            serde_json::json!({"stock_sources":"owner_resource|unknown|owner_resource"}),
            serde_json::json!({"item_menu":0}),
        ] {
            let mut hidden = row.as_object().unwrap().clone();
            hidden.extend(delta.as_object().unwrap().clone());
            assert!(Panel::for_row(&hidden).unwrap().title.is_empty());
        }
    }

    #[test]
    fn all_room_rewards_have_circular_icons() {
        let icons = catalog();
        for (room, kinds) in [
            (
                "Grimoire",
                &[
                    "Armor",
                    "Vitality",
                    "Damage",
                    "Dream_Shard",
                    "Crit_Chance",
                    "Crit_Damage",
                    "Reroll",
                ][..],
            ),
            (
                "Astral",
                &["Reroll", "Relearn_Talents", "Upgrade_Talents"][..],
            ),
        ] {
            for kind in kinds {
                for tier in ["Low", "Medium", "High"] {
                    let id = format!("Power_Up_{room}_{kind}_{tier}");
                    let name = crate::items::reward_name(&id).unwrap();
                    assert!(
                        matches!(
                            (room, style(&icons[name])),
                            ("Grimoire", Some(Round::Bonus)) | ("Astral", Some(Round::Astral))
                        ),
                        "{id}"
                    );
                }
            }
        }
        assert!(style(&icons["Dreamcatcher"]).is_none());
    }

    #[test]
    fn round_rewards_preserve_transparent_corners_without_a_frame() {
        let art = RgbaImage::from_pixel(132, 132, image::Rgba([90, 110, 220, 255]));
        for astral in [true, false] {
            let tile = frame::round(&art, None, astral);
            assert_eq!(tile.get_pixel(64, 64), art.get_pixel(66, 66));
            assert_eq!(tile.get_pixel(18, 18)[3], 0);
        }
    }

    #[test]
    fn reads_single_mip_bc1_and_bc3_and_rejects_bad_headers() {
        for (format, stride, w) in [
            (4u32, 8, 128u32),
            (5, 16, 40),
            (5, 16, 100),
            (4, 8, 384),
            (5, 16, 128),
            (5, 16, 132),
            (5, 16, 164),
            (5, 16, 232),
        ] {
            let size = (w as usize / 4).pow(2) * stride;
            let mut data = vec![0; size + 200];
            data[20..29].copy_from_slice(b"oCTexture");
            for (at, value) in [
                (137, w),
                (141, w),
                (149, format),
                (153, size as u32),
                (157, size as u32),
                (size + 196, 0xaabb2222),
            ] {
                data[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
            // Solid red first block, half alpha in BC3.
            data[161] = 128;
            let color = 161 + stride - 8;
            data[color..color + 2].copy_from_slice(&0xf800u16.to_le_bytes());
            let image = decode(&data).unwrap();
            assert_eq!(
                image.get_pixel(3, 3).0,
                [255, 0, 0, if format == 4 { 255 } else { 128 }]
            );
            assert_eq!(image.get_pixel(4, 3)[0], 0);
            assert!(decode(&data[..160]).is_none());
            data[153] = 1;
            assert!(decode(&data).is_none());
        }
    }
}

#[cfg(all(test, feature = "desktop"))]
#[test]
fn stock_game_can_supply_every_catalog_texture() {
    let paths = stock_paths();
    for path in paths.keys() {
        assert!(crate::paths::artwork::safe(path));
    }
    let names: std::collections::HashSet<_> = paths.into_values().collect();
    for name in catalog().values() {
        assert!(
            names.contains(&format!("Ui/{name}.png.Texture.dxt")),
            "missing {name}"
        );
    }
}
