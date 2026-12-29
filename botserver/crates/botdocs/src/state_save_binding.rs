//! #4833 — remember documents that have no Drive source binding.
//!
//! A plain Docs document created inside the app never gets a `.source.json`
//! binding. Reading that absent sidecar from Drive on every block-patch save is
//! a pure overhead; once a save observed no binding for an id (while the caller
//! did not request a source), later saves skip the read until a binding is
//! recorded or deleted.

use crate::state::DocState;

fn binding_key(user_id: &str, doc_id: &str) -> String {
    format!("{user_id}::{doc_id}")
}

impl DocState {
    pub(crate) async fn save_binding_absent(&self, user_id: &str, doc_id: &str) -> bool {
        self.save_binding_absent
            .lock()
            .await
            .contains(&binding_key(user_id, doc_id))
    }

    pub(crate) async fn mark_save_binding_absent(&self, user_id: &str, doc_id: &str) {
        let mut absent = self.save_binding_absent.lock().await;
        if absent.len() >= 4096 {
            absent.clear();
        }
        absent.insert(binding_key(user_id, doc_id));
    }

    pub(crate) async fn forget_save_binding_absent(&self, user_id: &str, doc_id: &str) {
        self.save_binding_absent
            .lock()
            .await
            .remove(&binding_key(user_id, doc_id));
    }
}
