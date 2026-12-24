use super::Renderer;
use crate::{Result, bridge, telemetry::Snapshot};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        shape::{ConnectionExt as _, SK, SO},
        xproto::*,
    },
    wrapper::ConnectionExt as _,
};

use super::placement::Drag;

pub fn run(path: &Path, font: Option<&Path>, gamescope: bool, record: bool) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    bridge::session(path, record, &stop, |feed| {
        render(path, font, gamescope, record, &stop, feed)
    })
}

pub(crate) fn independent(
    path: &Path,
    gamescope: bool,
    stop: &AtomicBool,
    profile: bridge::LiveProfile,
) -> Result<()> {
    bridge::with_profile(path, true, stop, profile, |feed| {
        render(path, None, gamescope, true, stop, feed)
    })
}

fn render(
    path: &Path,
    font: Option<&Path>,
    gamescope: bool,
    record: bool,
    stop: &AtomicBool,
    feed: &mut bridge::Feed<'_>,
) -> Result<()> {
    // Keep results and the writer across Gamescope surface changes.
    let mut results = super::damage::EndScreen::default();
    while !stop.load(Ordering::Acquire) {
        let external = super::control::Control::read()
            .unwrap_or_default()
            .external_layer(gamescope);
        if let Err(error) = run_display(path, font, external, gamescope, feed, &mut results, stop) {
            if !record {
                return Err(error);
            }
            eprintln!("HUD unavailable, continuing recording: {error}");
            while !stop.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(100));
            }
            return Err(error);
        }
    }
    Ok(())
}

// Gamescope positions external overlays in physical output pixels, even when
// the Steam desktop switches to a smaller mode after a monitor reconnect.
fn output_size() -> Option<(u16, u16)> {
    let mut active = std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .filter(|entry| {
            std::fs::read_to_string(entry.path().join("enabled"))
                .is_ok_and(|s| s.trim() == "enabled")
        });
    let connector = active.next()?;
    if active.next().is_some() {
        return None;
    }
    let name = connector.file_name();
    let (card, _) = name.to_str()?.split_once('-')?;
    let driver =
        std::fs::read_link(Path::new("/sys/class/drm").join(card).join("device/driver")).ok()?;
    let modes = std::process::Command::new("modetest")
        .arg("-M")
        .arg(driver.file_name()?)
        .arg("-D")
        .arg(Path::new("/dev/dri").join(card))
        .arg("-p")
        .output()
        .ok()?;
    super::placement::scanout(std::str::from_utf8(&modes.stdout).ok()?)
}

// Steam may set only XDG_CURRENT_DESKTOP=gamescope and DISPLAY=:1.
// Its external overlay lives on the compositor's X server, not the game's.
fn overlay_display(gamescope: bool, configured: Option<&str>) -> Option<&str> {
    gamescope.then(|| configured.filter(|s| !s.is_empty()).unwrap_or(":0"))
}

