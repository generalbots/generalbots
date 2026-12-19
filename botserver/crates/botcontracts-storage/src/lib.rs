//! Focused Docs state contract (#4558).
//!
//! A Docs handler needs storage, authorization and event publication — not the
//! whole `AppState` or the document engines of unrelated applications. The
//! local adapters preserve existing behavior in single-process mode; a
//! distributed adapter can store bytes in shared storage and publish durable
//! events without changing callers.

use std::sync::Arc;

use botcontracts_events::{EventEnvelope, EVENT_SCHEMA_VERSION};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub tenant_id: String,
    pub user_id: String,
    pub branch_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectVersion {
    pub document_id: String,
    pub version: u64,
    pub etag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredDocument {
    pub bytes: Vec<u8>,
    pub version: ObjectVersion,
}

pub trait Authorization: Send + Sync {
    fn authorize(
        &self,
        scope: &Scope,
        action: &str,
        document_id: &str,
    ) -> Result<(), String>;
}

pub trait DocumentStorage: Send + Sync {
    fn get(
        &self,
        scope: &Scope,
        document_id: &str,
    ) -> Result<Option<StoredDocument>, String>;

    /// Compare-and-set save. `expected_version = None` creates a document;
    /// `Some(v)` must match the current version or return a conflict error.
    fn put(
        &self,
        scope: &Scope,
        document_id: &str,
        expected_version: Option<u64>,
        bytes: Vec<u8>,
    ) -> Result<ObjectVersion, String>;
}

pub trait EventPublisher: Send + Sync {
    fn publish(&self, event: &EventEnvelope) -> Result<(), String>;
}

/// Minimal state received by Docs handlers through the contract seam.
pub struct DocsState {
    pub storage: Arc<dyn DocumentStorage>,
    pub auth: Arc<dyn Authorization>,
    pub events: Arc<dyn EventPublisher>,
}

impl DocsState {
    /// Save a document with permission check, optimistic version check and a
    /// recoverable `document.saved` event. The event references the version
    /// rather than embedding document bytes.
    pub fn save_document(
        &self,
        scope: &Scope,
        document_id: &str,
        expected_version: Option<u64>,
        bytes: Vec<u8>,
        now_ms: i64,
        correlation_id: Option<String>,
    ) -> Result<ObjectVersion, String> {
        if scope.tenant_id.trim().is_empty() || document_id.trim().is_empty() {
            return Err("tenant and document id are required".to_string());
        }
        self.auth.authorize(scope, "write", document_id)?;
        let version = self
            .storage
            .put(scope, document_id, expected_version, bytes)?;
        let event = EventEnvelope {
            event_id: format!("doc-{}-{}-{}", document_id, version.version, now_ms),
            event_type: "document.saved".to_string(),
            schema_version: EVENT_SCHEMA_VERSION,
            tenant_id: scope.tenant_id.clone(),
            stream_id: format!("document:{document_id}"),
            sequence: version.version.max(1),
            occurred_at_ms: now_ms,
            causation_id: None,
            correlation_id,
            idempotency_key: Some(format!("doc:{document_id}:v{}", version.version)),
            payload: serde_json::json!({
                "document_id": document_id,
                "version": version.version,
                "etag": version.etag,
                "branch_id": scope.branch_id,
            }),
        };
        self.events.publish(&event)?;
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Memory {
        docs: Mutex<std::collections::HashMap<String, StoredDocument>>,
        events: Mutex<Vec<EventEnvelope>>,
    }

    impl DocumentStorage for Memory {
        fn get(&self, _scope: &Scope, id: &str) -> Result<Option<StoredDocument>, String> {
            Ok(self.docs.lock().map(|g| g.get(id).cloned()).unwrap_or(None))
        }

        fn put(
            &self,
            _scope: &Scope,
            id: &str,
            expected: Option<u64>,
            bytes: Vec<u8>,
        ) -> Result<ObjectVersion, String> {
            let mut docs = self.docs.lock().map_err(|_| "poisoned".to_string())?;
            let current = docs.get(id).map(|doc| doc.version.version).unwrap_or(0);
            if let Some(expected) = expected {
                if expected != current {
                    return Err("version conflict".to_string());
                }
            }
            let version = ObjectVersion {
                document_id: id.to_string(),
                version: current + 1,
                etag: format!("v{}", current + 1),
            };
            docs.insert(
                id.to_string(),
                StoredDocument {
                    bytes,
                    version: version.clone(),
                },
            );
            Ok(version)
        }
    }

    impl Authorization for Memory {
        fn authorize(&self, scope: &Scope, action: &str, _id: &str) -> Result<(), String> {
            if scope.user_id == "denied" {
                Err(format!("denied {action}"))
            } else {
                Ok(())
            }
        }
    }

    impl EventPublisher for Memory {
        fn publish(&self, event: &EventEnvelope) -> Result<(), String> {
            self.events
                .lock()
                .map_err(|_| "poisoned".to_string())?
                .push(event.clone());
            Ok(())
        }
    }

    fn scope(user: &str) -> Scope {
        Scope {
            tenant_id: "org-1".to_string(),
            user_id: user.to_string(),
            branch_id: "branch-1".to_string(),
        }
    }

    #[test]
    fn save_enforces_permissions_versions_and_publishes_event() {
        let memory = Arc::new(Memory::default());
        let storage: Arc<dyn DocumentStorage> = memory.clone();
        let auth: Arc<dyn Authorization> = memory.clone();
        let events: Arc<dyn EventPublisher> = memory.clone();
        let state = DocsState { storage, auth, events };
        let version = state
            .save_document(&scope("alice"), "doc-1", None, b"hello".to_vec(), 10, None)
            .unwrap_or_else(|e| panic!("save failed: {e}"));
        assert_eq!(version.version, 1);
        assert!(state
            .save_document(&scope("denied"), "doc-2", None, b"x".to_vec(), 11, None)
            .is_err());
        assert!(state
            .save_document(&scope("alice"), "doc-1", Some(7), b"x".to_vec(), 12, None)
            .is_err());
        assert_eq!(memory.events.lock().map(|g| g.len()).unwrap_or(0), 1);
    }
}
