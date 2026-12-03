//! #3104 — the translation workspace as the chat catalog declares it.
//!
//! `crate::main_module::translation` (#3096) mounts the whole `/api/translation`
//! surface, but nothing declared it for a conversation: `api.find` had no entry
//! to propose, so "translate this document with my glossary" could only be done
//! by hand in the browser. This module is that declaration — every route with
//! the parameters it takes and the JSON it answers, so a chat turn can detect a
//! language, create a draft, translate it against its glossaries, approve the
//! result and read the budget.
//!
//! None of the routes is admin-only: each one is scoped to the caller that owns
//! the drafts, glossaries and budget, so any session may drive its own work. A
//! deployment that gates `/api/translation` in `rbac_api_permissions` still
//! hides it here and refuses it in the executor.

pub(super) mod catalog;

pub(super) use catalog::{translation_declared_routes, translation_matches};

/// Every workspace route as `api.find` and `commands.list` render it (#3104).
/// The table stays private to `catalog`; this projection is the only read.
pub(super) fn translation_catalog() -> Vec<serde_json::Value> {
    catalog::TRANSLATION_ENDPOINTS
        .iter()
        .map(catalog::render_translation_endpoint)
        .collect()
}
