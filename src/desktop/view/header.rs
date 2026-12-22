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
    pub(super) fn header(&mut self, ctx: &Context) -> Response {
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
                    crest(ui);
                    const TITLE_GAP: f32 = 24.;
                    if ui.available_width() >= 848. + TITLE_GAP {
                        ui.label(title("Ravenswatch Buddy", 25.));
                        ui.add_space(TITLE_GAP);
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
                        let settings = tool(ui, "Settings", 36., self.tab == Tab::Options);
                        gear(ui.painter(), settings.rect.center());
                        if settings.on_hover_text("Settings").clicked() {
                            self.tab(Tab::Options);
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
                            self.request(Request::Scan(true));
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
                        self.server_picker(ui);
                        help
                    })
                    .inner
                })
                .inner
            })
            .inner
    }
    fn server_picker(&mut self, ui: &mut Ui) {
        let current = self.src.host.as_deref().unwrap_or(if self.src.all_devices {
            "All Devices"
        } else if self.src.local {
            "Remote Hosts"
        } else {
            "Local folder"
        });
        let mut selected = None;
        let mut add = false;
        let busy = self.pending != 0 && self.connection.error().is_none();
        let (status, dot) = if let Some(error) = self.connection.error() {
            (
                format!(
                    "Offline · cached\n{error}\nRetrying every minute. Use Refresh to try now."
                ),
                RED,
            )
        } else if busy {
            ("Updating…".into(), GOLD)
        } else if self.src.all_devices {
            ("Local and cached recordings".into(), MINT)
        } else if matches!(
            self.connection,
            Connection::Partial(_) | Connection::Connecting
        ) {
            (self.connection.label(), GOLD)
        } else {
            (self.connection.label(), MINT)
        };
        let width = ui.available_width().clamp(124., 176.);
        let (rect, response) = ui.allocate_exact_size(vec2(width, 36.), Sense::click());
        response
            .widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, ui.is_enabled(), current));
        let p = ui.painter();
        let border = if response.hovered() || response.has_focus() {
            GOLD
        } else {
            EDGE
        };
        p.rect(
            rect,
            18.,
            PANEL,
            Stroke::new(1_f32, border),
            StrokeKind::Inside,
        );
        p.circle_filled(rect.left_center() + vec2(16., 0.), 4., dot);
        let mut job = text::LayoutJob::simple_singleline(
            current.to_string(),
            FontId::proportional(14.),
            PAPER,
        );
        job.wrap = text::TextWrapping::truncate_at_width(width - 56.);
        let label = p.layout_job(job);
        p.galley(
            rect.left_center() + vec2(28., -label.size().y / 2.),
            label,
            PAPER,
        );
        let c = rect.right_center() - vec2(17., 0.);
        p.add(Shape::line(
            vec![c + vec2(-4., -2.), c + vec2(0., 2.), c + vec2(4., -2.)],
            Stroke::new(1.6_f32, PAPER),
        ));
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!("{current}\n{status}"));
        Popup::menu(&response).width(206.).gap(5.).show(|ui| {
            ScrollArea::vertical()
                .max_height(ui.ctx().content_rect().height() - 110.)
                .show(ui, |ui| {
                    ui.set_max_width(270.);
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                    ui.set_min_width(170.);
                    if ui
                        .selectable_label(self.src.all_devices, "All Devices")
                        .on_hover_text("Local and cached recordings. Open a server to sync it.")
                        .clicked()
                    {
                        selected = Some(ALL_DEVICES.to_owned());
                    }
                    ui.separator();
                    ui.label(RichText::new("Remote Hosts").color(GOLD));
                    for host in &self.servers.0 {
                        if ui
                            .selectable_label(self.src.host.as_ref() == Some(host), host)
                            .on_hover_text(host)
                            .clicked()
                        {
                            selected = Some(format!("ssh://{host}"));
                        }
                    }
                    ui.separator();
                    if ui.button("+ Add server").clicked() {
                        add = true;
                        ui.close();
                    }
                    ui.separator();
                    let local = if cfg!(target_os = "macos") {
                        "This Mac"
                    } else {
                        "This device"
                    };
                    if ui.selectable_label(self.src.local, local).clicked() {
                        selected = Some(String::new());
                    }
                });
        });
        if add {
            self.tab(Tab::Options);
            self.setting = 0;
            self.address.clear();
            self.focus_address = true;
        } else if let Some(value) = selected {
            match Source::new(Some(&value)) {
                Ok(src) => self.switch(src),
                Err(e) => self.tell(e.to_string()),
            }
        }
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
