//! Windows desktop and portable viewers can start the existing Bridge without
//! needing the Setup shortcut. The recorder outlives the viewer.
use super::*;
use crate::hud::windows::Output;
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};

struct Detected {
    game: PathBuf,
    native: bool,
    summaries: Vec<String>,
}

fn recent(log: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut start = None;
    for line in log.lines() {
        let Some((prefix, entry)) = line.split_once("[RavenswatchOverlay] [buddy] ") else {
            continue;
        };
        if entry.ends_with(" gameplay:ACTIVITY_START") {
            start = prefix
                .get(1..20)
                .and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok());
        } else if let Some(summary) = entry.strip_prefix("session enemy damage ")
            && let Some(when) = start.take()
        {
            let damage: f64 = summary
                .split_whitespace()
                .filter_map(|s| s.split_once('=')?.1.parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n >= 0.)
                .sum();
            let date = when.format("%Y-%m-%d  %H:%M");
            runs.push(if damage > 0. {
                format!("{date}   ·   {damage:.0} damage by source")
            } else {
                format!("{date}   ·   No damage breakdown")
            });
        }
    }
    runs
}

fn summaries(game: &Path) -> Vec<String> {
    let mut summaries = vec![];
    for file in ["_log.txt", "_log.prev.txt"] {
        let mut data = vec![];
        if let Ok(log) = std::fs::File::open(game.join("mods").join(file))
            && log.take(8 << 20).read_to_end(&mut data).is_ok()
        {
            summaries.extend(recent(&String::from_utf8_lossy(&data)).into_iter().rev());
        }
    }
    summaries
}

fn detect() -> Result<Detected> {
    let game = crate::steam::windows_game(None)?;
    let native = crate::telemetry::verified(&game.join("Ravenswatch.exe")).unwrap_or(false);
    Ok(Detected {
        native,
        summaries: summaries(&game),
        game,
    })
}

enum Update {
    Status(Output),
    Found(std::result::Result<Detected, String>),
    End(String),
}

pub(super) struct Integration {
    send: mpsc::Sender<Update>,
    receive: mpsc::Receiver<Update>,
    detected: Option<std::result::Result<Detected, String>>,
    busy: bool,
    output: Output,
}

impl Integration {
    pub fn new() -> Self {
        let (send, receive) = mpsc::channel();
        let mut this = Self {
            send,
            receive,
            detected: None,
            busy: false,
            output: Output::Idle,
        };
        let poll = this.send.clone();
        std::thread::spawn(move || {
            while poll
                .send(Update::Status(crate::hud::windows::output()))
                .is_ok()
            {
                std::thread::sleep(Duration::from_millis(650));
            }
        });
        this.search();
        this
    }

    fn search(&mut self) {
        self.detected = None;
        let send = self.send.clone();
        std::thread::spawn(move || {
            let _ = send.send(Update::Found(detect().map_err(|e| e.to_string())));
        });
    }

    pub fn poll(&mut self) -> Option<String> {
        loop {
            match self.receive.try_recv().ok()? {
                Update::Status(output) => {
                    self.output = output;
                    continue;
                }
                Update::Found(result) => {
                    self.detected = Some(result);
                }
                Update::End(text) => {
                    self.busy = false;
                    self.search();
                    return Some(text);
                }
            }
        }
    }

    pub fn panel(&mut self, ui: &mut egui::Ui, compact: bool) {
        self.controls(ui, compact, false);
    }

