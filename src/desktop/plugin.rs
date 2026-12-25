//! Entry points for hosts that already own an eframe event loop.
pub use super::App as Desktop;
use super::*;
pub use crate::hud::control::{Control, Paint, install_sink};
pub use crate::hud::layout::BLOCKS;
/// Match the standalone viewer: Gamescope unless explicitly forced windowed.
pub fn gamescope_mode() -> bool {
    gaming_mode(
        std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some(),
        std::env::var_os("RW_BUDDY_WINDOWED").is_some(),
    )
}

fn gaming_mode(gamescope: bool, windowed: bool) -> bool {
    gamescope && !windowed
}

/// The host initializes this before SDL/controllers and polls it even when
/// another game's view is active. Register only once per Gaming Mode process.
pub fn gamescope_stop() -> Result<Arc<AtomicBool>> {
    gamescope_stop_for(gamescope_mode())
}

fn gamescope_stop_for(game_mode: bool) -> Result<Arc<AtomicBool>> {
    if !game_mode {
        return Ok(Arc::new(AtomicBool::new(false)));
    }
    static STOP: std::sync::OnceLock<std::result::Result<Arc<AtomicBool>, String>> =
        std::sync::OnceLock::new();
    match STOP.get_or_init(|| register_stop().map_err(|error| error.to_string())) {
        Ok(stop) => Ok(stop.clone()),
        Err(error) => Err(error.clone().into()),
    }
}

pub(super) fn register_stop() -> std::io::Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    let interrupt = signal_hook::flag::register(signal_hook::consts::SIGINT, stop.clone())?;
    if let Err(error) = signal_hook::flag::register(signal_hook::consts::SIGTERM, stop.clone()) {
        // Do not leave a partial signal registration behind on failure.
        signal_hook::low_level::unregister(interrupt);
        return Err(error);
    }
    Ok(stop)
}

pub fn layout_path() -> Result<PathBuf> {
    Ok(crate::paths::current()?.config.join("hud.json"))
}

pub struct Prepared {
    source: Source,
    value: Option<String>,
}

pub fn archive_name(name: &str) -> bool {
    name.strip_prefix("run-")
        .and_then(|s| s.strip_suffix(".jsonl.zst"))
        .is_some_and(|id| {
            id.len() == 22
                && id.bytes().enumerate().all(|(i, b)| {
                    if i == 8 || i == 15 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                })
        })
}

pub fn verify_archive(file: &mut std::fs::File) -> Result<()> {
    let mut decoder = zstd::Decoder::new(file)?;
    decoder.window_log_max(26)?;
    verify_rows(decoder)
}

/// Validate an atomically synced, newline-terminated prefix of a live run.
pub fn verify_live(file: &mut std::fs::File) -> Result<()> {
    verify_rows(file)
}

fn verify_rows(reader: impl std::io::Read) -> Result<()> {
    use std::io::{BufRead, Read};
    let mut rows = std::io::BufReader::new(reader.take(256 << 20));
    let mut events = 0;
    let mut last = 0;
    let mut line = Vec::new();
    loop {
        line.clear();
        if rows.by_ref().take(2 << 20).read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if !line.ends_with(b"\n") {
            return Err("Incomplete recording row".into());
        }
        last = crate::Event::parse(std::str::from_utf8(&line)?, last)?.elapsed_ms;
        events += 1;
    }
    if rows.get_ref().limit() == 0 || events == 0 {
        return Err("Invalid recording size".into());
    }
    Ok(())
}

pub fn data_root() -> Result<PathBuf> {
    Ok(crate::paths::current()?.data.clone())
}

/// Read-only viewer for a local, imported library.
pub fn from_library(root: PathBuf) -> Prepared {
    Prepared {
        source: Source {
            root,
            local: false,
            all_devices: false,
        },
        value: None,
    }
}

pub fn prepare() -> Result<Prepared> {
    let (source, value) = super::library_source(None, false)?;
    Ok(Prepared { source, value })
}

impl Prepared {
    pub fn open(self, ctx: &egui::Context) -> Desktop {
        let game_mode = gamescope_mode();
        // A host should already have initialized this Gaming Mode flag before
        // controller startup. Desktop embedding does not install handlers.
        let stop = gamescope_stop_for(game_mode).unwrap_or_else(|error| {
            eprintln!("Ravenswatch Buddy: cannot register Steam shutdown signals: {error}");
            Arc::new(AtomicBool::new(false))
        });
        Desktop::new(
            ctx,
            game_mode,
            self.source,
            self.value,
            input::Controls::new(),
            stop,
        )
    }
}

pub fn add_fonts(fonts: &mut egui::FontDefinitions) {
    view::add_fonts(fonts);
}

pub fn theme(ctx: &egui::Context) {
    view::theme(ctx);
}

pub fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../data/app-icon.png"))
        .expect("bundled Ravenswatch icon")
}

impl Desktop {
    pub fn alert(&mut self, message: &str) {
        self.tell(message);
    }
    pub fn background(&mut self) {
        self.refresh();
    }

    pub fn take_settings_request(&mut self) -> bool {
        if self.tab != Tab::Options {
            return false;
        }
        self.tab = Tab::Runs;
        true
    }

