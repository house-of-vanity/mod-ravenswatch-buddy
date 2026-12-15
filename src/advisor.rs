use image::RgbImage;
use std::{collections::BTreeMap, path::Path};

type Catalog = BTreeMap<String, Vec<f32>>;

fn identify<'a>(
    img: &RgbImage,
    catalog: &'a Catalog,
    x: i32,
    y: i32,
    scale: i32,
) -> Option<&'a str> {
    let mut scores = BTreeMap::new();
    for dx in -1..=1 {
        for dy in -2..=1 {
            for size in [30, 32, 34] {
                let mut patch = [0f32; 81];
                for (i, p) in patch.iter_mut().enumerate() {
                    let coord = |base, offset, grid: i32| {
                        ((base as f32
                            + scale as f32
                                * (offset as f32 + (grid - 4) as f32 * size as f32 / 12.))
                            * img.width() as f32
                            / 1440.)
                            .round() as u32
                    };
                    let [r, g, b] = img
                        .get_pixel(coord(x, dx, i as i32 % 9), coord(y, dy, i as i32 / 9))
                        .0;
                    *p = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
                }
                let mean = patch.iter().sum::<f32>() / 81.;
                let norm = patch.iter().map(|p| (p - mean).powi(2)).sum::<f32>().sqrt();
                if norm < 75. {
                    continue;
                }
                for (name, reference) in catalog {
                    let similarity = patch
                        .iter()
                        .zip(reference)
                        .map(|(p, r)| (p - mean) * r)
                        .sum::<f32>()
                        / (100. * norm);
                    let best = scores.entry(name.as_str()).or_insert(0f32);
                    *best = best.max(similarity);
                }
            }
        }
    }
    let mut ranked: Vec<_> = scores.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let &(name, score) = ranked.first()?;
    (score >= 0.52 && score - ranked.get(1)?.1 >= 0.10).then_some(name)
}

use crate::coach::priority;

pub fn advise(path: &Path) -> super::Result<()> {
    let img = image::open(path)?.into_rgb8();
    if img.width() < 960 || img.width() * 9 != img.height() * 16 {
        return Err("Expected a 16:9 Gamescope frame".into());
    }
    let catalog: Catalog = serde_json::from_str(include_str!("../data/piper.json"))?;
    let mut owned = vec![];
    for i in 0..10 {
        let Some(name) = identify(
            &img,
            &catalog,
            if i % 2 == 0 { 54 } else { 27 },
            698 - 27 * i,
            1,
        ) else {
            break;
        };
        if (i > 0
            && matches!(
                name,
                "Virtuoso" | "Freezing Trap" | "Sound Barrier" | "Horde"
            ))
            || owned.contains(&name)
        {
            break;
        }
        owned.push(name);
    }
    if owned.first() != Some(&"Virtuoso") {
        return Ok(());
    }
    let choices = match (
        identify(&img, &catalog, 193, 479, 2),
        identify(&img, &catalog, 193, 626, 2),
    ) {
        (Some(a), Some(b)) if a != b && !owned.contains(&a) && !owned.contains(&b) => Some([a, b]),
        _ => None,
    };
    rank(&owned, choices)
}

pub fn rank(owned: &[&str], choices: Option<[&str; 2]>) -> super::Result<()> {
    if owned.first() != Some(&"Virtuoso") {
        return Err("Only Pied Piper with Virtuoso is supported".into());
    }
    println!("{}", owned.join(" / "));
    let rank = crate::coach::hero_rank(&crate::coach::Row::new(), "PIPER");
    if let Some([a, b]) = choices {
        if rank.is_some()
            && [a, b]
                .iter()
                .any(|n| !crate::coach::eligible(n, owned, rank))
        {
            return Err("Check talent names, ownership and hero rank".into());
        }
        if a == b || owned.contains(&a) || owned.contains(&b) {
            return Err("Expected two distinct unowned talents".into());
        }
        let (sa, ra) = priority(a, owned);
        let (sb, rb) = priority(b, owned);
        if sa.min(sb) == 0 || sa == sb {
            println!("Choices   {a} / {b}");
        } else if sa > sb {
            println!("1. {a} over {b}\n{ra}");
        } else {
            println!("2. {b} over {a}\n{rb}");
        }
    } else {
        let catalog: Catalog = serde_json::from_str(include_str!("../data/piper.json"))?;
        let mut targets: Vec<_> = catalog
            .keys()
            .map(String::as_str)
            .filter(|n| crate::coach::eligible(n, owned, rank) && priority(n, owned).0 > 0)
            .collect();
        targets.sort_by_key(|n| std::cmp::Reverse(priority(n, owned).0));
        if !targets.is_empty() {
            println!("Look for   {}", targets[..targets.len().min(2)].join(" / "));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dash_build_changes_pick() {
        let base = ["Virtuoso"];
        let dash = ["Virtuoso", "Music of the Spheres"];
        assert!(priority("Sniper", &base).0 > priority("Spinning Solo", &base).0);
        assert!(priority("Sniper", &dash).0 < priority("Spinning Solo", &dash).0);
        assert!(priority("Music of the Spheres", &base).0 > priority("Perfect Harmony", &base).0);
        assert_eq!(priority("Unknown", &base).0, 0);
    }
}
