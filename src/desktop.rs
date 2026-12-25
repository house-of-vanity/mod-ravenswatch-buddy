mod bridge_settings;
use crate::bridge::preferences::Preferences;
pub(crate) mod challenges;
mod input;
pub mod plugin;
mod review;
#[cfg(not(target_arch = "wasm32"))]
mod report_index;
mod source;
mod view;
#[cfg(windows)]
mod windows;

use crate::{Result, library::Favorites, vault};
use eframe::egui;
use review::{Index, Run};
use web_time::Instant;
use source::Source;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

// Windowed Linux applies viewer_zoom (1.05 at this width).
const INITIAL_SIZE: egui::Vec2 = egui::vec2(
    1260.,
    if cfg!(target_os = "linux") {
        882.
    } else {
        864.
    },
);
const MIN_SIZE: egui::Vec2 = egui::vec2(760., 520.);
const MIN_WINDOW: egui::Vec2 = egui::vec2(480., 320.);

fn fit_window(size: egui::Vec2, screen: egui::Vec2) -> egui::Vec2 {
    // Reserve room for the title bar and desktop panels on the launch display.
    size.min((screen - egui::vec2(20., 80.)).max(MIN_WINDOW))
}

fn saved_source(value: String) -> String {
    if value.trim().starts_with("ssh://") {
        source::ALL_DEVICES.to_owned()
    } else {
        value
    }
}

