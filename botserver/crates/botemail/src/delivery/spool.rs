//! The durable spool of [`super`] — one directory of message files (#3163).
//!
//! Layout below the spool root:
//!
//! ```text
//! queue/<key>.json     envelope, attempts, next attempt
//! queue/<key>.eml      the exact bytes that go on the wire
//! dead/<key>.json      the same entry, last_error set to the refusal
//! dead/<key>.eml       the refused message, kept for inspection
//! ```
//!
//! Why files and not a table: the submission path must not depend on the
//! database being healthy at the moment the relay is not, and the spool has to
//! travel with the stack for a single-host or desktop install. A cluster mounts
//! the same directory on every submission node (documented in the runbook), so
//! the queue is shared and a node that dies mid-send leaves its message behind
//! for the next one.
//!
//! Every write is `write to <key>.tmp` followed by `rename`, and the modes are
//! restrictive from the first byte (`0600` for the message, `0600` for the
//! metadata). A crash therefore leaves either the previous state or the new
//! one, never a truncated file a later parse would drop on the floor.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::OutboundEnvelope;

/// One spooled message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpoolEntry {
    /// `Message-ID`, the idempotency key.
    pub message_id: String,
    /// Envelope sender.
    pub from: String,
    /// Envelope recipients.
    pub recipients: Vec<String>,
    /// `user_email_accounts.id` of the composing mailbox (#3298); empty on an
    /// entry accepted before the drain existed.
    #[serde(default)]
    pub account_id: String,
    /// Failed attempts so far.
    pub attempts: u32,
    /// Unix second of the next attempt (0 means "now").
    pub next_attempt_epoch: i64,
    /// Refusal of the last attempt, for the dead-letter record.
    pub last_error: String,
    /// Unix second the message was accepted into the spool.
    pub created_epoch: i64,
}

impl SpoolEntry {
    /// The entry for a new message.
    #[must_use]
    pub fn new(envelope: &OutboundEnvelope, now_epoch: i64) -> Self {
        Self {
            message_id: envelope.message_id.clone(),
            from: envelope.from.clone(),
            recipients: envelope.recipients.clone(),
            account_id: envelope.account_id.clone(),
            attempts: 0,
            next_attempt_epoch: 0,
            last_error: String::new(),
            created_epoch: now_epoch,
        }
    }

    /// `true` when the policy allows another attempt at `now_epoch`.
    #[must_use]
    pub fn is_due(&self, now_epoch: i64) -> bool {
        self.next_attempt_epoch <= now_epoch
    }
}

/// A directory of spooled messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSpool {
    root: PathBuf,
}

impl MailSpool {
    /// A spool rooted at `root` (created on the first write).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The spool root, for a log line that names where the message went.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `true` when nothing is queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.depth() == 0
    }

    /// Messages waiting for delivery.
    #[must_use]
    pub fn depth(&self) -> usize {
        count_entries(&self.queue_dir())
    }

    /// Messages kept after a permanent refusal.
    #[must_use]
    pub fn dead_depth(&self) -> usize {
        count_entries(&self.dead_dir())
    }

    /// Accept a message, or return the entry already stored under its id.
    ///
    /// Idempotent by `Message-ID`: a browser resend or a retried HTTP request
    /// finds the first entry and does not duplicate the message.
    pub fn enqueue(
        &self,
        envelope: &OutboundEnvelope,
        raw: &[u8],
        now_epoch: i64,
    ) -> Result<SpoolEntry, String> {
        if let Some(existing) = self.entry(&envelope.message_id) {
            return Ok(existing);
        }
        let key = file_key(&envelope.message_id);
        let queue = self.queue_dir();
        fs::create_dir_all(&queue)
            .map_err(|error| format!("create the mail spool {}: {error}", queue.display()))?;

        let body_path = queue.join(format!("{key}.eml"));
        write_atomic(&body_path, raw, 0o600)?;

        let entry = SpoolEntry::new(envelope, now_epoch);
        let meta_path = queue.join(format!("{key}.json"));
        let body = serde_json::to_vec_pretty(&entry)
            .map_err(|error| format!("serialize the spool entry {}: {error}", entry.message_id))?;
        write_atomic(&meta_path, &body, 0o600)?;
        log::info!(
            "Mail {} accepted into the spool at {}",
            envelope.label(),
            self.root.display()
        );
        Ok(entry)
    }

    /// The stored entry of `message_id`, when it is still in the queue.
    #[must_use]
    pub fn entry(&self, message_id: &str) -> Option<SpoolEntry> {
        let path = self
            .queue_dir()
            .join(format!("{}.json", file_key(message_id)));
        read_entry(&path)
    }

    /// The bytes that go on the wire.
    pub fn raw(&self, message_id: &str) -> Result<Vec<u8>, String> {
        let path = self
            .queue_dir()
            .join(format!("{}.eml", file_key(message_id)));
        fs::read(&path)
            .map_err(|error| format!("read the spooled message {}: {error}", path.display()))
    }

    /// Record a failed attempt and the moment of the next one.
    pub fn record_attempt(
        &self,
        message_id: &str,
        attempts: u32,
        next_attempt_epoch: i64,
        last_error: &str,
    ) -> Result<(), String> {
        let mut entry = self
            .entry(message_id)
            .ok_or_else(|| format!("mail {message_id} is not in the spool"))?;
        entry.attempts = attempts;
        entry.next_attempt_epoch = next_attempt_epoch;
        entry.last_error = last_error.to_string();
        let path = self
            .queue_dir()
            .join(format!("{}.json", file_key(message_id)));
        write_entry(&path, &entry)
    }

    /// Drop the message: the relay accepted it.
    pub fn mark_delivered(&self, message_id: &str) -> Result<(), String> {
        let key = file_key(message_id);
        let queue = self.queue_dir();
        for name in [format!("{key}.json"), format!("{key}.eml")] {
            remove_if_present(&queue.join(name))?;
        }
        Ok(())
    }

    /// Keep the message, with the reason it will never be sent.
    pub fn dead_letter(
        &self,
        message_id: &str,
        reason: &str,
        now_epoch: i64,
    ) -> Result<(), String> {
        let mut entry = match self.entry(message_id) {
            Some(entry) => entry,
            None => SpoolEntry {
                message_id: message_id.to_string(),
                from: String::new(),
                recipients: Vec::new(),
                account_id: String::new(),
                attempts: 0,
                next_attempt_epoch: now_epoch,
                last_error: String::new(),
                created_epoch: now_epoch,
            },
        };
        entry.last_error = reason.to_string();
        entry.next_attempt_epoch = 0;

        let dead = self.dead_dir();
        fs::create_dir_all(&dead).map_err(|error| {
            format!(
                "create the dead-letter directory {}: {error}",
                dead.display()
            )
        })?;
        let key = file_key(message_id);
        write_entry(&dead.join(format!("{key}.json")), &entry)?;

        let queue = self.queue_dir();
        let body = queue.join(format!("{key}.eml"));
        if body.is_file() {
            fs::rename(&body, dead.join(format!("{key}.eml"))).map_err(|error| {
                format!(
                    "move {} to the dead-letter directory: {error}",
                    body.display()
                )
            })?;
        }
        remove_if_present(&queue.join(format!("{key}.json")))?;
        log::error!(
            "Mail {message_id} is dead-lettered at {}: {reason}",
            dead.display()
        );
        Ok(())
    }

    /// Every queued message whose backoff elapsed, oldest failure first.
    pub fn due(&self, now_epoch: i64) -> Result<Vec<SpoolEntry>, String> {
        let mut entries = self.entries()?;
        entries.retain(|entry| entry.is_due(now_epoch));
        Ok(entries)
    }

    /// Every queued message, in id order.
    pub fn entries(&self) -> Result<Vec<SpoolEntry>, String> {
        read_entries(&self.queue_dir())
    }

    /// Every message kept after a permanent refusal (#3298).
    ///
    /// A mirror of [`Self::entries`] over `dead/`, so a caller can name the
    /// messages that will never be sent — `dead_depth` only counts them. The
    /// entry carries the refusal in `last_error`, which is all the UI says
    /// ("not sent — see the log") and all an operator needs to triage it.
    pub fn dead_entries(&self) -> Result<Vec<SpoolEntry>, String> {
        read_entries(&self.dead_dir())
    }

    fn queue_dir(&self) -> PathBuf {
        self.root.join("queue")
    }

    fn dead_dir(&self) -> PathBuf {
        self.root.join("dead")
    }
}

