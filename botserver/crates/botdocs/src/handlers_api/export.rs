use crate::auth::DocUser;
use crate::export_isolation::{html_export_headers, render_html_export, text_export_headers};
use crate::handlers_api::admission::admit;
use crate::state::DocState;
use crate::storage::load_document_from_drive;
use crate::storage_core::strip_html;
use crate::storage_docx_source::{DocxFidelity, DocxRegenerate, DocxSourceError};
use crate::types::ExportQuery;
use crate::utils_ooxml::html_to_odt_zip;
use axum::{
    extract::{ConnectInfo, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use botcore::WorkClass;
use botsecurity_core::artifact_classification::ArtifactKind;

#[path = "export_artifact.rs"]
mod export_artifact;
#[path = "export_active_content.rs"]
mod export_active_content;
use export_artifact::{
    export_classification, insert_headers as insert_classification_headers,
    resolve_package_classification,
};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

// Pure DOCX rendering, below the handler limit (#2452 follow-up).
#[path = "export_docx.rs"]
mod export_docx;
pub(crate) use export_docx::html_to_docx_full;

// #3264 — fidelity headers ("a rebuild is never `preserved`").
#[path = "export_fidelity.rs"]
mod export_fidelity;

// #2452 — the role gate lives beside the handlers but in its own file so the
// handler module stays below the 450-line limit. It reuses the `decide()` ACL
// and the `resource_permissions` role source of the AST read.
#[path = "export_acl.rs"]
pub(crate) mod export_acl;
use export_acl::{acl_denied, denial_code, export_decision};

/// #2459 — emit export duration under a sanitized format token.
async fn record_export(state: &DocState, format: &str, started: Instant) {
    let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
    botcore::shared::analytics::track_office_export(&state.metrics_collector, format, duration_ms)
        .await;
}

pub async fn handle_export_pdf(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<ExportQuery>,
    // #2452 — botserver inserts ConnectInfo on both its listeners.
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let started = Instant::now();
    let doc = load_export_document(&state, &user, &query).await?;
    // #2530 — hold the export gate across the renderer; RAII releases it.
    let tenant = user.id().to_string();
    let permit = admit(
        WorkClass::OfficeExport,
        doc.content.len() as u64,
        Some(&tenant),
    )
    .await?;
    log::debug!("docs pdf export admitted: {}", permit.class().as_str());
    // #3196 — the export consumes the same deterministic pagination pipeline
    // the tests drive; `?strict=1` refuses embedded objects it cannot flatten.
    let options = crate::pdf::PdfOptions {
        metadata: crate::pdf::PdfMetadata {
            title: doc.title.clone(),
            language: String::new(),
        },
        strict: query.strict.unwrap_or(false),
    };
    let rendered = crate::pdf::render_pdf_with_pagination_preview(&doc.content, &options)
        .map_err(pdf_export_error)?;
    if let Some(warning) = rendered.pagination_warning() { log::warn!("docs pdf: {warning}"); }
    let pdf_bytes = rendered.pdf;
    record_export(&state, "pdf", started).await;
    let client_ip = addr.ip().to_string();
    crate::access_audit::record_export_access_with_ip(
        &state,
        &user,
        &doc.id,
        "pdf",
        Some(client_ip.as_str()),
    );

    let mut headers = crate::export_isolation::download_headers(
        "application/pdf",
        &crate::export_isolation::export_filename(&doc.title, "pdf"),
        None,
    );
    if let Ok(value) = axum::http::HeaderValue::from_str(&pdf_bytes.len().to_string()) {
        headers.insert(axum::http::header::CONTENT_LENGTH, value);
    }
    // #3718 — classifier metadata travels in headers for the durable PDF.
    let (_, metadata) = export_classification(&doc, ArtifactKind::Pdf)?;
    insert_classification_headers(&mut headers, &metadata);

    Ok((headers, pdf_bytes))
}

/// Maps a typed PDF failure to its HTTP status (#3196).
///
/// A missing document is already reported as 404 by the loader; a block the
/// strict export refuses is `415 Unsupported Media Type`, with the offending
/// tag in the body so the client can explain the failure.
fn pdf_export_error(error: crate::pdf::PdfError) -> (StatusCode, Json<serde_json::Value>) {
    let status = match error {
        crate::pdf::PdfError::UnsupportedBlock { .. } => StatusCode::UNSUPPORTED_MEDIA_TYPE,
    };
    log::warn!("docs pdf export refused: {}", error.message());
    (
        status,
        Json(serde_json::json!({
            "error": error.message(),
            "code": "unsupported_block",
            "tag": error.tag(),
        })),
    )
}

pub async fn handle_export_docx(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<ExportQuery>,
    // #2452 — botserver inserts ConnectInfo on both its listeners.
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let started = Instant::now();
    let doc = load_export_document(&state, &user, &query).await?;
    // #2530 — hold the export gate across the package rebuild; RAII releases it.
    let tenant = user.id().to_string();
    let permit = admit(
        WorkClass::OfficeExport,
        doc.content.len() as u64,
        Some(&tenant),
    )
    .await?;
    log::debug!("docs docx export admitted: {}", permit.class().as_str());
    // #2042 — export honours the preserved package, like save does. Rebuilding
    // from HTML drops styles, headers/footers, tables and images.
    let user_id = user.id().to_string();
    // #3264 — the export only reads, so it asks the source layer for a refused
    // patch (never a rebuild). A package that cannot be patched is delivered
    // from the text model but labelled `degraded` with the typed reason; it is
    // never labelled `preserved`.
    let (docx_bytes, fidelity, patch, reason) = match crate::storage::docx_bytes_with_fidelity(
        &state,
        &user_id,
        &doc.id,
        &doc.title,
        &doc.content,
        DocxRegenerate::Refuse,
    )
    .await
    {
        Ok(saved) => (saved.bytes, saved.fidelity, saved.patch, None),
        Err(error @ DocxSourceError::Refused(_)) => {
            log::warn!(
                "docs export: stored package was not patched ({}); exporting a rebuild",
                error
            );
            let rebuilt = html_to_docx_full(&doc.title, &doc.content).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::export", None)})),
                )
            })?;
            (rebuilt, DocxFidelity::Degraded, error.report(), Some(error.code().to_string()))
        }
        Err(error) => {
            log::warn!("docs export: could not build a package: {error}");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&error, "botdocs::export", None)})),
            ));
        }
    };

    // #3718 — stamp the label into the package so it survives outside the app.
    let (classification, metadata) = export_classification(&doc, ArtifactKind::Export)?;
    let docx_bytes = botsecurity_core::artifact_classification::stamp_ooxml_classification(
        &docx_bytes,
        &classification,
    )
    .map_err(|error| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": error.to_string(),
                "code": error.code(),
            })),
        )
    })?;
    // #3263/#3264 — the label, the paragraph counts and any typed refusal
    // reason all come from the same pure builder the tests drive.
    let mut headers = export_fidelity::docx_headers(fidelity, &patch, reason.as_deref());
    insert_classification_headers(&mut headers, &metadata);
    record_export(&state, "docx", started).await;
    let client_ip = addr.ip().to_string();
    crate::access_audit::record_export_access_with_ip(
        &state,
        &user,
        &doc.id,
        "docx",
        Some(client_ip.as_str()),
    );
    Ok((headers, docx_bytes))
}

