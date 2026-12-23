use super::*;
use crate::bridge::preferences::Preferences;

fn limit(value: u8, step: i32) -> u8 {
    let options = [0, 5, 20, 50];
    let i = options.iter().position(|v| *v == value).unwrap_or_default();
    options[(i as i32 + step).rem_euclid(4) as usize]
}
fn change(draft: &mut Preferences, index: usize, step: i32) {
    match index {
        0 => draft.hide_overlay = !draft.hide_overlay,
        1 => draft.backup_saves = !draft.backup_saves,
        2 => draft.keep_runs = limit(draft.keep_runs, step),
        3 => draft.keep_saves = limit(draft.keep_saves, step),
        4 => {
            draft.screenshots = match (draft.screenshots, step > 0) {
                (None, true) | (Some(false), false) => Some(true),
                (Some(true), true) | (None, false) => Some(false),
                _ => None,
            }
        }
        _ => (),
    }
}

impl App {
    pub(super) fn bridge_rows(&self) -> usize {
        if !self.src.configurable() {
            0
        } else if cfg!(target_os = "linux") || self.src.host.is_some() {
            5
        } else {
            4
        }
    }
    pub(super) fn bridge_panel(&mut self, ui: &mut Ui, input: &Input, rows: usize) {
        if rows == 0 {
            ui.label(small(
                "Select a gaming device to configure its overlay and backups.",
            ));
            return;
        }
        let device = self
            .src
            .host
            .clone()
            .unwrap_or_else(|| "This device".into());
        ui.horizontal(|ui| {
            ui.label(title("Buddy Bridge", 28.));
            if self.editor.busy {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        small(if self.editor.saved.is_some() {
                            "Saving…"
                        } else {
                            "Loading…"
                        })
                        .color(GOLD),
                    );
                });
            } else if self.editor.saved.is_some_and(|p| p != self.editor.draft) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(small("Unsaved changes").color(GOLD));
                });
            }
        });
        let status = &self.editor.runtime;
        if !status.text.is_empty() {
            ui.label(small(&status.text).color(if status.active { PAPER } else { DUST }));
        }
        if let Some(warning) = self.editor.compatibility {
            ui.colored_label(GOLD, warning);
        }
        if let Some(error) = &self.editor.error {
            ui.colored_label(RED, error);
        }
        let editable = !self.editor.busy && self.editor.saved.is_some();
        let retry = !self.editor.busy && self.editor.saved.is_none();
        let order: &[usize] = if rows == 5 {
            &[0, 4, 1, 2, 3]
        } else {
            &[0, 1, 2, 3]
        };
        let split = ui.available_width() >= 710.;
        let moving = input.row != 0 || input.step != 0;
        ui.add_space(6.);
        let left = if split {
            ui.available_width() * 0.575
        } else {
            ui.available_width()
        };

        let group = ui.horizontal_top(|ui| {
            let mut focus = None;
            let mut edit = |ui: &mut Ui| {
                for (name, range) in [
                    ("In-game experience", 0..rows - 3),
                    ("Run history & saves", rows - 3..rows),
                ] {
                    if range.start > 0 {
                        ui.add_space(5.);
                    }
                    paper(ui.ctx()).show(ui, |ui| {
                        section(ui, name, None);
                        for i in range {
                            let id = order[i];
                            let selected = self.setting == i;
                            let (response, mouse) = setting_row(
                                ui,
                                id,
                                self.editor.saved.map(|_| self.editor.draft),
                                selected,
                                editable,
                            );
                            if response.hovered() && !self.controls.device.pad() {
                                focus = Some(id);
                            }
                            if selected && moving {
                                response.scroll_to_me(None);
                            }
                            let step = if response.clicked() {
                                self.setting = i;
                                mouse
                            } else if !selected {
                                0
                            } else if input.accept {
                                1
                            } else {
                                input.step
                            };
                            if editable && step != 0 {
                                change(&mut self.editor.draft, id, step);
                            }
                        }
                    });
                }
            };
            let height = ui
                .vertical(|ui| {
                    ui.set_width(left);
                    edit(ui);
                })
                .response
                .rect
                .height();
            let id = focus.unwrap_or(order[self.setting.min(order.len() - 1)]);
            if split {
                ui.add_space(6.);
                ui.vertical(|ui| {
                    self.preview(ui, id, height);
                });
            }
            id
        });
        if !split {
            paper(ui.ctx()).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(small(HELP[group.inner].1).color(PAPER));
            });
        }
        let dirty = editable && Some(self.editor.draft) != self.editor.saved;
        let shortcut = self.controls.device.labels()[2];
        let caption = if retry {
            format!("{shortcut}  ·  Retry")
        } else {
            format!("{shortcut}  ·  Apply to {device}")
        };
        let notice = "Restart Ravenswatch to use new settings.";
        let caption_width = ui
            .painter()
            .layout_no_wrap(caption.clone(), face(17.), PAPER)
            .size()
            .x;
        let notice_width = ui
            .painter()
            .layout_no_wrap(notice.into(), FontId::proportional(12.), DUST)
            .size()
            .x;
        let stacked = caption_width.max(165.) + notice_width + 36. > ui.available_width();
        if stacked {
            ui.label(small(notice));
        }
        let mut apply = false;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 37.),
            Layout::right_to_left(Align::Center),
            |ui| {
                let button = ui.add_enabled(
                    dirty || retry,
                    Button::new(title(caption, 17.).color(if dirty { BG } else { DUST }))
                        .fill(if dirty { GOLD } else { PANEL })
                        .truncate()
                        .min_size(vec2(165., 35.))
                        .stroke(Stroke::new(1.5_f32, EDGE)),
                );
                apply = (dirty || retry) && (button.clicked() || input.action);
                if stacked {
                    button.on_hover_text(&device);
                } else {
                    ui.label(small(notice));
                }
            },
        );
        if apply {
            self.request(Request::Bridge(dirty.then_some(self.editor.draft)));
        }
    }

    fn screenshot_example(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter_at(r.shrink(6.));
        let scene = r.shrink2(vec2(12., 10.));
        let scene = Rect::from_min_max(scene.min, scene.max - vec2(0., 14.));
        p.rect_filled(scene, 3., Color32::from_rgb(37, 49, 53));
        let side = (scene.height() * 0.43).min(48.);

        let card = |x: f32, y: f32| {
            pos2(
                scene.left() + x * scene.width(),
                scene.top() + y * scene.height(),
            )
        };
        for (x, y) in [(0.04, 0.12), (0.14, 0.8), (0.94, 0.19), (0.68, 0.92)] {
            p.circle_filled(card(x, y), side * 0.52, Color32::from_rgb(29, 40, 44));
        }
        let art = ["Grand Finale", "Stimulant Vibes"];
        for (i, (x, y)) in [(0.31, 0.54), (0.55, 0.54), (0.84, 0.30)]
            .into_iter()
            .enumerate()
        {
            let at = card(x, y);
            let scale = if i == 2 { 0.64 } else { 1. };
            let size = side * scale;
            let key = self.texture(ui, "Pied Piper", art[i % 2]);
            let frame = Rect::from_center_size(at, vec2(size * 1.35, size * 1.53));
            p.rect_filled(frame, 3., INK);
            p.rect_stroke(
                frame,
                3.,
                Stroke::new(1_f32, if i == 1 { DUST } else { GOLD }),
                StrokeKind::Inside,
            );
            if let Some(t) = self.textures.get(&key) {
                p.image(
                    t.id(),
                    Rect::from_center_size(at, Vec2::splat(size * 0.82)),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            } else {
                diamond(
                    &p,
                    at,
                    size * 0.29,
                    if i == 1 { VIOLET } else { GOLD },
                    PAPER,
                );
            }
            p.hline(
                at.x - size * 0.36..=at.x + size * 0.36,
                at.y + size * 0.57,
                Stroke::new(1.5_f32, GOLD),
            );
        }
        let map = card(0.84, 0.79);
        p.circle_filled(map, side * 0.38, INK);
        p.circle_stroke(map, side * 0.38, Stroke::new(1_f32, DUST));
        diamond(&p, map, 3., MINT, PAPER);
        p.text(
            pos2(card(0.43, 0.).x, scene.top() + 3.),
            Align2::CENTER_TOP,
            "Choose a talent",
            face(13.),
            PAPER,
        );
    }
    fn overlay_example(&mut self, ui: &Ui, area: Rect) {
        const KEY: &str = "@settings/overlay";
        if !self.textures.contains_key(KEY)
            && let Ok(image) = crate::hud::Renderer::settings_example(&mut self.icons)
        {
            let pixels = ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            );
            self.textures.insert(
                KEY.into(),
                ui.ctx().load_texture(KEY, pixels, TextureOptions::LINEAR),
            );
        }
        let p = ui.painter();
        if let Some(texture) = self.textures.get(KEY) {
            let fit = area.shrink(8.).size() / texture.size_vec2();
            let size = texture.size_vec2() * fit.x.min(fit.y);
            p.image(
                texture.id(),
                Rect::from_center_size(area.center(), size),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            p.text(
                area.center(),
                Align2::CENTER_CENTER,
                "Pied Piper · Grand Finale",
                face(18.),
                PAPER,
            );
        }
    }

    fn library_example(&mut self, ui: &Ui, id: usize, r: Rect) {
        let (hero, detail) = match id {
            1 => ("Sun Wukong", "Chapter 2  ·  Level 6"),
            2 => ("Geppetto", "Victory  ·  52:07"),
            _ => ("The Snow Queen", "Chapter 3  ·  Level 9"),
        };
        let p = ui.painter_at(r);
        let key = self.texture(ui, hero, "@Portrait");
        let portrait = self.textures.get(&key);
        let side = if portrait.is_some() {
            (r.height() - 75.).clamp(34., 110.)
        } else {
            0.
        };
        let top = r.center().y - (side + 54.) / 2.;
        let x = r.center().x;
        if let Some(t) = portrait {
            p.image(
                t.id(),
                Rect::from_center_size(pos2(x, top + side / 2.), Vec2::splat(side)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        p.text(
            pos2(x, top + side + 18.),
            Align2::CENTER_CENTER,
            hero,
            face(24.),
            PAPER,
        );
        p.text(
            pos2(x, top + side + 43.),
            Align2::CENTER_CENTER,
            detail,
            FontId::proportional(16.),
            if id == 2 { MINT } else { GOLD },
        );
    }

    fn preview(&mut self, ui: &mut Ui, id: usize, height: f32) {
        let (name, description) = HELP[id];
        let frame = paper(ui.ctx());
        let inner = height - frame.total_margin().sum().y;
        frame.show(ui, |ui| {
            let top = ui.cursor().top();
            section(ui, name, None);
            let width = ui.available_width();
            let body =
                ui.painter()
                    .layout(description.into(), FontId::proportional(15.), PAPER, width);
            let free = inner
                - (ui.cursor().top() - top)
                - body.size().y
                - ui.spacing().item_spacing.y
                - 10.;
            let (r, _) = ui.allocate_exact_size(vec2(width, free.max(120.)), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 4., BG);
            match id {
                0 => self.overlay_example(ui, r),
                4 => self.screenshot_example(ui, r),
                _ => self.library_example(ui, id, r),
            }
            if id == 4 {
                for corner in [
                    r.left_top(),
                    r.right_top(),
                    r.left_bottom(),
                    r.right_bottom(),
                ] {
                    let v = r.center() - corner;
                    let sign = vec2(v.x.signum(), v.y.signum());
                    let at = corner + sign * 7.;
                    for d in [vec2(sign.x, 0.), vec2(0., sign.y)] {
                        p.line_segment([at, at + d * 12.], Stroke::new(1.5_f32, GOLD));
                    }
                }
                p.text(
                    r.center_bottom() - vec2(0., 15.),
                    Align2::CENTER_CENTER,
                    "Screenshot with Buddy",
                    FontId::proportional(12.),
                    DUST,
                );
            }
            ui.add_space(10.);
            let (text, _) = ui.allocate_exact_size(body.size(), Sense::hover());
            ui.painter().galley(text.min, body, PAPER);
        });
    }
}
const HELP: [(&str, &str); 5] = [
    (
        "Show overlay",
        "Show live suggestions and combat stats above the minimap. Recording continues with the overlay off.",
    ),
    (
        "Back up on Save & Quit",
        "Keep a backup when you use Save & Quit after a solo chapter. Restoring replaces the whole profile, including ranks and unlocks.",
    ),
    (
        "Run history",
        "Choose how many runs to keep. New recordings remove older runs above the limit. Favorites on the gaming device are protected.",
    ),
    (
        "Saved games",
        "Limit automatic backups. Favorites on the gaming device, manual backups and recovery copies are protected.",
    ),
    (
        "Screenshot copies",
        "Keep Steam’s original and save a copy with Buddy. Requires the overlay and Steam PNG copies. Auto uses your configured folder. On falls back to ~/.screenshots.",
    ),
];
fn setting_row(
    ui: &mut Ui,
    id: usize,
    draft: Option<Preferences>,
    selected: bool,
    editable: bool,
) -> (Response, i32) {
    let on = |v| if v { "On" } else { "Off" };
    let limit = |n| {
        if n == 0 {
            "Unlimited".to_string()
        } else {
            format!("Last {n}")
        }
    };
    let value = draft.map_or_else(
        || "…".to_string(),
        |draft| match id {
            0 => on(!draft.hide_overlay).to_string(),
            1 => on(draft.backup_saves).to_string(),
            2 => limit(draft.keep_runs),
            3 => limit(draft.keep_saves),
            _ => draft.screenshots.map_or("Auto", on).to_string(),
        },
    );
    let (r, response) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            if compact(ui.ctx()) { 38. } else { 48. },
        ),
        Sense::click(),
    );
    let p = ui.painter();
    if selected {
        p.rect_filled(r, 4., Color32::from_rgb(70, 49, 35));
        p.rect_stroke(r, 4., Stroke::new(1_f32, GOLD), StrokeKind::Inside);
        diamond(p, r.left_center(), 4., GOLD, GOLD);
    } else if response.hovered() {
        p.rect_filled(r, 4., INK);
    }
    let color = if selected { GOLD } else { PAPER };
    let width = (r.width() * 0.42).clamp(120., 184.);
    let start = r.right() - width;
    let label = HELP[id].0;
    let text = p.layout(
        label.into(),
        face(if r.width() < 326. { 15. } else { 18. }),
        color,
        (start - r.left() - 14.).max(40.),
    );
    p.galley(
        r.left_center() + vec2(12., -text.size().y / 2.),
        text,
        color,
    );
    let center = pos2(start + width / 2., r.center().y);
    p.text(
        center,
        Align2::CENTER_CENTER,
        value,
        FontId::proportional(15.),
        color,
    );
    if !editable {
        return (response, 0);
    }
    let mut step = 0;
    for direction in [-1, 1] {
        let sign = direction as f32;
        let at = center + vec2(sign * (width / 2. - 12.), 0.);
        let hit = Rect::from_center_size(at, vec2(24., 32.));
        if response.hover_pos().is_some_and(|pos| hit.contains(pos)) {
            p.rect_filled(hit, 4., GOLD.gamma_multiply(0.15));
        }
        if response.clicked()
            && response
                .interact_pointer_pos()
                .is_some_and(|pos| hit.contains(pos))
        {
            step = direction;
        }
        p.add(Shape::line(
            vec![at - vec2(sign * 5., 5.), at, at - vec2(sign * 5., -5.)],
            Stroke::new(1.7_f32, GOLD),
        ));
    }
    (response.on_hover_cursor(CursorIcon::PointingHand), step)
}

#[test]
fn controller_cycles_all_bridge_values_without_applying() {
    let mut p = Preferences::default();
    change(&mut p, 0, 1);
    change(&mut p, 1, 1);
    assert!(p.hide_overlay && p.backup_saves);
    for n in [5, 20, 50, 0] {
        change(&mut p, 2, 1);
        assert_eq!(p.keep_runs, n);
    }
    change(&mut p, 3, -1);
    assert_eq!(p.keep_saves, 50);
    for v in [Some(true), Some(false), None] {
        change(&mut p, 4, 1);
        assert_eq!(p.screenshots, v);
    }
}
