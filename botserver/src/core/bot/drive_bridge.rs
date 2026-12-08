//! Drive ↔ agent workspace bridge (#1584).
//!
//! One place that resolves the bot's Drive location, finds an object by the
//! name a user typed, reads it for the VM (`data/`) and publishes artifacts
//! back under a conversation folder keyed by the conversation *title*, so the
//! copy survives deletion of the ephemeral session folder.
//!
//! Every call is scoped to the bot's own tree or the caller's `users/{email}/`
//! folder — the same buckets `/api/files/*` uses. No Drive credential ever
//! reaches the model or a generated program.

use std::sync::Arc;

use botcore::shared::state::AppState;
use uuid::Uuid;

use super::artifact_scope;

pub const MAX_FETCH_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_FETCH_FILES: usize = 3;

#[derive(Clone, Debug)]
pub struct DriveScope {
    pub bucket: String,
    /// `{bot}.gbdrive/` inside the bot's workspace.
    pub bot_prefix: String,
    /// `users/{user id}/`, when the account row is available.
    pub user_prefix: Option<String>,
    /// The verified caller — the only user whose private conversation output
    /// this scope may list, find or read (#3278).
    pub user_id: Uuid,
}

impl DriveScope {
    fn prefixes(&self) -> Vec<&str> {
        let mut prefixes = vec![self.bot_prefix.as_str()];
        if let Some(user) = self.user_prefix.as_deref() {
            prefixes.push(user);
        }
        prefixes
    }

    /// #3278 — may this caller's listing or read address `key`? The decision
    /// lives in [`artifact_scope::KeyScope`] and fails closed.
    fn admits(&self, key: &str) -> bool {
        artifact_scope::KeyScope {
            bot_prefix: &self.bot_prefix,
            user_prefix: self.user_prefix.as_deref(),
            user_id: self.user_id,
        }
        .admits(key)
    }
}

pub fn scope(state: &Arc<AppState>, bot_uuid: &Uuid, user_id: Uuid) -> Option<DriveScope> {
    let mut conn = state.conn.get().ok()?;
    let location = botbasic_core::utils::bot_drive_location_for(&mut conn, *bot_uuid);
    if location.key_prefix.is_empty() {
        return None;
    }
    drop(conn);
    Some(DriveScope {
        bucket: location.bucket,
        bot_prefix: location.key_prefix,
        user_prefix: Some(format!("users/{}/", user_id)),
        user_id,
    })
}

/// Item returned by [`list_bot_drive_objects`].
#[derive(Clone, Debug)]
pub struct DriveListItem {
    /// Full object key inside the bucket.
    pub key: String,
    /// Path relative to the bot `.gbdrive/` prefix.
    pub relative: String,
    pub size: u64,
}

/// Lists objects under the bot's `.gbdrive` scope only (never the caller's
/// personal `users/{user id}/` tree), newest first by key (best proxy without
/// per-object mtime), capped to `limit`. Objects the caller may not read
/// (#3278: another person's conversation output or personal tree) are dropped
/// before the cap. Returns `None` when Drive is unavailable or listing fails.
pub async fn list_bot_drive_objects(
    state: &Arc<AppState>,
    scope: &DriveScope,
    limit: usize,
) -> Option<Vec<DriveListItem>> {
    let drive = state.drive.clone()?;
    let mut objects = match drive
        .list_objects_with_metadata(&scope.bucket, Some(&scope.bot_prefix))
        .await
    {
        Ok(objects) => objects,
        Err(e) => {
            log::warn!("drive bridge: list {} failed: {e}", scope.bot_prefix);
            return None;
        }
    };
    // #3278 — the bot tree is not a public tree: drop everything this caller
    // cannot be attributed, before sorting and capping.
    objects.retain(|object| scope.admits(&object.key));
    // Newest first: DriveObjectInfo has no mtime; key-desc is a stable proxy
    // (paths/timestamps in names sort late) and avoids per-object HEAD calls.
    objects.sort_by(|a, b| b.key.cmp(&a.key));
    let mut out = Vec::new();
    for object in objects.into_iter().take(limit) {
        let relative = object
            .key
            .strip_prefix(&scope.bot_prefix)
            .unwrap_or(&object.key)
            .to_string();
        out.push(DriveListItem {
            key: object.key,
            relative,
            size: object.size,
        });
    }
    Some(out)
}

/// Finds the object a user meant by `reference` (a file name, a relative path
/// such as `documents/report.csv`, or a full Drive key). Objects the caller may
/// not read are never candidates (#3278).
pub async fn find_object(
    state: &Arc<AppState>,
    scope: &DriveScope,
    reference: &str,
) -> Option<(String, String)> {
    let drive = state.drive.clone()?;
    let wanted = reference.trim().trim_start_matches('/').to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    let wanted_name = wanted.rsplit('/').next().unwrap_or(&wanted);
    let mut fallback: Option<(String, String)> = None;
    for prefix in scope.prefixes() {
        let listed = drive
            .list_objects_with_metadata(&scope.bucket, Some(prefix))
            .await
            .ok()?;
        for object in listed {
            let key = object.key;
            if !scope.admits(&key) {
                continue;
            }
            let relative = key.strip_prefix(prefix).unwrap_or(&key).to_string();
            let lower = relative.to_lowercase();
            let name = lower.rsplit('/').next().unwrap_or(&lower);
            if lower == wanted {
                return Some((key, relative));
            }
            if name == wanted_name && fallback.is_none() {
                fallback = Some((key, relative));
            }
        }
    }
    fallback
}