pub async fn handle_export_odt(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<ExportQuery>,
    // #2452 — botserver inserts ConnectInfo on both its listeners.
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let started = Instant::now();
    let doc = load_export_document(&state, &user, &query).await?;
    // #2530 — hold the export gate across the ODT builder; RAII releases it.
    let tenant = user.id().to_string();
    let permit = admit(
        WorkClass::OfficeExport,
        doc.content.len() as u64,
        Some(&tenant),
    )
    .await?;
    log::debug!("docs odt export admitted: {}", permit.class().as_str());
    let odt_bytes = html_to_odt_zip(&doc.title, &doc.content)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::export", None)}))))?;

    record_export(&state, "odt", started).await;
    let client_ip = addr.ip().to_string();
    crate::access_audit::record_export_access_with_ip(
        &state,
        &user,
        &doc.id,
        "odt",
        Some(client_ip.as_str()),
    );
    Ok((
        [(
            axum::http::header::CONTENT_TYPE,
            "application/vnd.oasis.opendocument.text",
        )],
        odt_bytes,
    ))
}

async fn load_export_document(
    state: &Arc<DocState>,
    user: &DocUser,
    query: &ExportQuery,
) -> Result<crate::types::Document, (StatusCode, Json<serde_json::Value>)> {
    // #2452 — authorize BEFORE reading or rendering any bytes. Previously the
    // only "denial" was the namespace lookup below, which returned a generic
    // 404 for a foreign caller and never consulted the object role. The gate
    // resolves the verified caller's effective role from the shared
    // `resource_permissions` store and runs the existing `decide()` policy with
    // `Action::Export`; resolution failures fail closed.
    let decision = export_decision(state, user, &query.id);
    if !decision.is_allowed() {
        log::warn!(
            "docs export: ACL denied ({})",
            denial_code(decision.reason())
        );
        return Err(acl_denied(decision.reason()));
    }

    let user_id = user.id();

    match load_document_from_drive(state, user_id, &query.id).await {
        // #2624 — every mounted export format flows through this loader;
        // redact here so a stored secret never leaves in pdf/docx/html/odt.
        Ok(Some(mut d)) => {
            let dlp_user = uuid::Uuid::parse_str(user_id).ok();
            d.content = botsecurity_core::dlp::redact_text(
                &d.content,
                botsecurity_core::dlp::ScanDirection::Outbound,
                dlp_user,
            )
            .await;
            // #3718 — a legacy sidecar may predate classification; its sibling
            // DOCX package is the next best source, never an implicit default.
            resolve_package_classification(state, &mut d).await;
            // An export is a durable artifact; refuse before rendering when
            // neither source carries a usable classification.
            export_classification(&d, ArtifactKind::Export)?;
            Ok(d)
        }
        // #3018 — the ACL above already resolved the caller's role on the
        // shared document, so a granted editor/viewer reads the body from the
        // owner's namespace exactly like the load and save paths do; without
        // this fallback the export answered a generic 404 for the collaborator
        // even though the gate had just allowed it.
        Ok(None) => {
            if let Some(owner_id) = export_acl::shared_owner_namespace(state, user, &query.id).await {
                if let Ok(Some(mut d)) = load_document_from_drive(state, &owner_id, &query.id).await {
                    let dlp_user = uuid::Uuid::parse_str(user_id).ok();
                    d.content = botsecurity_core::dlp::redact_text(
                        &d.content,
                        botsecurity_core::dlp::ScanDirection::Outbound,
                        dlp_user,
                    )
                    .await;
                    resolve_package_classification(state, &mut d).await;
                    export_classification(&d, ArtifactKind::Export)?;
                    return Ok(d);
                }
            }
            Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Document not found" })),
            ))
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::export", None)}),
            ),
        )),
    }
}