fn run_display(
    path: &Path,
    font: Option<&Path>,
    gamescope: bool,
    auto_gamescope: bool,
    feed: &mut bridge::Feed<'_>,
    results: &mut super::damage::EndScreen,
    stop: &AtomicBool,
) -> Result<()> {
    let configured = std::env::var("RW_BUDDY_DISPLAY").ok();
    let output = overlay_display(gamescope, configured.as_deref());
    let (conn, index) = x11rb::connect(output)?;
    if let Some(output) = output {
        eprintln!("HUD Gamescope display {output}");
    }
    let screen = &conn.setup().roots[index];
    // Gamescope presents external overlays at the output origin. Put the panel
    // inside an ARGB surface, using its own coordinates for both paint and input.
    let depth = if gamescope { 32 } else { screen.root_depth };
    let format = conn
        .setup()
        .pixmap_formats
        .iter()
        .find(|f| f.depth == depth);
    if !matches!(depth, 24 | 32)
        || !format.is_some_and(|f| f.bits_per_pixel == 32)
        || conn.setup().image_byte_order != ImageOrder::LSB_FIRST
    {
        return Err("HUD requires a little-endian X11 display with 32-bit storage".into());
    }
    let desktop = (screen.width_in_pixels, screen.height_in_pixels);
    let (width_px, height_px) = if gamescope {
        super::placement::surface_size(desktop, output_size())
    } else {
        desktop
    };
    eprintln!("HUD surface {width_px}x{height_px}");
    let mut renderer = Renderer::new(width_px, font)?.with_game(path.ancestors().nth(3));
    let mut placement = renderer.layout(width_px, height_px);
    conn.change_window_attributes(
        screen.root,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
    )?
    .check()?;
    let (w, h) = renderer.dimensions();
    let (w, h) = (w as u16, h as u16);
    let mut control = super::control::Control::read().unwrap_or_default();
    let mut interactive = control.mouse || std::env::var("RW_BUDDY_DRAG").as_deref() == Ok("1");
    let mut last_layer = false;
    let mut anchor = placement.load();
    let mut pos = anchor;
    let mut visible_height = 0;
    let mut drag = None;

    let win = conn.generate_id()?;
    let gc = conn.generate_id()?;
    let pix = conn.generate_id()?;
    let attrs = CreateWindowAux::new()
        .override_redirect(1)
        .event_mask(EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE);
    let (visual, attrs) = if gamescope {
        let visual = screen
            .allowed_depths
            .iter()
            .filter(|d| d.depth == depth)
            .flat_map(|d| &d.visuals)
            .find(|v| {
                v.class == VisualClass::TRUE_COLOR
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)
            })
            .ok_or("Gamescope needs an ARGB visual")?
            .visual_id;
        let cmap = conn.generate_id()?;
        conn.create_colormap(ColormapAlloc::NONE, cmap, screen.root, visual)?
            .check()?;
        (
            visual,
            attrs.colormap(cmap).background_pixel(0).border_pixel(0),
        )
    } else {
        (screen.root_visual, attrs)
    };
    let (x, y, width, height) = if gamescope {
        (0, 0, width_px, height_px)
    } else {
        (pos.0 as i16, pos.1 as i16, w, h)
    };
    conn.create_window(
        depth,
        win,
        screen.root,
        x,
        y,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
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
    conn.create_pixmap(depth, pix, win, w, h)?.check()?;
    conn.create_gc(gc, pix, &CreateGCAux::new().graphics_exposures(0))?
        .check()?;

    let mut pointer: Option<GamePointer> = None;
    let mut rect = Rectangle::default();
    let mut mask = Vec::new();
    let mut previous = None;
    let health = crate::bridge::runtime::Display;
    let mut last_status = None;
    let mut layout_settings = super::layout::Layout::default();
    let mut shots = super::shots::Watcher::start((width_px, height_px));
    let mut next = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Some(watcher) = &mut shots {
            watcher.poll((pos.0 + i32::from((w - rect.width) / 2), pos.1));
        }
        let mut save = false;
        let mut moved = anchor;
        while let Some(event) = match conn.poll_for_event()? {
            Some(event) => Some(event),
            None => match &pointer {
                Some(p) => p.conn.poll_for_event()?,
                None => None,
            },
        } {
            match event {
                Event::ConfigureNotify(e)
                    if e.window == screen.root
                        && (e.width, e.height)
                            != (screen.width_in_pixels, screen.height_in_pixels) =>
                {
                    return Ok(());
                }
                Event::Expose(_) if previous.is_some() => {
                    conn.copy_area(pix, win, gc, 0, 0, rect.x, rect.y, rect.width, rect.height)?;
                }
                Event::Error(e) => return Err(format!("X11 error {e:?}").into()),
                Event::ButtonPress(e) if interactive && previous.is_some() && e.detail == 1 => {
                    let (x, y) = coordinates(&pointer, e.root_x, e.root_y);
                    drag = Some(Drag {
                        offset: (i32::from(x) - pos.0, i32::from(y) - pos.1),
                        pointer_y: y,
                        anchor_y: anchor.1,
                    })
                }
                Event::ButtonPress(e) if interactive && previous.is_some() && e.detail == 3 => {
                    drag = None;
                    moved = placement.default;
                    save = true;
                }
                Event::ButtonRelease(e) if e.detail == 1 => {
                    if let Some(start) = drag.take() {
                        let (x, y) = coordinates(&pointer, e.root_x, e.root_y);
                        moved = placement.drag(start, x, y, visible_height);
                        save = true;
                    }
                }
                _ => {}
            }
        }
        if previous.is_some() {
            if let Some(start) = drag {
                let state = if let Some(p) = &pointer {
                    p.conn.query_pointer(p.root)?.reply()?
                } else {
                    conn.query_pointer(screen.root)?.reply()?
                };
                let (x, y) = coordinates(&pointer, state.root_x, state.root_y);
                moved = placement.drag(start, x, y, visible_height);
                if !state.mask.contains(KeyButMask::BUTTON1) {
                    drag = None;
                    save = true;
                }
            }
            anchor = moved;
            let visible = placement.visible(anchor, visible_height);
            let changed = visible != pos;
            if changed {
                pos = visible;
                if gamescope {
                    conn.clear_area(false, win, rect.x, rect.y, rect.width, rect.height)?;
                    rect.x = pos.0 as i16 + ((w - rect.width) / 2) as i16;
                    rect.y = pos.1 as i16;
                    conn.copy_area(pix, win, gc, 0, 0, rect.x, rect.y, rect.width, rect.height)?;
                } else {
                    conn.configure_window(win, &ConfigureWindowAux::new().x(pos.0).y(pos.1))?;
                }
            }
            if interactive && changed && gamescope {
                input(&conn, win, &pointer, rect, &mask, gamescope)?;
            }
            if save && let Err(e) = placement.save(anchor) {
                eprintln!("Cannot save HUD position: {e}");
            }
            conn.flush()?;
        }
        let remaining = next.saturating_duration_since(Instant::now());
        let tick = Duration::from_millis(if drag.is_some() { 12 } else { 30 });
        if !remaining.is_zero() && !feed.wait(remaining.min(tick)) {
            continue;
        }
        next = Instant::now() + Duration::from_millis(200);
        let snapshot = feed.read();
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
            last_status = Some(status);
        }
        let before = control;
        if let Some(new) = super::control::Control::read() {
            if new.external_layer(auto_gamescope) != gamescope {
                let _ = control.use_layer(false);
                return Ok(());
            }
            control = new;
            interactive = control.mouse;
        }
        if !interactive {
            pointer = None;
            drag = None;
        }
        let mut panel = layout_settings.apply(results.panel(snapshot)).filter(|p| {
            p.chapter.is_some()
                || p.rank.is_some()
                || !p.title.is_empty()
                || p.damage.is_some()
                || !p.bonuses.is_empty()
        });
        if !control.visible || control.suspended {
            panel = None;
        }
        let layer = control.use_layer(panel.is_some());
        if layer && let Some(p) = &panel {
            let (mut image, lift) = renderer.draw_with_lift(p);
            placement.lift = lift;
            control.tint(&mut image);
            let (x, y) = placement.visible(anchor, image.height() as u16);
            if super::control::paint(
                &image,
                x + ((w - image.width() as u16) / 2) as i32,
                y,
                width_px,
                height_px,
            ) {
                panel = None;
            }
        }
        let mut redraw = false;
        if panel != previous || before != control || last_layer != layer {
            last_layer = layer;
            if let Some(p) = &panel {
                if interactive && gamescope && pointer.is_none() {
                    pointer = GamePointer::open(screen, output).unwrap_or_else(|e| {
                        eprintln!("HUD mouse unavailable: {e}");
                        None
                    });
                }
                let (mut rgba, lift) = renderer.draw_with_lift(p);
                placement.lift = lift;
                control.tint(&mut rgba);
                if interactive {
                    mask = super::parchment::mask(&rgba);
                }
                let left = (w - rgba.width() as u16) / 2;
                visible_height = rgba.height() as u16;
                pos = placement.visible(anchor, visible_height);
                let old = rect;
                rect = Rectangle {
                    x: left as i16,
                    y: 0,
                    width: rgba.width() as u16,
                    height: visible_height,
                };
                if gamescope {
                    rect.x += pos.0 as i16;
                    rect.y = pos.1 as i16;
                } else {
                    conn.configure_window(
                        win,
                        &ConfigureWindowAux::new()
                            .x(pos.0)
                            .y(pos.1)
                            .height(u32::from(visible_height)),
                    )?;
                }
                input(&conn, win, &pointer, rect, &mask, gamescope)?;
                if !interactive {
                    conn.shape_rectangles(
                        SO::SET,
                        SK::INPUT,
                        ClipOrdering::UNSORTED,
                        win,
                        0,
                        0,
                        &[],
                    )?;
                }
                let w = rect.width;
                let bytes = super::surface_pixels(&rgba, gamescope);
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
                        depth,
                        chunk,
                    )?;
                }
                if gamescope
                    && (old.x, old.y, old.width, old.height)
                        != (rect.x, rect.y, rect.width, rect.height)
                    && old.width > 0
                {
                    conn.clear_area(false, win, old.x, old.y, old.width, old.height)?;
                }
                if previous.is_none() {
                    conn.map_window(win)?;
                }
                if let Some(watcher) = &mut shots {
                    watcher.pixels = Some(rgba.into());
                }
                redraw = true;
            } else {
                if let Some(watcher) = &mut shots {
                    watcher.pixels = None;
                }
                conn.unmap_window(win)?;
                drag = None;
                pointer = None;
                conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &[])?;
            }
            health.report(panel.is_some());
            previous = panel;
        }
        if redraw && previous.is_some() {
            conn.copy_area(pix, win, gc, 0, 0, rect.x, rect.y, rect.width, rect.height)?;
        }
        conn.flush()?;
    }
}

