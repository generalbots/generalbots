//! #3175 — validation of Drive-relative paths before they become S3 keys.
//!
//! [`BotDriveLocation::key_for`] glued a caller-supplied path onto the bot's
//! Drive prefix with no validation, so `../other.gbdrive/x` escaped into a
//! sibling bot (reads and writes) once the HTTP client resolved the `..`
//! segments of the request URL. This module is the single validator behind
//! every key built for a bot's Drive tree:
//!
//! * [`normalize_drive_relative_path`] — accepts only plain relative
//!   segments (`a/b/c`), folds `.` away, and rejects `..`, absolute paths,
//!   backslashes, control characters and percent-encoded traversal.
//! * [`BotDriveLocation::checked_key_for`] — fallible key builder; refuses an
//!   empty path and re-checks that the produced key stays inside `key_prefix`.
//! * [`BotDriveLocation::checked_key_prefix`] — same rules for LIST/enumeration
//!   prefixes, where the empty path means "the bot's Drive root".
//! * [`BotDriveLocation::key_for`] — kept infallible for the call sites that
//!   have not migrated yet: it delegates to the validator and, when the path is
//!   refused, returns a poison key inside the prefix that addresses nothing.

use std::fmt;

use super::*;

/// Percent-encoded forms of the traversal characters (`%2e` `.`, `%2f` `/`,
/// `%5c` `\`), including the double-encoded variants and the overlong UTF-8
/// encodings used to smuggle a separator past a single decode.
const ENCODED_TRAVERSAL: [&str; 9] = [
    "%2e", "%2f", "%5c", "%252e", "%252f", "%255c", "%c0%ae", "%c0%af", "%c1%9c",
];

/// Segment produced for a refused path by the infallible [`key_for`]. It lives
/// *inside* the bot's own prefix, so a caller that ignores the refusal can
/// never read or write outside the bot's Drive directory; it simply addresses
/// an object that does not exist.
pub const REJECTED_DRIVE_KEY: &str = ".rejected-invalid-drive-path";

/// Why a Drive-relative path was refused before it became an S3 key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotDrivePathError {
    /// Nothing left after normalization (empty, whitespace or `.` only).
    Empty,
    /// `path` starts with `/` (bucket-relative or filesystem-absolute shape).
    Absolute,
    /// A `..` segment — the traversal this guard exists for.
    ParentDirectory,
    /// A backslash — a separator on Windows and in several key decoders.
    Backslash,
    /// A control character (NUL, newline, DEL, …) that would truncate or
    /// reshape the request path downstream.
    ControlCharacter,
    /// `%2e` / `%2f` / `%5c` (also double-encoded and overlong forms).
    EncodedTraversal,
    /// Belt and braces: the assembled key did not stay under `key_prefix`.
    PrefixEscape,
}

impl fmt::Display for BotDrivePathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self {
            BotDrivePathError::Empty => "the path is empty",
            BotDrivePathError::Absolute => "absolute paths are not allowed",
            BotDrivePathError::ParentDirectory => "path traversal ('..') is not allowed",
            BotDrivePathError::Backslash => "backslashes are not allowed in a Drive path",
            BotDrivePathError::ControlCharacter => "control characters are not allowed",
            BotDrivePathError::EncodedTraversal => {
                "percent-encoded traversal (%2e / %2f / %5c) is not allowed"
            }
            BotDrivePathError::PrefixEscape => "the path would leave the bot's Drive directory",
        };
        f.write_str(reason)
    }
}

impl std::error::Error for BotDrivePathError {}

