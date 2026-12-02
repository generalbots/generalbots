//! Integrity of the installed local engine.
//!
//! When the engine is installed, the SHA-256 of `llama-server` and of every
//! library next to it is written to [`MANIFEST_FILE`] beside the build record.
//! Before each start the files are hashed again: a changed, missing or added
//! file refuses the start with [`CODE_ENGINE_INTEGRITY`], and Settings offers
//! to reinstall the engine. An engine installed before manifests existed is
//! recorded at its first start.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// The engine files differ from what was installed.
pub const CODE_ENGINE_INTEGRITY: &str = "engine_integrity_failed";
/// The record of the installed files, next to `.engine-build`.
pub const MANIFEST_FILE: &str = ".engine-files";

/// A start of the chat and one of the embedding engine within this window
/// hash the files once.
const REUSE_WINDOW: Duration = Duration::from_secs(30);

/// The last verification: the folder, when, and whether it passed.
static LAST: Mutex<Option<(PathBuf, Instant, bool)>> = Mutex::new(None);

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Every recorded file is there and unchanged, and nothing was added.
    Intact,
    /// There was no record yet; one was written now.
    Recorded,
    /// This file was changed, removed or added since the install.
    Changed(String),
}

/// The engine itself and the shared libraries it loads.
fn is_tracked(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "llama-server"
        || lower == "llama-server.exe"
        || lower.ends_with(".dll")
        || lower.ends_with(".dylib")
        || lower.ends_with(".so")
        || lower.contains(".so.")
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Hash of every tracked file in `dir` and `dir/bin`, by relative path.
fn current(dir: &Path) -> std::io::Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for (sub, prefix) in [(dir.to_path_buf(), ""), (dir.join("bin"), "bin/")] {
        if !sub.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&sub)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.file_type()?.is_file() && is_tracked(&name) {
                files.insert(format!("{prefix}{name}"), hash_file(&entry.path())?);
            }
        }
    }
    Ok(files)
}

fn render(files: &BTreeMap<String, String>) -> String {
    files.iter().map(|(name, hash)| format!("{hash}  {name}\n")).collect()
}

fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once("  "))
        .map(|(hash, name)| (name.trim().to_string(), hash.trim().to_string()))
        .collect()
}

/// The first file that differs between the record and the folder.
fn first_difference(recorded: &BTreeMap<String, String>, found: &BTreeMap<String, String>) -> Option<String> {
    recorded
        .iter()
        .find(|(name, hash)| found.get(*name) != Some(*hash))
        .map(|(name, _)| name.clone())
        .or_else(|| found.keys().find(|name| !recorded.contains_key(*name)).cloned())
}

/// Write the record of the engine installed in `dir`.
pub fn record(dir: &Path) -> Result<(), String> {
    let files = current(dir).map_err(|e| format!("cannot hash the engine files: {e}"))?;
    std::fs::write(dir.join(MANIFEST_FILE), render(&files))
        .map_err(|e| format!("cannot write the engine record: {e}"))?;
    remember(dir, true);
    Ok(())
}

/// Compare the engine in `dir` with its record, recording it when it has none.
pub fn check(dir: &Path) -> Result<Verdict, String> {
    let manifest = dir.join(MANIFEST_FILE);
    let recorded = match std::fs::read_to_string(&manifest) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            record(dir)?;
            return Ok(Verdict::Recorded);
        }
        Err(e) => return Err(format!("cannot read the engine record: {e}")),
    };
    let found = current(dir).map_err(|e| format!("cannot hash the engine files: {e}"))?;
    Ok(match first_difference(&recorded, &found) {
        Some(name) => Verdict::Changed(name),
        None => Verdict::Intact,
    })
}

fn remember(dir: &Path, intact: bool) {
    if let Ok(mut last) = LAST.lock() {
        *last = Some((dir.to_path_buf(), Instant::now(), intact));
    }
}

fn recently_verified(dir: &Path) -> bool {
    LAST.lock()
        .ok()
        .and_then(|last| last.clone())
        .is_some_and(|(at, when, intact)| intact && at == dir && when.elapsed() < REUSE_WINDOW)
}

/// Called before `llama-server` starts from `dir`. `Err` starts with
/// [`CODE_ENGINE_INTEGRITY`] when the files changed since the install.
pub fn verify_before_start(dir: &Path) -> Result<(), String> {
    if recently_verified(dir) {
        return Ok(());
    }
    match check(dir) {
        Ok(Verdict::Intact) => {
            remember(dir, true);
            Ok(())
        }
        Ok(Verdict::Recorded) => {
            log::warn!("[engine_integrity] no record for the engine in {}; recorded it now", dir.display());
            Ok(())
        }
        Ok(Verdict::Changed(name)) => {
            remember(dir, false);
            log::error!("[engine_integrity] {name} in {} differs from the installed engine; start refused", dir.display());
            Err(format!("{CODE_ENGINE_INTEGRITY}: {name} differs from the installed engine"))
        }
        Err(reason) => {
            remember(dir, false);
            log::error!("[engine_integrity] cannot verify the engine in {}: {reason}", dir.display());
            Err(format!("{CODE_ENGINE_INTEGRITY}: {reason}"))
        }
    }
}

/// Hash the engine in `dir` now, ignoring the start-time cache, and remember
/// the verdict. Settings shows the result on demand; `Err` carries the
/// [`CODE_ENGINE_INTEGRITY`] reason a start would get, so the same code is
/// named in both places. `Ok(Verdict::Recorded)` means there was no record
/// yet and this call wrote the baseline — the files are not compared to
/// anything, which the caller must say instead of claiming they matched.
pub fn verify(dir: &Path) -> Result<Verdict, String> {
    match check(dir) {
        Ok(Verdict::Changed(name)) => {
            remember(dir, false);
            Err(format!("{CODE_ENGINE_INTEGRITY}: {name} differs from the installed engine"))
        }
        Ok(Verdict::Recorded) => {
            remember(dir, true);
            log::warn!("[engine_integrity] no record for the engine in {}; recorded it now", dir.display());
            Ok(Verdict::Recorded)
        }
        Ok(Verdict::Intact) => {
            remember(dir, true);
            Ok(Verdict::Intact)
        }
        Err(reason) => {
            remember(dir, false);
            Err(format!("{CODE_ENGINE_INTEGRITY}: {reason}"))
        }
    }
}

/// The last start found the engine changed (Settings offers a reinstall).
pub fn damaged() -> bool {
    LAST.lock().ok().and_then(|last| last.clone()).is_some_and(|(_, _, intact)| !intact)
}

/// Forget the last verdict (the engine was reinstalled).
pub fn forget() {
    if let Ok(mut last) = LAST.lock() {
        *last = None;
    }
}

#[cfg(test)]
#[path = "engine_integrity_tests.rs"]
mod engine_integrity_tests;
