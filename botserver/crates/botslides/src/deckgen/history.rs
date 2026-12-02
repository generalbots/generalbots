//! Deck generation history (#3095).
//!
//! Every prompt and every refinement command is appended to a per-deck history
//! object stored next to the deck itself, so "make slide 3 a chart" stays
//! visible after a reload and the deck can always be read back in order. The
//! history is a plain JSON array of typed entries; a corrupt or truncated file
//! is dropped with a log line instead of failing the request.

use crate::storage::{get_user_presentations_path, DriveOps};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Newest entries are kept; the oldest are dropped first.
pub const MAX_HISTORY_ENTRIES: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub presentation_id: String,
    /// The raw command the user sent.
    pub command: String,
    /// Typed action name, so a client never has to parse the sentence.
    pub action: String,
    /// What actually happened to the deck.
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide_index: Option<usize>,
    pub created_at: DateTime<Utc>,
}

/// `users/{owner}/presentations/{deck}.history.json`.
pub fn deck_history_path(user_id: &str, presentation_id: &str) -> String {
    format!(
        "{}/{}.history.json",
        get_user_presentations_path(user_id),
        presentation_id
    )
}

/// Reads the deck history. A missing object is an empty history, not an error.
pub async fn load_history<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation_id: &str,
) -> Vec<HistoryEntry> {
    let path = deck_history_path(user_id, presentation_id);
    let bytes = match drive.get_object("gbo", &path).await {
        Ok(bytes) => bytes,
        Err(error) => {
            log::debug!("slides history: no history at {path}: {error}");
            return Vec::new();
        }
    };
    match serde_json::from_slice::<Vec<HistoryEntry>>(&bytes) {
        Ok(entries) => entries,
        Err(error) => {
            log::warn!("slides history: {path} is not readable, starting a new history: {error}");
            Vec::new()
        }
    }
}

/// Appends one entry and keeps the newest `MAX_HISTORY_ENTRIES`.
pub async fn append_history<D: DriveOps>(
    drive: &D,
    user_id: &str,
    entry: &HistoryEntry,
) -> Result<(), String> {
    let mut entries = load_history(drive, user_id, &entry.presentation_id).await;
    entries.push(entry.clone());
    if entries.len() > MAX_HISTORY_ENTRIES {
        let drop_count = entries.len() - MAX_HISTORY_ENTRIES;
        entries.drain(0..drop_count);
    }
    let path = deck_history_path(user_id, &entry.presentation_id);
    let body = serde_json::to_vec(&entries).map_err(|e| format!("History serialization: {e}"))?;
    drive
        .put_object("gbo", &path, body, "application/json")
        .await
}

/// Builds an entry with a fresh id and the server timestamp.
pub fn history_entry(
    presentation_id: &str,
    command: &str,
    action: &str,
    summary: &str,
    slide_index: Option<usize>,
) -> HistoryEntry {
    HistoryEntry {
        id: uuid::Uuid::new_v4().to_string(),
        presentation_id: presentation_id.to_string(),
        command: command.to_string(),
        action: action.to_string(),
        summary: summary.to_string(),
        slide_index,
        created_at: Utc::now(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Clone, Default)]
    struct MemoryDrive {
        objects: std::sync::Arc<Mutex<HashMap<String, Vec<u8>>>>,
    }

    impl DriveOps for MemoryDrive {
        async fn put_object(
            &self,
            bucket: &str,
            key: &str,
            body: Vec<u8>,
            _content_type: &str,
        ) -> Result<(), String> {
            let mut objects = self.objects.lock().map_err(|e| e.to_string())?;
            objects.insert(format!("{bucket}/{key}"), body);
            Ok(())
        }

        async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
            let objects = self.objects.lock().map_err(|e| e.to_string())?;
            objects
                .get(&format!("{bucket}/{key}"))
                .cloned()
                .ok_or_else(|| "404 Not Found".to_string())
        }

        async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
            let needle = format!("{bucket}/{prefix}");
            let objects = self.objects.lock().map_err(|e| e.to_string())?;
            Ok(objects
                .keys()
                .filter(|key| key.starts_with(&needle))
                .filter_map(|key| key.strip_prefix(&needle).map(str::to_string))
                .collect())
        }

        async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
            let mut objects = self.objects.lock().map_err(|e| e.to_string())?;
            objects.remove(&format!("{bucket}/{key}"));
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_fresh_deck_has_an_empty_history() {
        let drive = MemoryDrive::default();
        assert!(load_history(&drive, "user-a", "deck-1").await.is_empty());
    }

    #[tokio::test]
    async fn entries_are_appended_in_order() {
        let drive = MemoryDrive::default();
        for command in ["generate", "make slide 3 a chart", "regenerate slide 5"] {
            let entry = history_entry("deck-1", command, "slides.slide.add", "done", None);
            append_history(&drive, "user-a", &entry)
                .await
                .expect("append");
        }
        let history = load_history(&drive, "user-a", "deck-1").await;
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].command, "generate");
        assert_eq!(history[1].command, "make slide 3 a chart");
        assert_eq!(history[2].command, "regenerate slide 5");
        assert_eq!(history[1].slide_index, None);
    }

    #[tokio::test]
    async fn the_history_stays_bounded() {
        let drive = MemoryDrive::default();
        for index in 0..(MAX_HISTORY_ENTRIES + 5) {
            let entry = history_entry(
                "deck-1",
                &format!("command {index}"),
                "slides.slide.add",
                "done",
                Some(index),
            );
            append_history(&drive, "user-a", &entry)
                .await
                .expect("append");
        }
        let history = load_history(&drive, "user-a", "deck-1").await;
        assert_eq!(history.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(
            history.last().map(|entry| entry.command.as_str()),
            Some("command 104")
        );
    }

    #[tokio::test]
    async fn a_corrupt_history_is_dropped_not_fatal() {
        let drive = MemoryDrive::default();
        drive
            .put_object(
                "gbo",
                &deck_history_path("user-a", "deck-1"),
                b"not json".to_vec(),
                "application/json",
            )
            .await
            .expect("write corrupt history");
        assert!(load_history(&drive, "user-a", "deck-1").await.is_empty());
    }
}
