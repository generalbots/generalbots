pub mod access_audit;
pub mod access_control;
pub mod approval;
pub mod block_delta;
pub mod block_delta_codec;
#[cfg(test)]
#[path = "approval_tests.rs"]
mod approval_tests;
pub mod auth;
pub mod collab_state;
pub mod collaboration;
pub mod contract;
pub mod doc_format_gate;
pub mod docx_fidelity;
mod docx_comment_cleanup;
mod storage_docx_copy;
pub mod docx_patch;
pub mod docx_render_compare;
pub mod docx_table;
pub mod export_isolation;
pub mod handlers_api;
mod html_entities;
#[cfg(test)]
#[path = "hostile_corpus_tests.rs"]
mod hostile_corpus_tests;
pub mod import_pdf;
mod import_security;
pub mod ingest;
pub mod legacy;
pub mod math_docx;
pub mod math_omml;
mod math_omml_mathml;
mod math_omml_parse;
mod math_omml_render;
mod math_omml_scan;
pub mod ooxml;
mod package_zip;
#[cfg(test)]
mod package_zip_tests;
pub mod pdf;
pub mod preview;
mod search_visibility;
pub mod review;
pub mod semantic;
pub mod shared_link;
pub mod shared_link_gates;
pub mod state;
mod state_save_binding;
pub mod storage;
pub mod scale_outbox;
mod storage_cache_scope;
pub mod storage_core;
pub mod storage_docx;
mod storage_docx_tables;
pub mod storage_docx_hf;
pub mod docx_source_types;
pub mod storage_docx_source;
pub mod storage_docx_revisions;
pub mod storage_docx_story;
pub mod storage_docx_story_map;
pub mod storage_docx_upgrade;
pub mod storage_drive;
pub mod storage_drive_listing;
pub mod storage_drive_package;
pub mod storage_save_back;
pub mod storage_save_back_error;
pub mod storage_save_version;
pub mod types;
pub mod types_core;
pub mod types_requests;
pub mod types_save_response;
pub mod ui_fragments;
pub mod utils;
pub mod utils_convert;
pub mod utils_format;
mod utils_markdown;
pub mod utils_ooxml;
pub mod utils_pdf;

mod kb_ingest;
mod kb_tokens;
mod office_bridge;
mod re_cache;

use axum::{Router, routing::get};
use botsecurity_core::upload_policy;
use state::DocState;
use std::sync::Arc;

pub use auth::{DocAuthError, DocUser};
pub use block_delta::{acknowledge_block_delta, normalize_block_delta};
pub use collaboration::{
    handle_docs_websocket, handle_get_collaborators, handle_get_mentions, handle_get_presence,
    handle_get_selections, handle_get_typing,
};
pub use handlers_api::*;
pub use review::{MergedFinding, ReviewOutcome, ReviewerRole, Severity};
pub use types::{
    AiRequest, AiResponse, CollabMessage, CommentReply, ComparisonSummary, Document,
    DocumentComment, DocumentComparison, DocumentDiff, DocumentMetadata, DocumentStyle, DocsSaveResponse, Endnote,
    Footnote, OutlineItem, SaveRequest, SaveResponse, SearchQuery, SpellcheckCorrection,
    SpellcheckResponse, TableOfContents, TocEntry, TrackChange,
};
pub use types_requests::*;