/// Every `<key>.json` entry in `dir`, sorted the way a queue is served.
///
/// A directory that does not exist is an empty spool, not a failure: the spool
/// is created on the first write. Any other read error is returned, because a
/// queue that cannot be read must not answer as a queue that is empty (#3298).
fn read_entries(dir: &Path) -> Result<Vec<SpoolEntry>, String> {
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("read the mail spool {}: {error}", dir.display())),
    };
    let mut entries = Vec::new();
    for item in read {
        let item = match item {
            Ok(item) => item,
            Err(error) => {
                log::warn!("Mail spool entry skipped: {error}");
                continue;
            }
        };
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        match read_entry(&path) {
            Some(entry) => entries.push(entry),
            None => log::warn!("Mail spool entry {} is unreadable", path.display()),
        }
    }
    entries.sort_by(|left, right| {
        left.next_attempt_epoch
            .cmp(&right.next_attempt_epoch)
            .then_with(|| left.message_id.cmp(&right.message_id))
    });
    Ok(entries)
}

/// A file name for one `Message-ID`.
///
/// A `Message-ID` carries `<`, `>`, `@` and a domain, so it cannot be a file
/// name; the readable prefix keeps a spool directory browsable and the digest
/// keeps two ids that sanitize to the same prefix apart.
#[must_use]
pub fn file_key(message_id: &str) -> String {
    let readable: String = message_id
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .take(48)
        .collect();
    let prefix = if readable.is_empty() {
        "message".to_string()
    } else {
        readable
    };
    let mut hasher = Sha256::new();
    hasher.update(message_id.trim().as_bytes());
    let digest = hasher.finalize();
    let suffix = hex::encode(digest);
    format!("{prefix}-{}", &suffix[..16])
}

fn count_entries(dir: &Path) -> usize {
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(_) => return 0,
    };
    read.filter_map(Result::ok)
        .filter(|item| item.path().extension().and_then(|ext| ext.to_str()) == Some("json"))
        .count()
}

fn read_entry(path: &Path) -> Option<SpoolEntry> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_entry(path: &Path, entry: &SpoolEntry) -> Result<(), String> {
    let body = serde_json::to_vec_pretty(entry)
        .map_err(|error| format!("serialize the spool entry {}: {error}", entry.message_id))?;
    write_atomic(path, &body, 0o600)
}

/// Write through a temporary file in the same directory, then rename.
fn write_atomic(path: &Path, body: &[u8], mode: u32) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    let temp = path.with_extension("tmp");
    remove_if_present(&temp)?;
    fs::write(&temp, body).map_err(|error| format!("write {}: {error}", temp.display()))?;
    set_mode(&temp, mode)?;
    fs::rename(&temp, path)
        .map_err(|error| format!("move {} to {}: {error}", temp.display(), path.display()))?;
    set_mode(path, mode)
}

fn remove_if_present(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("remove {}: {error}", path.display())),
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|error| format!("restrict {}: {error}", path.display()))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<(), String> {
    Ok(())
}
