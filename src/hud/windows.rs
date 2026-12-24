//! Click-through, non-activating window over the selected game's client area.
use super::{Renderer, damage::EndScreen, surface_pixels};
use crate::{Result, Snapshot, bridge};
use image::RgbaImage;
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::Path,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::*,
        System::Threading::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

// Titles can include a build or mod suffix. Require the selected executable.
pub(crate) fn find_game(exe: &Path) -> Option<HWND> {
    let mut window = null_mut();
    loop {
        window = unsafe { FindWindowExW(null_mut(), window, null(), null()) };
        if window.is_null() {
            return None;
        }
        let mut client = RECT::default();
        let candidate = unsafe {
            IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER).is_null()
                && GetClientRect(window, &mut client) != 0
                && client.right >= 500
                && client.bottom >= 300
        };
        if candidate && window_exe(window).as_deref() == Some(exe) {
            return Some(window);
        }
    }
}

fn window_exe(window: HWND) -> Option<std::path::PathBuf> {
    let mut pid = 0;
    let mut path = vec![0u16; 32768];
    let mut size = path.len() as u32;
    unsafe {
        if GetWindowThreadProcessId(window, &mut pid) == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let actual = OsString::from_wide(&path[..size as usize]);
        Path::new(&actual).canonicalize().ok()
    }
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

impl Window {
    fn new() -> io::Result<Self> {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("Ravenswatch Buddy HUD"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(hwnd))
    }

    fn show(&self, image: &RgbaImage, at: POINT) -> io::Result<()> {
        let bytes = surface_pixels(image, true);
        let size = SIZE {
            cx: image.width() as i32,
            cy: image.height() as i32,
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy, // Top-down, four bytes per pixel, no row padding.
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                let err = io::Error::last_os_error();
                DeleteDC(dc);
                return Err(err);
            }
            // The DIB above is exactly the size of the BGRA image.
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), bits.cast(), bytes.len());
            let old = SelectObject(dc, bmp);
            let ok = UpdateLayeredWindow(
                self.0,
                null_mut(),
                &at,
                &size,
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
            let error = (ok == 0).then(io::Error::last_os_error);
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            if let Some(err) = error {
                return Err(err);
            }
            // A game regaining focus may itself be topmost. Raise the panel again
            // after every hide/show without activating it or moving the game.
            if SetWindowPos(
                self.0,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

fn display(
    game: HWND,
    read: &mut dyn FnMut() -> Snapshot,
    mut renderer: Renderer,
    stop: &AtomicBool,
) -> Result<()> {
    let hud = Window::new()?;
    let mut results = EndScreen::default();
    let mut previous = None;
    let health = crate::bridge::runtime::Display;
    let mut last_status = None;
    let mut collector_seen = false;
    while !stop.load(Ordering::Relaxed) && unsafe { IsWindow(game) } != 0 {
        let mut msg = MSG::default();
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        let active = unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            GetForegroundWindow() == game
                && IsIconic(game) == 0
                && GetClientRect(game, &mut rect) != 0
                && ClientToScreen(game, &mut origin) != 0
                && rect.right >= 500
                && rect.bottom >= 300
        };
        let snapshot = read();
        collector_seen |= matches!(snapshot, Snapshot::Fresh(_) | Snapshot::Inactive);
        let status = match &snapshot {
            Snapshot::Fresh(_) => "active",
            Snapshot::Missing => "waiting for the game collector",
            Snapshot::Inactive => "no active run",
            Snapshot::Stale => "stale game state",
            Snapshot::Future => "future timestamp",
            Snapshot::Invalid => "invalid or unreadable game state",
        };
        if last_status != Some(status) {
            eprintln!("HUD {status}");
            last_status = Some(status);
        }
        let panel = results.panel(snapshot).filter(|p| {
            active
                && (p.chapter.is_some()
                    || p.rank.is_some()
                    || !p.title.is_empty()
                    || !p.bonuses.is_empty())
        });
        let (w, h) = (rect.right as u16, rect.bottom as u16);
        let next = panel.map(|p| (p, w, h, origin.x, origin.y));
        if next != previous {
            if let Some((panel, ..)) = &next {
                renderer.scale = (f32::from(w) / 1920.).clamp(0.85, 2.5);
                let mut layout = renderer.layout(w, h);
                let (image, lift) = renderer.draw_with_lift(panel);
                layout.lift = lift;
                let (x, y) = layout.visible(layout.default, image.height() as u16);
                origin.x += x + (renderer.dimensions().0.saturating_sub(image.width()) / 2) as i32;
                origin.y += y;
                hud.show(&image, origin)?;
            } else {
                unsafe { ShowWindow(hud.0, SW_HIDE) };
            }
            health.report(next.is_some());
            previous = next;
        }
        thread::sleep(Duration::from_millis(200));
    }
    if !collector_seen {
        return Err("No live Buddy data arrived. Check the selected game folder and start Buddy before Ravenswatch.".into());
    }
    Ok(())
}

pub fn run(game: &Path, state: &Path, font: Option<&Path>, record: bool) -> Result<()> {
    run_with(game, state, font, record, None, false)
}

pub(crate) fn independent(game: &Path, launch: bool) -> Result<()> {
    let state = &crate::paths::current()?.state;
    std::fs::create_dir_all(state)?;
    let _launch = crate::library::lease(&state.join("launch.lock"))?;
    let preferences = bridge::preferences::Preferences::launch();
    let source = bridge::LiveProfile::independent(game, preferences);
    if launch
        && game
            .join("Ravenswatch.exe")
            .canonicalize()
            .ok()
            .and_then(|exe| find_game(&exe))
            .is_none()
    {
        use windows_sys::{Win32::UI::Shell::ShellExecuteW, core::w};
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                w!("open"),
                w!("steam://rungameid/2071280"),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            return Err("Cannot launch Ravenswatch. Check the Steam installation.".into());
        }
    }
    run_with(
        game,
        &game.join("_Logs/Buddy/native"),
        None,
        true,
        Some(source?),
        preferences.hide_overlay,
    )
}

fn run_with(
    game: &Path,
    state: &Path,
    font: Option<&Path>,
    record: bool,
    source: Option<bridge::LiveProfile>,
    hide_overlay: bool,
) -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let exe = game.join("Ravenswatch.exe").canonicalize()?;
    let start = Instant::now();
    let window = loop {
        if let Some(window) = find_game(&exe) {
            break window;
        }
        if start.elapsed() > Duration::from_secs(120) {
            return Err("Could not find the game window in two minutes. Check the game folder in Setup and run both applications as the same user.".into());
        }
        thread::sleep(Duration::from_millis(500));
    };
    eprintln!("Found Ravenswatch, waiting for game data");
    let stop = AtomicBool::new(false);
    let show = |read: &mut dyn FnMut() -> Snapshot| {
        if hide_overlay {
            while unsafe { IsWindow(window) } != 0 {
                thread::sleep(Duration::from_millis(250));
            }
            return Ok(());
        }
        let mut render = || {
            let renderer = Renderer::new(1920, font)?.with_game(Some(game));
            display(window, read, renderer, &stop)
        };
        let result = render();
        if let Err(error) = &result
            && record
            && unsafe { IsWindow(window) } != 0
        {
            eprintln!("HUD unavailable, continuing recording: {error}");
            while unsafe { IsWindow(window) } != 0 {
                thread::sleep(Duration::from_millis(250));
            }
        }
        result
    };
    if let Some(source) = source {
        bridge::with_profile(state, record, &stop, source, show)
    } else {
        bridge::session(state, record, &stop, show)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layered_window_accepts_a_rendered_panel_without_taking_focus() {
        let snapshot = serde_json::from_str(include_str!("../../tests/piper.json")).unwrap();
        let panel = EndScreen::default().panel(snapshot).unwrap();
        let mut renderer = Renderer::new(1920, None).unwrap();
        renderer.layout(1920, 1080);
        let image = renderer.draw(&panel);
        let hud = Window::new().unwrap();
        hud.show(
            &image,
            POINT {
                x: -32000,
                y: -32000,
            },
        )
        .unwrap();
        let mut bounds = RECT::default();
        unsafe {
            assert_ne!(GetForegroundWindow(), hud.0);
            assert_ne!(GetWindowRect(hud.0, &mut bounds), 0);
            assert_ne!(IsWindowVisible(hud.0), 0);
            let styles = GetWindowLongW(hud.0, GWL_EXSTYLE) as u32;
            let required = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            assert_eq!(styles & required, required);
        }
        assert_eq!(bounds.right - bounds.left, image.width() as i32);
        assert_eq!(bounds.bottom - bounds.top, image.height() as i32);
    }
}
