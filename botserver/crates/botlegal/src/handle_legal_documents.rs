//! Document endpoints behind `/suite/legal` (#3201).
//!
//! Every handler resolves the caller's branch first and applies it to the
//! query; the pages address a document either by id (the detail page) or by
//! slug (the documented API), and both forms are accepted on the same route
//! because axum cannot mount `:id` and `:slug` side by side.

use super::*;

use axum::http::HeaderMap;
use axum::response::Html;

/// How a path segment addresses a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LookupKey {
    Id(Uuid),
    Slug(String),
}

impl LookupKey {
    /// A UUID segment is an id; anything else is a slug.
    pub(super) fn parse(raw: &str) -> Self {
        match Uuid::parse_str(raw) {
            Ok(id) => Self::Id(id),
            Err(_) => Self::Slug(raw.to_string()),
        }
    }
}

pub async fn handle_list_documents(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Query(query): Query<ListDocumentsQuery>,
) -> Result<Json<Vec<LegalDocument>>, LegalError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| LegalError::Database(e.to_string()))?;
        let branch_id = tenant_branch(&headers, &mut conn)?;

        let mut db_query = legal_documents::table
            .filter(legal_documents::branch_id.eq(branch_id))
            .into_boxed();

        if let Some(doc_type) = query.document_type {
            db_query = db_query.filter(legal_documents::document_type.eq(doc_type));
        }

        if query.active_only.unwrap_or(true) {
            db_query = db_query.filter(legal_documents::is_active.eq(true));
        }

        let db_docs: Vec<DbLegalDocument> = db_query
            .order(legal_documents::created_at.desc())
            .load(&mut conn)
            .map_err(|e| LegalError::Database(e.to_string()))?;

        let docs: Vec<LegalDocument> = documents_in_branch(db_docs, branch_id)
            .into_iter()
            .map(db_document_to_document)
            .collect();
        Ok::<_, LegalError>(docs)
    })
    .await
    .map_err(|e| LegalError::Internal(e.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_get_document(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Path(identifier): Path<String>,
) -> Result<Json<Option<LegalDocument>>, LegalError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| LegalError::Database(e.to_string()))?;
        let branch_id = tenant_branch(&headers, &mut conn)?;
        let key = LookupKey::parse(&identifier);

        let mut db_query = legal_documents::table
            .filter(legal_documents::branch_id.eq(branch_id))
            .into_boxed();

        db_query = match &key {
            LookupKey::Id(id) => db_query.filter(legal_documents::id.eq(*id)),
            LookupKey::Slug(slug) => db_query
                .filter(legal_documents::slug.eq(slug.clone()))
                .filter(legal_documents::is_active.eq(true)),
        };

        let db_doc: Option<DbLegalDocument> = db_query
            .first(&mut conn)
            .optional()
            .map_err(|e| LegalError::Database(e.to_string()))?;

        Ok::<_, LegalError>(db_doc.map(db_document_to_document))
    })
    .await
    .map_err(|e| LegalError::Internal(e.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_create_document(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Json(req): Json<CreateDocumentRequest>,
) -> Result<Json<LegalDocument>, LegalError> {
    let status = req.status.unwrap_or_else(|| "active".to_string());
    validate_status(&status)?;
    let description = req.description.unwrap_or_default();
    let effective_date = req.effective_date.as_deref().and_then(parse_instant);
    let expiry_date = req.expiry_date.as_deref().and_then(parse_instant);
    let slug = req
        .slug
        .unwrap_or_else(|| slug_from_title(&req.title));

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| LegalError::Database(e.to_string()))?;
        let branch_id = tenant_branch(&headers, &mut conn)?;
        let now = Utc::now();

        let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
        let metadata = merge_document_metadata(
            &serde_json::json!({}),
            Some(&status),
            Some(description.as_str()),
            Some(expiry_date),
        );
        let db_doc = DbLegalDocument {
            id: Uuid::new_v4(),
            org_id,
            bot_id,
            slug,
            title: req.title,
            content: req.content,
            document_type: req.document_type.to_string(),
            version: req.version.unwrap_or_else(|| "1.0.0".to_string()),
            effective_date: effective_date.unwrap_or(now),
            is_active: status == "active",
            requires_acceptance: req.requires_acceptance.unwrap_or(false),
            metadata,
            created_by: None,
            created_at: now,
            updated_at: now,
            branch_id,
        };

        diesel::insert_into(legal_documents::table)
            .values(&db_doc)
            .execute(&mut conn)
            .map_err(|e| LegalError::Database(e.to_string()))?;

        Ok::<_, LegalError>(db_document_to_document(db_doc))
    })
    .await
    .map_err(|e| LegalError::Internal(e.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_update_document(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Path(identifier): Path<String>,
    Json(req): Json<UpdateDocumentRequest>,
) -> Result<Json<LegalDocument>, LegalError> {
    if let Some(status) = req.status.as_deref() {
        validate_status(status)?;
    }
    let expiry = match req.expiry_date.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => Some(None),
        Some(raw) => Some(Some(parse_instant(raw).ok_or_else(|| {
            LegalError::Validation("expiry_date must be YYYY-MM-DD".to_string())
        })?)),
    };

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| LegalError::Database(e.to_string()))?;
        let branch_id = tenant_branch(&headers, &mut conn)?;
        let now = Utc::now();
        let key = LookupKey::parse(&identifier);

        let mut db_query = legal_documents::table
            .filter(legal_documents::branch_id.eq(branch_id))
            .into_boxed();
        db_query = match &key {
            LookupKey::Id(id) => db_query.filter(legal_documents::id.eq(*id)),
            LookupKey::Slug(slug) => db_query.filter(legal_documents::slug.eq(slug.clone())),
        };

        let mut db_doc: DbLegalDocument = db_query
            .first(&mut conn)
            .map_err(|_| LegalError::NotFound("Document not found".to_string()))?;
        if !document_in_scope(&db_doc, branch_id) {
            return Err(LegalError::NotFound("Document not found".to_string()));
        }

        if let Some(title) = req.title {
            db_doc.title = title;
        }
        if let Some(content) = req.content {
            if content != db_doc.content {
                let version_record = DbDocumentVersion {
                    id: Uuid::new_v4(),
                    document_id: db_doc.id,
                    version: db_doc.version.clone(),
                    content: db_doc.content.clone(),
                    change_summary: None,
                    created_by: None,
                    created_at: now,
                };

                diesel::insert_into(legal_document_versions::table)
                    .values(&version_record)
                    .execute(&mut conn)
                    .map_err(|e| LegalError::Database(e.to_string()))?;
            }
            db_doc.content = content;
        }
        if let Some(is_active) = req.is_active {
            db_doc.is_active = is_active;
        }
        if let Some(requires_acceptance) = req.requires_acceptance {
            db_doc.requires_acceptance = requires_acceptance;
        }
        if req.status.is_some() || req.description.is_some() || expiry.is_some() {
            db_doc.metadata = merge_document_metadata(
                &db_doc.metadata,
                req.status.as_deref(),
                req.description.as_deref(),
                expiry,
            );
        }
        // An explicit `is_active` wins; otherwise the stored status decides.
        if req.is_active.is_none() {
            if let Some(status) = db_doc.metadata.get("status").and_then(|v| v.as_str()) {
                db_doc.is_active = status == "active";
            }
        }
        db_doc.updated_at = now;

        diesel::update(legal_documents::table.find(db_doc.id))
            .set(&db_doc)
            .execute(&mut conn)
            .map_err(|e| LegalError::Database(e.to_string()))?;

        Ok::<_, LegalError>(db_document_to_document(db_doc))
    })
    .await
    .map_err(|e| LegalError::Internal(e.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_delete_document(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Path(identifier): Path<String>,
) -> Result<Json<serde_json::Value>, LegalError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| LegalError::Database(e.to_string()))?;
        let branch_id = tenant_branch(&headers, &mut conn)?;
        let key = LookupKey::parse(&identifier);
        let scoped = legal_documents::table.filter(legal_documents::branch_id.eq(branch_id));

        let deleted = match &key {
            LookupKey::Id(id) => {
                diesel::delete(scoped.filter(legal_documents::id.eq(*id))).execute(&mut conn)
            }
            LookupKey::Slug(slug) => {
                diesel::delete(scoped.filter(legal_documents::slug.eq(slug.clone())))
                    .execute(&mut conn)
            }
        }
        .map_err(|e| LegalError::Database(e.to_string()))?;

        if deleted == 0 {
            return Err(LegalError::NotFound("Document not found".to_string()));
        }
        Ok::<_, LegalError>(serde_json::json!({ "success": true, "deleted": deleted }))
    })
    .await
    .map_err(|e| LegalError::Internal(e.to_string()))??;

    Ok(Json(result))
}

