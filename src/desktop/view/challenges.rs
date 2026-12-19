use super::*;
use crate::desktop::{challenges::Challenges, input::Device};

struct Layout {
    center: f32,
    scale: f32,
}

impl Layout {
    fn new(rect: Rect) -> Self {
        let scale = ((rect.width() - 150.) / 90.).clamp(0.75, 1.);
        Self {
            center: rect.right() - 45. * scale,
            scale,
        }
    }

    fn first_modifier(&self, count: usize) -> f32 {
        self.center
            - match count {
                0 | 1 => 0.,
                2 => 14.,
                _ => 25.,
            } * self.scale
    }
}

// Fit text independently on each line. Keep the time legible before shrinking the type.
pub(super) fn row_text(
    p: &Painter,
    rect: Rect,
    r: &Run,
    star: bool,
    selected: bool,
    label: String,
) {
    let layout = Layout::new(rect);
    let at = rect.min + vec2(53., 9.);
    let difficulty = r.challenges.difficulty.is_some();
    let count = r.challenges.modifiers.len();
    let emblem = layout.center - 18. * layout.scale;
    let tiles = layout.first_modifier(count) - 13. * layout.scale;
    let name_right = if difficulty {
        emblem
    } else if star {
        rect.right() - 20.
    } else {
        rect.right()
    };
    let date_right = match (difficulty, count) {
        (true, _) => emblem,
        (false, 0) => rect.right(),
        _ => tiles,
    };
    let label_right = if count > 0 { tiles } else { date_right };
    let line = |y, right: f32, text: String, mut font: FontId, color| {
        let width = (right - at.x - 4.).max(1.);
        let mut galley = p.layout_no_wrap(text, font.clone(), color);
        if galley.size().x > width && galley.text().contains("   ·   ") {
            galley = p.layout_no_wrap(galley.text().replace("   ·   ", " · "), font.clone(), color);
        }
        if galley.size().x > width {
            font.size *= width / galley.size().x;
            galley = p.layout_no_wrap(galley.text().to_owned(), font, color);
        }
        p.galley(at + vec2(0., y), galley, color);
    };
    line(
        0.,
        name_right,
        outcome(r).into(),
        face(18.),
        if selected { GOLD } else { PAPER },
    );
    line(
        25.,
        date_right,
        r.when.format("%b %d   ·   %H:%M").to_string(),
        FontId::proportional(12.),
        DUST,
    );
    line(
        43.,
        label_right,
        label,
        FontId::proportional(12.),
        result_color(&r.result),
    );
}

impl App {
    fn challenge_icon(&mut self, ui: &Ui, id: &str, center: Pos2, size: f32) -> bool {
        let key = self.texture(ui, "@Challenge", id);
        let Some(texture) = self.textures.get(&key) else {
            return false;
        };
        ui.painter().image(
            texture.id(),
            Rect::from_center_size(center, Vec2::splat(size)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        true
    }

    pub(super) fn run_badges(
        &mut self,
        ui: &Ui,
        response: &Response,
        settings: &Challenges,
        selected: bool,
    ) {
        let rect = response.rect;
        if !ui.is_rect_visible(rect)
            || (settings.difficulty.is_none() && settings.modifiers.is_empty())
        {
            return;
        }
        let layout = Layout::new(rect);
        let Layout { center, scale } = layout;
        let count = settings.modifiers.len();
        let p = ui.painter();
        if let Some(name) = settings.difficulty {
            let at = pos2(center, rect.top() + if count == 0 { 38. } else { 22. });
            if !self.challenge_icon(ui, name, at, 35. * scale) {
                diamond(p, at, 16. * scale, BG, GOLD);
                p.text(
                    at,
                    Align2::CENTER_CENTER,
                    name.chars().next().unwrap(),
                    face(16.),
                    GOLD,
                );
            }
        }
        let y = rect.top()
            + if settings.difficulty.is_some() {
                56.
            } else {
                38.
            };
        let start = layout.first_modifier(count);
        for (i, m) in settings.modifiers.iter().take(2).enumerate() {
            let at = pos2(start + i as f32 * 28. * scale, y);
            let fill = if m.helpful {
                Color32::from_rgb(226, 195, 144)
            } else {
                Color32::from_rgb(180, 174, 201)
            };
            diamond(p, at, 13. * scale, fill, fill);
            if !self.challenge_icon(ui, m.id, at, 17. * scale) {
                p.text(
                    at,
                    Align2::CENTER_CENTER,
                    m.name.chars().next().unwrap(),
                    face(13. * scale),
                    BG,
                );
            }
        }
        if count > 2 {
            p.text(
                pos2(center + 29. * scale, y),
                Align2::CENTER_CENTER,
                format!("+{}", count - 2),
                face(14. * scale),
                GOLD,
            );
        }

        let hovered = self.controls.device == Device::Mouse
            && response.hovered()
            && ui.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|p| p.x >= center - 40. * scale)
            });
        if hovered
            || (selected
                && self
                    .challenge_focus
                    .is_some_and(|until| Instant::now() < until))
        {
            Tooltip::for_widget(response).width(260.).show(|ui| {
                if let Some(difficulty) = settings.difficulty {
                    ui.label(title(difficulty, 18.).color(GOLD));
                }
                for m in &settings.modifiers {
                    ui.label(title(m.name, 16.).color(if m.helpful { GOLD } else { VIOLET }));
                    ui.label(small(m.effect));
                }
            });
        }
    }
}

#[test]
fn badges_fit_compact_and_full_width_rows() {
    for w in [210., 232., 244., 262.] {
        let row = Rect::from_min_size(Pos2::ZERO, vec2(w, 76.));
        let layout = Layout::new(row);
        let s = layout.scale;
        // Leave the favorite star and at least 88 points of status text visible.
        assert!(layout.center + 17.5 * s <= w - 19.);
        for count in 1..=5 {
            assert!(layout.first_modifier(count) - 13. * s >= 53. + 88. + 4.);
        }
        assert!(layout.center + 40. * s <= w);
    }
}
