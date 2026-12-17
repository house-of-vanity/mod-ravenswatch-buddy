use eframe::egui::{self, Key};
use libloading::Library;
use std::{
    ffi::{c_int, c_void},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Device {
    #[default]
    Mouse,
    Keys,
    Xbox,
    PlayStation,
    DualSense,
    Switch,
}

impl Device {
    pub fn labels(self) -> [&'static str; 5] {
        match self {
            Self::PlayStation | Self::DualSense => {
                ["Cross", "Circle", "Square", "Triangle", "L2 / R2"]
            }
            Self::Switch => ["B", "A", "Y", "X", "ZL / ZR"],
            Self::Xbox => ["A", "B", "X", "Y", "LT / RT"],
            _ => ["Enter", "Esc", "R", "F", "Tab"],
        }
    }
    pub fn pad(self) -> bool {
        !matches!(self, Self::Mouse | Self::Keys)
    }
}

#[derive(Default)]
pub struct Input {
    pub inspect: [i32; 2],
    pub row: i32,
    pub scroll: f32,
    pub step: i32,
    pub tab: i32,
    pub accept: bool,
    pub back: bool,
    pub action: bool,
    pub star: bool,
    pub player: bool,
}

type Handle = *mut c_void;
type Button = unsafe extern "C" fn(Handle, c_int) -> u8;
type Axis = unsafe extern "C" fn(Handle, c_int) -> i16;

// SDL is optional. Steam Input can also expose the keyboard shortcuts directly.
struct Pad {
    _lib: Library,
    handle: Handle,
    update: unsafe extern "C" fn(),
    count: unsafe extern "C" fn() -> c_int,
    open: unsafe extern "C" fn(c_int) -> Handle,
    attached: unsafe extern "C" fn(Handle) -> c_int,
    family: unsafe extern "C" fn(Handle) -> c_int,
    close: unsafe extern "C" fn(Handle),
    quit: unsafe extern "C" fn(u32),
    button: Button,
    axis: Axis,
    previous: [bool; 15],
    previous_direction: [i32; 2],
    repeat: Instant,
    scan: Instant,
}

const CONTROLLERS: u32 = 0x2000;
impl Pad {
    fn new() -> Option<Self> {
        let names = if cfg!(target_os = "macos") {
            &[
                "/opt/homebrew/lib/libSDL2.dylib",
                "/usr/local/lib/libSDL2.dylib",
            ][..]
        } else {
            &["libSDL2-2.0.so.0"][..]
        };
        // All functions come from one SDL2 library retained for the handle lifetime.
        unsafe {
            let lib = names.iter().find_map(|s| Library::new(s).ok())?;
            let init = *lib
                .get::<unsafe extern "C" fn(u32) -> c_int>(b"SDL_InitSubSystem")
                .ok()?;
            let pad = Self {
                handle: std::ptr::null_mut(),
                update: *lib.get(b"SDL_GameControllerUpdate").ok()?,
                count: *lib.get(b"SDL_NumJoysticks").ok()?,
                open: *lib.get(b"SDL_GameControllerOpen").ok()?,
                attached: *lib.get(b"SDL_GameControllerGetAttached").ok()?,
                family: *lib.get(b"SDL_GameControllerGetType").ok()?,
                close: *lib.get(b"SDL_GameControllerClose").ok()?,
                quit: *lib.get(b"SDL_QuitSubSystem").ok()?,
                button: *lib.get(b"SDL_GameControllerGetButton").ok()?,
                axis: *lib.get(b"SDL_GameControllerGetAxis").ok()?,
                _lib: lib,
                previous: [false; 15],
                previous_direction: [0, 0],
                repeat: Instant::now(),
                scan: Instant::now(),
            };
            if init(CONTROLLERS) != 0 {
                return None;
            }
            Some(pad)
        }
    }
    fn poll(&mut self, device: &mut Device, input: &mut Input, focused: bool) {
        let now = Instant::now();
        // Open, read and close on the UI thread, never poll a detached handle.
        unsafe {
            (self.update)();
            if !self.handle.is_null() && (self.attached)(self.handle) == 0 {
                (self.close)(self.handle);
                self.handle = std::ptr::null_mut();
                *device = Device::Keys;
                self.previous.fill(false);
            }
            if self.handle.is_null() && now >= self.scan {
                self.scan = now + Duration::from_secs(2);
                for i in 0..(self.count)() {
                    self.handle = (self.open)(i);
                    if !self.handle.is_null() {
                        break;
                    }
                }
            }
            let h = self.handle;
            if h.is_null() {
                return;
            }
            let mut keys = [false; 15];
            for (i, key) in keys.iter_mut().enumerate() {
                *key = (self.button)(h, i as i32) != 0;
            }
            let x = (self.axis)(h, 0);
            let y = (self.axis)(h, 1);
            let old = self.previous;
            // Keep shoulder shortcuts alongside analog triggers.
            for (button, axis) in [(9, 4), (10, 5)] {
                keys[button] |= (self.axis)(h, axis) > if old[button] { 8000 } else { 16000 };
            }
            self.previous = keys;
            if !focused {
                return;
            }
            let direction = stick_direction(x, y);
            let right = f32::from((self.axis)(h, 3)) / 32768.;
            if right.abs() > 0.3 {
                input.scroll = -right * 16.;
            }
            let edge = |i: usize| keys[i] && !old[i];
            let fresh = (0..keys.len()).any(edge)
                || (direction != [0, 0] && self.previous_direction != direction);
            self.previous_direction = direction;
            if direction == [0, 0]
                && input.scroll == 0.
                && !fresh
                && (now < self.repeat || !keys[11..].iter().any(|b| *b))
            {
                return;
            }

            *device = match (self.family)(h) {
                3 | 4 => Device::PlayStation,
                7 => Device::DualSense,
                5 | 11..=13 => Device::Switch,
                _ => Device::Xbox,
            };
            if !fresh && now < self.repeat {
                return;
            }
            self.repeat = now + Duration::from_millis(if fresh { 320 } else { 95 });
            let delta = |a: usize, b: usize| i32::from(keys[b]) - i32::from(keys[a]);
            input.inspect = direction;
            input.row = delta(11, 12);
            input.step = delta(13, 14);
            input.tab = i32::from(edge(10)) - i32::from(edge(9));
            input.accept = edge(0);
            input.back = edge(1);
            input.action = edge(2);
            input.star = edge(3);
            input.player = edge(4);
        }
    }
}
impl Drop for Pad {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                (self.close)(self.handle);
            }
            (self.quit)(CONTROLLERS);
        }
    }
}

