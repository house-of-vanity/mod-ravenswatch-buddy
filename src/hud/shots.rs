use super::{Panel, Renderer};
use crate::{Result, telemetry::Snapshot};
use image::{ImageFormat, RgbaImage, imageops};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

#[cfg(any(test, target_os = "linux"))]
mod steam;
#[cfg(target_os = "linux")]
mod watch;
#[cfg(target_os = "linux")]
pub(super) use watch::Watcher;

fn read(path: &Path) -> Result<RgbaImage> {
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    Ok(reader.decode()?.into_rgba8())
}

fn save(mut game: RgbaImage, hud: &RgbaImage, pos: (i32, i32), output: &Path) -> Result<()> {
    let format = ImageFormat::from_path(output)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err("Choose a PNG or JPEG output".into());
    }
    imageops::overlay(&mut game, hud, pos.0.into(), pos.1.into());
    // Floating-point alpha blending can round an opaque screenshot down to 254.
    let game = image::DynamicImage::ImageRgba8(game).into_rgb8();
    let encode = |file: File| -> Result<()> {
        let mut out = BufWriter::new(file);
        if format == ImageFormat::Jpeg {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 94).encode_image(&game)?;
        } else {
            game.write_to(&mut out, format)?;
        }
        out.flush()?;
        Ok(())
    };

    // Publish the complete image in one filesystem event for folder sync tools.
    #[cfg(target_os = "linux")]
    if let Some(parent) = output.parent() {
        use rustix::fs::{AtFlags, CWD, Mode, OFlags, linkat, open};
        use std::os::fd::AsRawFd;
        if let Ok(fd) = open(
            parent,
            OFlags::TMPFILE | OFlags::WRONLY | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        ) {
            encode(File::from(fd.try_clone()?))?;
            let path = format!("/proc/self/fd/{}", fd.as_raw_fd());
            linkat(CWD, path, CWD, output, AtFlags::SYMLINK_FOLLOW)?;
            return Ok(());
        }
    }

    let result = encode(File::create_new(output)?);
    if result.is_err() {
        let _ = std::fs::remove_file(output);
    }
    result
}

pub(crate) fn render(
    source: &Path,
    snapshot: &Snapshot,
    output: &Path,
    font: Option<&Path>,
    at: Option<[u16; 2]>,
) -> Result<()> {
    let panel = Panel::from(snapshot).ok_or("Screenshot requires a fresh snapshot")?;
    let game = read(source)?;
    let (width, height) = (game.width() as u16, game.height() as u16);
    if width < 640 || height < 360 {
        return Err("Screenshot too small".into());
    }
    let mut renderer = Renderer::new(width, font)?.with_game(
        std::env::var_os("RW_BUDDY_GAME_DIR")
            .as_deref()
            .map(Path::new),
    );
    let mut placement = renderer.layout(width, height);
    let (hud, lift) = renderer.draw_with_lift(&panel);
    placement.lift = lift;
    let (x, y) = placement.visible(placement.default, hud.height() as u16);
    let left = (renderer.dimensions().0.saturating_sub(hud.width())) / 2;
    let pos = at.map_or((x + left as i32, y), |[x, y]| (i32::from(x), i32::from(y)));
    if pos.0 as u32 + hud.width() > game.width() || pos.1 as u32 + hud.height() > game.height() {
        return Err("Panel would extend beyond the screenshot".into());
    }
    save(game, &hud, pos, output)
}

