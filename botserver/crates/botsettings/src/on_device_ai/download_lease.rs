//! One writer per model file, across processes and replicas (#3165, #3123).
//!
//! The download jobs in [`super::jobs`] are tracked in an in-memory registry,
//! which is correct for one process and wrong for two: on a cluster every
//! replica sees the same "model not downloaded" state, every replica opens the
//! same `{file}.part` and every replica writes the same bytes through its own
//! copy of the file. Two writers on one path corrupt the download, and the
//! checksum then fails for both.
//!
//! A download must also survive the DB being unavailable (a first-run install
//! downloads weights while PostgreSQL is still being provisioned), so the lock
//! lives next to the artifact, not in PostgreSQL: `{file}.lock` in the models
//! directory, claimed with `create_new` (atomic `O_EXCL`) and carrying an owner
//! and a timestamp.
//!
//! - **Acquire** — creating the file is the claim; a second process reads the
//!   owner and reports `Busy` instead of writing.
//! - **TTL** — a download refreshes the timestamp while it makes progress
//!   ([`Lease::refresh`]); a claim older than [`STALE_AFTER`] means the owner
//!   died mid-download.
//! - **Takeover** — a stale claim is renamed aside (atomic, so exactly one
//!   contender wins the rename) and claimed again. The partial `.part` file is
//!   resumed with a `Range` request, so nothing is lost.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A claim that has not been refreshed for this long is considered abandoned.
/// The downloader refreshes every [`REFRESH_EVERY`], so three misses in a row
/// are needed before another process takes the job over.
pub const STALE_AFTER: Duration = Duration::from_secs(90);

/// How often a running download rewrites its claim.
pub const REFRESH_EVERY: Duration = Duration::from_secs(20);

/// Field separator inside the claim file. A tab cannot appear in a file name.
const SEPARATOR: char = '\t';

/// What a contender may do with the current state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// No claim exists.
    Free,
    /// The claim is older than the TTL: rename it aside and take over.
    Takeover,
    /// Another process is downloading, and it is alive.
    Busy,
}

/// The claim another process holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Existing {
    pub owner: String,
    /// Seconds since the claim was last refreshed; `None` when the file cannot
    /// be read or says nothing parseable — treated as alive, never as free.
    pub age_secs: Option<u64>,
}

/// The rule, decided without the filesystem so it can be proven in a unit test.
pub fn decide(existing: Option<&Existing>, stale_after: Duration) -> Decision {
    let Some(existing) = existing else {
        return Decision::Free;
    };
    match existing.age_secs {
        // Unreadable or malformed: never assume the other writer is gone.
        None => Decision::Busy,
        Some(age) if Duration::from_secs(age) >= stale_after => Decision::Takeover,
        // An age in the future means the clocks disagree; the claim is alive.
        Some(_) => Decision::Busy,
    }
}

/// What [`acquire`] produced.
#[derive(Debug)]
pub enum Acquired {
    /// This process owns the download for the file.
    Owned(Lease),
    /// Another process owns it; `owner` and `age_secs` name it.
    Busy {
        owner: String,
        age_secs: Option<u64>,
    },
}

/// A held claim. Released when dropped, so a cancelled or failed download frees
/// the file for the next attempt immediately instead of waiting for the TTL.
#[derive(Debug)]
pub struct Lease {
    path: PathBuf,
    model_file: String,
    owner: String,
    token: String,
    last_refresh: AtomicU64,
}

impl Lease {
    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn model_file(&self) -> &str {
        &self.model_file
    }

    /// Rewrite the claim timestamp when [`REFRESH_EVERY`] has passed, so a long
    /// download keeps its claim without a filesystem write per chunk.
    pub fn refresh(&self) {
        let now = epoch_secs();
        let last = self.last_refresh.load(Ordering::Relaxed);
        if now.saturating_sub(last) < REFRESH_EVERY.as_secs() {
            return;
        }
        if self.last_refresh.swap(now, Ordering::SeqCst) == now {
            return;
        }
        if let Err(error) = write_claim(&self.path, &self.owner, &self.token) {
            log::warn!(
                "[on_device_ai] cannot refresh the download claim for {}: {error}",
                self.model_file
            );
        }
    }

