//! The recorder reads only display preferences. Hotkeys stay with the desktop.
use std::sync::OnceLock;
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Control {
    pub visible: bool,
    pub suspended: bool,
    pub mouse: bool,
    pub vulkan: bool,
    pub gamescope: Option<bool>,
    pub opacity: u8,
}
impl Default for Control {
    fn default() -> Self {
        Self {
            visible: true,
            suspended: false,
            mouse: false,
            vulkan: false,
            gamescope: None,
            opacity: 100,
        }
    }
}
impl Control {
    #[cfg(any(test, target_os = "linux"))]
    pub fn external_layer(self, auto: bool) -> bool {
        self.gamescope.unwrap_or(auto)
    }

    pub fn read() -> Option<Self> {
        let file = crate::paths::current()
            .ok()?
            .config
            .join("overlay-control.json");
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }
    #[cfg(feature = "desktop")]
    pub fn write(self) -> crate::Result<()> {
        let dir = &crate::paths::current()?.config;
        std::fs::create_dir_all(dir)?;
        crate::library::atomic(
            &dir.join("overlay-control.json"),
            &serde_json::to_vec(&self)?,
        )
    }
    pub fn tint(self, image: &mut image::RgbaImage) {
        if self.opacity < 100 {
            for p in image.pixels_mut() {
                p[3] = (u16::from(p[3]) * u16::from(self.opacity.max(20)) / 100) as u8;
            }
        }
    }
    // A native input surface is used only while repositioning. Keep the
    // normal window visible until the game has a live Vulkan swapchain.
    pub fn use_layer(self, visible: bool) -> bool {
        SINK.get().is_some_and(|sink| {
            sink(if self.vulkan && self.visible && visible && !self.mouse {
                Paint::Check
            } else {
                Paint::Hide
            })
        })
    }
}
pub enum Paint<'a> {
    Check,
    Hide,
    Image {
        rgba: &'a [u8],
        size: [usize; 2],
        origin: [i32; 2],
        screen: [u16; 2],
    },
}
pub type Sink = for<'a> fn(Paint<'a>) -> bool;
static SINK: OnceLock<Sink> = OnceLock::new();
#[cfg(feature = "desktop")]
pub fn install_sink(sink: Sink) {
    let _ = SINK.set(sink);
}
// Only the combined host provides global mouse-mode controls.
#[cfg(any(windows, target_os = "linux"))]
pub(super) fn hosted() -> bool {
    SINK.get().is_some()
}
pub fn paint(image: &image::RgbaImage, x: i32, y: i32, w: u16, h: u16) -> bool {
    SINK.get().is_some_and(|sink| {
        sink(Paint::Image {
            rgba: image.as_raw(),
            size: [image.width() as usize, image.height() as usize],
            origin: [x, y],
            screen: [w, h],
        })
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_is_passive_and_old_settings_get_full_opacity() {
        let settings: Control = serde_json::from_str(r#"{"visible":true}"#).unwrap();
        assert_eq!(settings, Control::default());
        assert!(settings.external_layer(true));
        assert!(!settings.external_layer(false));
        assert!(
            !Control {
                gamescope: Some(false),
                ..settings
            }
            .external_layer(true)
        );
        let mut image = image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 200]));
        Control {
            opacity: 50,
            ..settings
        }
        .tint(&mut image);
        assert_eq!(image.as_raw(), &[1, 2, 3, 100]);
    }
}
