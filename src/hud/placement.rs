#[cfg(any(test, windows, target_os = "linux"))]
use crate::Result;

type Point = (i32, i32);

#[cfg(any(test, target_os = "linux"))]
#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub offset: Point,
    pub pointer_y: i16,
    pub anchor_y: i32,
}

pub(super) struct Placement {
    pub(super) lift: u16,
    limit: Point,
    pub default: Point,
    min_x: i32,
    #[cfg(any(test, windows, target_os = "linux"))]
    file: Option<std::path::PathBuf>,
}

// The Deck scans out a rotated panel. Gamescope draws in desktop orientation.
#[cfg(any(test, target_os = "linux"))]
pub(super) fn surface_size(desktop: (u16, u16), output: Option<(u16, u16)>) -> (u16, u16) {
    match output {
        Some((w, h)) if (h, w) == desktop => desktop,
        Some(size) => size,
        None => desktop,
    }
}

// Only use a single active scanout. Multiple outputs can have different origins.
#[cfg(any(test, target_os = "linux"))]
pub(super) fn scanout(modes: &str) -> Option<(u16, u16)> {
    let mut sizes = modes
        .lines()
        .skip_while(|line| *line != "CRTCs:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| {
            let mut cols = line.split_ascii_whitespace();
            cols.next()?.parse::<u32>().ok()?;
            cols.next()?.parse::<u32>().ok()?;
            if cols.next()? != "(0,0)" {
                return None;
            }
            let (w, h) = cols
                .next()?
                .strip_prefix('(')?
                .strip_suffix(')')?
                .split_once('x')?;
            let size = (w.parse().ok()?, h.parse().ok()?);
            (size.0 > 0 && size.1 > 0).then_some(size)
        });
    let size = sizes.next()?;
    sizes.next().is_none().then_some(size)
}

impl Placement {
    // Reserve the minimap and its prompt below the overlay.
    pub fn map_top(height: u16) -> i32 {
        i32::from(height) * 56 / 100
    }

    // Reserve room for a second pick before the user drags a single one.
    pub fn fit_scale(width: u16, height: u16, requested: f32) -> f32 {
        let (w, h) = super::cards::MAX_SIZE;
        requested
            .min(f32::from(width) / w as f32)
            .min(Self::map_top(height) as f32 / h as f32)
    }

    pub fn new(width: u16, height: u16, w: u16, default_height: u32, margin: u32) -> Self {
        let limit = (
            (i32::from(width) - i32::from(w)).max(0),
            Self::map_top(height),
        );
        let default = (
            (i32::from(width) - i32::from(height) * 21 / 100 - i32::from(w) / 2)
                .clamp(0, (limit.0 - margin as i32).max(0)),
            (limit.1 - default_height as i32).max(0),
        );
        #[cfg(any(test, windows, target_os = "linux"))]
        let file = crate::paths::current().ok().map(|paths| {
            paths
                .state
                .join(format!("positions/position-{width}x{height}.json"))
        });
        Self {
            min_x: (i32::from(width) - i32::from(height) * 36 / 100 - i32::from(w) / 2)
                .clamp(0, default.0),
            lift: 0,
            limit,
            default,
            #[cfg(any(test, windows, target_os = "linux"))]
            file,
        }
    }

    // The host can unlock the entire game surface. Standalone shortcuts
    // retain the original minimap constraints.
    #[cfg(any(test, windows, target_os = "linux"))]
    pub fn unlock(&mut self, height: u16) {
        self.min_x = 0;
        self.limit.1 = i32::from(height);
    }

    pub fn clamp(&self, (x, y): Point) -> Point {
        (x.clamp(self.min_x, self.limit.0), y.clamp(0, self.limit.1))
    }

    // A tall panel temporarily moves up without overwriting the saved anchor.
    pub fn visible(&self, preferred: Point, height: u16) -> Point {
        let (x, y) = self.clamp(preferred);
        (
            x,
            (y - i32::from(self.lift)).clamp(0, (self.limit.1 - i32::from(height)).max(0)),
        )
    }

    #[cfg(any(test, target_os = "linux"))]
    pub fn drag(&self, start: Drag, x: i16, y: i16, height: u16) -> Point {
        let (dx, dy) = start.offset;
        let lift = i32::from(self.lift);
        let mut point = self.visible((i32::from(x) - dx, i32::from(y) - dy + lift), height);
        point.1 += lift;
        // Horizontal drags should not make a temporary lift permanent.
        if y == start.pointer_y {
            point.1 = start.anchor_y;
        }
        point
    }

    #[cfg(any(test, windows, target_os = "linux"))]
    pub fn load(&self) -> Point {
        self.file
            .as_ref()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .map(|point| self.clamp(point))
            .unwrap_or(self.default)
    }

