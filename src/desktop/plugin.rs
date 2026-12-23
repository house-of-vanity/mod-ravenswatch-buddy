//! Entry points for hosts that already own an eframe event loop.
pub use super::App as Desktop;
use super::*;
pub use crate::hud::control::{Control, Paint, install_sink};
pub use crate::hud::layout::BLOCKS;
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
    use std::io::{BufRead, Read};
    let mut decoder = zstd::Decoder::new(file)?;
    decoder.window_log_max(26)?;
    let mut rows = std::io::BufReader::new(decoder.take(256 << 20));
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
        Desktop::new(
            ctx,
            false,
            self.source,
            self.value,
            input::Controls::new(),
            Arc::new(AtomicBool::new(false)),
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
        ui.collapsing(tr("Recordings and backups","Запись и копии"),|ui|{
            ui.small(tr("In game, open Settings → Mods → Ravenswatch Buddy for retention and backup options.","Срок хранения и резервные копии доступны в игре через Настройки → Моды → Ravenswatch Buddy."));
        });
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
        Some(mode @ ("rsmm" | "attach")) => {
            let state = std::env::var_os("RW_BUDDY_STATE")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| game.join("mods/RavenswatchOverlay/.rsmm_state"));
            if mode == "attach" {
                crate::hud::windows::attach(&game, &state)
            } else {
                crate::hud::windows::run(&game, &state, None, true)
            }
        }
        Some("native") => crate::hud::windows::independent(&game, false),
        _ => Err("Expected rsmm or native".into()),
    }
}
