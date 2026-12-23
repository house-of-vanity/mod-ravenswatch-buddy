mod bridge_settings;
use crate::bridge::preferences::Preferences;
pub(crate) mod challenges;
mod input;
mod review;
mod source;
mod view;

use crate::{Result, library::Favorites, vault};
use eframe::egui;
use review::{Index, Run};
use source::Source;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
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

pub fn open(value: Option<String>, check: bool) -> Result<()> {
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
            .filter(|s| !s.is_empty() && Source::new(Some(s)).is_ok())
    });
    let source = Source::new(value.as_deref())?;
    if check {
        let sync = source.sync()?;
        eprintln!("Updated {} files", sync.updated);
        if let Some(reason) = sync.warning() {
            eprintln!("Partial sync: {reason}");
        }
        if source.host.is_some() {
            match source.art() {
                Ok(dir) => eprintln!("Artwork: {}", dir.display()),
                Err(e) => eprintln!("{e}"),
            }
        }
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
    let game_mode = std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
        && std::env::var_os("RW_BUDDY_WINDOWED").is_none();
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
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    let controls = input::Controls::new();
    eframe::run_native(
        "Ravenswatch Buddy",
        options,
        Box::new(move |cc| {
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
    Scan(bool),
    Remember(String, Vec<String>),
    Forget(source::Servers, String),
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
    Forgotten(source::Servers),
    Synced(std::result::Result<source::SyncReport, String>),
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
        } else if src.local || src.host.is_some() {
            src.root.clone()
        } else {
            // Imported folders are read-only, including removable media.
            paths.import_preferences(&src.root)
        };
        let state = if src.host.is_none() {
            crate::steam::game_anchor().ok()
        } else {
            None
        };
        let artwork = || {
            let game = std::env::var_os("RW_BUDDY_GAME_DIR")
                .map(PathBuf::from)
                .or_else(|| state.as_ref()?.ancestors().nth(3).map(PathBuf::from));
            crate::hud::icons::Icons::combined(game.into_iter().chain([paths.artwork()]))
        };
        let _ = reply.send(Reply::Artwork(Box::new(artwork())));
        let mut attempted_art = false;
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
                let mut load_art = false;
                match request {
                    Request::Status => unreachable!(),
                    Request::Bridge(change) => {
                        let result = src.bridge_settings(change).map_err(|e| e.to_string());
                        let _ = reply.send(Reply::Bridge(change.is_some(), result));
                        return Ok(());
                    }
                    Request::Remember(value, servers) => {
                        let mut settings = paths.settings()?;
                        settings.desktop.source = value;
                        settings.desktop.servers = Some(servers);
                        paths.save_settings(&settings)?;
                        return Ok(());
                    }
                    Request::Forget(mut servers, host) => {
                        servers.forget(paths, &host, &src)?;
                        let _ = reply.send(Reply::Forgotten(servers));
                    }
                    Request::Scan(sync) => {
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
                        if sync && src.host.is_some() {
                            let result = src.sync().map_err(|e| e.to_string());
                            load_art = !attempted_art && result.is_ok();
                            let offline = result.is_err();
                            let _ = reply.send(Reply::Synced(result));
                            if offline {
                                // The initial local scan already populated the cache.
                                return Ok(());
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
                if let Err(e) = src.compact_cache(|p| index.verified(p)) {
                    eprintln!("Cache cleanup: {e}");
                }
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
                if load_art && src.art().is_ok() {
                    attempted_art = true;
                    let _ = reply.send(Reply::Artwork(Box::new(artwork())));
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
#[derive(Debug, PartialEq)]
enum Connection {
    Local,
    Connecting,
    Online(usize),
    Partial(String),
    Offline(String),
}

impl Connection {
    fn new(remote: bool) -> Self {
        if remote {
            Self::Connecting
        } else {
            Self::Local
        }
    }
    fn error(&self) -> Option<&str> {
        if let Self::Offline(error) = self {
            Some(error)
        } else {
            None
        }
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(match self {
            Self::Local => 4,
            Self::Offline(_) => 60,
            Self::Connecting | Self::Online(_) | Self::Partial(_) => 30,
        })
    }
    fn label(&self) -> String {
        match self {
            Self::Local => "Local library".into(),
            Self::Connecting => "Connecting…".into(),
            Self::Partial(_) => "Connected · partial sync".into(),
            Self::Online(n) => format!("Connected · {n} updated"),
            Self::Offline(_) => "Offline · cached".into(),
        }
    }
}

struct App {
    game_mode: bool,
    src: Source,
    address: String,
    servers: source::Servers,
    focus_address: bool,
    connection: Connection,
    pending: usize,
    restoring: bool,
    forgetting: bool,
    confirm_forget: Option<String>,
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
}
impl App {
    fn new(
        ctx: &egui::Context,
        game_mode: bool,
        src: Source,
        value: Option<String>,
        controls: input::Controls,
        stop: Arc<AtomicBool>,
    ) -> Self {
        view::style(ctx);
        let (send, receive) = worker(src.clone());
        let _ = send.send(Request::Scan(false));
        let remote = src.host.is_some();
        if remote {
            let _ = send.send(Request::Scan(true));
        }
        let mut servers = source::Servers::load();
        if let Some(host) = &src.host {
            servers.add(host);
        }
        Self {
            game_mode,
            address: src.host.clone().or(value).unwrap_or_default(),
            servers,
            focus_address: false,
            connection: Connection::new(remote),
            src,
            pending: if remote { 2 } else { 1 },
            restoring: false,
            forgetting: false,
            confirm_forget: None,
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
        }
    }
    fn remember(&mut self) {
        let value = match &self.src.host {
            Some(host) => format!("ssh://{host}"),
            None if self.src.all_devices => source::ALL_DEVICES.into(),
            None if self.src.local => String::new(),
            None => self.src.root.display().to_string(),
        };
        self.request(Request::Remember(value, self.servers.0.clone()));
    }
    fn switch(&mut self, src: Source) {
        if self.forgetting {
            return;
        }
        self.connection = Connection::new(src.host.is_some());
        self.toast = None;
        self.player = None;
        self.follow = true;
        self.cursor = 0;
        self.address = if let Some(host) = &src.host {
            self.servers.add(host);
            host.clone()
        } else if src.all_devices {
            source::ALL_DEVICES.into()
        } else if src.local {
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
        self.request(Request::Scan(false));
        if self.src.host.is_some() {
            self.request(Request::Scan(true))
        }
    }
    fn tell(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), Instant::now() + Duration::from_secs(5)));
    }
    fn request(&mut self, r: Request) {
        self.editor.busy |= matches!(r, Request::Bridge(_));
        self.forgetting |= matches!(r, Request::Forget(..));
        self.restoring |= matches!(r, Request::Restore(..));
        self.pending += 1;
        if self.send.send(r).is_err() {
            self.editor.busy = false;
            self.restoring = false;
            self.forgetting = false;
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
                        self.forgetting = false;
                        self.restoring = false;
                    }
                    if self.src.host.is_none() {
                        self.next = Instant::now() + self.connection.interval();
                    }
                }
                Reply::Synced(result) => {
                    self.connection = match result {
                        Ok(report) => report
                            .warning()
                            .map_or(Connection::Online(report.updated), Connection::Partial),
                        Err(error) => Connection::Offline(error),
                    };
                    self.next = Instant::now() + self.connection.interval();
                }
                Reply::Forgotten(servers) => {
                    self.servers = servers;
                    self.setting = 0;
                    self.tell("Server and local cache removed");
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
            self.request(Request::Scan(true));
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
        if !self.game_mode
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
        apply_viewer_zoom(ctx, self.game_mode);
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
            self.show(ctx);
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

    #[test]
    fn offline_retries_quietly_and_resumes_normal_sync() {
        let tmp = crate::library::tests::Temp::new();
        let mut app = App::new(
            &egui::Context::default(),
            false,
            Source {
                root: tmp.0.clone(),
                host: None,
                local: true,
                all_devices: false,
            },
            None,
            input::Controls::default(),
            Arc::new(AtomicBool::new(false)),
        );
        let (send, requests) = mpsc::channel();
        let (reply, receive) = mpsc::channel();
        app.send = send;
        app.receive = receive;
        app.src.host = Some("example".into());
        app.src.local = false;
        app.connection = Connection::Online(0);
        app.cursor = 21000;
        app.selected = Some(("cached".into(), 0));

        for _ in 0..2 {
            let start = Instant::now();
            reply
                .send(Reply::Synced(Err("unreachable".into())))
                .unwrap();
            reply.send(Reply::Done).unwrap();
            app.refresh();
            assert!(app.next >= start + Duration::from_secs(60));
            assert!(app.next <= Instant::now() + Duration::from_secs(60));
            assert!(requests.try_recv().is_err());
            app.next = Instant::now();
            app.refresh();
            app.refresh();
            assert!(matches!(requests.try_recv(), Ok(Request::Scan(true))));
            assert!(requests.try_recv().is_err());
            assert_eq!(app.connection.label(), "Offline · cached");
            assert!(app.toast.is_none());
        }
        let start = Instant::now();
        reply
            .send(Reply::Synced(Ok(source::SyncReport {
                updated: 2,
                ..Default::default()
            })))
            .unwrap();
        reply.send(Reply::Done).unwrap();
        app.refresh();
        assert_eq!(app.connection, Connection::Online(2));
        assert!(app.next >= start + Duration::from_secs(30));
        assert!(app.next <= Instant::now() + Duration::from_secs(30));
        assert_eq!(app.cursor, 21000);
        assert_eq!(app.selected, Some(("cached".into(), 0)));
        assert!(app.toast.is_none());
    }
}
