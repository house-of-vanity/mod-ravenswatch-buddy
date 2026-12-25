//! Portable hosted run review. The only native adapter is archive discovery;
//! rendering is the existing desktop detail view, not a second implementation.
use super::*;
use crate::desktop::review::{self, Run};

#[cfg(not(target_arch = "wasm32"))]
pub struct ReportRequest {
    source: Source,
    run: Arc<Run>,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ReportArchive {
    pub name: String,
    pub modified_ms: i64,
    pub bytes: Vec<u8>,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct PreparedReport {
    pub recording_id: String,
    pub offset_ms: u64,
    pub hero: String,
    pub result: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub duration_ms: u64,
    pub archives: Vec<ReportArchive>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ReportRequest {
    /// Resolve only the selected run's finished recording parts. Never send live
    /// streams, unrelated library records, local paths or saved profiles.
    pub fn prepare(self) -> Result<PreparedReport> {
        use std::{
            collections::HashSet,
            io::{Read, Seek},
        };
        let run = self.run;
        if !run.archived || run.save.is_some() {
            return Err("Select a finished recording".into());
        }
        let paths = source::review_files(&self.source.root, self.source.all_devices)?;
        let mut archives = Vec::new();
        let mut names = HashSet::new();
        let mut bytes_total = 0usize;
        for id in &run.parts {
            let name = format!(
                "{}.jsonl.zst",
                id.rsplit('/')
                    .next()
                    .ok_or("Missing recording identifier")?
            );
            if !archive_name(&name) || !names.insert(name.clone()) {
                return Err("Unsupported or ambiguous recording part".into());
            }
            let mut candidates = paths.iter().filter(|path| {
                if path.file_name().and_then(|n| n.to_str()) != Some(name.as_str()) {
                    return false;
                }
                if !self.source.all_devices {
                    return true;
                }
                let Ok(rel) = path.strip_prefix(&self.source.root) else {
                    return false;
                };
                let folder = rel.parent().unwrap_or_else(|| std::path::Path::new(""));
                let logical = if let Ok(local) = folder.strip_prefix("library") {
                    local.to_owned()
                } else if let Ok(remote) = folder
                    .strip_prefix("devices")
                    .or_else(|_| folder.strip_prefix("paired"))
                {
                    PathBuf::from("remote").join(remote)
                } else {
                    return false;
                };
                format!(
                    "{}/{}",
                    logical.to_string_lossy().replace('\\', "/"),
                    name.trim_end_matches(".jsonl.zst")
                ) == *id
            });
            let path = candidates
                .next()
                .ok_or("A recording part is still live or missing")?;
            if candidates.next().is_some() {
                return Err("Ambiguous recording part".into());
            }
            let meta = path.symlink_metadata()?;
            if !meta.is_file() || meta.len() == 0 || meta.len() > (80 << 20) {
                return Err("Invalid recording size".into());
            }
            let mut file = std::fs::File::open(path)?;
            verify_archive(&mut file)?;
            file.rewind()?;
            let mut bytes = Vec::new();
            file.take((80 << 20) + 1).read_to_end(&mut bytes)?;
            bytes_total = bytes_total
                .checked_add(bytes.len())
                .ok_or("Recording too large")?;
            if bytes.len() as u64 != meta.len() || bytes_total > 80 << 20 {
                return Err("Recording too large or changed during upload".into());
            }
            let modified_ms = i64::try_from(
                meta.modified()?
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_millis(),
            )?;
            archives.push(ReportArchive {
                name,
                modified_ms,
                bytes,
            });
        }
        if archives.is_empty() || archives.len() > 64 {
            return Err("Invalid recording part count".into());
        }
        let start_ms = run.when.timestamp_millis();
        Ok(PreparedReport {
            recording_id: run.id.rsplit('/').next().unwrap_or_default().into(),
            offset_ms: run.offset,
            hero: review::hero(run.last()).into(),
            result: run.result.clone(),
            start_ms,
            end_ms: start_ms.saturating_add(i64::try_from(run.wall_ms)?),
            duration_ms: run.end(),
            archives,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Desktop {
    pub fn report_enabled(&mut self, enabled: bool) {
        self.report_enabled = enabled;
    }
    pub fn take_report_request(&mut self) -> Option<ReportRequest> {
        Some(ReportRequest {
            source: self.src.clone(),
            run: self.report_request.take()?,
        })
    }
}

/// UI state is deliberately read-only: no OS library worker, controller,
/// restore, favorite mutation, recorder or platform navigation in web reports.
pub struct ReportViewer {
    app: Desktop,
    run: Arc<Run>,
}
impl ReportViewer {
    pub fn from_index(value: serde_json::Value) -> Result<Self> {
        let run: Run = serde_json::from_value(value)?;
        if run.frames.is_empty()
            || run
                .frames
                .iter()
                .any(|f| f.party.is_empty() || f.party.len() > 4)
            || run.frames.windows(2).any(|p| p[0].ms > p[1].ms)
            || run.save.is_some()
        {
            return Err("Invalid portable Ravenswatch review".into());
        }
        let (send, _) = mpsc::channel();
        let (_, receive) = mpsc::channel();
        let mut app = Desktop::with_channels(
            false,
            Source {
                root: PathBuf::new(),
                local: false,
                all_devices: false,
            },
            None,
            input::Controls::default(),
            Arc::new(AtomicBool::new(false)),
            send,
            receive,
        );
        app.pending = 0;
        app.report_only = true;
        let run = Arc::new(run);
        app.select(&run);
        Ok(Self { app, run })
    }
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        self.app.report_detail(ui, &self.run);
    }
    pub fn clock(&self) -> f64 {
        self.app.cursor as f64 / 1000.
    }
}