    pub fn controls(&mut self, ui: &mut egui::Ui, compact: bool, ru: bool) {
        use egui::{Color32, Label, RichText};
        let tr = move |en, rus| if ru { rus } else { en };
        let Some(Ok(info)) = &self.detected else {
            if let Some(Err(error)) = &self.detected {
                ui.label(error);
                if ui.button("Scan Steam again").clicked() {
                    self.search();
                }
            } else {
                ui.spinner();
            }
            return;
        };
        let game = info.game.clone();
        let mut mode = None;
        let amber = Color32::from_rgb(240, 191, 107);
        let mint = Color32::from_rgb(108, 217, 180);
        let (color, state) = match self.output {
            Output::Idle if self.busy => (amber, tr("Waiting for game", "Ожидание игры")),
            Output::Idle => (Color32::GRAY, tr("Not running", "Не запущен")),
            Output::Legacy => (amber, tr("Earlier HUD active", "Старый HUD активен")),
            Output::Waiting => (amber, tr("Waiting for data", "Ожидание данных")),
            Output::Hidden => (Color32::GRAY, tr("Hidden", "Скрыт")),
            Output::Window => (mint, tr("Win32 window", "Окно Win32")),
            Output::Mouse => (mint, tr("Win32 · drag enabled", "Win32 · перемещение")),
            Output::Vulkan => (mint, "Vulkan"),
            Output::Fallback => (
                amber,
                tr("Win32 · waiting for Vulkan", "Win32 · ожидание Vulkan"),
            ),
        };
        ui.horizontal(|ui| {
            ui.strong("HUD");
            ui.add(Label::new(RichText::new(format!("●  {state}")).color(color)).truncate())
                .on_hover_text(game.display().to_string());
        });
        ui.allocate_ui(egui::vec2(ui.available_width(), 48.), |ui| {
            if self.output == Output::Legacy {
                let connect = ui.add_enabled(
                    !self.busy,
                    egui::Button::new(tr("Connect HUD", "Подключить HUD")),
                );
                let help = tr(
                    "Hide the old HUD and keep recording through RSMM.",
                    "Скрыть прежний HUD и продолжить запись через RSMM.",
                );
                if connect.on_hover_text(help).clicked() {
                    mode = Some("attach");
                }
                ui.small(tr(
                    "Keeps the current RSMM recording.",
                    "Запись RSMM продолжится.",
                ));
            } else if self.output == Output::Idle {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!self.busy, egui::Button::new("RSMM"))
                        .on_hover_text(tr(
                            "Overlay and recording with the Buddy mod",
                            "Оверлей и запись через мод Buddy",
                        ))
                        .clicked()
                    {
                        mode = Some("rsmm");
                    }
                    if ui
                        .add_enabled(!self.busy && info.native, egui::Button::new("Standalone"))
                        .on_hover_text(tr(
                            "Preview without the mod. No save backups.",
                            "Без мода. Экспериментально, без резервных копий.",
                        ))
                        .clicked()
                    {
                        mode = Some("native");
                    }
                });
                ui.small(tr(
                    "Launch the game within 2 min.",
                    "Запусти игру в течение 2 мин.",
                ));
            } else if self.output == Output::Fallback {
                ui.small(tr(
                    "Vulkan requires a Vulkan game session.",
                    "Для Vulkan нужен запуск игры в этом режиме.",
                ));
            }
        });
        if !info.summaries.is_empty() && !compact {
            ui.collapsing(tr("Recent logs", "Последние логи"), |ui| {
                for line in info.summaries.iter().take(6) {
                    ui.small(line);
                }
            });
        }
        if let Some(mode) = mode {
            self.busy = true;
            let send = self.send.clone();
            std::thread::spawn(move || {
                let message = match launch(mode, game) {
                    Ok(()) => "HUD session closed".into(),
                    Err(_) if mode == "attach" => tr(
                        "No active RSMM feed. Restart the HUD after this game.",
                        "Нет данных RSMM. Перезапусти HUD после игры.",
                    )
                    .to_owned(),
                    Err(error) => error.to_string(),
                };
                let _ = send.send(Update::End(message));
            });
        }
    }
}

fn launch(mode: &str, game: PathBuf) -> Result<()> {
    let paths = crate::paths::current()?;
    std::fs::create_dir_all(&paths.logs)?;
    let path = paths.logs.join("desktop-bridge.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let status = Command::new(std::env::current_exe()?)
        .args(["--rw-record", mode])
        .arg(game)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .status()?;
    if !status.success() {
        return Err(format!("Bridge stopped. See {}", path.display()).into());
    }
    Ok(())
}

#[test]
fn log_summaries_only_pair_observed_boundaries() {
    let log = "[2026-12-23 01:09:12.398 3df7 9984] [RavenswatchOverlay] [buddy] 24 gameplay:ACTIVITY_START\n\
               [2026-12-23 01:21:31.833 3df7 9984] [RavenswatchOverlay] [buddy] session enemy damage attack=4938.54 other=227.89 power=1424.76 special=841.58 scenery 0 unknown 0";
    assert_eq!(
        recent(log),
        ["2026-12-23  01:09   ·   7433 damage by source"]
    );
    assert!(recent(log.lines().next().unwrap()).is_empty());
}