#[derive(Default)]
pub struct Controls {
    pub device: Device,
    pad: Option<Pad>,
}
impl Controls {
    pub fn new() -> Self {
        Self {
            device: Device::Mouse,
            pad: Pad::new(),
        }
    }
    pub fn read(&mut self, ctx: &egui::Context, settings: bool) -> Input {
        use egui::Event;
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    Event::PointerMoved(_)
                    | Event::PointerButton { .. }
                    | Event::MouseWheel { .. } => self.device = Device::Mouse,
                    Event::Key { pressed: true, .. } => self.device = Device::Keys,
                    _ => continue,
                }
            }
        });
        let mut input = Input::default();
        if let Some(pad) = &mut self.pad {
            pad.poll(&mut self.device, &mut input, ctx.input(|i| i.focused));
        }
        if self.device.pad() {
            if settings {
                input.inspect = [0, 0];
            }
            return input;
        }
        let typing = ctx.wants_keyboard_input();
        ctx.input(|i| {
            let p = |k| i.key_pressed(k);
            if typing || !i.focused {
                return Input {
                    back: p(Key::Escape),
                    ..Default::default()
                };
            }
            let delta = |a, b| i32::from(p(b)) - i32::from(p(a));
            Input {
                inspect: if settings {
                    [0, 0]
                } else {
                    [delta(Key::A, Key::D), delta(Key::W, Key::S)]
                },
                scroll: 0.,
                row: delta(Key::ArrowUp, Key::ArrowDown),
                step: delta(Key::ArrowLeft, Key::ArrowRight),
                tab: if p(Key::Tab) {
                    if i.modifiers.shift { -1 } else { 1 }
                } else {
                    0
                },
                accept: p(Key::Enter),
                back: p(Key::Escape),
                action: p(Key::R),
                star: p(Key::F),
                player: p(Key::P),
            }
        })
    }
}

fn stick_direction(x: i16, y: i16) -> [i32; 2] {
    if x.unsigned_abs().max(y.unsigned_abs()) < 18500 {
        return [0, 0];
    }
    if x.unsigned_abs() > y.unsigned_abs() {
        [i32::from(x.signum()), 0]
    } else {
        [0, i32::from(y.signum())]
    }
}

#[cfg(test)]
#[test]
fn left_stick_selects_one_grid_direction_and_ignores_drift() {
    assert_eq!(stick_direction(5000, 2000), [0, 0]);
    assert_eq!(stick_direction(-20000, 32767), [0, 1]);
    assert_eq!(stick_direction(i16::MIN, 1000), [-1, 0]);
    assert_eq!(stick_direction(19000, 0), [1, 0]);
    assert_eq!(stick_direction(0, -19000), [0, -1]);
}
