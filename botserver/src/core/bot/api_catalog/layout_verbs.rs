//! #3102 — the document layout surface as chat reaches it.
//!
//! The four layout routes live in `botvision` (#3091) and are registered in
//! the endpoint inventory, so `api.find` returns them and `api.exec` can drive
//! them. A chat turn cannot base64 a multi-megabyte scan, so the catalog also
//! offers two executable verbs that read a document already in the bot's
//! Drive:
//!
//! * `vision.layout.parse` answers with the structured summary (pages,
//!   sections, tables, per-page status) — never generated prose;
//! * `vision.layout.locate` answers **where** a phrase lives: its section,
//!   table, page or the whole document, through the typed fallback ladder.
//!
//! The routes are declared once here: method, path, parameters and the JSON
//! shape each answers, so a model calls a real route instead of inventing one.
//! Reads are open to every caller; a deployment that wants the whole
//! `/api/vision` prefix behind the admin role adds a row to
//! `rbac_api_permissions` (`endpoint_prefix_map` already maps that prefix) and
//! the filters below honour it.

use super::command_auth::TenantRole;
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

/// The chat verb that answers "which section/table says this".
const LAYOUT_LOCATE_COMMAND: &str = "vision.layout.locate";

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
#[cfg(test)]
pub(super) fn layout_catalog() -> Vec<Value> {
    LAYOUT_ENDPOINTS.iter().map(render_endpoint).collect()
}

/// The chat verb that parses a Drive document, as `api.find` offers it.
pub(super) fn layout_parse_command() -> Value {
    json!({
        "kind": "command",
        "name": LAYOUT_PARSE_COMMAND,
        "summary": "parse a document already in the bot's Drive and answer with pages, sections and tables",
        "admin_only": false,
        "params": [
            {"name": "path", "description": "Drive path of the document, for example docs/scan.pdf"},
            {"name": "max_pages", "description": "optional page budget; the default is 50"},
            {"name": "ocr", "description": "optional true/false; call the OCR engine for pages without a text layer"},
        ],
        "returns": "{file, document_id, source, page_count, blocks, sections, tables, formulas, failed_pages, pages:[{page,status,blocks,error}], sections_detail:[{heading,page,block,path}], tables_detail:[{page,rows,columns,header}], warnings, searchable_chars, excerpt, message}",
    })
}

/// The chat verb that locates a phrase inside a Drive document, as `api.find`
/// offers it. A turn cannot read the layout itself, so this is how the model
/// asks "which section/table answers this".
pub(super) fn layout_locate_command() -> Value {
    json!({
        "kind": "command",
        "name": LAYOUT_LOCATE_COMMAND,
        "summary": "say where a phrase lives inside a Drive document: its section, table, page or the whole document",
        "admin_only": false,
        "params": [
            {"name": "path", "description": "Drive path of the document, for example docs/scan.pdf"},
            {"name": "query", "description": "the phrase to locate, for example 'total belanja'"},
            {"name": "ocr", "description": "optional true/false; read pages without a text layer"},
        ],
        "returns": "{found, branch: section|table|page|document|none|unavailable, locator:{kind,page,heading,heading_path,block_id,rows,columns,header,section,excerpt,page_count}, outline:{sections:[{heading,page,block}], tables:[{page,block,rows,columns,header}]}, reason, detail, message}",
    })
}