#[cfg(any(test, target_os = "linux"))]
fn companion(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(name);
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let timestamp = stem
        .strip_prefix("2071280_")
        .or_else(|| dir.ends_with("2071280/screenshots").then_some(stem))?;
    let (date, index) = timestamp.split_once('_').unwrap_or((timestamp, "0"));
    if date.len() != 14
        || index.is_empty()
        || !date
            .bytes()
            .chain(index.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let folder = if dir.ends_with("2071280/screenshots") {
        dir.join("Buddy")
    } else {
        dir.to_owned()
    };
    Some(folder.join(format!("{stem}-buddy.{ext}")))
}

#[cfg(any(test, target_os = "linux"))]
fn compose(
    source: &Path,
    output: &Path,
    hud: &RgbaImage,
    pos: (i32, i32),
    size: (u16, u16),
) -> Result<()> {
    if !source.symlink_metadata()?.is_file() {
        return Err("Expected a regular screenshot".into());
    }
    let game = read(source)?;
    let (w, h) = (u32::from(size.0), u32::from(size.1));
    // Steam can pad a Gamescope capture by two scanlines (3840×2162).
    if game.dimensions() == (w, h)
        || (game.width() == w && h >= 360 && (h..=h + 2).contains(&game.height()))
    {
        return save(game, hud, pos, output);
    }
    if game.width() * h != game.height() * w || w == 0 || h == 0 {
        return Err("Screenshot and HUD aspect ratios differ".into());
    }
    let scale = game.width() as f32 / w as f32;
    let adjust = |v: f32| (v * scale).round();
    let scaled = imageops::resize(
        hud,
        adjust(hud.width() as f32) as u32,
        adjust(hud.height() as f32) as u32,
        imageops::FilterType::Triangle,
    );
    save(
        game,
        &scaled,
        (adjust(pos.0 as f32) as i32, adjust(pos.1 as f32) as i32),
        output,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn only_steam_screenshots_for_ravenswatch() {
        let dir = Path::new("remote/2071280/screenshots");
        let shared = Path::new("exports");
        assert_eq!(
            companion(dir, "20261217001001_1.jpg").unwrap(),
            dir.join("Buddy/20261217001001_1-buddy.jpg")
        );
        assert_eq!(
            companion(shared, "2071280_20261217001001_1.PNG").unwrap(),
            shared.join("2071280_20261217001001_1-buddy.png")
        );
        for name in [
            "20261217001001_1.jpg",
            "1234_20261217001001_1.jpg",
            "2071280_20261217001001_1-buddy.png",
            "2071280_20261217001001_1.tmp",
        ] {
            assert!(companion(shared, name).is_none());
        }
    }

    #[test]
    fn steam_padding_preserves_native_coordinates() {
        let dir = std::env::temp_dir().join(format!("buddy-padding-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let source = dir.join("source.png");
        let out = dir.join("copy.png");
        RgbaImage::new(640, 362).save(&source).unwrap();
        let pixel = Rgba([255, 0, 0, 255]);
        compose(
            &source,
            &out,
            &RgbaImage::from_pixel(1, 1, pixel),
            (639, 359),
            (640, 360),
        )
        .unwrap();
        let image = read(&out).unwrap();
        assert_eq!(image.dimensions(), (640, 362));
        assert_eq!(*image.get_pixel(639, 359), pixel);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn blend_at_scaled_position_and_preserve_both_files() {
        let dir = std::env::temp_dir().join(format!("buddy-blend-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let source = dir.join("source.png");
        let out = dir.join("copy.png");
        let bg = Rgba([0u8, 0, 0, 255]);
        RgbaImage::from_pixel(16, 12, bg).save(&source).unwrap();
        let panel = RgbaImage::from_pixel(2, 2, Rgba([255, 0, 0, 128]));
        compose(&source, &out, &panel, (1, 2), (8, 6)).unwrap();
        assert!(compose(&source, &out, &panel, (0, 0), (8, 6)).is_err());
        assert!(compose(&source, &source, &panel, (0, 0), (8, 6)).is_err());
        let img = read(&out).unwrap();
        assert_eq!(*img.get_pixel(1, 4), bg);
        assert_eq!(*img.get_pixel(2, 4), Rgba([128, 0, 0, 255]));
        assert_eq!(*read(&source).unwrap().get_pixel(2, 4), bg);
        assert!(compose(&source, &dir.join("bad.png"), &panel, (0, 0), (8, 8)).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
