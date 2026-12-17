use super::{Device, Sample};
use libloading::Library;
use std::{
    ffi::{c_int, c_void},
    time::{Duration, Instant},
};

type Handle = *mut c_void;
type Button = unsafe extern "C" fn(Handle, c_int) -> u8;
type Axis = unsafe extern "C" fn(Handle, c_int) -> i16;

// SDL is optional. Steam Input can also expose the keyboard shortcuts directly.
pub(super) struct Controller {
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
    scan: Instant,
}

const CONTROLLERS: u32 = 0x2000;
impl Controller {
    pub(super) fn new() -> Option<Self> {
        // All functions come from one SDL2 library retained for the handle lifetime.
        unsafe {
            let lib = Library::new("libSDL2-2.0.so.0").ok()?;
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
                scan: Instant::now(),
            };
            if init(CONTROLLERS) != 0 {
                return None;
            }
            Some(pad)
        }
    }
    pub(super) fn sample(&mut self) -> Option<Sample> {
        let now = Instant::now();
        // Open, read and close on the UI thread, never poll a detached handle.
        unsafe {
            (self.update)();
            if !self.handle.is_null() && (self.attached)(self.handle) == 0 {
                (self.close)(self.handle);
                self.handle = std::ptr::null_mut();
                self.scan = now + Duration::from_secs(2);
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
                return None;
            }
            let mut keys = [false; 15];
            for (i, key) in keys.iter_mut().enumerate() {
                *key = (self.button)(h, i as i32) != 0;
            }
            let x = (self.axis)(h, 0);
            let y = (self.axis)(h, 1);
            let family = match (self.family)(h) {
                3 | 4 => Device::PlayStation,
                7 => Device::DualSense,
                5 | 11..=13 => Device::Switch,
                _ => Device::Xbox,
            };
            Some(Sample {
                keys,
                x,
                y,
                right_y: (self.axis)(h, 3),
                triggers: [(self.axis)(h, 4), (self.axis)(h, 5)],
                family,
            })
        }
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                (self.close)(self.handle);
            }
            (self.quit)(CONTROLLERS);
        }
    }
}