    pub fn game_settings(&mut self, ui: &mut egui::Ui, ru: bool) {
        let tr = |en, rus| if ru { rus } else { en };
        #[cfg(windows)]
        self.integration.controls(ui, true, ru);
        ui.add_space(3.);
        ui.separator();
        ui.strong(tr("Library", "Библиотека"));
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.src.local, tr("This device", "Это устройство"))
                .clicked()
            {
                pick = Some(String::new());
            }
            if ui
                .selectable_label(self.src.all_devices, tr("All devices", "Все устройства"))
                .clicked()
            {
                pick = Some(source::ALL_DEVICES.into());
            }
        });
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.address)
                    .desired_width((ui.available_width() - 84.).max(40.))
                    .hint_text(tr("Local folder", "Локальная папка")),
            );
            if ui.button(tr("Open", "Открыть")).clicked()
                || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                pick = Some(self.address.trim().to_owned());
            }
        });
        if let Some(path) = pick {
            match Source::new(Some(&path)) {
                Ok(src) => self.switch(src),
                Err(e) => self.tell(e.to_string()),
            }
        }
        let path = self.src.root.display().to_string();
        ui.add(egui::Label::new(egui::RichText::new(&path).small().weak()).truncate())
            .on_hover_text(path);
        if let Some(warning) = &self.library_warning {
            ui.colored_label(egui::Color32::GOLD, warning);
        }
        if self.src.configurable() {
            if self.editor.saved.is_none() && !self.editor.busy && self.editor.error.is_none() {
                self.request(Request::Bridge(None));
            }
            ui.add_space(3.);
            ui.separator();
            ui.strong(tr("Recordings and backups", "Запись и копии"));
            if let Some(warning) = self.editor.compatibility {
                ui.colored_label(egui::Color32::GOLD, warning);
            }
            if let Some(error) = &self.editor.error {
                ui.colored_label(egui::Color32::from_rgb(230, 110, 110), error);
            }
            let enabled = self.editor.saved.is_some() && !self.editor.busy;
            let before = self.editor.draft;
            ui.add_enabled_ui(enabled, |ui| {
                ui.checkbox(
                    &mut self.editor.draft.backup_saves,
                    tr(
                        "Back up solo Save & Quit checkpoints",
                        "Копии соло-сохранений (Save & Quit)",
                    ),
                );
                let limit_label = |n: u8| match n {
                    0 => tr("Unlimited", "Без лимита").to_owned(),
                    v => v.to_string(),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Keep runs", "Хранить забегов"));
                    for value in [0_u8, 5, 20, 50] {
                        ui.selectable_value(
                            &mut self.editor.draft.keep_runs,
                            value,
                            limit_label(value),
                        );
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Keep saves", "Хранить копий"));
                    for value in [0_u8, 5, 20, 50] {
                        ui.selectable_value(
                            &mut self.editor.draft.keep_saves,
                            value,
                            limit_label(value),
                        );
                    }
                });
                #[cfg(target_os = "linux")]
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Screenshot copies", "Копии скриншотов"));
                    for (value, label) in [
                        (None, tr("Auto", "Авто")),
                        (Some(true), tr("On", "Вкл")),
                        (Some(false), tr("Off", "Выкл")),
                    ] {
                        ui.selectable_value(&mut self.editor.draft.screenshots, value, label);
                    }
                });
            });
            if enabled && self.editor.draft != before {
                let next = self.editor.draft;
                self.request(Request::Bridge(Some(next)));
            }
        }
    }

    pub fn show_all_devices(&mut self) {
        if self.can_switch() && !self.src.all_devices {
            match Source::new(Some(source::ALL_DEVICES)) {
                Ok(src) => self.switch(src),
                Err(e) => self.tell(e.to_string()),
            }
        }
    }

    pub fn can_switch(&self) -> bool {
        !self.restoring && self.confirm.is_none()
    }
}

#[cfg(windows)]
pub fn record() -> Result<()> {
    crate::paths::portable()?;
    let game = crate::steam::windows_game(std::env::args_os().nth(3).map(PathBuf::from))?;
    match std::env::args().nth(2).as_deref() {
        Some("launch") => crate::hud::windows::independent(&game, true),
        Some("native") => crate::hud::windows::independent(&game, false),
        _ => Err("Expected launch or native".into()),
    }
}

#[cfg(test)]
mod gamescope_tests {
    use super::*;

    #[test]
    fn detection_matches_standalone_and_windowed_override_wins() {
        assert!(gaming_mode(true, false));
        assert!(!gaming_mode(true, true));
        assert!(!gaming_mode(false, false));
        assert!(!gaming_mode(false, true));
    }

    #[test]
    fn hosted_desktop_shutdown_flags_are_not_global() {
        let first = gamescope_stop_for(false).unwrap();
        let second = gamescope_stop_for(false).unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        first.store(true, Ordering::Relaxed);
        assert!(!second.load(Ordering::Relaxed));
    }
}

impl App {
    /// Names are supplied by the platform; recording paths and run identities
    /// remain the authenticated endpoint IDs. Standalone keeps its legacy labels.
    pub fn set_device_names(
        &mut self,
        local: &str,
        names: &std::collections::BTreeMap<String, String>,
    ) {
        if self.local_device_name != local && !local.is_empty() {
            self.local_device_name = local.to_owned();
        }
        if &self.device_names != names {
            self.device_names = names.clone();
        }
    }
}