fn library_source(value: Option<String>, check: bool) -> Result<(Source, Option<String>)> {
    let paths = crate::paths::current()?;
    paths.prepare()?;
    let value = value.or_else(|| {
        if check {
            return None;
        }
        paths
            .settings()
            .ok()
            .map(|settings| settings.desktop.source)
            .map(saved_source)
            .filter(|s| !s.is_empty() && Source::new(Some(s)).is_ok())
    });
    Ok((Source::new(value.as_deref())?, value))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open(value: Option<String>, check: bool) -> Result<()> {
    let (source, value) = library_source(value, check)?;
    if check {
        let mut index = Index::new(source.all_devices);
        for r in index.scan(&source.root)? {
            println!(
                "{} {} {} {} {} frames, {} items, {} talents, {} markers",
                r.id,
                r.result,
                review::hero(r.last()),
                review::clock(r.end()),
                r.frames.len(),
                review::stacks(r.last()).len(),
                review::talents(r.last()).len(),
                r.marks.len()
            );
        }
        if let Some(warning) = index.warning() {
            eprintln!("{warning}");
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    let icon = include_bytes!("../data/app-icon-macos.png");
    #[cfg(not(target_os = "macos"))]
    let icon = include_bytes!("../data/app-icon.png");
    let game_mode = plugin::gamescope_mode();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(eframe::icon_data::from_png_bytes(icon)?)
            .with_inner_size(INITIAL_SIZE)
            .with_min_inner_size(MIN_WINDOW)
            .with_fullscreen(game_mode),
        renderer: eframe::Renderer::Glow,
        run_and_return: false,
        ..Default::default()
    };
    // Steam sends SIGTERM. Claim it before SDL can translate it to an SDL_QUIT event.
    let stop = if game_mode {
        plugin::gamescope_stop()?
    } else {
        // Standalone desktop has always owned its process's shutdown.
        plugin::register_stop()?
    };
    let controls = input::Controls::new();
    eframe::run_native(
        "Ravenswatch Buddy",
        options,
        Box::new(move |cc| {
            view::style(&cc.egui_ctx);
            Ok(Box::new(App::new(
                &cc.egui_ctx,
                game_mode,
                source,
                value,
                controls,
                stop,
            )))
        }),
    )?;
    Ok(())
}

enum Request {
    Status,
    Bridge(Option<Preferences>),
    Scan,
    Remember(String),
    Favorites(Favorites),
    Restore(PathBuf, String),
}
enum Reply {
    Status(bridge_settings::Runtime),
    Bridge(
        bool,
        std::result::Result<(Preferences, Option<&'static str>), String>,
    ),
    Library(Vec<Arc<Run>>, Favorites, bool, Option<String>),
    Message(String),
    Done,
    Artwork(Box<crate::hud::icons::Icons>),
}

fn worker(src: Source) -> (mpsc::Sender<Request>, mpsc::Receiver<Reply>) {
    let (send, requests) = mpsc::channel();
    let (reply, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut index = Index::new(src.all_devices);
        let Ok(paths) = crate::paths::current() else {
            return;
        };
        let preferences = if src.all_devices {
            src.root.join("all-devices")
        } else if src.local {
            src.root.clone()
        } else {
            // Imported folders are read-only, including removable media.
            paths.import_preferences(&src.root)
        };
        let state = crate::steam::game_anchor().ok();
        let artwork = || {
            let game = std::env::var_os("RW_BUDDY_GAME_DIR")
                .map(PathBuf::from)
                .or_else(|| state.as_ref()?.ancestors().nth(3).map(PathBuf::from));
            crate::hud::icons::Icons::combined(game.into_iter().chain([paths.artwork()]))
        };
        let _ = reply.send(Reply::Artwork(Box::new(artwork())));
        while let Ok(request) = requests.recv() {
            if matches!(request, Request::Status) {
                let status = src.runtime().unwrap_or_else(|_| bridge_settings::Runtime {
                    text: "Bridge status unavailable".into(),
                    ..Default::default()
                });
                if reply.send(Reply::Status(status)).is_err() {
                    break;
                }
                continue;
            }
            let run = || -> Result<()> {
                match request {
                    Request::Status => unreachable!(),
                    Request::Bridge(change) => {
                        let result = src.bridge_settings(change).map_err(|e| e.to_string());
                        let _ = reply.send(Reply::Bridge(change.is_some(), result));
                        return Ok(());
                    }
                    Request::Remember(value) => {
                        let mut settings = paths.settings()?;
                        settings.desktop.source = value;
                        paths.save_settings(&settings)?;
                        return Ok(());
                    }
                    Request::Scan => {
                        if src.local
                            && let Some(path) = &state
                        {
                            match vault::recover(&src.root, path) {
                                Ok(true) => {
                                    let _ = reply.send(Reply::Message(
                                        "Interrupted restore checked. Profile files match.".into(),
                                    ));
                                }
                                Err(e) => {
                                    let _ = reply
                                        .send(Reply::Message(format!("Recovery stopped: {e}")));
                                }
                                Ok(false) => {}
                            }
                        }
                    }
                    Request::Favorites(stars) => {
                        stars.write(&preferences)?;
                        let _ = reply.send(Reply::Message("Library updated".into()));
                    }
                    Request::Restore(backup, hash) => {
                        if !src.can_restore() {
                            return Err("Restoring requires the local Linux library".into());
                        }

                        vault::restore(
                            &src.root,
                            state.as_ref().ok_or("Missing game path")?,
                            &backup,
                            &hash,
                        )?;
                        let _ = reply.send(Reply::Message(
                            "Restored. Undo from Saved Games > Previous profile.".into(),
                        ));
                    }
                }
                let records = index.scan(&src.root)?;
                let settings = Favorites::read(&preferences)?;
                let ready = src.can_restore()
                    && state
                        .as_deref()
                        .and_then(crate::inventory::single_profile)
                        .is_some()
                    && !vault::running(&src.root).unwrap_or(true);
                if reply
                    .send(Reply::Library(records, settings, ready, index.warning()))
                    .is_err()
                {
                    return Ok(());
                }
                Ok(())
            };
            if let Err(e) = run() {
                let _ = reply.send(Reply::Message(e.to_string()));
            }
            if reply.send(Reply::Done).is_err() {
                break;
            }
        }
    });
    (send, receive)
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Runs,
    Saves,
    Options,
}
pub struct App {
    #[cfg(windows)]
    integration: windows::Integration,
    game_mode: bool,
    src: Source,
    address: String,
    focus_address: bool,
    pending: usize,
    restoring: bool,
    stop: Arc<AtomicBool>,
    next: Instant,
    send: mpsc::Sender<Request>,
    receive: mpsc::Receiver<Reply>,
    records: Vec<Arc<Run>>,
    library_warning: Option<String>,
    settings: Favorites,
    ready: bool,
    tab: Tab,
    selected: Option<(String, u64)>,
    challenge_focus: Option<Instant>,
    cursor: u64,
    player: Option<review::Member>,
    search: String,
    local_device_name: String,
    device_names: std::collections::BTreeMap<String, String>,
    starred: bool,
    scroll: bool,
    follow: bool,
    setting: usize,
    editor: bridge_settings::Editor,
    confirm: Option<Arc<Run>>,
    toast: Option<(String, Instant)>,
    controls: input::Controls,
    help: view::Help,
    icons: crate::hud::icons::Icons,
    textures: std::collections::HashMap<String, egui::TextureHandle>,
    report_only: bool,
    report_enabled: bool,
    report_request: Option<Arc<Run>>,
}
impl App {
    fn new(
        _ctx: &egui::Context,
        game_mode: bool,
        src: Source,
        value: Option<String>,
        controls: input::Controls,
        stop: Arc<AtomicBool>,
    ) -> Self {
        let (send, receive) = worker(src.clone());
        let _ = send.send(Request::Scan);
        Self::with_channels(game_mode, src, value, controls, stop, send, receive)
    }
    fn with_channels(game_mode: bool, src: Source, value: Option<String>, controls: input::Controls, stop: Arc<AtomicBool>, send: mpsc::Sender<Request>, receive: mpsc::Receiver<Reply>) -> Self {
        Self {
            #[cfg(windows)]
            integration: windows::Integration::new(),
            game_mode,
            address: value
                .filter(|s| s != source::ALL_DEVICES)
                .unwrap_or_default(),
            focus_address: false,
            src,
            pending: 1,
            restoring: false,
            stop,
            next: Instant::now() + Duration::from_secs(8),
            send,
            receive,
            records: vec![],
            library_warning: None,
            settings: Favorites::default(),
            ready: false,
            tab: Tab::Runs,
            selected: None,
            challenge_focus: None,
            cursor: 0,
            player: None,
            search: String::new(),
            local_device_name: "Local".into(),
            device_names: Default::default(),
            starred: false,
            scroll: false,
            follow: true,
            setting: 0,
            editor: Default::default(),
            confirm: None,
            toast: None,
            controls,
            help: Default::default(),
            icons: Default::default(),
            textures: Default::default(),
            report_only: false,
            report_enabled: false,
            report_request: None,
        }
    }
    fn remember(&mut self) {
        let value = if self.src.all_devices {
            source::ALL_DEVICES.into()
        } else if self.src.local {
            String::new()
        } else {
            self.src.root.display().to_string()
        };
        self.request(Request::Remember(value));
    }
    fn switch(&mut self, src: Source) {
        self.toast = None;
        self.player = None;
        self.follow = true;
        self.cursor = 0;
        self.address = if src.local || src.all_devices {
            String::new()
        } else {
            src.root.display().to_string()
        };
        self.pending = 0;
        self.src = src;
        self.editor = Default::default();
        (self.send, self.receive) = worker(self.src.clone());
        self.records.clear();
        self.library_warning = None;
        self.icons = Default::default();
        self.textures.clear();
        self.remember();
        self.settings = Favorites::default();
        self.ready = false;
        self.selected = None;
        self.tab = Tab::Runs;
        self.starred = false;
        self.search.clear();
        self.request(Request::Scan);
    }
    fn tell(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), Instant::now() + Duration::from_secs(5)));
    }
    fn request(&mut self, r: Request) {
        self.editor.busy |= matches!(r, Request::Bridge(_));
        self.restoring |= matches!(r, Request::Restore(..));
        self.pending += 1;
        if self.send.send(r).is_err() {
            self.editor.busy = false;
            self.restoring = false;
            self.pending -= 1;
            self.tell("Library worker disconnected");
        }
    }
    fn select(&mut self, run: &Run) {
        self.challenge_focus = None;
        self.selected = Some((run.id.clone(), run.offset));
        self.cursor = run.end();
        self.follow = true;
        self.player = None;
        self.scroll = true;
    }
    fn matches(&self, r: &Run) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|(id, offset)| *id == r.id && *offset == r.offset)
    }
    fn refresh(&mut self) {
        #[cfg(windows)]
        if let Some(message) = self.integration.poll() {
            self.tell(message);
        }
        while let Ok(msg) = self.receive.try_recv() {
            match msg {
                Reply::Status(status) => {
                    self.editor.compatibility = status.warning;
                    self.editor.runtime = status;
                    self.editor.checked = Some(Instant::now());
                }
                Reply::Bridge(applied, result) => {
                    self.editor.busy = false;
                    match result {
                        Ok((settings, warning)) => {
                            self.editor.compatibility = warning;
                            self.editor.saved = Some(settings);
                            self.editor.draft = settings;
                            self.editor.error = None;
                            if applied {
                                self.tell("Settings saved · Restart Ravenswatch to apply");
                            }
                        }
                        Err(e) => self.editor.error = Some(e),
                    }
                }
                Reply::Library(records, settings, ready, warning) => {
                    self.records = records;
                    self.library_warning = warning;
                    self.settings = settings;
                    self.ready = ready;
                    if !ready && self.confirm.take().is_some() {
                        self.tell(
                            "Restore canceled. Close Ravenswatch and check your local profile.",
                        );
                    }
                }
                Reply::Message(s) => self.tell(s),
                Reply::Done => {
                    self.pending = self.pending.saturating_sub(1);
                    if self.pending == 0 {
                        self.restoring = false;
                    }
                    self.next = Instant::now() + Duration::from_secs(4);
                }
                Reply::Artwork(icons) => {
                    self.textures.clear();
                    self.icons = *icons;
                }
            }
        }
        if self.tab == Tab::Options
            && self.src.configurable()
            && self.pending == 0
            && self
                .editor
                .checked
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(4))
        {
            let _ = self.send.send(Request::Status);
            self.editor.checked = Some(Instant::now() + Duration::from_secs(20));
        }
        if self.pending == 0 && Instant::now() >= self.next {
            self.request(Request::Scan);
        }
    }
}
fn fit_scale(size: egui::Vec2) -> f32 {
    (size.x / MIN_SIZE.x)
        .min(size.y / MIN_SIZE.y)
        .clamp(0.5, 1.)
}

