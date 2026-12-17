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
    Setting,
    Change,
    Apply,
    Back,
}
const SETTINGS: &[Action] = &[Pages, Setting, Change, Apply, Back];
const RUNS: &[Action] = &[Pages, Browse, Events, Latest, Favorite, Scroll];
const SAVES: &[Action] = &[Pages, Browse, Restore, Favorite, Scroll];
fn actions_for(tab: Tab, local_restore: bool) -> &'static [Action] {
    match tab {
        Tab::Runs => RUNS,
        Tab::Saves if !local_restore => &[Pages, Browse, Favorite, Scroll],
        Tab::Saves => SAVES,
        Tab::Options => SETTINGS,
    }
}

const FULL: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
fn symbol(p: &Painter, c: Pos2, action: Action, scale: f32) {
    let pt = |x: f32, y: f32| c + vec2(x, y) * scale;
    let gold = Color32::from_rgb(246, 199, 112);
    let cream = Color32::from_rgb(255, 239, 197);
    let shadow = Color32::from_rgb(174, 100, 47);
    let poly = |v: &[(f32, f32)], color| {
        p.add(Shape::convex_polygon(
            v.iter().map(|(x, y)| pt(*x, *y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let ln = |x, y, u, v| {
        p.line_segment([pt(x, y), pt(u, v)], Stroke::new(1.7_f32 * scale, gold));
    };
    let dm = |x, y, r: f32, col| {
        poly(&[(x - r, y), (x, y - r), (x + r, y), (x, y + r)], col);
    };
    match action {
        Setting => {
            for (y, x) in [(-10., -6.), (0., 6.), (10., -3.)] {
                ln(-15., y, 15., y);
                dm(x, y, 5., cream);
                dm(x, y, 2., INK);
            }
        }
        Change => {
            for d in [-1., 1.] {
                ln(14. * d, 0., 6. * d, -9.);
                ln(14. * d, 0., 6. * d, 9.);
            }
            dm(0., 0., 4., cream);
        }
        Apply => {
            ln(-14., 0., -4., 11.);
            ln(-4., 11., 14., -10.);
            ln(-14., -2., -4., 9.);
            ln(-4., 9., 14., -12.);
        }
        Back => {
            ln(-14., 0., 14., 0.);
            ln(-14., 0., -3., -11.);
            ln(-14., 0., -3., 11.);
            ln(-12., 0., -3., -9.);
            ln(-12., 0., -3., 9.);
        }
        Pages => {
            for d in [-1., 1.] {
                ln(d * 16., -8., d * 16., 10.);
                ln(d * 16., 10., 0., 13.);
                poly(
                    &[(d * 13., -11.), (d * 2., -8.), (d * 2., 9.), (d * 13., 6.)],
                    if d > 0. { gold } else { cream },
                );
                for y in [-5., -1., 3.] {
                    p.line_segment(
                        [pt(d * 4., y), pt(d * 10., y - 1.6)],
                        Stroke::new(scale * 1.1, shadow),
                    );
                }
            }
            ln(0., -7., 0., 12.);
        }
        Browse => {
            for (j, y) in [-10., 0., 10.].into_iter().enumerate() {
                dm(-12., y, 3.8, if j == 1 { cream } else { gold });
                poly(
                    &[(-5., y - 1.5), (13., y - 1.5), (16., y), (-5., y + 1.5)],
                    if j == 1 { cream } else { gold },
                );
            }
        }
        Events => {
            ln(-16., 0., 16., 0.);
            dm(0., 0., 9., gold);
            dm(0., 0., 5., INK);
            dm(0., 0., 2.8, cream);
            for d in [-1., 1.] {
                dm(14. * d, 0., 4., gold);
            }
        }
        Restore => {
            let points = (0..=24)
                .map(|i| {
                    let a = -2.5 + i as f32 * 0.215;
                    pt(a.cos() * 12., a.sin() * 12.)
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(2.5 * scale, gold)));
            poly(&[(-14., -14.), (-14., -3.), (-3., -4.)], cream);
            ln(0., -7., 0., 0.);
            ln(0., 0., 6., 3.);
        }
        Latest => {
            for x in [-15., -3.] {
                poly(
                    &[(x, -10.), (x + 11., 0.), (x, 10.)],
                    if x < -5. { gold } else { cream },
                );
            }
            poly(&[(11., -11.), (15., -11.), (15., 11.), (11., 11.)], gold);
        }
        Favorite => {
            for j in 0..5 {
                let a = j as f32 * std::f32::consts::TAU / 5.;
                let b = a - 0.628;
                let d = a + 0.628;
                poly(
                    &[
                        (a.sin() * 16., -a.cos() * 16.),
                        (b.sin() * 7., -b.cos() * 7.),
                        (0., 0.),
                    ],
                    cream,
                );
                poly(
                    &[
                        (a.sin() * 16., -a.cos() * 16.),
                        (d.sin() * 7., -d.cos() * 7.),
                        (0., 0.),
                    ],
                    gold,
                );
            }
        }
        Scroll => {
            for d in [-1., 1.] {
                poly(
                    &[(-9., d * 6.), (0., d * 15.), (9., d * 6.), (0., d * 10.)],
                    gold,
                );
            }
            dm(0., 0., 4., cream);
        }
    }
}

impl Action {
    fn activate(self, input: &mut Input, direction: i32) {
        match self {
            Pages => input.tab = direction,
            Browse | Setting => input.row = direction,
            Events | Change => input.step = direction,
            Restore => input.action = true,
            Back => input.back = true,
            Latest | Apply => input.accept = true,
            Favorite => input.star = true,
            Scroll => input.scroll = -120. * direction as f32,
        }
    }
    fn active(self, input: &Input) -> bool {
        match self {
            Pages => input.tab != 0,
            Browse | Setting => input.row != 0,
            Events | Change => input.step != 0,
            Restore => input.action,
            Back => input.back,
            Latest | Apply => input.accept,
            Favorite => input.star,
            Scroll => input.scroll != 0.,
        }
    }
    fn prompt(self, device: Device, saved: bool) -> (&'static str, &'static str, &'static [usize]) {
        let [a, b, x, y, triggers] = device.labels();
        let pad = device.pad();
        match self {
            Pages => ("Pages", triggers, if pad { &[4, 5] } else { &[20] }),
            Browse | Setting => (
                if self == Setting {
                    "Setting"
                } else if saved {
                    "Saves"
                } else {
                    "Runs"
                },
                "Up / Down",
                if pad { &[10, 11] } else { &[8, 9] },
            ),
            Events | Change => (
                if self == Change { "Change" } else { "Events" },
                "Left / Right",
                if pad { &[12, 13] } else { &[10, 11] },
            ),
            Restore => ("Restore", x, if pad { &[2] } else { &[0] }),
            Back => ("Back", b, if pad { &[1] } else { &[0] }),
            Latest | Apply => (
                if self == Apply { "Apply" } else { "Latest" },
                a,
                if pad { &[0] } else { &[17] },
            ),
            Favorite => ("Favorite", y, if pad { &[3] } else { &[0] }),
            Scroll => (
                "Scroll",
                if pad { "RS" } else { "Wheel" },
                if pad { &[9] } else { &[6, 7] },
            ),
        }
    }
}
impl App {
    pub(super) fn command_bar(&mut self, ctx: &Context, input: &mut Input) {
        let device = self.controls.device;
        let sheet = device.sheet();
        let pad = device.pad();
        let saved = self.tab == Tab::Saves;
        let actions = actions_for(self.tab, self.src.can_restore());
        TopBottomPanel::bottom("keys")
            .frame(Frame::new().fill(INK))
            .show(ctx, |ui| {
                let (bar, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 111.), Sense::hover());
                let picker_rect =
                    Rect::from_min_size(bar.right_bottom() - vec2(164., 43.), vec2(150., 34.));
                ui.scope_builder(UiBuilder::new().max_rect(picker_rect), |ui| {
                    self.server_picker(ui)
                });
                let p = ui.painter();
                let key = self.texture(ui, "", sheet);
                let frame = self.texture(ui, "", "@AbilityFrame");
                let span=(actions.len() as f32 + 0.26)/2.;
                let step = ((bar.width() - 178.) / (2.*span+0.34)).min(118.);
                let middle = bar.center().x.min(bar.right() - 174. - step * span);

                let y = bar.top() + 32.;
                for d in [-1., 1.] {
                    let x = middle + step * span * d;
                    p.line_segment(
                        [
                            pos2(
                                if d < 0. {
                                    bar.left() + 12.
                                } else {
                                    bar.right() - 12.
                                },
                                y,
                            ),
                            pos2(x, y),
                        ],
                        Stroke::new(1_f32, EDGE),
                    );
                    diamond(p, pos2(x, y), 4., EDGE, GOLD);
                }
                for (i,&action) in actions.iter().enumerate() {
                    let (label,hint_text,keys)=action.prompt(device,saved);
                    let disabled=action==Restore && (!self.ready || self.pending!=0);
                    let x = middle + step * (i as f32 - (actions.len()-1) as f32/2.);
                    let c = pos2(x, y);
                    let r = Rect::from_center_size(c, Vec2::splat(55.));
                    let hit = Rect::from_center_size(
                        pos2(x, bar.center().y),
                        vec2(step - 4., bar.height()),
                    );
                    let response = ui
                        .interact(hit, ui.id().with((self.tab as u8,i)), if disabled {Sense::hover()}else{Sense::click()})
                        .on_hover_cursor(if disabled{CursorIcon::NotAllowed}else{CursorIcon::PointingHand});
                    let direction = if response.hover_pos().is_some_and(|pt| {
                        if action == Scroll {
                            pt.y < bar.center().y
                        } else {
                            pt.x < x
                        }
                    }) {
                        -1
                    } else {
                        1
                    };
                    if response.clicked() {
                        action.activate(input,direction);
                    }
                    if response.hovered() {
                        let hint = match (action, direction) {
                            (Setting,-1)=>"Previous setting",(Setting,_)=>"Next setting",
                            (Change,-1)=>"Previous value",(Change,_)=>"Next value",
                            (Apply,_)=>"Apply selection",(Back,_)=>"Back to Run History",
                            (Pages,-1)=>"Previous page",(Pages,_)=>"Next page",
                            (Browse,-1) if saved=>"Previous save",(Browse,_) if saved=>"Next save",
                            (Browse,-1)=>"Previous run",(Browse,_)=>"Next run",
                            (Events,-1)=>"Previous event",(Events,_)=>"Next event",
                            (Restore,_) if disabled=>"Close Ravenswatch and use one local profile. Wait for refresh to finish.",
                            (Restore,_)=>"Review restore and preserve the current profile",
                            (Latest,_)=>"Follow latest event",(Favorite,_)=>"Toggle favorite",
                            (Scroll,-1)=>"Scroll up",(Scroll,_)=>"Scroll down",
                        };
                        response.clone().on_hover_text(hint);
                    }
                    let lit = !disabled && (action.active(input) || response.hovered());
                    let mut painter=p.clone();
                    if disabled {painter.set_opacity(0.45);}
                    let p=&painter;
                    p.rect_filled(
                        r.shrink(2.),
                        1.,
                        if lit {
                            Color32::from_rgb(103, 64, 28)
                        } else {
                            Color32::from_rgb(24, 18, 23)
                        },
                    );
                    for n in 0..14 {
                        p.circle_filled(
                            c,
                            23. - n as f32 * 1.4,
                            Color32::from_rgba_unmultiplied(171, 93, 30, 7),
                        );
                    }
                    if let Some(t) = self.textures.get(&frame) {
                        p.image(t.id(), r, FULL, Color32::WHITE);
                    } else {
                        p.rect_stroke(r, 1., Stroke::new(1_f32, GOLD), StrokeKind::Inside);
                    }
                    symbol(p, c - vec2(0., 2.), action, 1.);
                    p.text(
                        pos2(x, bar.top() + 89.),
                        Align2::CENTER_CENTER,
                        label,
                        face(17.),
                        if lit { GOLD } else { PAPER },
                    );

                    let Some(t) = self.textures.get(&key) else {
                        p.text(
                            pos2(x, bar.top() + 65.),
                            Align2::CENTER_CENTER,
                            hint_text,
                            FontId::proportional(13.),
                            GOLD,
                        );
                        continue;
                    };
                    for (j, cell) in keys.iter().enumerate() {
                        let x = x + (j as f32 - (keys.len() - 1) as f32 / 2.) * 25.;
                        let center = pos2(x, bar.top() + 60.);
                        let prompt = Rect::from_center_size(center, Vec2::splat(25.));
                        let uv = Rect::from_min_size(
                            pos2((*cell % 8) as f32 / 8., (*cell / 8) as f32 / 4.),
                            vec2(0.125, 0.25),
                        )
                        .shrink(0.0007);
                        p.image(t.id(), prompt, uv, Color32::WHITE);
                        if !pad && *cell == 0 {
                            p.text(center, Align2::CENTER_CENTER, hint_text, face(if action==Back {11.}else{15.}), PAPER);
                        }
                    }
                }
            });
    }
}

#[test]
fn read_only_saves_hide_only_restore() {
    assert_eq!(actions_for(Tab::Saves, true), SAVES);
    assert_eq!(
        actions_for(Tab::Saves, false),
        &[Pages, Browse, Favorite, Scroll]
    );
}

#[test]
fn commands_match_the_current_page() {
    for actions in [RUNS, SAVES] {
        let saved = actions == SAVES;
        let mut input = Input::default();
        for action in actions {
            action.activate(&mut input, -1);
        }
        assert_eq!((input.tab, input.row, input.scroll), (-1, -1, 120.));
        assert!(input.star && !input.back);
        assert_eq!(input.action, saved);
        assert_eq!(input.accept, !saved);
        assert_eq!(input.step != 0, !saved);
    }
    for device in [
        Device::Keys,
        Device::DualSense,
        Device::PlayStation,
        Device::Xbox,
        Device::Switch,
    ] {
        assert_eq!(Restore.prompt(device, true).1, device.labels()[2]);
    }
}

#[test]
fn settings_shortcuts_match_input_devices() {
    let mut input = Input::default();
    for action in SETTINGS {
        action.activate(&mut input, 1);
        assert!(action.active(&input));
    }
    assert_eq!((input.tab, input.row, input.step), (1, 1, 1));
    assert!(input.accept && input.back && !input.action && !input.star);
    for device in [
        Device::Keys,
        Device::DualSense,
        Device::PlayStation,
        Device::Xbox,
        Device::Switch,
    ] {
        let prompts = SETTINGS
            .iter()
            .map(|action| action.prompt(device, false).2)
            .collect::<Vec<_>>();
        let expected: &[&[usize]] = if device.pad() {
            &[&[4, 5], &[10, 11], &[12, 13], &[0], &[1]]
        } else {
            &[&[20], &[8, 9], &[10, 11], &[17], &[0]]
        };
        assert_eq!(prompts, expected);
    }
}

impl Device {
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
