//! #3102 — the document layout surface as chat reaches it.
//!
//! The four layout routes live in `botvision` (#3091) and are registered in
//! the endpoint inventory, so `api.find` returns them and `api.exec` can drive
//! them. A chat turn cannot base64 a multi-megabyte scan, so the catalog also
//! offers one executable verb — `vision.layout.parse` — that reads a document
//! already in the bot's Drive and answers with a structured summary (pages,
//! blocks, tables) instead of prose.
//!
//! Both surfaces are declared once here: method, path, parameters and the JSON
//! shape each route answers, so a model calls a real route instead of
//! inventing one. Reads are open to every caller; a deployment that wants the
//! whole `/api/vision` prefix behind the admin role adds a row to
//! `rbac_api_permissions` (`endpoint_prefix_map` already maps that prefix) and
//! the filters below honour it.

use super::*;

/// One layout route as the catalog advertises it.
struct LayoutEndpoint {
    method: &'static str,
    path: &'static str,
    summary: &'static str,
    params: &'static [(&'static str, &'static str)],
    returns: &'static str,
    admin_only: bool,
}

/// Pages listed in one answer; a longer document still parses, the summary
/// only stops enumerating.
#[cfg(feature = "vision")]
const MAX_PAGES: usize = 50;

/// Tables described in one answer.
#[cfg(feature = "vision")]
const MAX_TABLES: usize = 10;

/// Characters of flattened text carried in one answer.
#[cfg(feature = "vision")]
const MAX_EXCERPT_CHARS: usize = 2_000;

/// The layout REST surface: two ways in (synchronous parse and a queued job)
/// and two ways to read a job back.
const LAYOUT_ENDPOINTS: &[LayoutEndpoint] = &[
    LayoutEndpoint {
        method: "POST",
        path: "/api/vision/layout/parse",
        summary: "parse one document and answer with its layout immediately (text, tables, formulas, reading order, boxes)",
        params: &[
            ("file_name", "name handed to the OCR engine, for example receipt.jpg"),
            ("mime_type", "declared media type; the magic bytes still decide"),
            ("data_base64", "the file bytes, base64; up to the 50 MB knowledge-base budget"),
            ("document_id", "optional caller identifier; generated when absent"),
            ("options", "optional {ocr, language, max_pages, tables, formulas}"),
        ],
        returns: "{document_id, source, page_count, pages:[{page,width,height,rotation_deg,status,blocks:[{id,kind,text,bbox,reading_order,confidence,bbox_source,cells,latex}],error}],warnings,markdown,searchable_text}",
        admin_only: false,
    },
    LayoutEndpoint {
        method: "POST",
        path: "/api/vision/layout",
        summary: "queue a multi-page scan and answer with its job id (per-page progress, then the outputs)",
        params: &[
            ("file_name", "name handed to the OCR engine, for example contract.pdf"),
            ("mime_type", "declared media type; the magic bytes still decide"),
            ("data_base64", "the file bytes, base64; up to the 50 MB knowledge-base budget"),
            ("document_id", "optional caller identifier; generated when absent"),
            ("options", "optional {ocr, language, max_pages, tables, formulas}"),
        ],
        returns: "202 {job_id, status:\"queued\"}",
        admin_only: false,
    },
    LayoutEndpoint {
        method: "GET",
        path: "/api/vision/layout/jobs/{job_id}",
        summary: "read one layout job: status, per-page status and, once finished, the outputs",
        params: &[("job_id", "the id the submit route answered with")],
        returns: "{id, branch_id, document_id, file_name, status, page_count, pages:[{page,status,blocks,error}], error, created_at, updated_at, outputs:{markdown, searchable_text, json}}",
        admin_only: false,
    },
    LayoutEndpoint {
        method: "GET",
        path: "/api/vision/layout/jobs",
        summary: "list the caller's recent layout jobs, newest first",
        params: &[],
        returns: "{items:[{id, document_id, file_name, status, page_count, failed_pages, created_at}]}",
        admin_only: false,
    },
];

/// The chat verb that parses a document already in Drive. It is not an app
/// command, so it is described here rather than in the app registry.
const LAYOUT_PARSE_COMMAND: &str = "vision.layout.parse";

