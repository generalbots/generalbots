//! #3104 — the translation workspace routes, parameters and answer shapes.
//!
//! Mirrors the importer table in `migration_verbs`: a declarative entry per
//! mounted route, rendered into `api.find` results, so the model calls a real
//! path with the parameters the handler reads instead of guessing a schema from
//! a prompt.

use super::*;

use botcore::shared::state::AppState;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::core::bot::api_catalog::{score_tokens, tokens_of};

/// One workspace route as the catalog advertises it.
pub struct TranslationEndpoint {
    pub(super) method: &'static str,
    pub(super) path: &'static str,
    pub(super) summary: &'static str,
    pub(super) params: &'static [(&'static str, &'static str)],
    pub(super) returns: &'static str,
    pub(super) admin_only: bool,
}

/// The workspace surface: detection, the draft lifecycle, glossaries and the
/// budget. Every route is caller-scoped, so none is admin-only.
pub const TRANSLATION_ENDPOINTS: &[TranslationEndpoint] = &[
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/strategies",
        summary: "the translation strategies and target languages the workspace offers",
        params: &[],
        returns: "{strategies:[{id, name, summary, cost, speed, passes}], languages:[{id, label}]}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "POST",
        path: "/api/translation/detect",
        summary: "name the language of a text; costs nothing and needs no draft",
        params: &[("text", "the text whose language is wanted")],
        returns: "{language, label, confidence, matched}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/jobs",
        summary: "list the caller's translation drafts, most recently touched first",
        params: &[("limit", "how many drafts to return; 50 when omitted")],
        returns: "{drafts:[{id, title, source_language, target_language, strategy, status, version, segment_count, cost_micro, updated_at}]}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "POST",
        path: "/api/translation/jobs",
        summary: "create a draft from a document body or a chat turn and segment it",
        params: &[
            ("text", "the source document or chat turn to translate"),
            ("title", "a label for the draft"),
            ("target_language", "target language id from /api/translation/strategies"),
            ("source_language", "optional; detected when omitted"),
            ("strategy", "direct, paraphrase or reflective"),
            ("glossary_ids", "glossaries this draft must enforce"),
            ("overrides", "term pairs for this request only; not saved"),
            ("max_cost_micro", "a per-run cost cap stricter than the deployment default"),
        ],
        returns: "{draft:{id, title, source_language, target_language, strategy, status, segments:[{id, position, source, target, status, glossary_hits, glossary_differences:[{source, target}]}], ...}, detected:{language, label, confidence}}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id",
        summary: "read one draft with its segments and per-segment glossary hits",
        params: &[("job_id", "the draft to read")],
        returns: "{draft:{..., segments:[{id, position, source, target, status, glossary_hits, glossary_differences}]}}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "POST",
        path: "/api/translation/jobs/:job_id/translate",
        summary: "translate every pending segment with the draft's glossaries and charge the budget",
        params: &[
            ("job_id", "the draft to run"),
            ("overrides", "term pairs for this run only"),
            ("max_cost_micro", "a cost cap stricter than the deployment default"),
        ],
        returns: "{draft:{...}, cost_micro, latency_ms, glossary_applied:[...], glossary_misses:[...], translated}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "POST",
        path: "/api/translation/jobs/:job_id/approve",
        summary: "approve a draft into a numbered version that stays restorable",
        params: &[
            ("job_id", "the draft to approve"),
            ("note", "why this version was approved"),
        ],
        returns: "{version:{id, version, note, segment_count, created_at}, draft:{...}}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id/versions",
        summary: "list the approved versions of one draft",
        params: &[("job_id", "the draft whose versions are wanted")],
        returns: "{versions:[{id, version, note, segment_count, restored_from, created_at}]}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id/versions/:version",
        summary: "read one approved version with its segments",
        params: &[
            ("job_id", "the draft that owns the version"),
            ("version", "the version number to read"),
        ],
        returns: "{version:{id, version, note, segment_count, created_at, segments:[...]}}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "POST",
        path: "/api/translation/jobs/:job_id/versions/:version/restore",
        summary: "load an earlier version back into the workspace as a new version",
        params: &[
            ("job_id", "the draft to restore into"),
            ("version", "the version number to restore"),
        ],
        returns: "{version:{...}, draft:{...}}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id/stream",
        summary: "stream one translation run as server-sent events, segment by segment",
        params: &[("job_id", "the draft to run")],
        returns: "server-sent events: one event per translated segment, then a final cost event (not a JSON object)",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "PATCH",
        path: "/api/translation/segments/:segment_id",
        summary: "save a reviewer's edit of one segment; the glossary pass runs again on it",
        params: &[
            ("segment_id", "the segment being edited"),
            ("target", "the reviewer's text"),
        ],
        returns: "{segment:{id, target, status, glossary_hits, glossary_misses, glossary_differences}, draft:{...}}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/glossaries",
        summary: "list the caller's glossaries with their terms",
        params: &[],
        returns: "{glossaries:[{id, name, description, terms:[{source, target}], updated_at}]}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "POST",
        path: "/api/translation/glossaries",
        summary: "create a glossary from an uploaded term list",
        params: &[
            ("text", "the term pairs, one per line or as CSV/TSV/JSON"),
            ("format", "csv, tsv, json, lines or auto"),
            ("name", "a label for the glossary"),
            ("description", "what the glossary is for"),
        ],
        returns: "{glossary:{id, name, description, terms:[...], updated_at}, skipped}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/glossaries/:glossary_id",
        summary: "read one glossary with its terms",
        params: &[("glossary_id", "the glossary to read")],
        returns: "{glossary:{id, name, description, terms:[...], updated_at}}",
        admin_only: false,
    },
    TranslationEndpoint {
        method: "GET",
        path: "/api/translation/budget",
        summary: "the caller's translation budget: cap, today's spend and what is left",
        params: &[],
        returns: "{budget:{cap_micro, spent_micro, remaining_micro, cap_reached}}",
        admin_only: false,
    },
];

