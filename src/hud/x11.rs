use super::{Panel, Renderer};
use crate::{Result, sample, telemetry::Snapshot};
use std::{path::Path, thread, time::Duration};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        shape::{ConnectionExt as _, SK, SO},
        xproto::*,
    },
    wrapper::ConnectionExt as _,
};

fn single_profile(state: &Path) -> Option<std::path::PathBuf> {
    let dir = state.ancestors().nth(3)?.join("_Save");
    let mut profiles = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|ext| ext == "ob")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.strip_prefix("Profile_"))
                    .is_some_and(|s| s.parse::<u32>().is_ok())
        });
    let first = profiles.next()?;
    profiles.next().is_none().then_some(first)
}

pub fn run(path: &Path, font: Option<&Path>, gamescope: bool) -> Result<()> {
    let (conn, index) = x11rb::connect(None)?;
    let screen = &conn.setup().roots[index];
    let format = conn
        .setup()
        .pixmap_formats
        .iter()
        .find(|f| f.depth == screen.root_depth);
    if screen.root_depth != 24
        || !format.is_some_and(|f| f.bits_per_pixel == 32)
        || conn.setup().image_byte_order != ImageOrder::LSB_FIRST
    {
        return Err("HUD requires a 24-bit X11 display with 32-bit storage".into());
    }
    let renderer = Renderer::new(screen.width_in_pixels, font)?;
    let (w, h) = (renderer.px(436) as u16, renderer.px(120) as u16);
    let win = conn.generate_id()?;
    let gc = conn.generate_id()?;
    let pix = conn.generate_id()?;
    let attrs = CreateWindowAux::new()
        .override_redirect(1)
        .event_mask(EventMask::EXPOSURE);
    conn.create_window(
        screen.root_depth,
        win,
        screen.root,
        16,
        16,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &attrs,
    )?
    .check()?;
    conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"Ravenswatch Buddy",
    )?;
    conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &[])?
        .check()?;
    if gamescope {
        let atom = conn
            .intern_atom(false, b"GAMESCOPE_EXTERNAL_OVERLAY")?
            .reply()?
            .atom;
        conn.change_property32(PropMode::REPLACE, win, atom, AtomEnum::CARDINAL, &[1])?
            .check()?;
    }
    conn.create_pixmap(screen.root_depth, pix, win, w, h)?
        .check()?;
    conn.create_gc(gc, pix, &CreateGCAux::new().graphics_exposures(0))?
        .check()?;
    let mut ranks = crate::inventory::Ranks::new();
    let mut previous = None;
    let mut last_status = None;
    loop {
        let mut snapshot = sample(path).unwrap_or(Snapshot::Invalid);
        let status = std::mem::discriminant(&snapshot);
        if last_status != Some(status) {
            eprintln!(
                "HUD {}",
                match snapshot {
                    Snapshot::Fresh(_) => "active",
                    Snapshot::Invalid => "invalid or unreadable state",
                    Snapshot::Missing => "waiting for collector",
                    Snapshot::Inactive => "inactive",
                    Snapshot::Stale => "stale",
                    Snapshot::Future => "future timestamp",
                }
            );
            if matches!(snapshot, Snapshot::Fresh(_)) {
                ranks = single_profile(path)
                    .and_then(|p| crate::inventory::ranks(&p).ok())
                    .unwrap_or_default();
            }
            last_status = Some(status);
        }
        if let Snapshot::Fresh(row) = &mut snapshot {
            for (name, key) in [("Pied Piper", "PIPER"), ("Romeo", "ROMEO")] {
                if let Some(rank) = ranks.get(name) {
                    row.insert(format!("profile_rank_{key}"), (*rank).into());
                }
            }
        }
        let panel = Panel::from(&snapshot);
        let mut redraw = false;
        while let Some(event) = conn.poll_for_event()? {
            match event {
                Event::Expose(_) => redraw = true,
                Event::Error(e) => return Err(format!("X11 error {e:?}").into()),
                _ => {}
            }
        }
        if panel != previous {
            if let Some(p) = &panel {
                let rgb = renderer.draw(p);
                let bytes: Vec<_> = rgb.pixels().flat_map(|p| [p[2], p[1], p[0], 0]).collect();
                // Stay below the core X11 request limit. Present only complete frames.
                let stride = w as usize * 4;
                for (i, chunk) in bytes.chunks(stride * 32).enumerate() {
                    conn.put_image(
                        ImageFormat::Z_PIXMAP,
                        pix,
                        gc,
                        w,
                        (chunk.len() / stride) as u16,
                        0,
                        (i * 32) as i16,
                        0,
                        screen.root_depth,
                        chunk,
                    )?;
                }
                if previous.is_none() {
                    conn.map_window(win)?;
                }
                redraw = true;
            } else {
                conn.unmap_window(win)?;
            }
            previous = panel;
        }
        if redraw && previous.is_some() {
            conn.copy_area(pix, win, gc, 0, 0, 0, 0, w, h)?;
        }
        conn.flush()?;
        thread::sleep(Duration::from_millis(200));
    }
}
