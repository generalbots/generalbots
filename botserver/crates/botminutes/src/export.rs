use axum::body::Body;
use axum::extract::{Json, Path, Query};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use chrono::{DateTime, Utc};
use diesel::RunQueryDsl;
use serde::Deserialize;
use uuid::Uuid;

use crate::db;
use crate::export_render::{csv_field, filename_slug, parse_format, render_export, ExportDoc};
use crate::storage::ensure_schema_sync;

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    #[serde(default)]
    pub format: Option<String>,
}

fn response_with_file(
    bytes: Vec<u8>,
    content_type: &'static str,
    filename: &str,
) -> Result<Response, (StatusCode, String)> {
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Invalid filename: {e}")))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, content_type)
        .header(CONTENT_DISPOSITION, disposition)
        .header("Cache-Control", "no-store")
        .body(Body::from(bytes))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Export response: {e}")))
}

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

/// `GET /api/minutes/documents/:id/export?format=txt|md|csv|docx|pdf`
pub async fn export_document(
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    let Some(format) = parse_format(query.format.as_deref()) else {
        return Err((
            StatusCode::BAD_REQUEST,
            "Unsupported export format; use txt, md, csv, docx or pdf".to_string(),
        ));
    };
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        content: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        version: i64,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        updated_at: DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT title, kind, content, status, version, updated_at \
         FROM minutes_documents WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let Some(row) = rows.into_iter().next() else {
        return Err((StatusCode::NOT_FOUND, "Document not found".to_string()));
    };
    let doc = ExportDoc {
        title: row.title,
        kind: row.kind,
        content: row.content,
        status: row.status,
        version: row.version,
        updated_at: row.updated_at.to_rfc3339(),
    };
    let bytes = render_export(format, &doc)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let filename = format!("{}.{}", filename_slug(&doc.title), format.extension());
    response_with_file(bytes, format.content_type(), &filename)
}

/// `GET /api/minutes/transcripts/export` — CSV of the branch's transcripts.
pub async fn export_transcripts(headers: HeaderMap) -> Result<Response, (StatusCode, String)> {
    let Json(value) = crate::handlers::list_transcripts(headers).await?;
    let items = value
        .get("items")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = String::from(
        "id,meeting_id,title,language,word_count,created_at,source,content\n",
    );
    for item in items {
        let field = |key: &str| item.get(key).and_then(|v| v.as_str()).unwrap_or("");
        out.push_str(&csv_field(field("id")));
        out.push(',');
        out.push_str(&csv_field(field("meeting_id")));
        out.push(',');
        out.push_str(&csv_field(field("title")));
        out.push(',');
        out.push_str(&csv_field(field("language")));
        out.push(',');
        let words = item
            .get("word_count")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        out.push_str(&words.to_string());
        out.push(',');
        out.push_str(&csv_field(field("created_at")));
        out.push(',');
        out.push_str(&csv_field(field("source")));
        out.push(',');
        out.push_str(&csv_field(field("content")));
        out.push('\n');
    }
    response_with_file(
        out.into_bytes(),
        "text/csv; charset=utf-8",
        "minutes-transcripts.csv",
    )
}