fn viewer_zoom(size: egui::Vec2) -> f32 {
    let fit = fit_scale(size);
    if fit < 1. {
        return fit;
    }
    // Handheld layouts can trade some whitespace for larger text.
    let handheld = (size.x / 1200.).min(size.y / 675.).clamp(1., 1.08);
    (size.x / 1570.).min(size.y / 885.).clamp(handheld, 3.)
}

fn apply_viewer_zoom(ctx: &egui::Context, game_mode: bool) {
    // Gamescope's reported monitor size can make X11 apply a second DPI scale.
    // Fit the physical framebuffer there, preserving desktop DPI elsewhere.
    let native = if game_mode {
        ctx.native_pixels_per_point().unwrap_or(1.)
    } else {
        1.
    };
    let size = ctx.content_rect().size() * (ctx.zoom_factor() * native);
    if !size.is_finite() || size.min_elem() <= 0. {
        return;
    }
    let zoom = if game_mode || cfg!(target_os = "linux") {
        viewer_zoom(size) / native
    } else {
        // Preserve desktop zoom preferences when switching between displays.
        let fit = fit_scale(size);
        let id = egui::Id::new("desktop-fit");
        let previous = ctx.data_mut(|d| {
            let old = d.get_temp::<f32>(id).unwrap_or(1.);
            d.insert_temp(id, fit);
            old
        });
        (ctx.zoom_factor() / previous) * fit
    };
    if (ctx.zoom_factor() - zoom).abs() > 0.0001 {
        ctx.set_zoom_factor(zoom);
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.controls.clear_stale_hover(ctx, raw);
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx, None);
    }
}

