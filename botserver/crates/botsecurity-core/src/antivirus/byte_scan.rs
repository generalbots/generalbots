//! Byte-oriented ClamAV scan used by the upload malware hook (#2597).
//!
//! The upload gate owns an in-memory payload, so a filesystem-path scanner is
//! not directly usable. This module writes the bounded payload to a private,
//! owner-only staging file, runs the allowlisted `clamscan` binary through
//! [`SafeCommand`] and maps its exit status and output to a typed verdict.
//! A scanner error is always a failure — it is never reported as clean.

use std::fs::{self, OpenOptions};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use uuid::Uuid;

use super::{Context, Result, SafeCommand};

/// Same bound as the hostile-file gate's compressed payload cap.
pub const MAX_SCAN_BYTES: usize = 100 * 1024 * 1024;
const SCANNER_NAME: &str = "clamav";
const SCAN_DIR: &str = "gb-clamav-scan";

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

/// Typed result of a ClamAV byte scan. Callers must not turn `Failed` into a
/// clean verdict: an unavailable or broken scanner fails closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ByteScanVerdict {
    Clean { scanner: String },
    Infected { scanner: String, signature: String },
    Failed { detail: String },
}

/// Scan `data` with ClamAV. The staging file is created with `create_new` in a
/// 0700 directory (0600 on the file), so no other local user can influence the
/// bytes the privileged scanner reads.
pub fn scan_bytes(data: &[u8]) -> ByteScanVerdict {
    if data.is_empty() {
        return ByteScanVerdict::Failed {
            detail: "empty payload".to_string(),
        };
    }
    if data.len() > MAX_SCAN_BYTES {
        return ByteScanVerdict::Failed {
            detail: format!("payload exceeds {MAX_SCAN_BYTES} byte scan limit"),
        };
    }

    let path = match stage(data) {
        Ok(path) => path,
        Err(detail) => {
            return ByteScanVerdict::Failed {
                detail: detail.to_string(),
            };
        }
    };

    let outcome = run_clamscan(&path);
    if let Err(error) = fs::remove_file(&path) {
        log::warn!("clamav staging cleanup failed: {error}");
    }
    outcome
}

fn stage(data: &[u8]) -> Result<PathBuf> {
    let dir = std::env::temp_dir().join(SCAN_DIR);
    fs::create_dir_all(&dir).context("clamav staging directory")?;
    #[cfg(unix)]
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
        .context("clamav staging directory permissions")?;

    let path = dir.join(format!("{}.bin", Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&path).context("clamav staging file create")?;
    file.write_all(data).context("clamav staging file write")?;
    file.flush().context("clamav staging file flush")?;
    drop(file);
    Ok(path)
}

/// Explicit cooperative cancellation signal for bounded byte staging/scans.
#[derive(Clone)]
pub struct CancelSignal {
    cancelled: Arc<AtomicBool>,
}

impl CancelSignal {
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

impl Default for CancelSignal {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for CancelSignal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CancelSignal")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

/// Typed outcome of a cancellable byte scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancellableScanOutcome {
    Completed(ByteScanVerdict),
    Cancelled { bytes_read: usize },
}

const STAGE_CHUNK_BYTES: usize = 64 * 1024;

enum StageOutcome {
    Staged(StagedPayload),
    Cancelled { bytes_read: usize },
    Failed(String),
}

/// Owner of one private staging file. Dropping it closes the handle first and
/// removes the temporary file, so cancellation and I/O errors cannot leak it.
struct StagedPayload {
    path: PathBuf,
    bytes: usize,
    file: Option<fs::File>,
}

impl StagedPayload {
    fn write_chunk(&mut self, chunk: &[u8]) -> std::io::Result<()> {
        self.file
            .as_mut()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "staging file closed"))?
            .write_all(chunk)
    }

    fn finish(&mut self) -> std::io::Result<()> {
        if let Some(mut file) = self.file.take() {
            file.flush()?;
        }
        Ok(())
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn bytes(&self) -> usize {
        self.bytes
    }
}

impl Drop for StagedPayload {
    fn drop(&mut self) {
        drop(self.file.take());
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => log::warn!("clamav staging cleanup failed: {error}"),
        }
    }
}