/// Renders one route as the model reads it.
pub fn render_translation_endpoint(endpoint: &TranslationEndpoint) -> Value {
    json!({
        "kind": "endpoint",
        "method": endpoint.method,
        "path": endpoint.path,
        "summary": endpoint.summary,
        "params": endpoint
            .params
            .iter()
            .map(|(name, description)| json!({"name": name, "description": description}))
            .collect::<Vec<_>>(),
        "returns": endpoint.returns,
        "admin_only": endpoint.admin_only,
    })
}

/// `(method, path, admin_only)` for every declared workspace route. The fields
/// stay private to this module; the platform guard and the executor read this
/// projection.
pub fn translation_declared_routes() -> impl Iterator<Item = (&'static str, &'static str, bool)> {
    TRANSLATION_ENDPOINTS
        .iter()
        .map(|endpoint| (endpoint.method, endpoint.path, endpoint.admin_only))
}

/// Workspace matches for an `api.find` query, RBAC-filtered like every other
/// entry: a deployment that gates `/api/translation` in `rbac_api_permissions`
/// hides the route here too.
pub fn translation_matches(
    state: &Arc<AppState>,
    user_id: Uuid,
    role: &str,
    query: &str,
) -> Vec<Value> {
    let tokens = tokens_of(query);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Value> = Vec::new();
    for endpoint in TRANSLATION_ENDPOINTS {
        if endpoint.admin_only && role != crate::security::user_role::ROLE_ADMIN {
            continue;
        }
        if crate::security::user_role::is_admin_only_endpoint(
            &state.conn,
            user_id,
            endpoint.method,
            endpoint.path,
        ) {
            continue;
        }
        let hay = format!(
            "{} {} {}",
            endpoint.method.to_lowercase(),
            endpoint.path.to_lowercase(),
            endpoint.summary.to_lowercase()
        );
        if score_tokens(&hay, &tokens) > 0 {
            out.push(render_translation_endpoint(endpoint));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every workspace route is declared with its parameters and the JSON it
    /// answers, so the model can call a real path instead of inventing one.
    #[test]
    fn the_workspace_surface_is_declared_with_params_and_shape() {
        let catalog: Vec<Value> = TRANSLATION_ENDPOINTS
            .iter()
            .map(render_translation_endpoint)
            .collect();
        assert_eq!(catalog.len(), 16, "sixteen workspace routes");
        for entry in &catalog {
            assert!(entry["method"].is_string());
            assert!(entry["path"]
                .as_str()
                .is_some_and(|path| path.starts_with("/api/translation/")));
            assert!(entry["params"].is_array());
            assert!(entry["returns"]
                .as_str()
                .is_some_and(|text| !text.is_empty()));
            assert!(entry["admin_only"].is_boolean());
        }
    }

    /// A candidate the workspace owns is never admin-only: it must work for the
    /// regular user who owns the draft.
    #[test]
    fn no_workspace_route_is_admin_only() {
        for endpoint in TRANSLATION_ENDPOINTS {
            assert!(
                !endpoint.admin_only,
                "{} {} is caller-scoped, so chat must not gate it",
                endpoint.method, endpoint.path
            );
        }
    }

    /// The route handler reads these names; a missing one would make the call
    /// fail with "empty source" or a 404 instead of doing the work.
    #[test]
    fn every_route_declares_the_parameters_its_handler_requires() {
        let required: &[(&str, &str, &[&str])] = &[
            ("POST", "/api/translation/detect", &["text"]),
            (
                "POST",
                "/api/translation/jobs",
                &["text", "target_language"],
            ),
            ("GET", "/api/translation/jobs/:job_id", &["job_id"]),
            (
                "POST",
                "/api/translation/jobs/:job_id/translate",
                &["job_id"],
            ),
            ("POST", "/api/translation/jobs/:job_id/approve", &["job_id"]),
            (
                "PATCH",
                "/api/translation/segments/:segment_id",
                &["segment_id", "target"],
            ),
            ("POST", "/api/translation/glossaries", &["text"]),
            (
                "GET",
                "/api/translation/glossaries/:glossary_id",
                &["glossary_id"],
            ),
        ];
        for (method, path, names) in required {
            let endpoint = TRANSLATION_ENDPOINTS
                .iter()
                .find(|endpoint| endpoint.method == *method && endpoint.path == *path)
                .unwrap_or_else(|| panic!("{method} {path} is not declared"));
            for name in *names {
                assert!(
                    endpoint.params.iter().any(|(param, _)| param == name),
                    "{method} {path} is missing the {name} argument"
                );
            }
        }
    }

    /// Domain words reach the routes: a user asking to translate must not need
    /// to know the path.
    #[test]
    fn domain_words_reach_the_workspace_routes() {
        assert!(
            score_tokens(
                "post /api/translation/jobs create a draft from a document body or a chat turn and segment it",
                &tokens_of("translate this document")
            ) > 0
        );
        assert!(
            score_tokens(
                "get /api/translation/budget the caller's translation budget: cap, today's spend and what is left",
                &tokens_of("how much budget is left")
            ) > 0
        );
    }
}