pub async fn read_object(state: &Arc<AppState>, scope: &DriveScope, key: &str) -> Option<Vec<u8>> {
    // #3278 — direct reads must use the same ownership decision as listings
    // and lookups. Never let a caller turn a key obtained elsewhere into a
    // cross-user or cross-tenant Drive read.
    if !scope.admits(key) {
        log::info!("drive bridge: refused out-of-scope read");
        return None;
    }
    let drive = state.drive.clone()?;
    match drive.get_object(&scope.bucket, key).await {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            log::warn!("drive bridge: read {key} failed: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: Uuid = Uuid::from_u128(0x0b7c2a9e111142228333944455556666);
    const BOB: Uuid = Uuid::from_u128(0x1c8d3baf222243338444a55556666777);

    fn scope_for(user_id: Uuid) -> DriveScope {
        DriveScope {
            bucket: "tenant.gborg".to_string(),
            bot_prefix: "sales.gbai/beiner.gbdrive/".to_string(),
            user_prefix: None,
            user_id,
        }
    }

    #[test]
    fn direct_read_gate_allows_owner_and_shared_keys_only() {
        let scope = scope_for(ALICE);
        assert!(scope.admits("sales.gbai/beiner.gbdrive/inbox/policy.md"));
        assert!(scope.admits("sales.gbai/beiner.gbdrive/conversations/shared/release.md"));
        assert!(scope.admits(&format!(
            "sales.gbai/beiner.gbdrive/{}notes/private.md",
            artifact_scope::person_prefix(ALICE)
        )));
        assert!(!scope.admits(&format!(
            "sales.gbai/beiner.gbdrive/{}notes/private.md",
            artifact_scope::person_prefix(BOB)
        )));
        assert!(!scope.admits("other.gbai/beiner.gbdrive/conversations/shared/release.md"));
    }
}

pub fn content_type(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "csv" => "text/csv; charset=utf-8",
        "json" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Writes `bytes` under `{bot}.gbdrive/conversations/person/{owner}/{folder}/
/// {name}`: the owner is part of the key, so grounding can attribute the
/// artifact without guessing (#3278). Idempotent — the key is deterministic,
/// so saving twice overwrites.
pub async fn save_object(
    state: &Arc<AppState>,
    bot_uuid: &Uuid,
    owner: Uuid,
    folder: &str,
    name: &str,
    bytes: Vec<u8>,
) -> Option<String> {
    let drive = state.drive.clone()?;
    let mut conn = state.conn.get().ok()?;
    let location = botbasic_core::utils::bot_drive_location_for(&mut conn, *bot_uuid);
    drop(conn);
    let key = location.key_for(&format!(
        "{}{folder}/{name}",
        artifact_scope::person_prefix(owner)
    ));
    let bucket = location.bucket;
    match drive
        .put_object(&bucket, &key, bytes, Some(content_type(name)))
        .await
    {
        Ok(()) => Some(format!("{bucket}/{key}")),
        Err(e) => {
            log::warn!("drive bridge: save {key} failed: {e}");
            None
        }
    }
}

/// Folder-safe, human-readable conversation name used as the Drive folder.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if matches!(ch, ' ' | '-' | '_' | '.' | ':' | '(' | ')') && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 60 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "conversation".to_string()
    } else {
        out
    }
}

/// Conversation title (first user turn) or a short session fallback.
pub async fn conversation_title(state: &Arc<AppState>, session_id: Uuid) -> String {
    let first = {
        let sm = state.session_manager.clone();
        sm.get_first_user_message(session_id).ok().flatten()
    };
    let id = session_id.to_string();
    let short = &id[..8.min(id.len())];
    match first {
        Some(text) if !text.trim().is_empty() => format!("{}-{short}", readable_slug(&text)),
        _ => format!("conversation-{short}"),
    }
}

/// [`slug`] that keeps accented letters (`Relatório-de-março`), for folder
/// names the person reads in Drive.
pub fn readable_slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.trim().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
        } else if matches!(ch, ' ' | '-' | '_' | '.' | ':' | '(' | ')') && !out.ends_with('-') {
            out.push('-');
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "conversation".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod readable_slug_tests {
    use super::readable_slug;

    #[test]
    fn accents_stay_and_separators_collapse() {
        assert_eq!(
            readable_slug("  Relatório de março: versão (final) "),
            "Relatório-de-março-versão-final"
        );
        assert_eq!(readable_slug("???"), "conversation");
        assert_eq!(readable_slug(&"á".repeat(80)).chars().count(), 60);
    }
}