fn default_scan_dir() -> PathBuf {
    std::env::temp_dir().join(SCAN_DIR)
}

fn ensure_private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).context("clamav staging directory")?;
    #[cfg(unix)]
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .context("clamav staging directory permissions")?;
    Ok(())
}

fn stage_reader_in<R: Read>(
    dir: &Path,
    mut reader: R,
    cancel: &CancelSignal,
) -> StageOutcome {
    let mut buffer = vec![0u8; STAGE_CHUNK_BYTES];
    let mut bytes_read = 0usize;
    let mut staged: Option<StagedPayload> = None;
    loop {
        if cancel.is_cancelled() {
            return StageOutcome::Cancelled { bytes_read };
        }
        let remaining = MAX_SCAN_BYTES.saturating_sub(bytes_read);
        let cap = STAGE_CHUNK_BYTES.min(remaining.saturating_add(1)).max(1);
        let read_len = match reader.read(&mut buffer[..cap]) {
            Ok(0) => break,
            Ok(len) => len,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return StageOutcome::Failed(format!("clamav staging stream read: {error}"))
            }
        };
        bytes_read += read_len;
        if bytes_read > MAX_SCAN_BYTES {
            return StageOutcome::Failed(format!(
                "payload exceeds {MAX_SCAN_BYTES} byte scan limit"
            ));
        }
        if cancel.is_cancelled() {
            return StageOutcome::Cancelled { bytes_read };
        }
        if staged.is_none() {
            if let Err(error) = ensure_private_dir(dir) {
                return StageOutcome::Failed(error.to_string());
            }
            let path = dir.join(format!("{}.bin", Uuid::new_v4()));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            options.mode(0o600);
            let file = match options.open(&path) {
                Ok(file) => file,
                Err(error) => {
                    return StageOutcome::Failed(format!("clamav staging file create: {error}"))
                }
            };
            staged = Some(StagedPayload {
                path,
                bytes: 0,
                file: Some(file),
            });
        }
        let Some(payload) = staged.as_mut() else {
            return StageOutcome::Failed("clamav staging file disappeared".to_string());
        };
        if let Err(error) = payload.write_chunk(&buffer[..read_len]) {
            return StageOutcome::Failed(format!("clamav staging file write: {error}"));
        }
        payload.bytes = bytes_read;
    }
    if cancel.is_cancelled() {
        return StageOutcome::Cancelled { bytes_read };
    }
    let Some(mut payload) = staged else {
        return StageOutcome::Failed("empty payload".to_string());
    };
    if let Err(error) = payload.finish() {
        return StageOutcome::Failed(format!("clamav staging file flush: {error}"));
    }
    if cancel.is_cancelled() {
        return StageOutcome::Cancelled { bytes_read };
    }
    payload.bytes = bytes_read;
    StageOutcome::Staged(payload)
}

fn scan_reader_cancellable_in<R: Read>(
    dir: &Path,
    reader: R,
    cancel: &CancelSignal,
) -> CancellableScanOutcome {
    let payload = match stage_reader_in(dir, reader, cancel) {
        StageOutcome::Staged(payload) => payload,
        StageOutcome::Cancelled { bytes_read } => {
            return CancellableScanOutcome::Cancelled { bytes_read }
        }
        StageOutcome::Failed(detail) => {
            return CancellableScanOutcome::Completed(ByteScanVerdict::Failed { detail })
        }
    };
    if cancel.is_cancelled() {
        return CancellableScanOutcome::Cancelled {
            bytes_read: payload.bytes(),
        };
    }
    let verdict = run_clamscan(payload.path());
    CancellableScanOutcome::Completed(verdict)
}

/// Bounded, cancellable byte scan. Cancellation is cooperative and checked at
/// stage chunk boundaries and before launching `clamscan`; a cancelled or
/// failed stage leaves no temporary file because cleanup is owned by the
/// staging guard's `Drop`.
pub fn scan_bytes_cancellable(data: &[u8], cancel: &CancelSignal) -> CancellableScanOutcome {
    scan_reader_cancellable(Cursor::new(data), cancel)
}