/// Renders one route as the model reads it.
fn render_endpoint(endpoint: &LayoutEndpoint) -> Value {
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

/// The layout routes, each with its parameters and returned JSON shape.
pub(super) fn layout_catalog() -> Vec<Value> {
    LAYOUT_ENDPOINTS.iter().map(render_endpoint).collect()
}

/// The chat verb that parses a Drive document, as `api.find` offers it.
pub(super) fn layout_parse_command() -> Value {
    json!({
        "kind": "command",
        "name": LAYOUT_PARSE_COMMAND,
        "summary": "parse a document already in the bot's Drive and answer with pages, blocks and tables",
        "admin_only": false,
        "params": [
            {"name": "path", "description": "Drive path of the document, for example docs/scan.pdf"},
            {"name": "max_pages", "description": "optional page budget; the default is 50"},
            {"name": "ocr", "description": "optional true/false; call the OCR engine for pages without a text layer"},
        ],
        "returns": "{file, document_id, source, page_count, blocks, tables, formulas, failed_pages, pages:[{page,status,blocks,error}], tables_detail:[{page,rows,columns}], warnings, searchable_chars, excerpt}",
    })
}

/// Layout matches for an `api.find` query, RBAC-filtered like every other
/// entry. The verb comes first: it is the only surface a chat turn can use
/// without base64-encoding the payload itself.
pub(super) fn layout_matches(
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
    let verb_hay = format!("{LAYOUT_PARSE_COMMAND} parse scan photo ocr receipt document layout");
    if score_tokens(&verb_hay, &tokens) >= 2 {
        out.push(layout_parse_command());
    }
    for endpoint in LAYOUT_ENDPOINTS {
        if endpoint.admin_only && role != crate::security::user_role::ROLE_ADMIN {
            continue;
        }
        // A deployment may gate the whole prefix; the shared resolver is the
        // same one the REST path uses, so a row in rbac_api_permissions hides
        // the route here too.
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
            out.push(render_endpoint(endpoint));
        }
    }
    out
}