// Gamescope draws on Steam's display but routes the pointer to the game's
// Xwayland server. An input-only window there follows the visible card.
struct GamePointer {
    conn: x11rb::rust_connection::RustConnection,
    win: Window,
    root: Window,
    scale: (f32, f32),
}

impl GamePointer {
    fn open(output: &Screen, overlay: Option<&str>) -> Result<Option<Self>> {
        let Ok(display) =
            std::env::var("RW_BUDDY_INPUT_DISPLAY").or_else(|_| std::env::var("DISPLAY"))
        else {
            return Ok(None);
        };
        if display.is_empty() || Some(display.as_str()) == overlay {
            return Ok(None);
        }
        let (conn, index) = x11rb::connect(Some(&display))?;
        let screen = &conn.setup().roots[index];
        let root = screen.root;
        // A root sibling is behind the fullscreen game even after a raise.
        let mut game = None;
        for child in conn.query_tree(root)?.reply()?.children.into_iter().rev() {
            let Ok(name) = conn
                .get_property(false, child, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 64)?
                .reply()
            else {
                continue;
            };
            if name.value != b"Ravenswatch" {
                continue;
            }
            let geometry = conn.get_geometry(child)?.reply()?;
            if geometry.width > 1 && geometry.height > 1 {
                game = Some((child, geometry));
                break;
            }
        }
        let (parent, geometry) = game.ok_or("Ravenswatch window unavailable")?;
        let scale = (
            f32::from(geometry.width) / f32::from(output.width_in_pixels),
            f32::from(geometry.height) / f32::from(output.height_in_pixels),
        );
        let win = conn.generate_id()?;
        let attrs = CreateWindowAux::new()
            .override_redirect(1)
            .event_mask(EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE);
        conn.create_window(
            0,
            win,
            parent,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &attrs,
        )?
        .check()?;
        conn.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"Buddy mouse",
        )?;
        eprintln!("HUD mouse on {display}");
        Ok(Some(Self {
            conn,
            win,
            root,
            scale,
        }))
    }
}

