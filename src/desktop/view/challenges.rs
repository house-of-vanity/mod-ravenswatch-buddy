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
            difficulty_badge(ui, name, at, 35. * scale, |ui, id, at, size| {
                self.challenge_icon(ui, id, at, size)
            });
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
            modifier_badge(ui, m, at, 13. * scale, |ui, id, at, size| {
                self.challenge_icon(ui, id, at, size)
            });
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
            guide(response, settings, |ui, id, at, size| {
                self.challenge_icon(ui, id, at, size)
            });
        }
    }
}

fn guide(
    row: &Response,
    settings: &Challenges,
    mut icon: impl FnMut(&Ui, &str, Pos2, f32) -> bool,
) -> Option<Rect> {
    let count = settings.modifiers.len();
    let screen = row.ctx.content_rect();
    let width = if count == 0 { 182_f32 } else { 322. }.min((screen.width() - 42.).max(1.));
    let frame = Frame::popup(&row.ctx.style())
        .fill(PANEL)
        .stroke(Stroke::new(1_f32, EDGE))
        .inner_margin(Margin::symmetric(16, 13))
        .corner_radius(6);
    let mut tip = Tooltip::for_widget(row).gap(10.).width(width);
    tip.popup = tip
        .popup
        .frame(frame)
        .align(RectAlign::RIGHT)
        .align_alternatives(&[RectAlign::RIGHT_START, RectAlign::RIGHT_END]);
    tip.show(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.;
        let (header, _) = ui.allocate_exact_size(vec2(width, 40.), Sense::hover());
        let p = ui.painter();
        let mut title_at = header.left_center();
        if let Some(name) = settings.difficulty {
            let at = title_at + vec2(20., 0.);
            difficulty_badge(ui, name, at, 40., &mut icon);
            title_at.x += 50.;
        }
        p.text(
            title_at,
            Align2::LEFT_CENTER,
            settings.difficulty.unwrap_or("Modifiers"),
            face(24.),
            GOLD,
        );
        if count == 0 {
            return;
        }
        let label = if count == 1 {
            "1 modifier".to_owned()
        } else {
            format!("{count} modifiers")
        };
        p.text(
            header.right_center(),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(13.),
            DUST,
        );
        let edge = header.right_bottom() + vec2(-4., 10.);
        p.hline(header.left()..=edge.x, edge.y, Stroke::new(1_f32, EDGE));
        diamond(p, edge, 4., PANEL, GOLD);
        ui.add_space(19.);
        for m in &settings.modifiers {
            let effect = ui.painter().layout(
                m.effect.into(),
                FontId::proportional(14.),
                PAPER,
                (width - 51.).max(1.),
            );
            let (line, _) = ui.allocate_exact_size(
                vec2(width, 53_f32.max(34. + effect.size().y)),
                Sense::hover(),
            );
            let at = line.left_center() + vec2(19., 0.);
            modifier_badge(ui, m, at, 19., &mut icon);
            let name = line.left_top() + vec2(51., 5.);
            ui.painter().text(
                name,
                Align2::LEFT_TOP,
                m.name,
                face(18.),
                if m.helpful { GOLD } else { VIOLET },
            );
            ui.painter().galley(name + vec2(0., 23.), effect, PAPER);
        }
    })
    .map(|shown| shown.response.rect)
}

fn difficulty_badge(
    ui: &Ui,
    name: &str,
    at: Pos2,
    size: f32,
    mut icon: impl FnMut(&Ui, &str, Pos2, f32) -> bool,
) {
    if !icon(ui, name, at, size) {
        let radius = size * 0.45;
        diamond(ui.painter(), at, radius, BG, GOLD);
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            name.chars().next().unwrap(),
            face(radius),
            GOLD,
        );
    }
}

fn modifier_badge(
    ui: &Ui,
    m: &crate::desktop::challenges::Modifier,
    at: Pos2,
    radius: f32,
    mut icon: impl FnMut(&Ui, &str, Pos2, f32) -> bool,
) {
    let fill = if m.helpful {
        Color32::from_rgb(226, 195, 144)
    } else {
        Color32::from_rgb(180, 174, 201)
    };
    diamond(ui.painter(), at, radius, fill, fill);
    if !icon(ui, m.id, at, radius * 1.31) {
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            m.name.chars().next().unwrap(),
            face(radius),
            BG,
        );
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

#[test]
fn guide_fits_beside_rows_even_with_five_long_effects() {
    let ctx = Context::default();
    style(&ctx);
    let mut settings = Challenges::default();
    let data = serde_json::json!({"game_difficulty":3,
        "run_modifiers":"LoseHpWhenNotInCombat|NoFeathers|StrongerLowLifeEnemies|OneMoreAbilityCharge|NoBossTimer"
    });
    settings.observe(data.as_object().unwrap());
    assert_eq!(settings.modifiers.len(), 5);
    for size in [vec2(760., 520.), vec2(1280., 800.), vec2(1440., 960.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        for y in [10., size.y - 90.] {
            let mut bounds = Rect::NOTHING;
            let mut icons = Vec::new();
            for _ in 0..3 {
                let input = RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let row = ui.interact(
                            Rect::from_min_size(pos2(10., y), vec2(262., 76.)),
                            ui.id().with("run"),
                            Sense::click(),
                        );
                        icons.clear();
                        bounds = guide(&row, &settings, |_, id, _, _| {
                            icons.push(id.to_owned());
                            true
                        })
                        .unwrap();
                    });
                });
            }
            assert!(
                screen.expand(1.).contains_rect(bounds),
                "{size:?} {bounds:?}"
            );
            assert!(
                bounds.left() >= 272. && bounds.width() >= 350.,
                "{bounds:?}"
            );
            assert_eq!(icons.len(), 6);
            assert_eq!(icons[0], "Nightmare");
            assert_eq!(icons[5], "NoBossTimer");
        }
    }
}