/// Streaming variant of [`scan_bytes_cancellable`]. Reads at most
/// `MAX_SCAN_BYTES` plus one probe byte, rejects larger streams with the same
/// typed failure as [`scan_bytes`], and stops early when `cancel` is set.
pub fn scan_reader_cancellable<R: Read>(
    reader: R,
    cancel: &CancelSignal,
) -> CancellableScanOutcome {
    scan_reader_cancellable_in(&default_scan_dir(), reader, cancel)
}

fn run_clamscan(path: &Path) -> ByteScanVerdict {
    let command = SafeCommand::new("clamscan")
        .and_then(|cmd| cmd.arg("--no-summary"))
        .and_then(|cmd| cmd.arg("--infected"))
        .and_then(|cmd| cmd.path_arg(path))
        .and_then(|cmd| cmd.execute());

    let output = match command {
        Ok(output) => output,
        Err(error) => {
            return ByteScanVerdict::Failed {
                detail: format!("clamscan could not be executed: {error}"),
            }
        }
    };

    let signature = infected_signature(&String::from_utf8_lossy(&output.stdout));
    if output.status.success() {
        return match &signature {
            Some(signature) => ByteScanVerdict::Infected {
                scanner: SCANNER_NAME.to_string(),
                signature: signature.clone(),
            },
            None => ByteScanVerdict::Clean {
                scanner: SCANNER_NAME.to_string(),
            },
        };
    }

    // clamscan exits 1 when a virus is found; any other non-zero status is an
    // engine failure and must never be reported as clean.
    if output.status.code() == Some(1) {
        if let Some(signature) = signature {
            return ByteScanVerdict::Infected {
                scanner: SCANNER_NAME.to_string(),
                signature,
            };
        }
    }

    let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
    ByteScanVerdict::Failed {
        detail: if detail.is_empty() {
            format!("clamscan exited with {}", output.status)
        } else {
            detail
        },
    }
}

fn infected_signature(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some(position) = line.find(" FOUND") {
            let head = &line[..position];
            if let Some((_, signature)) = head.rsplit_once(':') {
                let signature = signature.trim();
                if !signature.is_empty() {
                    return Some(signature.to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clamscan_infected_line() {
        let output = "/tmp/gb-clamav-scan/x.bin: Eicar-Test-Signature FOUND\n";
        assert_eq!(
            infected_signature(output),
            Some("Eicar-Test-Signature".to_string())
        );
    }

    #[test]
    #[ignore = "requires an installed ClamAV with signatures; CI job malware-clamav runs it"]
    fn clamav_detects_eicar_and_accepts_clean_payload() {
        let eicar = b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";
        assert!(matches!(
            scan_bytes(eicar),
            ByteScanVerdict::Infected { .. }
        ));
        assert!(matches!(
            scan_bytes(b"ordinary document bytes"),
            ByteScanVerdict::Clean { .. }
        ));
    }

    #[test]
    fn staging_is_private_and_cleanup_removes_file() -> Result<(), String> {
        let payload = b"staging-cleanup-probe";
        let dir = std::env::temp_dir().join(SCAN_DIR);
        let path = stage(payload).map_err(|error| format!("stage payload: {error}"))?;
        assert!(path.starts_with(&dir));
        assert_eq!(
            std::fs::read(&path).map_err(|error| format!("read staged payload: {error}"))?,
            payload
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = std::fs::metadata(&path)
                .map_err(|error| format!("staged file metadata: {error}"))?
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600, "staged payload must be owner-only");
            let dir_mode = std::fs::metadata(&dir)
                .map_err(|error| format!("staging dir metadata: {error}"))?
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700, "staging dir must be owner-only");
        }
        std::fs::remove_file(&path).map_err(|error| format!("cleanup staged payload: {error}"))?;
        assert!(!path.exists(), "cleanup must remove the staged payload");
        Ok(())
    }

    #[test]
    fn clean_and_empty_results_are_distinct() {
        assert_eq!(
            infected_signature("Scanning /tmp/x.bin\nInfected files: 0\n"),
            None
        );
        assert_eq!(
            scan_bytes(&[]),
            ByteScanVerdict::Failed {
                detail: "empty payload".to_string()
            }
        );
    }
}

#[cfg(test)]
#[path = "byte_scan_cancel_tests.rs"]
mod cancel_tests;