/// Normalizes a Drive-relative path, refusing anything that could address an
/// object outside the bot's Drive directory.
///
/// Accepted: `media/2026/10/a.mp4`, `a/./b` (the `.` is folded away, so the
/// result is `a/b`), `gbdrive/`-free relative keys.
/// Refused: `../x`, `a/../../b`, `/abs`, `//abs`, `a\..\b`, `..%2f`, `%2e%2e/x`,
/// any control character, and a path with no real segment.
pub fn normalize_drive_relative_path(path: &str) -> Result<String, BotDrivePathError> {
    if path.trim().is_empty() {
        return Err(BotDrivePathError::Empty);
    }
    if path.starts_with('/') {
        return Err(BotDrivePathError::Absolute);
    }
    if path.contains('\\') {
        return Err(BotDrivePathError::Backslash);
    }
    if path.chars().any(char::is_control) {
        return Err(BotDrivePathError::ControlCharacter);
    }
    let lower = path.to_ascii_lowercase();
    if ENCODED_TRAVERSAL.iter().any(|form| lower.contains(*form)) {
        return Err(BotDrivePathError::EncodedTraversal);
    }

    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            // Consecutive/trailing separators carry no meaning for a key
            // prefix and cannot move the result upwards.
            "" | "." => continue,
            ".." => return Err(BotDrivePathError::ParentDirectory),
            plain => parts.push(plain),
        }
    }
    if parts.is_empty() {
        return Err(BotDrivePathError::Empty);
    }
    Ok(parts.join("/"))
}

impl BotDriveLocation {
    /// Fallible key builder: the only supported way to turn a Drive-relative
    /// path into an S3 key (#3175).
    pub fn checked_key_for(&self, path: &str) -> Result<String, BotDrivePathError> {
        let relative = normalize_drive_relative_path(path)?;
        self.join_checked(&relative)
    }

    /// Fallible prefix builder for LIST/enumeration. Leading and trailing
    /// slashes are tolerated (a prefix can only descend) and the empty path
    /// means "the bot's Drive root"; every other rule is the one enforced by
    /// [`normalize_drive_relative_path`]. A non-empty prefix ends with `/` so
    /// it cannot match a sibling whose name merely starts with the same text.
    pub fn checked_key_prefix(&self, path: &str) -> Result<String, BotDrivePathError> {
        if self.key_prefix.is_empty() {
            return Err(BotDrivePathError::PrefixEscape);
        }
        let trimmed = path.trim_matches('/');
        if trimmed.is_empty() {
            return Ok(self.key_prefix.clone());
        }
        let relative = normalize_drive_relative_path(trimmed)?;
        let mut key = self.join_checked(&relative)?;
        key.push('/');
        Ok(key)
    }

    /// Infallible key builder kept for callers outside this crate that have not
    /// migrated to [`BotDriveLocation::checked_key_for`] yet.
    ///
    /// Fail-closed: a refused path yields [`REJECTED_DRIVE_KEY`] under the
    /// bot's own prefix, never a key outside it. A leading `/` is trimmed
    /// first — that can only descend, so `/media/a.mp4` still maps to
    /// `{prefix}media/a.mp4` and existing scripts keep working.
    pub fn key_for(&self, path: &str) -> String {
        let checked = normalize_drive_relative_path(path.trim_start_matches('/'))
            .and_then(|relative| self.join_checked(&relative));
        match checked {
            Ok(key) => key,
            Err(e) => {
                log::warn!(
                    "BotDriveLocation::key_for refused a Drive path ({e}); \
                     key {} addresses nothing",
                    REJECTED_DRIVE_KEY
                );
                let mut poison = self.key_prefix.clone();
                if !poison.ends_with('/') {
                    poison.push('/');
                }
                poison.push_str(REJECTED_DRIVE_KEY);
                poison
            }
        }
    }

    /// Joins an already validated relative path onto the prefix and asserts
    /// the result is still inside it (belt and braces for #3175).
    fn join_checked(&self, relative: &str) -> Result<String, BotDrivePathError> {
        // Without a prefix there is nothing to contain the key in.
        if self.key_prefix.is_empty() {
            return Err(BotDrivePathError::PrefixEscape);
        }
        let mut key = String::with_capacity(self.key_prefix.len() + relative.len() + 1);
        key.push_str(&self.key_prefix);
        if !key.ends_with('/') {
            key.push('/');
        }
        key.push_str(relative);
        if !key.starts_with(&self.key_prefix) || key.len() <= self.key_prefix.len() {
            return Err(BotDrivePathError::PrefixEscape);
        }
        // Re-verify the suffix alone: no segment may walk up, even if a future
        // normalization step were to regress.
        let suffix = &key[self.key_prefix.len()..];
        if suffix.split('/').any(|s| s == "." || s == "..") {
            return Err(BotDrivePathError::PrefixEscape);
        }
        Ok(key)
    }
}
