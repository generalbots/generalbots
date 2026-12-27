use axum::routing::{get, patch, post, put};
use axum::Router;

use crate::{actions, documents, export, forms, handlers, sample, transcripts};

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/minutes/meetings", get(handlers::list_meetings))
        .route("/api/minutes/actions", get(actions::list_actions))
        .route("/api/minutes/actions/:id/done", post(actions::complete_action))
        .route("/api/minutes/transcripts", get(handlers::list_transcripts))
        .route("/api/minutes/transcripts/export", get(export::export_transcripts))
        .route("/api/minutes/signatures", get(handlers::list_signatures))
        .route("/api/minutes/attendance/:id", get(handlers::list_attendance))
        .route("/api/minutes/documents", get(handlers::list_documents))
        .route(
            "/api/minutes/documents/:id",
            put(handlers::update_document),
        )
        .route(
            "/api/minutes/documents/:id/approve",
            post(documents::approve_document),
        )
        .route(
            "/api/minutes/documents/:id/export",
            get(export::export_document),
        )
        .route(
            "/api/minutes/forms/meeting/start/:id",
            post(handlers::start_meeting),
        )
        .route(
            "/api/minutes/forms/meeting/:id",
            patch(handlers::update_meeting),
        )
        .route("/api/minutes/forms/meeting", post(forms::create_meeting))
        .route("/api/minutes/forms/action", post(forms::create_action))
        .route("/api/minutes/forms/document", post(forms::create_document))
        .route("/api/minutes/forms/transcript", post(transcripts::create_transcript))
        .route("/api/minutes/forms/sign/:id", post(forms::sign_document))
        .route(
            "/api/minutes/forms/attendance/:id",
            post(forms::record_attendance),
        )
        .route("/api/minutes/forms/sample", post(sample::seed_sample))
}