/// `GET /api/legal/documents/:slug/versions` — the version history the detail
/// page shows. Versions are reached through the branch-scoped document.
pub async fn handle_list_document_versions(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Path(identifier): Path<String>,
) -> Result<Json<Vec<serde_json::Value>>, LegalError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| LegalError::Database(e.to_string()))?;
        let branch_id = tenant_branch(&headers, &mut conn)?;
        let key = LookupKey::parse(&identifier);

        let mut db_query = legal_documents::table
            .filter(legal_documents::branch_id.eq(branch_id))
            .into_boxed();
        db_query = match &key {
            LookupKey::Id(id) => db_query.filter(legal_documents::id.eq(*id)),
            LookupKey::Slug(slug) => db_query.filter(legal_documents::slug.eq(slug.clone())),
        };
        let document_id: Uuid = db_query
            .first::<DbLegalDocument>(&mut conn)
            .map(|document| document.id)
            .map_err(|_| LegalError::NotFound("Document not found".to_string()))?;

        let versions: Vec<DbDocumentVersion> = legal_document_versions::table
            .filter(legal_document_versions::document_id.eq(document_id))
            .order(legal_document_versions::created_at.desc())
            .load(&mut conn)
            .map_err(|e| LegalError::Database(e.to_string()))?;

        Ok::<_, LegalError>(
            versions
                .into_iter()
                .map(|version| {
                    serde_json::json!({
                        "id": version.id,
                        "version": version.version,
                        "created_at": version.created_at,
                        "change_summary": version.change_summary,
                    })
                })
                .collect(),
        )
    })
    .await
    .map_err(|e| LegalError::Internal(e.to_string()))??;

    Ok(Json(result))
}