/// Layout matches for an `api.find` query, RBAC-filtered like every other
/// entry. The verbs come first: they are the only surface a chat turn can use
/// without base64-encoding the payload itself. `role` is the caller's role in
/// the target bot's tenant (GHSA-x7gf-79ph-f85m), so a deployment row that
/// gates the prefix hides the route from an admin of another tenant too.
pub(super) fn layout_matches(role: &TenantRole, query: &str) -> Vec<Value> {
    let tokens = tokens_of(query);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Value> = Vec::new();
    let verb_hay = format!("{LAYOUT_PARSE_COMMAND} parse scan photo ocr receipt document layout");
    if score_tokens(&verb_hay, &tokens) >= 2 {
        out.push(layout_parse_command());
    }
    let locate_hay = format!(
        "{LAYOUT_LOCATE_COMMAND} locate find section table page where header footnote clause which"
    );
    if score_tokens(&locate_hay, &tokens) >= 2 {
        out.push(layout_locate_command());
    }
    for endpoint in LAYOUT_ENDPOINTS {
        if endpoint.admin_only && !role.is_admin() {
            continue;
        }
        // A deployment may gate the whole prefix; the shared resolver is the
        // same one the REST path uses, so a row in rbac_api_permissions hides
        // the route here too.
        if role.denies_endpoint(endpoint.method, endpoint.path) {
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

/// True when `name` is one of the layout verbs this module executes.
pub(super) fn handles(name: &str) -> bool {
    matches!(name, LAYOUT_PARSE_COMMAND | LAYOUT_LOCATE_COMMAND)
}

/// Executes one layout verb against the bot's own Drive.
pub(super) async fn execute(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    name: &str,
    params: &Value,
) -> Result<Value, String> {
    match name {
        LAYOUT_PARSE_COMMAND => execute_layout_parse(state, bot_uuid, params).await,
        LAYOUT_LOCATE_COMMAND => super::layout_locate::execute(state, bot_uuid, params).await,
        other => Err(format!("unknown layout command '{other}'")),
    }
}

/// Reads a parameter as a non-empty string.
#[cfg(feature = "vision")]
pub(super) fn param_str(params: &Value, key: &str) -> Option<String> {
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

/// A document read from the bot's own Drive and parsed, shared by the two
/// layout verbs so both resolve the path and the tenant scope the same way.
#[cfg(feature = "vision")]
pub(super) struct ParsedDocument {
    pub(super) file_name: String,
    pub(super) key: String,
    pub(super) layout: botvision::DocumentLayout,
}

/// Why a Drive document could not be parsed.
///
/// The two kinds are kept apart so `vision.layout.locate` can answer a
/// *typed* "unavailable" for a corrupt or encrypted file (a page-level fact
/// about the document) while a wrong path stays a caller error.
#[cfg(feature = "vision")]
pub(super) enum ParseFailure {
    /// The caller named no path, a path outside the bot, or an unreadable one.
    Request(String),
    /// The parser refused the payload; the message is already sanitized.
    Layout(String),
}

#[cfg(feature = "vision")]
impl ParseFailure {
    pub(super) fn message(self) -> String {
        match self {
            Self::Request(detail) | Self::Layout(detail) => detail,
        }
    }
}

/// Reads `params.path` inside the bot's own Drive location and parses it.
///
/// The path is resolved inside the bot's own location, so a caller can never
/// name another tenant's object. Every failure is a sanitized string.
#[cfg(feature = "vision")]
pub(super) async fn parse_drive_document(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    params: &Value,
) -> Result<ParsedDocument, ParseFailure> {
    let path = param_str(params, "path")
        .ok_or_else(|| ParseFailure::Request("params.path is required".to_string()))?;
    let drive = state
        .drive
        .clone()
        .ok_or_else(|| ParseFailure::Request("drive unavailable".to_string()))?;
    let loc = catalog_drive_location(state, &bot_uuid)
        .map_err(|e| ParseFailure::Request(e.to_string()))?;
    let bucket = loc.bucket.clone();
    let key = loc
        .key_for(&normalize_drive_path(&path).map_err(|e| ParseFailure::Request(e.to_string()))?);
    let data = drive
        .get_object(&bucket, &key)
        .await
        .map_err(|e| ParseFailure::Request(format!("drive read failed: {e}")))?;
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
        .map_err(|error| ParseFailure::Layout(error.message()))?;
    Ok(ParsedDocument {
        file_name,
        key,
        layout,
    })
}

/// `vision.layout.parse` — parses one document the bot already owns in Drive.
///
/// A corrupt or encrypted file answers per page with its reason and never
/// interrupts the session.
pub(super) async fn execute_layout_parse(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    params: &Value,
) -> Result<Value, String> {
    #[cfg(feature = "vision")]
    {
        let parsed = parse_drive_document(state, bot_uuid, params)
            .await
            .map_err(ParseFailure::message)?;
        Ok(super::layout_summary::layout_summary(
            &parsed.file_name,
            &parsed.key,
            &parsed.layout,
        ))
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
            assert!(entry["params"].is_array(), "params must be a list");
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
    fn the_chat_verbs_read_a_drive_path() {
        for command in [layout_parse_command(), layout_locate_command()] {
            assert!(command["name"].as_str().is_some());
            let names: Vec<&str> = command["params"]
                .as_array()
                .expect("params array")
                .iter()
                .filter_map(|param| param["name"].as_str())
                .collect();
            assert!(names.contains(&"path"), "the verb names the Drive path");
        }
    }

    /// Domain words reach the verbs: a user asking about a scan or about
    /// "which section says this" must not need to know the route name.
    #[test]
    fn domain_words_reach_the_layout_verbs() {
        assert!(
            score_tokens(
                "vision.layout.parse parse scan photo ocr receipt document layout",
                &tokens_of("read the receipt photo")
            ) >= 2
        );
        assert!(
            score_tokens(
                "vision.layout.locate locate find section table page where header footnote clause which",
                &tokens_of("which section is the fee in")
            ) >= 2
        );
    }

    /// The verbs are dispatched by name, and nothing else is accepted.
    #[test]
    fn only_the_layout_verbs_are_handled() {
        assert!(handles("vision.layout.parse"));
        assert!(handles("vision.layout.locate"));
        assert!(!handles("vision.analyze"));
        assert!(!handles("docs.new"));
    }
}