pub fn configure_docs_routes() -> Router<Arc<DocState>> {
    Router::new()
        .merge(ui_fragments::configure())
        .route(
            "/api/files/office-preview",
            get(preview::handle_office_preview),
        )
        .route("/api/docs/list", get(handle_list_documents))
        // #2253 — the read side of a share link. Read-only capability route
        // (anonymous); every write keeps requiring a `DocUser`.
        .route(
            "/api/docs/shared/:token",
            get(shared_link::handle_shared_document),
        )
        .route("/api/docs/search", get(handle_search_documents))
        // #2499 — citation-only read side of the in-memory KB projection.
        .route("/api/docs/kb/search", get(handle_kb_search))
        .route("/api/docs/load", get(handle_get_document))
        .route(
            "/api/docs/save",
            axum::routing::post(handle_docs_save).layer(upload_policy::body_limit(
                upload_policy::UploadClass::DocumentImport,
            )),
        )
        .route(
            "/api/docs/autosave",
            axum::routing::post(handle_autosave).layer(upload_policy::body_limit(
                upload_policy::UploadClass::DocumentImport,
            )),
        )
        .route(
            "/api/docs/history",
            axum::routing::post(handlers_api::history::handle_history),
        )
        .route(
            "/api/docs/delete",
            axum::routing::post(handle_delete_document),
        )
        // #4681/#4792 — read-only story handles over the stored DOCX package.
        // #4830 — pending tracked text revisions over the stored DOCX package.
        .route(
            "/api/docs/:id/revisions",
            get(handle_get_docx_revisions),
        )
        .route(
            "/api/docs/:id/revisions/track",
            axum::routing::post(handle_track_docx_revision),
        )
        .route(
            "/api/docs/:id/revisions/decide",
            axum::routing::post(handle_decide_docx_revision),
        )
        .route("/api/docs/docx/stories", get(handle_get_docx_stories))
        // #4681/#4792 — story-scoped DOCX package edit by explicit story/paraId.
        .route(
            "/api/docs/docx/story-patch",
            axum::routing::post(handle_patch_docx_story).layer(upload_policy::body_limit(
                upload_policy::UploadClass::DocumentImport,
            )),
        )
        // #3718 — the source classification uses the same write gate as a save.
        .route(
            "/api/docs/classification",
            axum::routing::post(handle_set_classification),
        )
        .route(
            "/api/docs/new",
            get(handle_new_document).post(handle_create_document),
        )
        .route("/api/docs/ai", axum::routing::post(handle_docs_ai))
        .route("/api/docs/:id", get(handle_docs_get_by_id))
        // #2451 — compact, tenant-scoped structured read for the Docs app.
        .route("/api/docs/:id/ast", get(handle_docs_ast))
        // #3209 — persisted co-editing state: structured model, review state
        // and the per-role permissions matrix, one sidecar per document.
        .route(
            "/api/docs/:id/collab",
            get(collab_state::handle_get_collab),
        )
        .route(
            "/api/docs/:id/model",
            get(collab_state::handle_get_model).put(collab_state::handle_put_model),
        )
        .route(
            "/api/docs/:id/model/replace",
            axum::routing::post(collab_state::handle_replace_block),
        )
        .route(
            "/api/docs/:id/review",
            get(collab_state::handle_get_review).post(collab_state::handle_post_review),
        )
        // #3210 — a review decided while offline is replayed here: the queued
        // intent is rebased onto the persisted status instead of replacing it.
        .route(
            "/api/docs/:id/review/replay",
            axum::routing::post(collab_state::handle_post_replay),
        )
        .route(
            "/api/docs/:id/permissions",
            get(collab_state::handle_get_permissions).put(collab_state::handle_put_permissions),
        )
        .route("/api/docs/template/blank", get(handle_template_blank))
        .route("/api/docs/template/meeting", get(handle_template_meeting))
        .route("/api/docs/template/report", get(handle_template_report))
        .route("/api/docs/template/letter", get(handle_template_letter))
        .route(
            "/api/docs/ai/summarize",
            axum::routing::post(handle_ai_summarize),
        )
        .route("/api/docs/ai/expand", axum::routing::post(handle_ai_expand))
        .route(
            "/api/docs/ai/improve",
            axum::routing::post(handle_ai_improve),
        )
        .route(
            "/api/docs/ai/spellcheck",
            axum::routing::post(handle_ai_spellcheck),
        )
        .route(
            "/api/docs/ai/review-pair",
            axum::routing::post(handle_ai_review_pair),
        )
        .route(
            "/api/docs/ai/simplify",
            axum::routing::post(handle_ai_simplify),
        )
        .route(
            "/api/docs/ai/translate",
            axum::routing::post(handle_ai_translate),
        )
        .route("/api/docs/ai/custom", axum::routing::post(handle_ai_custom))
        .route("/api/docs/export/pdf", get(handle_export_pdf))
        .route("/api/docs/export/docx", get(handle_export_docx))
        .route("/api/docs/export/odt", get(handle_export_odt))
        .route("/api/docs/export/md", get(handle_export_md))
        .route("/api/docs/export/html", get(handle_export_html))
        .route("/api/docs/export/txt", get(handle_export_txt))
        .route(
            "/api/docs/import",
            axum::routing::post(handle_import_document).layer(upload_policy::body_limit(
                upload_policy::UploadClass::DocumentImport,
            )),
        )
        .route(
            "/api/docs/open-from-drive",
            axum::routing::post(handle_open_from_drive),
        )
        .route("/api/docs/comment", axum::routing::post(handle_add_comment))
        .route(
            "/api/docs/comment/reply",
            axum::routing::post(handle_reply_comment),
        )
        .route(
            "/api/docs/comment/resolve",
            axum::routing::post(handle_resolve_comment),
        )
        .route(
            "/api/docs/comment/delete",
            axum::routing::post(handle_delete_comment),
        )
        .route("/api/docs/comments", get(handle_list_comments))
        .route(
            "/api/docs/track-changes/enable",
            axum::routing::post(handle_enable_track_changes),
        )
        .route(
            "/api/docs/track-changes/accept-reject",
            axum::routing::post(handle_accept_reject_change),
        )
        .route(
            "/api/docs/track-changes/accept-reject-all",
            axum::routing::post(handle_accept_reject_all),
        )
        .route("/api/docs/track-changes", get(handle_list_track_changes))
        .route(
            "/api/docs/toc/generate",
            axum::routing::post(handle_generate_toc),
        )
        .route(
            "/api/docs/toc/update",
            axum::routing::post(handle_update_toc),
        )
        .route(
            "/api/docs/footnote",
            axum::routing::post(handle_add_footnote),
        )
        .route(
            "/api/docs/footnote/update",
            axum::routing::post(handle_update_footnote),
        )
        .route(
            "/api/docs/footnote/delete",
            axum::routing::post(handle_delete_footnote),
        )
        .route("/api/docs/footnotes", get(handle_list_footnotes))
        .route("/api/docs/endnote", axum::routing::post(handle_add_endnote))
        .route(
            "/api/docs/endnote/update",
            axum::routing::post(handle_update_endnote),
        )
        .route(
            "/api/docs/endnote/delete",
            axum::routing::post(handle_delete_endnote),
        )
        .route("/api/docs/endnotes", get(handle_list_endnotes))
        .route("/api/docs/style", axum::routing::post(handle_create_style))
        .route(
            "/api/docs/style/update",
            axum::routing::post(handle_update_style),
        )
        .route(
            "/api/docs/style/delete",
            axum::routing::post(handle_delete_style),
        )
        .route(
            "/api/docs/style/apply",
            axum::routing::post(handle_apply_style),
        )
        .route("/api/docs/styles", get(handle_list_styles))
        .route("/api/docs/outline", axum::routing::post(handle_get_outline))
        .route(
            "/api/docs/compare",
            axum::routing::post(handle_compare_documents),
        )
        .route(
            "/api/docs/:doc_id/collaborators",
            get(handle_get_collaborators),
        )
        .route("/api/docs/:doc_id/presence", get(handle_get_presence))
        .route("/api/docs/:doc_id/typing", get(handle_get_typing))
        .route("/api/docs/:doc_id/selections", get(handle_get_selections))
        .route("/api/docs/mentions/:user_id", get(handle_get_mentions))
        .route("/ws/docs/:doc_id", get(handle_docs_websocket))
}
