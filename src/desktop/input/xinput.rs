use super::{Device, Sample};
use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::XboxController::{
    XINPUT_GAMEPAD, XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK,
    XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT,
    XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB,
    XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START,
    XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE, XUSER_MAX_COUNT,
};

type GetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

pub(super) struct Controller {
    _library: Library,
    get_state: GetState,
    index: Option<u32>,
    next_scan: Instant,
}

impl Controller {
    pub(super) fn new() -> Option<Self> {
        // SAFETY: Load the operating system's XInput library and retain it for
        // the lifetime of the documented XInputGetState entry point.
        let (library, get_state) = unsafe {
            let library =
                Library::load_with_flags("xinput1_4.dll", LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let get_state = *library.get::<GetState>(b"XInputGetState").ok()?;
            (library, get_state)
        };
        Some(Self {
            _library: library,
            get_state,
            index: None,
            next_scan: Instant::now(),
        })
    }

    fn read(&self, index: u32) -> Option<Sample> {
        let mut state = XINPUT_STATE::default();
        // SAFETY: The index comes from the supported user range, and state is
        // writable for the duration of the call.
        let status = unsafe { (self.get_state)(index, &mut state) };
        (status == 0).then(|| sample_from_gamepad(state.Gamepad))
    }

    pub(super) fn sample(&mut self) -> Option<Sample> {
        if let Some(index) = self.index {
            if let Some(sample) = self.read(index) {
                return Some(sample);
            }
            self.index = None;
        }
        let now = Instant::now();
        if now < self.next_scan {
            return None;
        }
        self.next_scan = now + Duration::from_secs(2);
        for index in 0..XUSER_MAX_COUNT {
            if let Some(sample) = self.read(index) {
                self.index = Some(index);
                return Some(sample);
            }
        }
        None
    }
}

fn sample_from_gamepad(gamepad: XINPUT_GAMEPAD) -> Sample {
    let buttons = [
        XINPUT_GAMEPAD_A,
        XINPUT_GAMEPAD_B,
        XINPUT_GAMEPAD_X,
        XINPUT_GAMEPAD_Y,
        XINPUT_GAMEPAD_BACK,
        0, // XInputGetState does not report the Guide button.
        XINPUT_GAMEPAD_START,
        XINPUT_GAMEPAD_LEFT_THUMB,
        XINPUT_GAMEPAD_RIGHT_THUMB,
        XINPUT_GAMEPAD_LEFT_SHOULDER,
        XINPUT_GAMEPAD_RIGHT_SHOULDER,
        XINPUT_GAMEPAD_DPAD_UP,
        XINPUT_GAMEPAD_DPAD_DOWN,
        XINPUT_GAMEPAD_DPAD_LEFT,
        XINPUT_GAMEPAD_DPAD_RIGHT,
    ];
    Sample {
        keys: buttons.map(|mask| gamepad.wButtons & mask != 0),
        x: gamepad.sThumbLX,
        y: gamepad.sThumbLY.saturating_neg(),
        right_y: gamepad.sThumbRY.saturating_neg(),
        triggers: [gamepad.bLeftTrigger, gamepad.bRightTrigger].map(|v| i16::from(v) * 128),
        family: Device::Xbox,
    }
}

#[test]
fn xinput_maps_buttons_sticks_and_triggers_to_viewer_controls() {
    let sample = sample_from_gamepad(XINPUT_GAMEPAD {
        wButtons: XINPUT_GAMEPAD_A | XINPUT_GAMEPAD_BACK | XINPUT_GAMEPAD_DPAD_RIGHT,
        sThumbLX: i16::MIN,
        sThumbLY: i16::MAX,
        sThumbRY: i16::MIN,
        bLeftTrigger: 255,
        ..Default::default()
    });
    assert_eq!(
        sample
            .keys
            .iter()
            .enumerate()
            .filter_map(|(i, &pressed)| pressed.then_some(i))
            .collect::<Vec<_>>(),
        [0, 4, 14]
    );
    assert_eq!(
        (sample.x, sample.y, sample.right_y),
        (i16::MIN, -i16::MAX, i16::MAX)
    );
    assert_eq!(sample.triggers, [32640, 0]);
}
