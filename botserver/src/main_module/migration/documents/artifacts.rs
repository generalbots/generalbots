//! Artifact writes and KB projection for legacy document ingestion.

use std::sync::Arc;

use botcore::shared::state::AppState;
use botdocs::ingest::{Destination, DocumentPlanItem};
use diesel::RunQueryDsl;
use serde_json::{json, Value};

use super::super::scope::TenantScope;
use super::store;

pub(super) fn item_citation(item: &DocumentPlanItem, version: u64) -> String {
    match item.qa.first() {
        Some(entry) => format!("{} · v{version}", entry.citation),
        None => format!("{} · v{version}", item.metadata.source_path),
    }
}

pub(super) async fn write_artifact(
    state: &Arc<AppState>,
    scope: &TenantScope,
    item: &DocumentPlanItem,
    version: u64,
) -> Result<(), String> {
    let base = format!("artifacts/{}/v{version}", item.document_id);
    match item.destination {
        Destination::Docs => {
            store::put_bytes(
                state,
                scope,
                &format!("{base}/document.html"),
                item.html.clone().into_bytes(),
                "text/html; charset=utf-8",
            )
            .await?;
            store::put_bytes(
                state,
                scope,
                &format!("{base}/document.md"),
                item.markdown.clone().into_bytes(),
                "text/markdown; charset=utf-8",
            )
            .await?;
            store::put_json(
                state,
                scope,
                &format!("{base}/metadata.json"),
                &artifact_payload(item, version),
            )
            .await?;
        }
        Destination::Kb => {
            store::put_json(
                state,
                scope,
                &format!("{base}/kb.json"),
                &artifact_payload(item, version),
            )
            .await?;
        }
        Destination::Research => {
            store::put_json(
                state,
                scope,
                &format!("{base}/research.json"),
                &artifact_payload(item, version),
            )
            .await?;
        }
        Destination::App => {
            let app = item.app.clone().unwrap_or_else(|| "xrm".to_string());
            let records = normalized_rows(item);
            store::put_json(
                state,
                scope,
                &format!("{base}/app-{app}.json"),
                &json!({
                    "app": &app,
                    "source_path": &item.metadata.source_path,
                    "sha256": &item.metadata.sha256,
                    "version": version,
                    "records": records,
                }),
            )
            .await?;
        }
        Destination::Vault => {
            // Never persist secret content: only the redaction audit and source identity.
            store::put_json(
                state,
                scope,
                &format!("{base}/vault-audit.json"),
                &json!({
                    "source_path": &item.metadata.source_path,
                    "sha256": &item.metadata.sha256,
                    "version": version,
                    "destination": "vault",
                    "blocked_from_shared": true,
                    "redaction": &item.redaction,
                }),
            )
            .await?;
        }
        Destination::Archive => {
            let mut payload = artifact_payload(item, version);
            if let Some(object) = payload.as_object_mut() {
                object.insert("restricted".to_string(), json!(true));
                if item.blocked_from_shared {
                    object.remove("html");
                    object.remove("text");
                    object.remove("markdown");
                }
            }
            store::put_json(state, scope, &format!("{base}/archive.json"), &payload).await?;
        }
    }
    Ok(())
}

fn artifact_payload(item: &DocumentPlanItem, version: u64) -> Value {
    json!({
        "document_id": &item.document_id,
        "source_path": &item.metadata.source_path,
        "title": &item.metadata.title,
        "author": &item.metadata.author,
        "created": &item.metadata.created,
        "modified": &item.metadata.modified,
        "format": &item.metadata.format,
        "sha256": &item.metadata.sha256,
        "bytes": item.metadata.bytes,
        "version": version,
        "kind": item.kind.key(),
        "destination": item.destination.key(),
        "app": &item.app,
        "blocked_from_shared": item.blocked_from_shared,
        "redaction": &item.redaction,
        "headings": &item.headings,
        "sheets": &item.sheets,
        "qa": &item.qa,
        "citation": item_citation(item, version),
        "html": &item.html,
        "markdown": &item.markdown,
        "text": &item.text,
    })
}

