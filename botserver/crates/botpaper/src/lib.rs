pub mod schema;
pub mod state;
pub mod models;
pub mod auth;
pub mod storage;
pub mod doc_meta;
pub mod history;
pub mod llm;
pub mod handlers;
pub mod history_handlers;
pub mod ai_handlers;
pub mod export;
pub mod export_files;
pub mod templates;
pub mod seed;
pub mod fixture;
pub mod utils;

pub use models::*;
pub use auth::{PaperUser, PaperUnauthorized};
pub use storage::{
    delete_document_from_drive, list_documents_from_drive, load_document_from_drive,
    save_document_to_drive, save_document_to_drive_with_history,
    search_documents_from_drive,
};
pub use history::{list_versions, load_version, write_version};
pub use llm::call_llm;
pub use handlers::{
    handle_autosave, handle_delete_document, handle_get_document, handle_list_documents,
    handle_new_document, handle_paper_import, handle_save_document, handle_search_documents,
};
pub use history_handlers::{
    handle_get_version, handle_list_versions, handle_restore_version,
};
pub use templates::{
    handle_template_blank, handle_template_letter, handle_template_meeting,
    handle_template_report, handle_template_research, handle_template_todo,
};
pub use ai_handlers::{
    handle_ai_custom, handle_ai_expand, handle_ai_improve, handle_ai_simplify,
    handle_ai_summarize, handle_ai_tone, handle_ai_translate,
};
pub use export::{
    handle_export_docx, handle_export_html, handle_export_md, handle_export_pdf,
    handle_export_txt,
};
pub use seed::{
    seed_paper_fixture, seed_paper_fixture_for_state, PaperSeedScope, PaperSeedSummary,
};
pub use fixture::{
    handle_paper_fixture, normalized_locale, PaperFixtureQuery, PaperFixtureResponse,
    PAPER_FIXTURE_VERSION,
};
pub use utils::{
    document_to_html, format_ai_response, format_document_content,
    format_document_content_with_id, format_document_list_item, format_error,
    format_relative_time, html_escape, html_to_markdown, html_to_text, looks_like_html,
    markdown_to_html, strip_document_text, strip_markdown,
};

use axum::{routing::get, routing::post, Router};
use std::sync::Arc;

use crate::state::PaperState;

pub const PAPER_NEW: &str = "/api/ui/paper/new";
pub const PAPER_LIST: &str = "/api/ui/paper/list";
pub const PAPER_SEARCH: &str = "/api/ui/paper/search";
pub const PAPER_SAVE: &str = "/api/ui/paper/save";
pub const PAPER_AUTOSAVE: &str = "/api/ui/paper/autosave";
pub const PAPER_IMPORT: &str = "/api/ui/paper/import";
pub const PAPER_FIXTURE: &str = "/api/ui/paper/fixture";
pub const PAPER_BY_ID: &str = "/api/ui/paper/:id";
pub const PAPER_DELETE: &str = "/api/ui/paper/delete/:id";
pub const PAPER_HISTORY: &str = "/api/ui/paper/history/:id";
pub const PAPER_VERSION: &str = "/api/ui/paper/version/:id/:version";
pub const PAPER_RESTORE: &str = "/api/ui/paper/restore/:id/:version";
pub const PAPER_TEMPLATE_BLANK: &str = "/api/ui/paper/template/blank";
pub const PAPER_TEMPLATE_MEETING: &str = "/api/ui/paper/template/meeting";
pub const PAPER_TEMPLATE_TODO: &str = "/api/ui/paper/template/todo";
pub const PAPER_TEMPLATE_RESEARCH: &str = "/api/ui/paper/template/research";
pub const PAPER_TEMPLATE_REPORT: &str = "/api/ui/paper/template/report";
pub const PAPER_TEMPLATE_LETTER: &str = "/api/ui/paper/template/letter";
pub const PAPER_AI_SUMMARIZE: &str = "/api/ui/paper/ai/summarize";
pub const PAPER_AI_EXPAND: &str = "/api/ui/paper/ai/expand";
pub const PAPER_AI_IMPROVE: &str = "/api/ui/paper/ai/improve";
pub const PAPER_AI_SIMPLIFY: &str = "/api/ui/paper/ai/simplify";
pub const PAPER_AI_TRANSLATE: &str = "/api/ui/paper/ai/translate";
pub const PAPER_AI_TONE: &str = "/api/ui/paper/ai/tone";
pub const PAPER_AI_CUSTOM: &str = "/api/ui/paper/ai/custom";
pub const PAPER_EXPORT_PDF: &str = "/api/ui/paper/export/pdf";
pub const PAPER_EXPORT_DOCX: &str = "/api/ui/paper/export/docx";
pub const PAPER_EXPORT_MD: &str = "/api/ui/paper/export/md";
pub const PAPER_EXPORT_HTML: &str = "/api/ui/paper/export/html";
pub const PAPER_EXPORT_TXT: &str = "/api/ui/paper/export/txt";

pub fn configure_paper_routes() -> Router<Arc<PaperState>> {
    Router::new()
        .route(PAPER_NEW, post(handle_new_document))
        .route(PAPER_LIST, get(handle_list_documents))
        .route(PAPER_SEARCH, get(handle_search_documents))
        .route(PAPER_SAVE, post(handle_save_document))
        .route(PAPER_AUTOSAVE, post(handle_autosave))
        .route(PAPER_IMPORT, post(handle_paper_import))
        .route(PAPER_FIXTURE, post(handle_paper_fixture))
        .route(PAPER_HISTORY, get(handle_list_versions))
        .route(PAPER_VERSION, get(handle_get_version))
        .route(PAPER_RESTORE, post(handle_restore_version))
        .route(PAPER_BY_ID, get(handle_get_document))
        .route(PAPER_DELETE, post(handle_delete_document))
        .route(PAPER_TEMPLATE_BLANK, post(handle_template_blank))
        .route(PAPER_TEMPLATE_MEETING, post(handle_template_meeting))
        .route(PAPER_TEMPLATE_TODO, post(handle_template_todo))
        .route(PAPER_TEMPLATE_RESEARCH, post(handle_template_research))
        .route(PAPER_TEMPLATE_REPORT, post(handle_template_report))
        .route(PAPER_TEMPLATE_LETTER, post(handle_template_letter))
        .route(PAPER_AI_SUMMARIZE, post(handle_ai_summarize))
        .route(PAPER_AI_EXPAND, post(handle_ai_expand))
        .route(PAPER_AI_IMPROVE, post(handle_ai_improve))
        .route(PAPER_AI_SIMPLIFY, post(handle_ai_simplify))
        .route(PAPER_AI_TRANSLATE, post(handle_ai_translate))
        .route(PAPER_AI_TONE, post(handle_ai_tone))
        .route(PAPER_AI_CUSTOM, post(handle_ai_custom))
        .route(PAPER_EXPORT_PDF, get(handle_export_pdf))
        .route(PAPER_EXPORT_DOCX, get(handle_export_docx))
        .route(PAPER_EXPORT_MD, get(handle_export_md))
        .route(PAPER_EXPORT_HTML, get(handle_export_html))
        .route(PAPER_EXPORT_TXT, get(handle_export_txt))
}

#[cfg(test)]
#[path = "owner_isolation_tests.rs"]
mod owner_isolation_tests;

#[cfg(test)]
#[path = "route_tests.rs"]
mod route_tests;

#[cfg(test)]
#[path = "fixture_route_tests.rs"]
mod fixture_route_tests;