/// Reads a parameter as a non-empty string.
#[cfg(feature = "vision")]
fn param_str(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Media type handed to the engine; the parser still trusts the magic bytes.
#[cfg(feature = "vision")]
fn mime_for(file_name: &str) -> String {
    let extension = std::path::Path::new(file_name)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "tif" | "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// Table geometry of one table block: how many rows and columns it carries.
#[cfg(feature = "vision")]
fn table_shape(block: &botvision::Block) -> (usize, usize) {
    let Some(cells) = block.cells.as_ref() else {
        return (0, 0);
    };
    let rows = cells
        .iter()
        .map(|cell| cell.row)
        .max()
        .map(|row| row as usize + 1)
        .unwrap_or(0);
    let columns = cells
        .iter()
        .map(|cell| cell.column)
        .max()
        .map(|column| column as usize + 1)
        .unwrap_or(0);
    (rows, columns)
}

/// Deterministic, bounded summary of a parsed layout. Counts and per-page
/// status travel with it, never a generated markdown file: the model turns
/// these numbers into the answer.
#[cfg(feature = "vision")]
fn layout_summary(file_name: &str, drive_key: &str, layout: &botvision::DocumentLayout) -> Value {
    let pages: Vec<Value> = layout
        .pages
        .iter()
        .take(MAX_PAGES)
        .map(|page| {
            json!({
                "page": page.page,
                "status": page.status,
                "blocks": page.blocks.len(),
                "error": page.error,
            })
        })
        .collect();
    let tables: Vec<Value> = layout
        .tables()
        .into_iter()
        .take(MAX_TABLES)
        .map(|(page, block)| {
            let (rows, columns) = table_shape(block);
            json!({
                "page": page.page,
                "block": block.id,
                "rows": rows,
                "columns": columns,
                "text": block.text,
            })
        })
        .collect();
    let formulas = layout
        .blocks()
        .filter(|block| block.kind == botvision::BlockKind::Formula)
        .count();
    let failed_pages = layout
        .pages
        .iter()
        .filter(|page| page.status == botvision::PageStatus::Failed)
        .count();
    let blocks = layout.blocks().count();
    let excerpt: String = layout
        .searchable_text
        .chars()
        .take(MAX_EXCERPT_CHARS)
        .collect();
    let message = format!(
        "Parsed {file_name}: {} pages, {blocks} blocks, {} tables, {failed_pages} failed pages.",
        layout.page_count,
        tables.len()
    );
    json!({
        "file": file_name,
        "path": drive_key,
        "document_id": layout.document_id,
        "source": layout.source,
        "page_count": layout.page_count,
        "blocks": blocks,
        "tables": tables.len(),
        "formulas": formulas,
        "failed_pages": failed_pages,
        "pages": pages,
        "tables_detail": tables,
        "warnings": layout.warnings,
        "searchable_chars": layout.searchable_text.chars().count(),
        "excerpt": excerpt,
        "message": message,
    })
}

/// `vision.layout.parse` — parses one document the bot already owns in Drive.
///
/// The path is resolved inside the bot's own Drive location, so a caller can
/// never name another tenant's object. Every failure is a sanitized string:
/// a corrupt or encrypted file answers per page with its reason and never
/// interrupts the session.
pub(super) async fn execute_layout_parse(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    params: &Value,
) -> Result<Value, String> {
    #[cfg(feature = "vision")]
    {
        let path =
            param_str(params, "path").ok_or_else(|| "params.path is required".to_string())?;
        let drive = state
            .drive
            .clone()
            .ok_or_else(|| "drive unavailable".to_string())?;
        let loc = catalog_drive_location(state, &bot_uuid)?;
        let bucket = loc.bucket.clone();
        let key = loc.key_for(&normalize_drive_path(&path)?);
        let data = drive
            .get_object(&bucket, &key)
            .await
            .map_err(|e| format!("drive read failed: {e}"))?;
        let file_name = key.rsplit('/').next().unwrap_or("document").to_string();
        let mut options = botvision::ParseOptions::default();
        if let Some(max_pages) = params.get("max_pages").and_then(|value| value.as_u64()) {
            options.max_pages = (max_pages as usize).clamp(1, 200);
        }
        if let Some(ocr) = params.get("ocr").and_then(|value| value.as_bool()) {
            options.ocr = ocr;
        }
        let engine: Box<dyn botvision::LayoutOcrEngine> =
            match botvision::layout::ReqwestOcrEngine::from_stack() {
                Some(engine) => Box::new(engine),
                None => Box::new(botvision::layout::MissingEngine),
            };
        let source = botvision::LayoutSource::new(data, file_name.clone(), mime_for(&file_name));
        let layout = botvision::parse_document(&source, &options, engine.as_ref(), None)
            .await
            .map_err(|error| error.message())?;
        Ok(layout_summary(&file_name, &key, &layout))
    }
    #[cfg(not(feature = "vision"))]
    {
        let _ = (state, bot_uuid, params);
        Err("layout parsing requires the vision feature".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole layout surface is declared with its parameters and the JSON
    /// it answers, so a model can call a real route.
    #[test]
    fn the_layout_surface_is_declared_with_params_and_shape() {
        let catalog = layout_catalog();
        assert_eq!(catalog.len(), 4, "four layout routes");
        for entry in &catalog {
            assert!(entry["method"].is_string());
            assert!(entry["path"]
                .as_str()
                .is_some_and(|path| path.starts_with("/api/vision/layout")));
            assert!(entry["params"].as_array().is_some_and(|p| !p.is_empty()));
            assert!(entry["returns"].is_string());
            assert_eq!(
                entry["admin_only"], false,
                "reads stay open to every caller"
            );
        }
    }

    #[test]
    fn every_route_names_a_parameter_and_what_it_returns() {
        for endpoint in LAYOUT_ENDPOINTS {
            if endpoint.method == "GET" && endpoint.path.ends_with("/jobs") {
                assert!(
                    endpoint.params.is_empty(),
                    "the listing route takes no parameter"
                );
            } else {
                assert!(
                    !endpoint.params.is_empty(),
                    "{} {} declares no parameters",
                    endpoint.method,
                    endpoint.path
                );
            }
            assert!(!endpoint.returns.is_empty());
        }
    }

    /// A scan is read from Drive, not from a base64 payload in the prompt.
    #[test]
    fn the_chat_verb_reads_a_drive_path() {
        let command = layout_parse_command();
        assert_eq!(command["name"], "vision.layout.parse");
        let names: Vec<&str> = command["params"]
            .as_array()
            .expect("params array")
            .iter()
            .filter_map(|param| param["name"].as_str())
            .collect();
        assert!(names.contains(&"path"), "the verb names the Drive path");
    }

    /// Domain words reach the verb: a user asking about a scan must not need
    /// to know the route name.
    #[test]
    fn domain_words_reach_the_layout_verb() {
        assert!(
            score_tokens(
                "vision.layout.parse parse scan photo ocr receipt document layout",
                &tokens_of("read the receipt photo")
            ) >= 2
        );
        assert!(score_tokens(
            "/api/vision/layout/parse parse one document and answer with its layout immediately",
            &tokens_of("layout parse")
        ) > 0);
    }
}
