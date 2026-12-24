use super::{Report, audit};
use crate::{Result, library};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::{Path, PathBuf},
};

fn collect(dir: &Path, files: &mut BTreeSet<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect(&entry.path(), files)?;
        } else if kind.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|s| s.ends_with(".jsonl") || s.ends_with(".jsonl.zst"))
        {
            files.insert(entry.path());
        }
    }
    Ok(())
}

fn discover(root: &Path, files: &mut BTreeSet<PathBuf>) -> Result<()> {
    let mut add = |base: &Path| -> Result<()> {
        let dir = base.join("recordings");
        if !dir.is_symlink() && dir.is_dir() {
            collect(&dir, files)?;
        }
        Ok(())
    };
    add(&root.join("library"))?;
    let remote = root.join("devices");
    if !remote.is_symlink() && remote.is_dir() {
        for entry in std::fs::read_dir(remote)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                add(&entry.path())?;
            }
        }
    }
    Ok(())
}

#[derive(Default, Serialize)]
struct Summary {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    marker_events: BTreeMap<&'static str, usize>,
    files: usize,
    duplicates: usize,
    recordings: usize,
    recordings_with_signal: BTreeMap<&'static str, usize>,
    frames: usize,
    advice_frames: usize,
    selections: usize,
    inventory_picks: usize,
    inventory_compared: usize,
    inventory_followed: usize,
    compared: usize,
    absent_at_confirmation: usize,
    picked_suggestion: usize,
    inventory_frames: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    inventory_probe_frames: BTreeMap<&'static str, usize>,
    outcomes: BTreeMap<&'static str, usize>,
    warnings: BTreeMap<String, BTreeSet<String>>,
    failures: BTreeMap<String, BTreeSet<String>>,
}

impl Summary {
    fn include(&mut self, path: &Path, report: Report) {
        self.recordings += 1;
        for (k, v) in report.marker_events {
            *self.marker_events.entry(k).or_default() += v;
        }
        for signal in report.signals {
            *self.recordings_with_signal.entry(signal).or_default() += 1;
        }
        self.frames += report.frames;
        self.advice_frames += report.advice_frames;
        self.selections += report.selections;
        self.inventory_picks += report.inventory_picks;
        self.inventory_compared += report.inventory_compared;
        self.inventory_followed += report.inventory_followed;
        self.compared += report.compared;
        self.absent_at_confirmation += report.absent_at_confirmation;
        self.picked_suggestion += report.picked_suggestion;
        for (k, v) in report.inventory_frames {
            *self.inventory_frames.entry(k).or_default() += v;
        }
        for (k, v) in report.inventory_probe_frames {
            *self.inventory_probe_frames.entry(k).or_default() += v;
        }
        for r in report.runs {
            *self.outcomes.entry(r.outcome).or_default() += 1;
        }
        for (dest, notes) in [
            (&mut self.warnings, report.warnings),
            (&mut self.failures, report.failures),
        ] {
            if !notes.is_empty() {
                dest.insert(path.display().to_string(), notes);
            }
        }
    }
}

fn fingerprint(path: &Path) -> Result<blake3::Hash> {
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut library::reader(path)?, &mut hasher)?;
    Ok(hasher.finalize())
}

pub(crate) fn run(
    inputs: &[PathBuf],
    strict: bool,
    summary: bool,
    mut out: impl Write,
) -> Result<()> {
    let mut files = BTreeSet::new();
    if inputs.is_empty() {
        let paths = crate::paths::current()?;
        paths.prepare()?;
        discover(&paths.data, &mut files)?;
    }
    for path in inputs {
        if path.is_dir() {
            collect(path, &mut files)?;
        } else {
            files.insert(path.clone());
        }
    }
    if files.is_empty() {
        return Err("no recordings found".into());
    }
    let mut failed = 0;
    let mut total = Summary {
        files: files.len(),
        ..Summary::default()
    };
    let mut seen = std::collections::HashSet::new();
    for path in files {
        let mut check = || -> Result<Option<Report>> {
            if summary && !seen.insert(fingerprint(&path)?) {
                return Ok(None);
            }
            Ok(Some(audit(library::reader(&path)?)?))
        };
        match check() {
            Ok(None) => total.duplicates += 1,
            Ok(Some(report)) => {
                if !report.failures.is_empty() || strict && !report.warnings.is_empty() {
                    failed += 1
                }
                if summary {
                    total.include(&path, report);
                    continue;
                }
                writeln!(
                    out,
                    "{}",
                    serde_json::json!({"file":path.to_string_lossy(),"report":report})
                )?;
            }
            Err(err) => {
                failed += 1;
                if summary {
                    total
                        .failures
                        .entry(path.display().to_string())
                        .or_default()
                        .insert(err.to_string());
                    continue;
                }
                writeln!(
                    out,
                    "{}",
                    serde_json::json!({"file":path.to_string_lossy(),"error":err.to_string()})
                )?;
            }
        }
    }
    if summary {
        writeln!(out, "{}", serde_json::to_string_pretty(&total)?)?;
    }
    if failed > 0 {
        return Err(format!("{failed} recording(s) failed regression checks").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    #[test]
    fn summary_keeps_inventory_evidence_separate_from_explicit_choices() {
        let mut summary = Summary::default();
        for path in ["first", "second"] {
            summary.include(
                Path::new(path),
                Report {
                    inventory_picks: 3,
                    inventory_compared: 2,
                    inventory_followed: 1,
                    ..Report::default()
                },
            );
        }
        assert_eq!(
            (
                summary.inventory_picks,
                summary.inventory_compared,
                summary.inventory_followed
            ),
            (6, 4, 2)
        );
        assert_eq!(
            (
                summary.selections,
                summary.compared,
                summary.picked_suggestion
            ),
            (0, 0, 0)
        );
    }

    #[test]
    fn summary_finds_local_and_cached_aliases_and_keeps_failures() {
        let tmp = library::tests::Temp::new();
        let data =
            br#"{"version":1,"elapsed_ms":1,"snapshot":{"status":"fresh","data":{"level":1,"hero_count":1,"inventory_probe_status":"pending"}}}"#;
        for dir in [
            "library/recordings",
            "devices/test/recordings",
            "devices/second/recordings",
        ] {
            std::fs::create_dir_all(tmp.0.join(dir)).unwrap();
        }
        std::fs::write(tmp.0.join("library/recordings/game.jsonl"), data).unwrap();
        std::fs::write(
            tmp.0.join("devices/test/recordings/game.jsonl.zst"),
            zstd::encode_all(&data[..], 1).unwrap(),
        )
        .unwrap();
        std::fs::write(tmp.0.join("devices/second/recordings/bad.jsonl"), b"?").unwrap();
        std::fs::write(tmp.0.join("unrelated.jsonl"), b"?").unwrap();
        let mut files = BTreeSet::new();
        discover(&tmp.0, &mut files).unwrap();
        assert_eq!(files.len(), 3);
        let mut output = Vec::new();
        assert!(
            run(
                &files.into_iter().collect::<Vec<_>>(),
                false,
                true,
                &mut output
            )
            .is_err()
        );
        let total: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(total["duplicates"], 1);
        assert_eq!(total["frames"], 1);
        assert_eq!(total["recordings_with_signal"]["solo"], 1);
        assert_eq!(total["inventory_probe_frames"]["pending"], 1);
        assert_eq!(total["failures"].as_object().unwrap().len(), 1);
    }
}
