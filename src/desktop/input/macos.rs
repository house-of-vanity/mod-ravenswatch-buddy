use super::{Device, Sample};
use objc2_game_controller::{GCController, GCDevice};

pub(super) struct Controller;

fn family(name: &str) -> Device {
    let name = name.to_ascii_lowercase();
    if name.contains("dualsense") || name.contains("ps5") {
        Device::DualSense
    } else if name.contains("dualshock") || name.contains("playstation") || name.contains("ps4") {
        Device::PlayStation
    } else if name.contains("switch") || name.contains("joy-con") || name.contains("nintendo") {
        Device::Switch
    } else {
        Device::Xbox
    }
}

fn axis(value: f32) -> i16 {
    (value * i16::MAX as f32) as i16
}

impl Controller {
    pub(super) fn new() -> Option<Self> {
        Some(Self)
    }

    pub(super) fn sample(&mut self) -> Option<Sample> {
        // Read retained Apple controller objects on the UI thread. SDL HID scans
        // can re-enter winit's event handler on macOS.
        unsafe {
            let controllers = GCController::controllers();
            let (pad, game) = controllers
                .iter()
                .find_map(|pad| pad.extendedGamepad().map(|game| (pad, game)))?;
            let dpad = game.dpad();
            let mut keys = [false; 15];
            keys[0] = game.buttonA().isPressed();
            keys[1] = game.buttonB().isPressed();
            keys[2] = game.buttonX().isPressed();
            keys[3] = game.buttonY().isPressed();
            keys[4] = game.buttonOptions().is_some_and(|b| b.isPressed());
            keys[6] = game.buttonMenu().isPressed();
            keys[9] = game.leftShoulder().isPressed();
            keys[10] = game.rightShoulder().isPressed();
            keys[11] = dpad.up().isPressed();
            keys[12] = dpad.down().isPressed();
            keys[13] = dpad.left().isPressed();
            keys[14] = dpad.right().isPressed();
            let left = game.leftThumbstick();
            let vendor = pad.vendorName().map(|n| n.to_string()).unwrap_or_default();
            Some(Sample {
                keys,
                family: family(&format!("{} {vendor}", pad.productCategory())),
                x: axis(left.xAxis().value()),
                y: axis(-left.yAxis().value()),
                right_y: axis(-game.rightThumbstick().yAxis().value()),
                triggers: [
                    axis(game.leftTrigger().value()),
                    axis(game.rightTrigger().value()),
                ],
            })
        }
    }
}

#[test]
fn controller_prompts_follow_apple_product_names() {
    assert!(matches!(
        family("DualSense Wireless Controller"),
        Device::DualSense
    ));
    assert!(matches!(family("DUALSHOCK 4"), Device::PlayStation));
    assert!(matches!(
        family("Nintendo Switch Pro Controller"),
        Device::Switch
    ));
    assert!(matches!(family("Xbox Wireless Controller"), Device::Xbox));
}

#[test]
fn native_poll_handles_repeated_device_discovery() {
    let mut pad = Controller::new().unwrap();
    for _ in 0..256 {
        let _ = pad.sample();
    }
}