pub async fn handle_export_md(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<ExportQuery>,
    // #2452 — botserver inserts ConnectInfo on both its listeners.
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let started = Instant::now();
    let doc = load_export_document(&state, &user, &query).await?;
    // #2530 — same gate for every export format, not just the heavy ones.
    let tenant = user.id().to_string();
    let permit = admit(
        WorkClass::OfficeExport,
        doc.content.len() as u64,
        Some(&tenant),
    )
    .await?;
    log::debug!("docs md export admitted: {}", permit.class().as_str());
    // #3722 — Markdown is an export surface: strip scripts, remote images and
    // embedded objects before external links become plain Markdown links.
    let markdown = export_active_content::sanitize_markdown(&doc.content);

    // A download, not a page: `attachment` keeps the browser from rendering it
    // on the suite origin (#2124 follow-up).
    record_export(&state, "md", started).await;
    let client_ip = addr.ip().to_string();
    crate::access_audit::record_export_access_with_ip(
        &state,
        &user,
        &doc.id,
        "md",
        Some(client_ip.as_str()),
    );
    Ok((
        text_export_headers(&doc.title, "md", "text/markdown; charset=utf-8"),
        markdown,
    ))
}

/// Serves the standalone HTML document as a download.
///
/// The title is escaped and the response carries the sandbox policy, so the
/// document can never run as the suite user even if a proxy drops
/// `Content-Disposition` (#2124 follow-up). See [`crate::export_isolation`].
pub async fn handle_export_html(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<ExportQuery>,
    // #2452 — botserver inserts ConnectInfo on both its listeners.
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let started = Instant::now();
    let doc = load_export_document(&state, &user, &query).await?;
    let tenant = user.id().to_string();
    let permit = admit(
        WorkClass::OfficeExport,
        doc.content.len() as u64,
        Some(&tenant),
    )
    .await?;
    log::debug!("docs html export admitted: {}", permit.class().as_str());
    record_export(&state, "html", started).await;
    let client_ip = addr.ip().to_string();
    crate::access_audit::record_export_access_with_ip(
        &state,
        &user,
        &doc.id,
        "html",
        Some(client_ip.as_str()),
    );

    // #3722 — the HTML export is a conversion surface, not a trusted page.
    // The CSP/attachment headers stay the outer layer; this removes active
    // content and leaves a bounded receipt in the file itself.
    let content = export_active_content::sanitize_html(&doc.content);
    Ok((
        html_export_headers(&doc.title),
        render_html_export(&doc.title, &content),
    ))
}

pub async fn handle_export_txt(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<ExportQuery>,
    // #2452 — botserver inserts ConnectInfo on both its listeners.
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let started = Instant::now();
    let doc = load_export_document(&state, &user, &query).await?;
    let tenant = user.id().to_string();
    let permit = admit(
        WorkClass::OfficeExport,
        doc.content.len() as u64,
        Some(&tenant),
    )
    .await?;
    log::debug!("docs txt export admitted: {}", permit.class().as_str());
    let plain_text = strip_html(&doc.content);
    record_export(&state, "txt", started).await;
    let client_ip = addr.ip().to_string();
    crate::access_audit::record_export_access_with_ip(
        &state,
        &user,
        &doc.id,
        "txt",
        Some(client_ip.as_str()),
    );

    Ok((
        text_export_headers(&doc.title, "txt", "text/plain; charset=utf-8"),
        plain_text,
    ))
}
