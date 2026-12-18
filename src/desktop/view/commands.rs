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
    Cancel,
    Confirm,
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

const BAR_HEIGHT: f32 = 64.;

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

        let Some(t) = texture else {
            p.text(
                pos2(x, bar.center().y - 12.),
                Align2::CENTER_CENTER,
                hint_text,
                FontId::proportional(13.),
                GOLD,
            );
            return;
        };
        for (j, cell) in keys.iter().enumerate() {
            let x = x + (j as f32 - (keys.len() - 1) as f32 / 2.) * 27.;
            let center = pos2(x, bar.center().y - 12.);
            let prompt = Rect::from_center_size(center, Vec2::splat(27.));
            let uv = Rect::from_min_size(
                pos2((*cell % 8) as f32 / 8., (*cell / 8) as f32 / 4.),
                vec2(0.125, 0.25),
            )
            .shrink(0.0007);
            p.image(t, prompt, uv, Color32::WHITE);
            if !device.pad() && *cell == 0 {
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    hint_text,
                    face(if matches!(self, Back | Cancel) {
                        11.
                    } else {
                        15.
                    }),
                    PAPER,
                );
            }
        }
    }

    fn activate(self, input: &mut Input, direction: i32) {
        match self {
            Pages => input.tab = direction,
            Browse | Setting => input.row = direction,
            Events | Change => input.step = direction,
            Restore => input.action = true,
            Back | Cancel => input.back = true,
            Latest | Apply | Confirm => input.accept = true,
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
            Back | Cancel => input.back,
            Latest | Apply | Confirm => input.accept,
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
            Cancel => ("Cancel", b, if pad { &[1] } else { &[0] }),
            Confirm => ("OK", a, if pad { &[0] } else { &[17] }),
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
pub(super) fn restore_buttons(
    ui: &mut Ui,
    device: Device,
    texture: Option<TextureId>,
) -> [bool; 2] {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
        [Cancel, Confirm].map(|action| {
            let (rect, response) = ui.allocate_exact_size(vec2(width, BAR_HEIGHT), Sense::click());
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

impl App {
    pub(super) fn command_bar(&mut self, ctx: &Context, input: &mut Input) {
        let device = self.controls.device;
        let sheet = device.sheet();
        let saved = self.tab == Tab::Saves;
        let actions = actions_for(self.tab, self.src.can_restore());
        TopBottomPanel::bottom("keys")
            .frame(Frame::new().fill(INK))
            .show(ctx, |ui| {
                if self.confirm.is_some() {
                    ui.disable();
                }
                let height = if compact(ctx) { 54. } else { BAR_HEIGHT };
                let (bar, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                let picker_rect =
                    Rect::from_center_size(bar.right_center() - vec2(89., 0.), vec2(150., 30.));
                ui.scope_builder(UiBuilder::new().max_rect(picker_rect), |ui| {
                    ui.horizontal_centered(|ui| self.server_picker(ui));
                });
                let p = ui.painter();
                let key = self.texture(ui, "", sheet);
                let span=(actions.len() as f32 + 0.26)/2.;
                let step = ((bar.width() - 178.) / (2.*span+0.34)).min(118.);
                let middle = bar.center().x.min(bar.right() - 174. - step * span);

                let y = bar.center().y;
                for d in [-1., 1.] {
                    let x = middle + step * span * d;
                    p.line_segment(
                        [
                            pos2(
                                if d < 0. {
                                    bar.left() + 12.
                                } else {
                                    picker_rect.left() - 12.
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
                    let disabled=action==Restore && (!self.ready || self.pending!=0);
                    let x = middle + step * (i as f32 - (actions.len()-1) as f32/2.);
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
                            (Cancel,_)=>"Cancel",(Confirm,_)=>"OK",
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
                    if lit {
                        p.rect_filled(hit.shrink2(vec2(3., 4.)), 3., EDGE);
                    }
                    action.paint(p,hit,self.textures.get(&key).map(|t|t.id()),device,saved,if lit { GOLD } else { PAPER });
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
        for (action, equivalent) in [(Cancel, Back), (Confirm, Apply)] {
            let (_, key, glyph) = action.prompt(device, true);
            let (_, expected_key, expected_glyph) = equivalent.prompt(device, false);
            assert_eq!((key, glyph), (expected_key, expected_glyph));
        }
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
