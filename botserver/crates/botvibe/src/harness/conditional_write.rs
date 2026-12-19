//! Conditional workspace writes with content-revision compare-and-swap.
//!
//! The editor verifies a file version through the read endpoint and then
//! writes it back. Both the version check and the write share this lock so a
//! concurrent writer cannot slip an update between the comparison and the
//! replacement.

use sha2::{Digest, Sha256};
use std::sync::{Mutex, MutexGuard};

static WORKSPACE_WRITE_LOCK: Mutex<()> = Mutex::new(());
const MAX_WRITE_BYTES: usize = 4 * 1024 * 1024;

pub(super) fn lock_writes() -> Result<MutexGuard<'static, ()>, String> {
    WORKSPACE_WRITE_LOCK
        .lock()
        .map_err(|error| format!("workspace write lock poisoned: {error}"))
}

/// Stable revision token for a file's exact bytes.
pub fn content_revision(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Result of a conditional write. A conflict carries the current revision and
/// bytes so the editor can show both versions without a second racy read.
#[derive(Debug)]
pub enum WriteRelFileOutcome {
    Written { revision: String },
    Conflict { revision: String, content: Vec<u8> },
}

/// Write a workspace file, optionally requiring the current bytes to have
/// `expected_revision` first. The comparison and replacement are serialized
/// with every other workspace write in this process.
pub fn write_rel_file_checked(
    project: &str,
    rel: &str,
    bytes: &[u8],
    expected_revision: Option<&str>,
) -> Result<WriteRelFileOutcome, String> {
    let path = crate::harness::resolve_workspace_path(project, rel)?;
    if bytes.len() > MAX_WRITE_BYTES {
        return Err("file exceeds 4 MiB write limit".into());
    }
    let write_guard = lock_writes()?;
    if let Some(expected) = expected_revision {
        let current = match std::fs::read(&path) {
            Ok(current) => current,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(format!("read {rel}: {error}")),
        };
        let current_revision = content_revision(&current);
        if current_revision != expected {
            return Ok(WriteRelFileOutcome::Conflict {
                revision: current_revision,
                content: current,
            });
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("mkdir {parent:?}: {error}"))?;
    }
    std::fs::write(&path, bytes).map_err(|error| format!("write {rel}: {error}"))?;
    drop(write_guard);
    Ok(WriteRelFileOutcome::Written {
        revision: content_revision(bytes),
    })
}