    fn release(&self) {
        if let Ok(text) = std::fs::read_to_string(&self.path) {
            // Never delete a claim another process took over.
            if claim_token(&text).as_deref() != Some(self.token.as_str()) {
                return;
            }
        }
        if let Err(error) = std::fs::remove_file(&self.path) {
            log::debug!(
                "[on_device_ai] download claim for {} already gone: {error}",
                self.model_file
            );
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.release();
        if let Ok(mut held) = HELD.lock() {
            held.remove(&self.model_file);
        }
    }
}

/// Claims held by this process, for the replica diagnostics (`/metrics`).
static HELD: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// `(model file, owner)` for every download this process currently owns.
pub fn held() -> Vec<(String, String)> {
    match HELD.lock() {
        Ok(held) => held
            .iter()
            .map(|(file, owner)| (file.clone(), owner.clone()))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// This process's identity inside a claim: host and pid, so a person reading
/// the models directory can tell which replica owns a download.
///
/// The host name is read from the kernel's own files rather than `HOSTNAME`:
/// the environment is not a settings store (#3241), and a lease owner is a
/// host property, not something an operator configures. A platform without
/// those files (Windows) reports `host`, which still separates processes by
/// pid — the lease is advisory, and a wrong host name cannot corrupt it.
pub fn owner_id() -> String {
    format!("{}-{}", host_name(), std::process::id())
}

/// Host name for a lease owner: `/etc/hostname`, then the kernel's
/// `hostname` entry, then a constant.
fn host_name() -> String {
    for path in ["/etc/hostname", "/proc/sys/kernel/hostname"] {
        if let Ok(raw) = std::fs::read_to_string(path) {
            let name = raw.trim();
            if !name.is_empty() {
                return name.to_string();
            }
        }
    }
    "host".to_string()
}

/// Claim the download of `model_file` in `models_dir`.
pub fn acquire(
    models_dir: &Path,
    model_file: &str,
    owner: &str,
    stale_after: Duration,
) -> Result<Acquired, String> {
    let lock = claim_path(models_dir, model_file);
    match claim_once(&lock, owner) {
        Ok(lease) => {
            remember(&lease);
            return Ok(Acquired::Owned(lease));
        }
        Err(ClaimError::Held(existing)) => match decide(Some(&existing), stale_after) {
            Decision::Busy => {
                return Ok(Acquired::Busy {
                    owner: existing.owner,
                    age_secs: existing.age_secs,
                })
            }
            Decision::Free | Decision::Takeover => {}
        },
        Err(ClaimError::Io(error)) => return Err(format!("claim_unavailable: {error}")),
    }

    // Takeover: move the stale claim aside first. `rename` is atomic, so of two
    // contenders exactly one succeeds; the loser re-reads and reports `Busy`.
    let token = new_token();
    let aside = models_dir.join(format!("{model_file}.lock.stale-{token}"));
    if let Err(error) = std::fs::rename(&lock, &aside) {
        // Another contender renamed the stale claim first, or the directory is
        // not writable: either way this process must not write the file.
        log::debug!("[on_device_ai] stale claim takeover lost for {model_file}: {error}");
        let existing = read_existing(&lock);
        return Ok(Acquired::Busy {
            owner: existing
                .as_ref()
                .map(|existing| existing.owner.clone())
                .unwrap_or_else(|| "unknown".to_string()),
            age_secs: existing.and_then(|existing| existing.age_secs),
        });
    }
    log::warn!(
        "[on_device_ai] took over the download of {model_file}: the previous claim was older \
         than {}s, so its owner is gone",
        stale_after.as_secs()
    );
    if let Err(error) = std::fs::remove_file(&aside) {
        log::debug!("[on_device_ai] stale claim cleanup failed: {error}");
    }
    match claim_once(&lock, owner) {
        Ok(lease) => {
            remember(&lease);
            Ok(Acquired::Owned(lease))
        }
        Err(ClaimError::Held(existing)) => Ok(Acquired::Busy {
            owner: existing.owner,
            age_secs: existing.age_secs,
        }),
        Err(ClaimError::Io(error)) => Err(format!("claim_unavailable: {error}")),
    }
}

fn remember(lease: &Lease) {
    if let Ok(mut held) = HELD.lock() {
        held.insert(lease.model_file.clone(), lease.owner.clone());
    }
}

fn claim_path(models_dir: &Path, model_file: &str) -> PathBuf {
    models_dir.join(format!("{model_file}.lock"))
}

enum ClaimError {
    Held(Existing),
    Io(std::io::Error),
}

fn claim_once(lock: &Path, owner: &str) -> Result<Lease, ClaimError> {
    let token = new_token();
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(lock)
    {
        Ok(mut file) => {
            if let Err(error) = write_claim_to(&mut file, owner, &token) {
                return Err(ClaimError::Io(error));
            }
            let model_file = lock
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.trim_end_matches(".lock").to_string())
                .unwrap_or_default();
            Ok(Lease {
                path: lock.to_path_buf(),
                model_file,
                owner: owner.to_string(),
                token,
                last_refresh: AtomicU64::new(epoch_secs()),
            })
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(ClaimError::Held(read_existing(lock).unwrap_or_else(|| {
                Existing {
                    owner: "unknown".to_string(),
                    age_secs: None,
                }
            })))
        }
        Err(error) => Err(ClaimError::Io(error)),
    }
}

fn write_claim(path: &Path, owner: &str, token: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)?;
    write_claim_to(&mut file, owner, token)
}

fn write_claim_to(file: &mut std::fs::File, owner: &str, token: &str) -> std::io::Result<()> {
    let line = format!("{owner}{SEPARATOR}{}{SEPARATOR}{token}\n", epoch_secs());
    file.set_len(0)?;
    file.write_all(line.as_bytes())?;
    file.flush()
}

fn read_existing(lock: &Path) -> Option<Existing> {
    let text = std::fs::read_to_string(lock).ok()?;
    Some(Existing {
        owner: text
            .split(SEPARATOR)
            .next()
            .unwrap_or_default()
            .trim()
            .to_string(),
        age_secs: claim_age(&text),
    })
}

fn claim_age(text: &str) -> Option<u64> {
    let mut fields = text.split(SEPARATOR);
    let _owner = fields.next()?;
    let stamp = fields.next()?.trim().parse::<u64>().ok()?;
    Some(epoch_secs().saturating_sub(stamp))
}

fn claim_token(text: &str) -> Option<String> {
    text.split(SEPARATOR)
        .nth(2)
        .map(|token| token.trim().to_string())
}

fn new_token() -> String {
    format!("{}-{}", epoch_secs(), std::process::id())
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "download_lease_tests.rs"]
mod download_lease_tests;
