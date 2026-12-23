use super::*;

#[derive(Default)]
pub(in crate::desktop) struct Help {
    pub(super) pinned: bool,
    dismissed: bool,
}

impl Help {
    pub(super) fn update(&mut self, button: &Response, input: &mut Input, modal: bool) -> bool {
        if modal {
            *self = Self::default();
            return false;
        }
        let hover = button.hovered() && button.ctx.pointer_hover_pos().is_some();
        self.dismissed &= hover;
        if input.help || button.clicked() {
            self.pinned = !self.pinned;
            self.dismissed = !self.pinned;
        } else if input.back && (self.pinned || (hover && !self.dismissed)) {
            self.pinned = false;
            self.dismissed = true;
            input.back = false;
        }
        self.pinned || (hover && !self.dismissed)
    }

    pub(super) fn close(&mut self) {
        self.pinned = false;
    }
}

fn tool(ui: &mut Ui, label: &str, width: f32, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 36.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    if active || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 18., EDGE);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn gear(p: &Painter, c: Pos2) {
    let stroke = Stroke::new(1.8_f32, GOLD);
    for i in 0..8 {
        let d = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
        p.line_segment([c + d * 7., c + d * 10.], Stroke::new(2.5_f32, GOLD));
    }
    p.circle_stroke(c, 7., stroke);
    p.circle_stroke(c, 3., stroke);
}

fn refresh(p: &Painter, c: Pos2, color: Color32) {
    let arc = (0..=32)
        .map(|i| c + Vec2::angled((5. + i as f32 * 9.5).to_radians()) * 8.)
        .collect();
    p.add(Shape::line(arc, Stroke::new(1.9_f32, color)));
    p.add(Shape::convex_polygon(
        vec![c + vec2(8., -3.), c + vec2(1., -4.), c + vec2(8., -10.)],
        color,
        Stroke::NONE,
    ));
}

impl App {
    pub(super) fn header(
        &mut self,
        ctx: &Context,
        switcher: Option<&mut dyn FnMut(&mut Ui)>,
    ) -> Response {
        TopBottomPanel::top("crown")
            .frame(
                Frame::new()
                    .fill(INK)
                    .inner_margin(Margin::symmetric(16, if compact(ctx) { 4 } else { 10 })),
            )
            .show(ctx, |ui| {
                if self.confirm.is_some() {
                    ui.disable();
                }
                ui.horizontal(|ui| {
                    if switcher.is_none() || ui.available_width() >= 880. {
                        crest(ui);
                    }
                    let (tabs, _) = ui.allocate_exact_size(vec2(244., 42.), Sense::hover());
                    ui.painter().rect_filled(tabs, 21., BG);
                    for (i, (tab, name)) in
                        [(Tab::Runs, "Run History"), (Tab::Saves, "Saved Games")]
                            .into_iter()
                            .enumerate()
                    {
                        let active = self.tab == tab;
                        let rect = Rect::from_min_size(
                            tabs.min + vec2(3. + i as f32 * 120., 3.),
                            vec2(118., 36.),
                        );
                        let button =
                            Button::new(title(name, 18.).color(if active { GOLD } else { DUST }))
                                .fill(if active { EDGE } else { Color32::TRANSPARENT })
                                .stroke(Stroke::NONE)
                                .corner_radius(18);
                        if ui
                            .put(rect, button)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.tab(tab);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let hosted = switcher.is_some();
                        if let Some(switcher) = switcher {
                            switcher(ui);
                        }
                        let device = self.controls.device;
                        let glyph = if device.pad() {
                            let key = self.texture(ui, "", device.sheet());
                            self.textures.get(&key).map(|t| t.id())
                        } else {
                            None
                        };
                        let width = if !device.pad() {
                            36.
                        } else if glyph.is_some() {
                            72.
                        } else {
                            110.
                        };
                        let help = tool(ui, "Controls", width, self.help.pinned);
                        let c = help.rect.right_center() - vec2(18., 0.);
                        ui.painter()
                            .circle_stroke(c, 10., Stroke::new(1.7_f32, GOLD));
                        ui.painter().text(
                            c,
                            Align2::CENTER_CENTER,
                            "?",
                            FontId::proportional(16.),
                            GOLD,
                        );
                        if device.pad() {
                            super::commands::menu_key(
                                ui.painter(),
                                help.rect.left_center() + vec2((width - 36.) / 2., 0.),
                                device,
                                glyph,
                            );
                        }
                        if !hosted {
                            let settings = tool(ui, "Settings", 36., self.tab == Tab::Options);
                            gear(ui.painter(), settings.rect.center());
                            if settings.on_hover_text("Settings").clicked() {
                                self.tab(Tab::Options);
                            }
                        }
                        let busy = self.pending != 0;
                        let scan = ui
                            .add_enabled_ui(!busy, |ui| tool(ui, "Refresh", 36., false))
                            .inner;
                        refresh(
                            ui.painter(),
                            scan.rect.center(),
                            if busy { DUST } else { GOLD },
                        );
                        if scan
                            .on_hover_text("Refresh")
                            .on_disabled_hover_text("Updating…")
                            .clicked()
                        {
                            self.request(Request::Scan);
                        }
                        if self.library_notice() {
                            let notice = tool(ui, "Library details", 32., false);
                            let c = notice.rect.center();
                            ui.painter().add(Shape::convex_polygon(
                                vec![c + vec2(0., -11.), c + vec2(11., 9.), c + vec2(-11., 9.)],
                                GOLD,
                                Stroke::NONE,
                            ));
                            ui.painter().text(
                                c + vec2(0., 2.),
                                Align2::CENTER_CENTER,
                                "!",
                                FontId::proportional(14.),
                                BG,
                            );
                            if notice
                                .on_hover_text("Library details · Open Settings")
                                .clicked()
                            {
                                self.tab(Tab::Options);
                            }
                        }
                        help
                    })
                    .inner
                })
                .inner
            })
            .inner
    }
}

#[test]
fn help_hover_pin_and_back_leave_page_and_restore_controls_alone() {
    let ctx = Context::default();
    let mut help = Help::default();
    let pos = pos2(25., 25.);
    let pointer = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut frame = |events, toggle, back, modal| {
        let mut input = Input {
            help: toggle,
            back,
            ..Default::default()
        };
        let mut visible = false;
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let button = tool(ui, "Controls", 36., help.pinned);
                    visible = help.update(&button, &mut input, modal);
                });
            },
        );
        (visible, input.back)
    };
    frame(vec![], false, false, false);
    assert!(frame(vec![Event::PointerMoved(pos)], false, false, false).0);
    assert!(!frame(vec![Event::PointerGone], false, false, false).0);
    frame(
        vec![Event::PointerMoved(pos), pointer(true)],
        false,
        false,
        false,
    );
    frame(vec![pointer(false)], false, false, false);
    assert!(frame(vec![Event::PointerGone], false, false, false).0);
    assert_eq!(frame(vec![], false, true, false), (false, false));
    assert_eq!(frame(vec![], false, true, false), (false, true));
    assert!(frame(vec![], true, false, false).0);
    assert_eq!(frame(vec![], true, true, true), (false, true));
    assert!(!frame(vec![], false, false, false).0);
}
