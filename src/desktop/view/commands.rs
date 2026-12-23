use super::{super::input::Device, *};
use Action::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Pages,
    Browse,
    Events,
    Restore,
    Latest,
    Favorite,
    Scroll,
    Inspect,
    Player,
    HelpKey,
    Setting,
    Change,
    Apply,
    Select,
    Forget,
    Back,
    Cancel,
    Confirm,
}
const SETTINGS: &[Action] = &[Pages, Setting, Change, Select, Apply, Forget, Scroll, Back];
const RUNS: &[Action] = &[Pages, Browse, Events, Latest, Inspect, Favorite, Scroll];
const SAVES: &[Action] = &[Pages, Browse, Inspect, Restore, Favorite, Scroll];
fn actions_for(tab: Tab, local_restore: bool) -> &'static [Action] {
    match tab {
        Tab::Runs => RUNS,
        Tab::Saves if !local_restore => &[Pages, Browse, Inspect, Favorite, Scroll],
        Tab::Saves => SAVES,
        Tab::Options => SETTINGS,
    }
}

const RESTORE_HEIGHT: f32 = 64.;

impl Action {
    fn paint(
        self,
        p: &Painter,
        bar: Rect,
        texture: Option<TextureId>,
        device: Device,
        saved: bool,
        color: Color32,
    ) {
        let (label, hint_text, keys) = self.prompt(device, saved);
        let x = bar.center().x;
        p.text(
            pos2(x, bar.center().y + 14.),
            Align2::CENTER_CENTER,
            label,
            face(17.),
            color,
        );

        keycaps(
            p,
            pos2(x, bar.center().y - 12.),
            texture,
            device,
            hint_text,
            keys,
        );
    }
    fn prompt(self, device: Device, saved: bool) -> (&'static str, &'static str, &'static [usize]) {
        let [a, b, x, y, triggers] = device.labels();
        let pad = device.pad();
        match self {
            HelpKey if pad => ("Toggle help", device.menu(), &[16]),
            HelpKey => ("Toggle help  (or ?)", "F1", &[0]),
            Inspect if pad => ("Inspect build", "LS", &[8]),
            Inspect => ("Inspect build", "WASD", &[0, 0, 0, 0]),
            Player if pad => (
                "Switch player",
                device.select(),
                if matches!(device, Device::DualSense | Device::PlayStation) {
                    &[18]
                } else {
                    &[17]
                },
            ),
            Player => ("Switch player", "P", &[0]),
            Pages => ("Switch page", triggers, if pad { &[4, 5] } else { &[20] }),
            Browse | Setting => (
                if self == Setting {
                    "Select setting"
                } else if saved {
                    "Browse saves"
                } else {
                    "Browse runs"
                },
                "Up / Down",
                if pad { &[10, 11] } else { &[8, 9] },
            ),
            Events | Change => (
                if self == Change {
                    "Change value"
                } else {
                    "Browse events"
                },
                "Left / Right",
                if pad { &[12, 13] } else { &[10, 11] },
            ),
            Restore => ("Restore", x, if pad { &[2] } else { &[0] }),
            Cancel => ("Cancel", b, if pad { &[1] } else { &[0] }),
            Confirm => ("OK", a, if pad { &[0] } else { &[17] }),
            Back => ("Back", b, if pad { &[1] } else { &[0] }),
            Select => ("Select / connect", a, if pad { &[0] } else { &[17] }),
            Forget => ("Forget device", y, if pad { &[3] } else { &[0] }),
            Apply => ("Apply", x, if pad { &[2] } else { &[0] }),
            Latest => ("Latest event", a, if pad { &[0] } else { &[17] }),
            Favorite => ("Favorite", y, if pad { &[3] } else { &[0] }),
            Scroll => (
                "Scroll",
                if pad { "RS" } else { "Wheel" },
                if pad { &[9] } else { &[6, 7] },
            ),
        }
    }
}
pub(super) fn confirm_buttons(
    ui: &mut Ui,
    device: Device,
    texture: Option<TextureId>,
) -> [bool; 2] {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
        [Cancel, Confirm].map(|action| {
            let (rect, response) =
                ui.allocate_exact_size(vec2(width, RESTORE_HEIGHT), Sense::click());
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            let fill = if response.hovered() { EDGE } else { INK };
            ui.painter()
                .rect(rect, 3., fill, Stroke::new(1_f32, EDGE), StrokeKind::Inside);
            action.paint(
                ui.painter(),
                rect,
                texture,
                device,
                true,
                if action == Confirm { GOLD } else { PAPER },
            );
            response.clicked()
        })
    })
    .inner
}

impl Device {
    fn menu(self) -> &'static str {
        match self {
            Device::PlayStation | Device::DualSense => "Options",
            Device::Switch => "+",
            _ => "Menu",
        }
    }
    pub(super) fn select(self) -> &'static str {
        match self {
            Device::PlayStation => "Share",
            Device::DualSense => "Create",
            Device::Switch => "−",
            Device::Xbox => "View",
            _ => "P",
        }
    }

    pub(super) fn sheet(self) -> &'static str {
        match self {
            Device::PlayStation => "@ButtonsPS4",
            Device::DualSense => "@ButtonsPS5",
            Device::Xbox => "@ButtonsXbox",
            Device::Switch => "@ButtonsSwitch",
            _ => "@ButtonsPC",
        }
    }
}