/// `GET /api/legal/documents/:slug/pdf` — a print-ready rendering of the
/// document. The workspace has no PDF writer, so the answer is the HTML the
/// browser saves as PDF through its own print dialog.
pub async fn handle_document_pdf(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Path(identifier): Path<String>,
) -> Result<Html<String>, LegalError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| LegalError::Database(e.to_string()))?;
        let branch_id = tenant_branch(&headers, &mut conn)?;
        let key = LookupKey::parse(&identifier);

        let mut db_query = legal_documents::table
            .filter(legal_documents::branch_id.eq(branch_id))
            .into_boxed();
        db_query = match &key {
            LookupKey::Id(id) => db_query.filter(legal_documents::id.eq(*id)),
            LookupKey::Slug(slug) => db_query.filter(legal_documents::slug.eq(slug.clone())),
        };
        let db_doc: DbLegalDocument = db_query
            .first(&mut conn)
            .map_err(|_| LegalError::NotFound("Document not found".to_string()))?;

        Ok::<_, LegalError>(render_print_view(&db_document_to_document(db_doc)))
    })
    .await
    .map_err(|e| LegalError::Internal(e.to_string()))??;

    Ok(Html(result))
}

/// The print view: header, body and an automatic print dialog. Everything the
/// tenant wrote is passed through untouched (it is trusted HTML, exactly as the
/// detail page renders it); only the title is escaped.
pub(super) fn render_print_view(document: &LegalDocument) -> String {
    let title = escape_html(&document.title);
    let version = escape_html(&document.version);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>{title}</title>
<style>
body {{ font-family: Georgia, 'Times New Roman', serif; max-width: 760px; margin: 0 auto; padding: 48px 32px; color: #111; line-height: 1.7; }}
h1 {{ font-size: 26px; margin-bottom: 4px; }}
.meta {{ color: #555; font-size: 13px; margin-bottom: 32px; }}
.toolbar {{ margin-bottom: 24px; }}
button {{ padding: 8px 16px; font-size: 14px; cursor: pointer; }}
@media print {{ .toolbar {{ display: none; }} body {{ padding: 0; }} }}
</style>
</head>
<body>
<div class="toolbar"><button onclick="window.print()">Save as PDF</button></div>
<h1>{title}</h1>
<div class="meta">Version {version}</div>
{document_body}
<script>window.print();</script>
</body>
</html>"#,
        document_body = document.content,
    )
}

/// Minimal text escaping for the values interpolated into the print view.
pub(super) fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
