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
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            WindowsAndMessaging::*,
        },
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

// Unversioned recorders can outlive their desktop. Identify only our own
// layered, non-activating STATIC surfaces, never a game or desktop window.
fn surfaces() -> Vec<(HWND, u32)> {
    let mut list = Vec::new();
    let mut window = null_mut();
    loop {
        window = unsafe {
            FindWindowExW(
                null_mut(),
                window,
                w!("STATIC"),
                w!("Ravenswatch Buddy HUD"),
            )
        };
        if window.is_null() {
            break;
        }
        let required = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32 & required != required {
            continue;
        }
        if !window_exe(window)
            .and_then(|f| {
                f.file_name()
                    .map(|n| n.to_string_lossy().to_ascii_lowercase())
            })
            .is_some_and(|s| matches!(s.as_str(), "buddy.exe" | "ravenswatch-buddy.exe"))
        {
            continue;
        }
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
        }
        if pid != 0 {
            list.push((window, pid));
        }
    }
    list
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(usize)]
pub(crate) enum Output {
    Legacy = 0,
    Waiting = 1,
    Hidden = 2,
    Window = 3,
    Mouse = 4,
    Vulkan = 5,
    Fallback = 6,
    #[default]
    Idle,
}

fn status(hwnd: HWND) -> Output {
    match unsafe { GetPropW(hwnd, w!("Buddy.HUD.v2")) } as usize {
        1 => Output::Waiting,
        2 => Output::Hidden,
        3 => Output::Window,
        4 => Output::Mouse,
        5 => Output::Vulkan,
        6 => Output::Fallback,
        _ => Output::Legacy,
    }
}
#[cfg(feature = "desktop")]
pub(crate) fn output() -> Output {
    let mut found = Output::Idle;
    for (hwnd, _) in surfaces() {
        found = status(hwnd);
        if found != Output::Legacy {
            break;
        }
    }
    found
}

// An explicit "Connect HUD" opens only an RSMM reader. Clip legacy Buddy
// surfaces for this session so that refreshing their content cannot uncover
// a second HUD. No recorder is stopped and no remote process data is changed.
struct Previous(Vec<(HWND, u32)>);
impl Previous {
    fn mask(window: HWND) -> io::Result<()> {
        unsafe {
            let empty = CreateRectRgn(0, 0, 0, 0);
            if empty.is_null() {
                return Err(io::Error::last_os_error());
            }
            if GetWindowRgn(window, empty) != 0 {
                DeleteObject(empty);
                return Err(io::Error::other("HUD already has a window region"));
            }
            if SetWindowRgn(window, empty, 1) == 0 {
                DeleteObject(empty);
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
    fn attach() -> Result<Self> {
        let mut old = Self(Vec::new());
        for (window, pid) in surfaces() {
            if status(window) != Output::Legacy {
                return Err("A connected HUD is already active".into());
            }
            Self::mask(window)?;
            old.0.push((window, pid));
        }
        if old.0.is_empty() {
            return Err("Previous HUD closed".into());
        }
        Ok(old)
    }
}
impl Drop for Previous {
    fn drop(&mut self) {
        for (window, pid) in self.0.drain(..) {
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(window, &mut owner);
                if owner == pid && status(window) == Output::Legacy {
                    SetWindowRgn(window, null_mut(), 1);
                }
            }
        }
    }
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            RemovePropW(self.0, w!("Buddy.HUD.v2"));
            DestroyWindow(self.0)
        };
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
                WS_POPUP | 0x100, // SS_NOTIFY lets the static window receive drag events.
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
        let hud = Self(hwnd);
        hud.report(Output::Waiting);
        Ok(hud)
    }