fn normalized_rows(item: &DocumentPlanItem) -> Vec<Value> {
    let mut records = Vec::new();
    for sheet in &item.sheets {
        let Some(header) = sheet.rows.first() else {
            continue;
        };
        for row in sheet.rows.iter().skip(1).take(500) {
            let mut record = serde_json::Map::new();
            for (index, cell) in row.cells.iter().enumerate() {
                let key = header
                    .cells
                    .get(index)
                    .filter(|name| !name.trim().is_empty())
                    .cloned()
                    .unwrap_or_else(|| format!("col{}", index + 1));
                record.insert(key, Value::String(cell.clone()));
            }
            record.insert("_sheet".to_string(), Value::String(sheet.name.clone()));
            record.insert("_row".to_string(), json!(row.row));
            records.push(Value::Object(record));
        }
    }
    records
}

pub(super) async fn index_kb(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
    item: &DocumentPlanItem,
    version: &str,
) -> Result<(), String> {
    if !matches!(item.destination, Destination::Docs | Destination::Kb) {
        return Ok(());
    }
    if item.blocked_from_shared {
        block_kb_document(state, scope, item).await;
        return Ok(());
    }
    let chunks = kb_chunks(item);
    record_kb_document(state, scope, import_id, item, version, &chunks)?;
    if let Some(stored) = state
        .extensions
        .get::<Arc<botdocs::state::DocState>>()
        .await
    {
        let docs_state: Arc<botdocs::state::DocState> = (*stored).clone();
        if !chunks.is_empty() {
            docs_state.project_cited_chunks(
                &item.document_id,
                &item.metadata.source_path,
                version,
                &chunks,
            );
        }
    }
    Ok(())
}

/// Confidential or blocked imports must not remain searchable after a
/// re-import: evict the live projection and remove the persisted KB citation
/// row for this document (#4542).
pub(super) async fn block_kb_document(
    state: &Arc<AppState>,
    scope: &TenantScope,
    item: &DocumentPlanItem,
) {
    if let Some(stored) = state
        .extensions
        .get::<Arc<botdocs::state::DocState>>()
        .await
    {
        let docs_state: Arc<botdocs::state::DocState> = (*stored).clone();
        docs_state.remove_ingested_document(&item.document_id, &item.metadata.source_path);
    }
    let Ok(mut conn) = state.conn.get() else {
        log::warn!("document KB row cleanup skipped: database pool unavailable");
        return;
    };
    let id = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, item.document_id.as_bytes());
    if let Err(error) = diesel::sql_query(
        "DELETE FROM kb_documents WHERE id = $1 AND bot_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .execute(&mut conn)
    {
        log::warn!(
            "document KB row cleanup failed for {}: {error}",
            item.metadata.source_path
        );
    }
}

fn kb_chunks(
    item: &DocumentPlanItem,
) -> Vec<(botcore::kb::structured::SourceRef, Vec<String>, String)> {
    use botcore::kb::structured::SourceRef;
    let heading = vec![item.metadata.title.clone()];
    let mut chunks = Vec::new();
    if !item.qa.is_empty() {
        for entry in &item.qa {
            chunks.push((
                SourceRef::cell(entry.locator.clone()),
                heading.clone(),
                format!("Q: {}\nA: {}", entry.question, entry.answer),
            ));
        }
        return chunks;
    }
    if !item.sheets.is_empty() {
        for sheet in &item.sheets {
            let body = sheet
                .rows
                .iter()
                .take(100)
                .map(|row| row.cells.join(" "))
                .collect::<Vec<_>>()
                .join("\n");
            if !body.trim().is_empty() {
                chunks.push((
                    SourceRef::cell(format!("sheet:{}", sheet.name)),
                    vec![item.metadata.title.clone(), sheet.name.clone()],
                    body,
                ));
            }
        }
        return chunks;
    }
    let source = if item.metadata.title.trim().is_empty() {
        SourceRef::page(1)
    } else {
        SourceRef::section(item.metadata.title.clone())
    };
    for piece in split_text(&item.text, 1200) {
        chunks.push((source.clone(), heading.clone(), piece));
    }
    chunks
}