impl App {
    pub fn draw(&mut self, ctx: &egui::Context, switcher: Option<&mut dyn FnMut(&mut egui::Ui)>) {
        if switcher.is_none()
            && !self.game_mode
            && ctx.cumulative_frame_nr() == 0
            && let Some(screen) = ctx.input(|i| {
                let v = i.viewport();
                v.monitor_size
                    .filter(|_| v.fullscreen != Some(true) && v.maximized != Some(true))
            })
        {
            let size = ctx.content_rect().size();
            let fitted = fit_window(size, screen);
            if fitted != size {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(fitted));
            }
        }
        // The Buddy host owns the root viewport scale. Keep the existing fit
        // only for our standalone viewer, including standalone Gamescope.
        if switcher.is_none() {
            apply_viewer_zoom(ctx, self.game_mode);
        }
        self.refresh();
        if self.restoring {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.spinner();
                    ui.heading("Backing up and restoring your profile…");
                    ui.label("Keep Ravenswatch closed until verification finishes.");
                });
            });
        } else if self.stop.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.show(ctx, switcher);
        }
        // Keyboard and pointer events wake egui. Only connected controllers
        // need continuous low-latency polling while the window has focus.
        let delay = if !ctx.input(|i| i.focused) {
            500
        } else if self.controls.polling() || self.pending != 0 {
            33
        } else {
            250
        };
        ctx.request_repaint_after(Duration::from_millis(delay));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_remote_opens_offline_feed_without_changing_folder_preferences() {
        assert_eq!(saved_source("ssh://old-device".into()), source::ALL_DEVICES);
        for folder in ["", "all://", "D:/My recordings"] {
            assert_eq!(saved_source(folder.into()), folder);
        }
    }

    #[test]
    fn initial_window_fits_the_desktop() {
        let large = fit_window(INITIAL_SIZE, egui::vec2(1512., 982.));
        assert_eq!(large, INITIAL_SIZE);
        let zoom = if cfg!(target_os = "linux") {
            viewer_zoom(large)
        } else {
            1.
        };
        assert!(large.y / zoom >= 840.);
        assert_eq!(
            fit_window(INITIAL_SIZE, egui::vec2(1280., 800.)),
            egui::vec2(1260., 720.)
        );
        assert_eq!(
            fit_window(INITIAL_SIZE, egui::vec2(1024., 600.)),
            egui::vec2(1004., 520.)
        );
    }

    #[test]
    fn compact_windows_keep_room_for_the_header_and_sidebar() {
        for w in [480., 640., 760., 960., 1280., 1920., 3840.] {
            for h in [320., 400., 520., 675., 800., 1080., 2160.] {
                let size = egui::vec2(w, h);
                let layout = size / viewer_zoom(size);
                assert!(layout.x >= MIN_SIZE.x - 0.1 && layout.y >= MIN_SIZE.y - 0.1);
            }
        }
        assert_eq!(
            fit_window(INITIAL_SIZE, egui::vec2(640., 480.)),
            egui::vec2(620., 400.)
        );
    }

    #[test]
    fn handheld_zoom_retains_room_for_the_build_and_chronicle() {
        for height in [720., 800.] {
            let size = egui::vec2(1280., height);
            let scale = viewer_zoom(size);
            assert!(scale > 1.);
            assert!(size.x / scale >= 1199. && size.y / scale >= 674.);
        }
        assert_eq!(viewer_zoom(egui::vec2(760., 520.)), 1.);
        assert_eq!(viewer_zoom(egui::vec2(3840., 2160.)), 2160. / 885.);
    }

    #[test]
    fn gamescope_fits_physical_pixels_even_with_scaled_x11() {
        let screen = egui::vec2(1280., 800.);
        for (game_mode, native, expected) in [
            (true, 26. / 12., egui::vec2(1200., 750.)),
            (true, 1., egui::vec2(1200., 750.)),
            (false, 2., egui::vec2(832., 520.)),
        ] {
            let ctx = egui::Context::default();
            for pass in 0..3 {
                let mut input = egui::RawInput::default();
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(native);
                let size = screen / (native * ctx.zoom_factor());
                input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
                let _ = ctx.run(input, |ctx| {
                    apply_viewer_zoom(ctx, game_mode);
                    if pass > 0 {
                        assert!((ctx.content_rect().size() - expected).length() < 0.1);
                    }
                });
            }
        }
    }
}