    fn report(&self, value: Output) {
        unsafe {
            SetPropW(self.0, w!("Buddy.HUD.v2"), value as usize as _);
        }
    }
    fn mouse(&self, interactive: bool) {
        unsafe {
            let flags = GetWindowLongW(self.0, GWL_EXSTYLE) as u32;
            let flags = if interactive {
                flags & !WS_EX_TRANSPARENT
            } else {
                flags | WS_EX_TRANSPARENT
            };
            SetWindowLongW(self.0, GWL_EXSTYLE, flags as i32);
        }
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
    feed: &mut bridge::Feed<'_>,
    renderer: Renderer,
    stop: &AtomicBool,
) -> Result<()> {
    let hud = Window::new()?;
    display_frames(
        &hud,
        feed,
        renderer,
        stop,
        super::control::Control::read,
        || {
            let mut rect = RECT::default();
            let mut origin = POINT::default();
            unsafe {
                if IsWindow(game) == 0 {
                    return None;
                }
                let active = GetForegroundWindow() == game
                    && IsIconic(game) == 0
                    && GetClientRect(game, &mut rect) != 0
                    && ClientToScreen(game, &mut origin) != 0
                    && rect.right >= 500
                    && rect.bottom >= 300;
                Some((active, rect, origin))
            }
        },
    )
}

fn display_frames(
    hud: &Window,
    feed: &mut bridge::Feed<'_>,
    mut renderer: Renderer,
    stop: &AtomicBool,
    mut preferences: impl FnMut() -> Option<super::control::Control>,
    mut viewport: impl FnMut() -> Option<(bool, RECT, POINT)>,
) -> Result<()> {
    let mut results = EndScreen::default();
    let mut previous = None;
    let health = crate::bridge::runtime::Display;
    let mut last_status = None;
    let mut layout_settings = super::layout::Layout::default();
    let mut collector_seen = false;
    let mut control = super::control::Control::default();
    let mut last_layer = false;
    let mut anchor = None;
    let mut drag = None;
    let mut surface = None;
    let mut rendered_lift = 0;
    let mut due = Instant::now();
    let mut save = false;
    while !stop.load(Ordering::Relaxed) {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.hwnd == hud.0 && control.mouse && previous.is_some() {
                    if msg.message == WM_LBUTTONDOWN {
                        if let Some((x, y)) = anchor {
                            SetCapture(hud.0);
                            drag = Some((msg.pt.x, msg.pt.y, x, y));
                        }
                        continue;
                    }
                    if matches!(
                        msg.message,
                        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE
                    ) && drag.take().is_some()
                    {
                        ReleaseCapture();
                        save = true;
                        due = Instant::now();
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let Some((active, rect, mut origin)) = viewport() else {
            break;
        };
        if let (Some((px, py, ax, ay)), Some((left, top, dx, height))) = (drag, surface) {
            let mut cursor = POINT::default();
            if active && unsafe { GetCursorPos(&mut cursor) } != 0 {
                let mut layout = renderer.layout(rect.right as u16, rect.bottom as u16);
                layout.lift = rendered_lift;
                let (_, top_at_start) = layout.visible((ax, ay), height);
                let preferred = if cursor.y == py {
                    layout.clamp((ax + cursor.x - px, ay))
                } else {
                    let lift = i32::from(layout.lift);
                    let (x, y) = layout.visible(
                        (ax + cursor.x - px, top_at_start + cursor.y - py + lift),
                        height,
                    );
                    layout.clamp((x, y + lift))
                };
                let (x, y) = layout.visible(preferred, height);
                anchor = Some(preferred);
                unsafe {
                    SetWindowPos(
                        hud.0,
                        HWND_TOPMOST,
                        left + x + dx,
                        top + y,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOSIZE,
                    );
                }
            } else {
                drag = None;
                unsafe {
                    ReleaseCapture();
                }
            }
        }
        let remaining = due.saturating_duration_since(Instant::now());
        let tick = Duration::from_millis(if control.mouse { 10 } else { 32 });
        if !remaining.is_zero() && !feed.wait(remaining.min(tick)) {
            continue;
        }
        due = Instant::now() + Duration::from_millis(150);
        let before = control;
        control = preferences().unwrap_or(before);
        if control != before {
            let interactive = control.mouse && control.visible && !control.suspended;
            hud.mouse(interactive);
            if !interactive && drag.take().is_some() {
                unsafe {
                    ReleaseCapture();
                }
                save = true;
            }
        }
        let snapshot = feed.read();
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
        let panel = layout_settings.apply(results.panel(snapshot)).filter(|p| {
            active
                && control.visible
                && !control.suspended
                && (p.chapter.is_some()
                    || p.rank.is_some()
                    || !p.title.is_empty()
                    || p.damage.is_some()
                    || !p.bonuses.is_empty())
        });
        let (w, h) = (rect.right as u16, rect.bottom as u16);
        let next = panel.map(|p| (p, w, h, origin.x, origin.y));
        let mut layer = control.use_layer(next.is_some());
        if next != previous || control != before || layer != last_layer || save {
            let resized = previous.as_ref().map(|(_, w, h, _, _)| (*w, *h)) != Some((w, h));
            if let Some((panel, ..)) = &next {
                renderer.scale = (f32::from(w) / 1920.).clamp(0.85, 2.5);
                let mut layout = renderer.layout(w, h);
                if resized || anchor.is_none() {
                    anchor = Some(layout.load());
                }
                if save && let Err(e) = layout.save(anchor.unwrap()) {
                    eprintln!("HUD position: {e}");
                }
                let (mut image, lift) = renderer.draw_with_lift(panel);
                rendered_lift = lift;
                layout.lift = lift;
                control.tint(&mut image);
                let (x, y) = layout.visible(anchor.unwrap(), image.height() as u16);
                let dx = (renderer.dimensions().0.saturating_sub(image.width()) / 2) as i32;
                surface = Some((origin.x, origin.y, dx, image.height() as u16));
                origin.x += x + dx;
                origin.y += y;
                layer = layer && super::control::paint(&image, x + dx, y, w, h);
                if layer {
                    unsafe {
                        ShowWindow(hud.0, SW_HIDE);
                    }
                } else {
                    hud.show(&image, origin)?;
                }
            } else {
                unsafe {
                    ShowWindow(hud.0, SW_HIDE);
                    if drag.take().is_some() {
                        ReleaseCapture();
                    }
                }
            }
            health.report(next.is_some());
            previous = next;
            last_layer = layer;
            save = false;
        }
        // Opening Settings takes focus from the game. The frame must be
        // hidden, but the swapchain can still be connected.
        hud.report(if control.suspended || !control.visible {
            Output::Hidden
        } else if !collector_seen {
            Output::Waiting
        } else if control.mouse {
            Output::Mouse
        } else if !control.vulkan {
            Output::Window
        } else if layer || (previous.is_none() && control.use_layer(true)) {
            Output::Vulkan
        } else {
            Output::Fallback
        });
    }
    let _ = super::control::Control::default().use_layer(false);
    if !collector_seen {
        return Err("No live Buddy data arrived. Check the selected game folder and start Buddy before Ravenswatch.".into());
    }
    Ok(())
}

#[cfg(feature = "desktop")]
pub(crate) fn attach(game: &Path, state: &Path) -> Result<()> {
    if find_game(&game.join("Ravenswatch.exe").canonicalize()?).is_none() {
        return Err("No active game".into());
    }
    if !matches!(
        bridge::LiveProfile::default().sample(state)?,
        Snapshot::Fresh(_) | Snapshot::Inactive
    ) {
        return Err("No live RSMM feed. Start a new session after this game.".into());
    }
    run_with(game, state, None, false, None, true, false)
}
pub fn run(game: &Path, state: &Path, font: Option<&Path>, record: bool) -> Result<()> {
    run_with(game, state, font, record, None, false, false)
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
        false,
        preferences.hide_overlay,
    )
}

fn run_with(
    game: &Path,
    state: &Path,
    font: Option<&Path>,
    record: bool,
    source: Option<bridge::LiveProfile>,
    attach: bool,
    hide_overlay: bool,
) -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dir = crate::paths::current()?.state.clone();
    std::fs::create_dir_all(&dir)?;
    let lease = std::fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("hud.lock"))?;
    lease
        .try_lock()
        .map_err(|_| "A Buddy HUD is already running")?;
    if !attach && !surfaces().is_empty() {
        return Err("Another Buddy HUD is active. Connect to the running session.".into());
    }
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
    let show = |feed: &mut bridge::Feed<'_>| {
        if hide_overlay {
            while unsafe { IsWindow(window) } != 0 {
                thread::sleep(Duration::from_millis(250));
            }
            return Ok(());
        }
        let mut render = || {
            let renderer = Renderer::new(1920, font)?.with_game(Some(game));
            let _previous = if attach {
                Some(Previous::attach()?)
            } else {
                None
            };
            display(window, feed, renderer, &stop)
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
    fn legacy_mask_is_reversible_and_never_ends_capture() {
        let w = Window::new().unwrap();
        assert_eq!(status(w.0), Output::Waiting);
        w.report(Output::Vulkan);
        assert_eq!(status(w.0), Output::Vulkan);
        unsafe {
            RemovePropW(w.0, w!("Buddy.HUD.v2"));
        }
        assert_eq!(status(w.0), Output::Legacy);
        Previous::mask(w.0).unwrap();
        let lease = Previous(vec![(w.0, unsafe { GetCurrentProcessId() })]);
        unsafe {
            let region = CreateRectRgn(0, 0, 1, 1);
            assert_eq!(GetWindowRgn(w.0, region), NULLREGION);
            drop(lease);
            assert_ne!(IsWindow(w.0), 0);
            assert_eq!(GetWindowRgn(w.0, region), 0);
            DeleteObject(region);
        }
    }

    #[test]
    fn same_snapshot_reacts_to_every_change_without_game_focus_or_input() {
        use super::super::control::Control;
        let panel: Snapshot = serde_json::from_str(include_str!("../../tests/piper.json")).unwrap();
        let hud = Window::new().unwrap();
        let renderer = Renderer::new(1920, None).unwrap();
        let mut step = 0;
        let stop = AtomicBool::new(false);
        let prefs = || {
            let expected = [
                Output::Waiting,
                Output::Window,
                Output::Hidden,
                Output::Mouse,
                Output::Fallback,
                Output::Hidden,
                Output::Window,
            ];
            assert_eq!(status(hud.0), expected[step]);
            unsafe {
                assert_eq!(IsWindowVisible(hud.0) != 0, matches!(step, 1 | 3 | 4 | 6));
                assert_eq!(
                    (GetWindowLongW(hud.0, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT) == 0,
                    step == 3
                );
            }
            step += 1;
            if step == expected.len() {
                stop.store(true, Ordering::Relaxed);
            }
            Some(Control {
                visible: step != 2,
                mouse: step == 3,
                vulkan: step == 4,
                suspended: step == 5,
                opacity: 50,
                ..Control::default()
            })
        };
        let viewport = || {
            Some((
                true,
                RECT {
                    right: 1920,
                    bottom: 1080,
                    ..Default::default()
                },
                POINT {
                    x: -32000,
                    y: -32000,
                },
            ))
        };
        display_frames(
            &hud,
            &mut bridge::Feed::for_test(&mut || panel.clone()),
            renderer,
            &stop,
            prefs,
            viewport,
        )
        .unwrap();
        assert_eq!(step, 7);
    }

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
            for active in [true, false, true, false] {
                hud.mouse(active);
                let current = GetWindowLongW(hud.0, GWL_EXSTYLE) as u32;
                assert_eq!(current & WS_EX_TRANSPARENT == 0, active);
                assert_ne!(current & WS_EX_NOACTIVATE, 0);
                assert_ne!(GetForegroundWindow(), hud.0);
            }
        }
        assert_eq!(bounds.right - bounds.left, image.width() as i32);
        assert_eq!(bounds.bottom - bounds.top, image.height() as i32);
    }
}
