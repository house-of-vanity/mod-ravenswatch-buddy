//! Shared headless archive validation and original review indexing.
use super::review::Index;
use crate::Result;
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

#[cfg(not(target_arch = "wasm32"))]
pub fn verify_archive(file: &mut std::fs::File) -> Result<()> {
    let mut decoder = zstd::Decoder::new(file)?;
    decoder.window_log_max(26)?;
    verify_rows(decoder).map(|_| ())
}

pub fn verify_archive_size(file: &mut std::fs::File) -> Result<u64> {
    let mut decoder = zstd::Decoder::new(file)?;
    decoder.window_log_max(26)?;
    verify_rows(decoder)
}

/// Validate an atomically synced, newline-terminated prefix of a live run.
pub fn verify_live(file: &mut std::fs::File) -> Result<()> {
    verify_rows(file).map(|_| ())
}

fn verify_rows(reader: impl std::io::Read) -> Result<u64> {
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
    Ok((256 << 20) - rows.get_ref().limit())
}

/// The server scans original verified archives with the same Index, calculations
/// and continuation matching as native history. Expand in-process pages only
/// for the portable payload; never serialize a local path.
#[cfg(not(target_arch = "wasm32"))]
pub fn index_report(
    root: &std::path::Path,
    recording_id: &str,
    offset_ms: u64,
) -> Result<serde_json::Value> {
    let mut index = Index::new(false);
    let runs = index.scan(root)?;
    if let Some(reason) = index.warning() {
        return Err(reason.into());
    }
    let run = runs
        .into_iter()
        .find(|r| r.id == recording_id && r.offset == offset_ms && r.save.is_none())
        .ok_or("Selected run not found in recording")?;
    run.portable()
}