fn keycaps(
    p: &Painter,
    c: Pos2,
    texture: Option<TextureId>,
    device: Device,
    hint: &str,
    keys: &[usize],
) {
    let Some(t) = texture else {
        let font = FontId::proportional(13.);
        let width = p.layout_no_wrap(hint.into(), font.clone(), PAPER).size().x + 14.;
        p.rect(
            Rect::from_center_size(c, vec2(width.max(24.), 23.)),
            5.,
            BG,
            Stroke::new(1_f32, EDGE),
            StrokeKind::Inside,
        );
        p.text(c, Align2::CENTER_CENTER, hint, font, GOLD);
        return;
    };
    for (j, cell) in keys.iter().enumerate() {
        let center = c + vec2((j as f32 - (keys.len() - 1) as f32 / 2.) * 26., 0.);
        let uv = Rect::from_min_size(
            pos2((*cell % 8) as f32 / 8., (*cell / 8) as f32 / 4.),
            vec2(0.125, 0.25),
        )
        .shrink(0.0007);
        p.image(
            t,
            Rect::from_center_size(center, Vec2::splat(26.)),
            uv,
            Color32::WHITE,
        );
        if !device.pad() && *cell == 0 {
            let text = if keys.len() > 1 {
                &hint[j..j + 1]
            } else {
                hint
            };
            p.text(
                center,
                Align2::CENTER_CENTER,
                text,
                face(if text.len() > 1 { 11. } else { 15. }),
                PAPER,
            );
        }
    }
}

pub(super) fn menu_key(p: &Painter, c: Pos2, device: Device, texture: Option<TextureId>) {
    let (_, label, keys) = HelpKey.prompt(device, false);
    keycaps(p, c, texture, device, label, keys);
}

impl App {
    pub(super) fn help_panel(&mut self, ctx: &Context, button: &Response, party: bool) {
        let device = self.controls.device;
        let mut close = false;
        let shown = Area::new(Id::new("controls"))
            .order(Order::Foreground)
            .movable(false)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(button.rect.right_bottom() + vec2(0., 16.))
            .show(ctx, |ui| {
                paper(ctx)
                    .corner_radius(10)
                    .inner_margin(15)
                    .show(ui, |ui| {
                        ui.set_width(300.);
                        ui.spacing_mut().item_spacing.y = 2.;
                        ui.horizontal(|ui| {
                            ui.label(title("Controls", 22.).color(GOLD));
                            ui.label(small(match self.tab {
                                Tab::Runs => "Run History",
                                Tab::Saves => "Saved Games",
                                Tab::Options => "Settings",
                            }));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.help.pinned {
                                    close = ui
                                        .add(Button::new(RichText::new("×").size(21.)).frame(false))
                                        .on_hover_text("Close controls")
                                        .clicked();
                                }
                            });
                        });
                        let (rule, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 13.), Sense::hover());
                        ui.painter().hline(
                            rule.x_range(),
                            rule.center().y,
                            Stroke::new(1_f32, EDGE),
                        );
                        diamond(
                            ui.painter(),
                            rule.right_center() - vec2(4., 0.),
                            3.,
                            EDGE,
                            GOLD,
                        );
                        let texture = self.texture(ui, "", device.sheet());
                        let texture = self.textures.get(&texture).map(|t| t.id());
                        let actions = actions_for(self.tab, self.src.can_restore());
                        for action in actions
                            .iter()
                            .copied()
                            .chain(party.then_some(Player))
                            .chain([HelpKey])
                        {
                            let (mut label, hint, keys) =
                                action.prompt(device, self.tab == Tab::Saves);
                            if action == Scroll && self.tab == Tab::Runs {
                                label = "Scroll Chronicle";
                            }
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 32.),
                                Sense::hover(),
                            );
                            let p = ui.painter();
                            keycaps(
                                p,
                                rect.left_center() + vec2(52., 0.),
                                texture,
                                device,
                                hint,
                                keys,
                            );
                            p.text(
                                rect.left_center() + vec2(123., 0.),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(15.),
                                PAPER,
                            );
                        }
                    });
            });
        if close || (button.clicked_elsewhere() && shown.response.clicked_elsewhere()) {
            self.help.close();
            ctx.request_repaint();
        }
    }
}

#[test]
fn help_matches_available_commands() {
    assert!(actions_for(Tab::Saves, true).contains(&Restore));
    assert!(!actions_for(Tab::Saves, false).contains(&Restore));
    assert!(RUNS.contains(&Latest) && !SAVES.contains(&Latest));
    for page in [RUNS, SAVES, SETTINGS] {
        assert!(page.contains(&Pages) && page.contains(&Scroll));
        assert_eq!(page.contains(&Inspect), page != SETTINGS);
    }
    for device in [
        Device::Keys,
        Device::DualSense,
        Device::PlayStation,
        Device::Xbox,
        Device::Switch,
    ] {
        assert_eq!(Restore.prompt(device, true).1, device.labels()[2]);
        if device.pad() {
            assert_ne!(
                HelpKey.prompt(device, false).2,
                Player.prompt(device, false).2
            );
        }
        for (action, equivalent) in [(Cancel, Back), (Restore, Apply)] {
            let (_, key, glyph) = action.prompt(device, true);
            let (_, expected_key, expected_glyph) = equivalent.prompt(device, false);
            assert_eq!((key, glyph), (expected_key, expected_glyph));
        }
    }
}