    #[cfg(any(test, windows, target_os = "linux"))]
    pub fn save(&self, point: Point) -> Result<()> {
        if let Some(path) = &self.file {
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, serde_json::to_vec(&point)?)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gamescope_respects_rotated_panels_and_external_monitor_modes() {
        assert_eq!(surface_size((1280, 800), Some((800, 1280))), (1280, 800));
        assert_eq!(surface_size((1920, 1080), Some((3840, 2160))), (3840, 2160));
        assert_eq!(surface_size((1280, 800), None), (1280, 800));
    }

    #[test]
    fn drag_never_pushes_a_panel_off_screen() {
        for (width, height) in [
            (320u16, 480u16),
            (640, 360),
            (1280, 800),
            (1920, 1080),
            (5120, 1440),
            (3840, 2160),
        ] {
            let scale =
                Placement::fit_scale(width, height, (f32::from(width) / 1920.).clamp(0.85, 2.5));
            let (w, h) = crate::hud::cards::MAX_SIZE;
            let w = (w as f32 * scale).round() as u16;
            let h = (h as f32 * scale).round() as u16;
            let p = Placement::new(
                width,
                height,
                w,
                (crate::hud::cards::INFO_HEIGHT as f32 * scale).round() as u32,
                18,
            );
            let start = Drag {
                offset: (i32::from(w) / 2, 10),
                pointer_y: 20,
                anchor_y: p.default.1,
            };
            for x in [i16::MIN, 0, width as i16, i16::MAX] {
                for y in [i16::MIN, 0, height as i16, i16::MAX] {
                    let anchor = p.drag(start, x, y, 28);
                    for visible_h in [28, h] {
                        let (left, top) = p.visible(anchor, visible_h);
                        assert!(left >= 0 && top >= 0);
                        assert!(left + i32::from(w) <= i32::from(width));
                        assert!(top + i32::from(visible_h) <= Placement::map_top(height));
                    }
                }
            }
        }
    }

    #[test]
    fn read_current_output_instead_of_steam_desktop() {
        let modes = "CRTCs:\nid fb pos size\n118 200 (0,0) (3840x2160)\n109 0 (0,0) (0x0)";
        assert_eq!(super::scanout(modes), Some((3840, 2160)));
        assert_eq!(
            super::scanout(&format!("{modes}\n120 210 (0,0) (1920x1080)")),
            None
        );
        assert_eq!(super::scanout(""), None);
    }

    #[test]
    fn default_centers_over_minimap_and_keeps_stats_stable() {
        let p = Placement::new(3840, 2160, 816, 156, 36);
        assert_eq!(p.default, (2979, 1053));
        assert_eq!(p.visible(p.default, 56), p.default);
        assert_eq!(p.visible(p.default, 156), p.default);
        assert_eq!(p.visible(p.default, 616), (2979, 593));
    }

    #[test]
    fn hosted_drag_uses_the_full_surface_and_stays_inside_it() {
        let mut p = Placement::new(1920, 1080, 408, 246, 18);
        let default = p.default;
        p.unlock(1080);
        assert_eq!(p.default, default);
        assert_eq!(p.visible((-100, 900), 246), (0, 834));
        assert_eq!(p.visible((400, 650), 246), (400, 650));
        assert_eq!(p.visible((2500, 950), 308), (1512, 772));
    }

    #[test]
    fn growth_only_lifts_the_panel_by_the_overflow() {
        for (width, height, w, normal, expanded) in [
            (1920, 1080, 408, 246, 308),
            (1280, 800, 347, 209, 262),
            (3840, 2160, 816, 492, 616),
        ] {
            let p = Placement::new(width, height, w, normal, 18);
            let anchor = p.default;
            for h in [28, 58, 78, normal as u16, expanded, expanded - 10, 78, 28] {
                let (x, top) = p.visible(anchor, h);
                assert_eq!(x, anchor.0);
                assert_eq!(top, anchor.1 - (i32::from(h) - normal as i32).max(0));
                assert!(top + i32::from(h) <= Placement::map_top(height));
            }
            let shown = p.visible(anchor, expanded);
            let start = Drag {
                offset: (10, 20),
                pointer_y: (shown.1 + 20) as i16,
                anchor_y: anchor.1,
            };
            assert_eq!(
                p.drag(start, anchor.0 as i16, start.pointer_y, expanded),
                (anchor.0 - 10, anchor.1)
            );
            assert_eq!(
                p.drag(start, anchor.0 as i16, start.pointer_y - 15, expanded),
                (anchor.0 - 10, shown.1 - 15)
            );
            let raised = (anchor.0 - 10, anchor.1 - 150);
            assert_eq!(p.visible(raised, expanded), raised);
            assert_eq!(p.visible(raised, 28), raised);
        }
    }

    #[test]
    fn drag_and_restored_positions_stay_above_the_map() {
        for (width, height, w, h) in [
            (1920, 1080, 408, 326),
            (1280, 800, 347, 277),
            (3840, 2160, 816, 652),
        ] {
            let normal = u32::from(h) * 3 / 4;
            let mut placement = Placement::new(width, height, w, normal, 18);
            let path = std::env::temp_dir().join(format!(
                "buddy-position-{}-{width}.json",
                std::process::id()
            ));
            placement.file = Some(path.clone());
            assert_eq!(
                placement.default.1 + normal as i32,
                Placement::map_top(height)
            );
            for point in [(-100, -100), (0, 5000), (5000, 5000), placement.default] {
                placement.save(point).unwrap();
                let anchor = placement.load();
                assert_eq!(anchor, placement.clamp(point));
                let (x, y) = placement.visible(anchor, h);
                assert!(x + i32::from(w) <= i32::from(width));
                assert!(x + i32::from(w) / 2 >= i32::from(width) - i32::from(height) * 36 / 100);
                assert!(y >= 0 && y + i32::from(h) <= Placement::map_top(height));
            }
            std::fs::remove_file(path).unwrap();
        }
    }
}