fn split_text(text: &str, limit: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.len() + word.len() + 1 > limit && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn record_kb_document(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
    item: &DocumentPlanItem,
    version: &str,
    chunks: &[(botcore::kb::structured::SourceRef, Vec<String>, String)],
) -> Result<(), String> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| format!("document KB record pool unavailable: {error}"))?;
    let id = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, item.document_id.as_bytes());
    let excerpt: String = item.text.chars().take(800).collect();
    let answer = item
        .qa
        .first()
        .map(|entry| entry.answer.clone())
        .unwrap_or_else(|| excerpt.clone());
    let citation = match item.qa.first() {
        Some(entry) => format!("{} · v{version}", entry.citation),
        None => format!("{} · v{version}", item.metadata.source_path),
    };
    let stored_chunks: Vec<Value> = chunks
        .iter()
        .map(|(source, heading_path, content)| {
            json!({
                "source": source,
                "heading_path": heading_path,
                "content": content,
            })
        })
        .collect();
    let metadata = json!({
        "document_id": &item.document_id,
        "import_id": import_id,
        "title": &item.metadata.title,
        "author": &item.metadata.author,
        "source_path": &item.metadata.source_path,
        "version": version,
        "sha256": &item.metadata.sha256,
        "format": &item.metadata.format,
        "destination": item.destination.key(),
        "kind": item.kind.key(),
        "blocked_from_shared": item.blocked_from_shared,
        "citation": citation,
        "excerpt": excerpt,
        "answer": answer,
        "qa": &item.qa,
        "chunks": stored_chunks,
    });
    let upsert = |tx: &mut diesel::PgConnection| -> Result<(), diesel::result::Error> {
        diesel::sql_query(
            "INSERT INTO kb_documents \
             (id, bot_id, collection_name, file_path, file_size, file_hash, \
              first_published_at, last_modified_at, indexed_at, fail_count, metadata, created_at, updated_at) \
             VALUES ($1, $2, 'legacy-import', $3, $4, $5, NOW(), NOW(), NOW(), 0, $6, NOW(), NOW()) \
             ON CONFLICT (id) DO UPDATE SET \
              file_size = EXCLUDED.file_size, file_hash = EXCLUDED.file_hash, \
              indexed_at = NOW(), metadata = EXCLUDED.metadata, updated_at = NOW()",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Text, _>(&item.metadata.source_path)
        .bind::<diesel::sql_types::BigInt, _>(item.metadata.bytes as i64)
        .bind::<diesel::sql_types::Text, _>(&item.metadata.sha256)
        .bind::<diesel::sql_types::Jsonb, _>(&metadata)
        .execute(tx)?;
        Ok(())
    };

    #[cfg(feature = "billing")]
    {
        use botbilling::entitlements::{
            assert_org_entitlement_tx, lock_org_entitlement_tx, EntitlementError,
            EntitlementResource,
        };
        use diesel::Connection;
        #[derive(diesel::QueryableByName)]
        struct PresentRow {
            #[diesel(sql_type = diesel::sql_types::Bool)]
            present: bool,
        }
        conn.transaction::<(), EntitlementError, _>(|tx| {
            lock_org_entitlement_tx(tx, scope.org_id, EntitlementResource::KbDocuments)?;
            let present = diesel::sql_query(
                "SELECT EXISTS(SELECT 1 FROM kb_documents WHERE id = $1) AS present",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .get_result::<PresentRow>(tx)?
            .present;
            if !present {
                assert_org_entitlement_tx(
                    tx,
                    scope.org_id,
                    Some(scope.branch_id),
                    EntitlementResource::KbDocuments,
                )?;
            }
            upsert(tx)?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    }
    #[cfg(not(feature = "billing"))]
    {
        upsert(&mut conn).map_err(|error| {
            format!(
                "document KB row upsert failed for {}: {error}",
                item.metadata.source_path
            )
        })?;
    }
    Ok(())
}