fn coordinates(pointer: &Option<GamePointer>, x: i16, y: i16) -> (i16, i16) {
    let (sx, sy) = pointer.as_ref().map_or((1., 1.), |p| p.scale);
    (
        (f32::from(x) / sx).round() as i16,
        (f32::from(y) / sy).round() as i16,
    )
}

fn input(
    conn: &impl Connection,
    win: Window,
    pointer: &Option<GamePointer>,
    rect: Rectangle,
    mask: &[(u16, u16, u16)],
    gamescope: bool,
) -> Result<()> {
    let (sx, sy) = pointer.as_ref().map_or((1., 1.), |p| p.scale);
    let width = (f32::from(rect.width) * sx).round().max(1.) as u16;
    let height = (f32::from(rect.height) * sy).round().max(1.) as u16;
    let spans: Vec<_> = mask
        .iter()
        .filter_map(|&(row, left, right)| {
            let y = (f32::from(row) * sy).round() as u16;
            let bottom = ((f32::from(row) + 1.) * sy).round() as u16;
            let x = (f32::from(left) * sx).round() as u16;
            let end = (f32::from(right) * sx).round() as u16;
            (end > x && bottom > y).then(|| Rectangle {
                x: x as i16,
                y: y as i16,
                width: end - x,
                height: bottom - y,
            })
        })
        .collect();
    if let Some(p) = pointer {
        let geometry = ConfigureWindowAux::new()
            .x((f32::from(rect.x) * sx).round() as i32)
            .y((f32::from(rect.y) * sy).round() as i32)
            .width(u32::from(width))
            .height(u32::from(height))
            .stack_mode(StackMode::ABOVE);
        p.conn.configure_window(p.win, &geometry)?;
        p.conn.shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            p.win,
            0,
            0,
            &spans,
        )?;
        p.conn.map_window(p.win)?;
        p.conn.flush()?;
    } else {
        if !gamescope {
            conn.shape_rectangles(
                SO::SET,
                SK::BOUNDING,
                ClipOrdering::UNSORTED,
                win,
                rect.x,
                0,
                &spans,
            )?;
        }
        conn.shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            win,
            rect.x,
            rect.y,
            &spans,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::overlay_display;

    #[test]
    fn gamescope_uses_steam_output_even_without_a_game_display_hint() {
        assert_eq!(overlay_display(true, None), Some(":0"));
        assert_eq!(overlay_display(true, Some("")), Some(":0"));
        assert_eq!(overlay_display(true, Some(":2")), Some(":2"));
        assert_eq!(overlay_display(false, Some(":2")), None);
    }
}
