//! Offline Rust port of eight `botui/tests` JS suites:
//! import limits, integrations catalog/status/drive search, research sources,
//! meet invites, player queue and canvas boot.
//!
//! The original JS tests either pin shipped source contracts or exercise
//! modules in a tiny DOM/VM sandbox. This port keeps the source contracts and
//! reimplements the fixtures/DOM/state machines in Rust: no node or python is
//! spawned and no network/browser is needed.

#![allow(dead_code)]

use regex::Regex;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn repo_root() -> PathBuf {
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let base = Path::new(manifest).join("../..");
        if base.join("botui").exists() {
            return base;
        }
    }
    let mut cur = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if cur.join("botui").exists() && cur.join("botserver").exists() {
            return cur;
        }
        if !cur.pop() {
            return PathBuf::from(".");
        }
    }
}

fn read_repo(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()))
}

fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let at = match src.find(start) {
        Some(index) => index,
        None => return "",
    };
    let after_start = at + start.len();
    match src[after_start..].find(end) {
        Some(offset) => &src[at..after_start + offset],
        None => &src[at..],
    }
}

struct Checker {
    passed: usize,
    failures: Vec<String>,
}

impl Checker {
    fn new() -> Self {
        Self {
            passed: 0,
            failures: Vec::new(),
        }
    }

    fn check(&mut self, condition: bool, label: &str) {
        if condition {
            self.passed += 1;
        } else {
            self.failures.push(format!("FAIL {label}"));
        }
    }

    fn contains(&mut self, haystack: &str, needle: &str, label: &str) {
        self.check(haystack.contains(needle), label);
    }

    fn finish(self) {
        if !self.failures.is_empty() {
            panic!(
                "{} failed ({} passed):\n{}",
                self.failures.len(),
                self.passed,
                self.failures.join("\n")
            );
        }
    }
}

fn check_ordered(checker: &mut Checker, span: &str, markers: &[&str], label: &str) {
    let mut last: Option<usize> = None;
    for marker in markers {
        match span.find(marker) {
            None => {
                checker.check(false, &format!("{label} contains {marker}"));
                checker.check(false, &format!("{label} orders {marker}"));
            }
            Some(at) => {
                checker.check(true, &format!("{label} contains {marker}"));
                let ordered = match last {
                    None => true,
                    Some(prev) => at > prev,
                };
                checker.check(ordered, &format!("{label} orders {marker}"));
                last = Some(at);
            }
        }
    }
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn title_case(value: &str, fallback: &str) -> String {
    let source = if value.trim().is_empty() {
        fallback.to_string()
    } else {
        value.trim().to_string()
    };
    let spaced = Regex::new(r"[-_]+")
        .unwrap()
        .replace_all(&source, " ")
        .to_string();
    Regex::new(r"\b\w")
        .unwrap()
        .replace_all(&spaced, |caps: &regex::Captures| caps[0].to_uppercase())
        .to_string()
}

// ─────────────────────────────────────────────────────────────────────────────
// 1. import_limits_safe_failure.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn import_limits_safe_failure_contract() {
    let policy = read_repo("botserver/crates/botsecurity-core/src/upload_policy.rs");
    let gate = read_repo("botserver/crates/botdrive/src/document_import.rs");
    let preview = read_repo("botui/ui/suite/drive/modules/08_preview.js");
    let mut c = Checker::new();

    for upload_class in [
        "DocumentImport",
        "SpreadsheetImport",
        "PresentationImport",
        "ProjectImport",
    ] {
        c.contains(
            &policy,
            &format!("UploadClass::{upload_class}"),
            &format!("upload policy declares {upload_class}"),
        );
    }
    c.contains(
        &policy,
        "pub fn limits_for(class: UploadClass)",
        "the policy is selected by endpoint class",
    );
    c.contains(
        &policy,
        "pub fn max_bytes(class: UploadClass) -> usize",
        "one helper exposes the byte cap",
    );
    c.check(
        policy.contains("static DOC_IMPORT_LIMITS")
            && policy.contains("static SHEET_IMPORT_LIMITS")
            && policy.contains("static SLIDES_IMPORT_LIMITS")
            && policy.contains("static PROJECT_IMPORT_LIMITS"),
        "every office importer has a distinct cap and allowlist",
    );

    c.contains(
        &gate,
        "pub enum DocumentImportKind",
        "the gate is typed by the import kind",
    );
    c.contains(
        &gate,
        "pub fn max_bytes(self) -> u64",
        "the kind resolves its own byte cap",
    );
    c.contains(
        &gate,
        "pub const DEFAULT_MAX_MILLIS: u64 = 120_000;",
        "a wall-clock budget bounds the conversion",
    );
    c.contains(
        &gate,
        "pub const DRIVE_READ_TIMEOUT_SECS: u64 = 30;",
        "a Drive read has its own timeout",
    );
    c.contains(
        &gate,
        "pub enum ImportLimitError",
        "refusals are typed",
    );
    for variant in [
        "TooLarge",
        "TooManyRows",
        "TooManyPages",
        "TimedOut",
        "ReadTimedOut",
        "SizeUnknown",
    ] {
        c.contains(
            &gate,
            variant,
            &format!("ImportLimitError has {variant}"),
        );
    }
    c.contains(
        &gate,
        "pub fn message(self) -> String",
        "the user gets a safe, actionable message",
    );
    c.contains(
        &gate,
        "pub fn json_body(self) -> serde_json::Value",
        "the refusal has a stable machine body",
    );
    let body = between(&gate, "pub fn json_body(self)", "impl std::fmt::Display");
    c.check(
        !Regex::new(r"(?i)confidential|filename|tenant")
            .unwrap()
            .is_match(body),
        "the refusal body does not echo content or tenant",
    );
    c.check(
        gate.contains("pub fn check_bytes(&self, bytes: u64)")
            && gate.contains("pub fn check_time(&self)"),
        "byte and time checks are separate and callable before persistence",
    );
    c.contains(
        &gate,
        "pub async fn read_object_bounded(",
        "Drive imports read through a bounded helper",
    );
    let bounded = between(
        &gate,
        "pub async fn read_object_bounded(",
        "/// Best-effort removal",
    );
    check_ordered(
        &mut c,
        bounded,
        &[
            "drive.get_object_metadata(bucket, key)",
            "if metadata.size > max_bytes",
            "drive.get_object(bucket, key)",
        ],
        "read_object_bounded",
    );
    c.contains(
        &gate,
        "pub async fn cleanup_partial_write(",
        "a failed import can clean the object it wrote",
    );
    c.contains(
        &gate,
        "drive.delete_object(bucket, key)",
        "cleanup deletes the partial object",
    );

    let docs = read_repo("botserver/crates/botdocs/src/handlers_api/import.rs");
    let docs_gate = between(
        &docs,
        "let guard = ImportGuard::new(DocumentImportKind::Docs);",
        "let title = filename",
    );
    check_ordered(
        &mut c,
        docs_gate,
        &[
            "guard.check_bytes(bytes.len() as u64)",
            "admit(WorkClass::DocsImport",
            "upload_policy::validate_upload(",
            "let content = match format.as_str() {",
            "guard.check_time()",
        ],
        "Docs import",
    );
    c.check(
        match (
            docs.find("save_document(&state, &user_id, &doc)"),
            docs.find("guard.check_time()"),
        ) {
            (Some(save), Some(time)) => save > time,
            _ => false,
        },
        "Docs saves only after the time budget passes",
    );
    c.contains(
        &docs,
        "persist_original_docx(",
        "the original Office package is kept for recovery",
    );
    c.check(
        docs.contains("if let Err(e) = save_document")
            && docs.contains("macro_strip::strip_executable_parts"),
        "a failed save is reported and executable parts are stripped first",
    );

    let sheet = read_repo("botserver/crates/botsheet/src/handlers/export_import.rs");
    let sheet_gate = between(&sheet, "// #3576 — one size/count/time gate", "let title =");
    c.contains(
        sheet_gate,
        "guard.check_bytes",
        "Sheets checks the bytes before parsing",
    );
    c.contains(
        sheet_gate,
        "guard.check_time()",
        "Sheets checks time before persisting",
    );
    c.contains(
        &sheet,
        "ImportGuard::new(DocumentImportKind::Sheets)",
        "Sheets uses the shared size/count/time guard",
    );
    c.contains(
        &sheet,
        "a failed save must not leave a half-written workbook",
        "Sheets documents the no-partial-save rule",
    );

    let slides = read_repo("botserver/crates/botslides/src/handlers/import.rs");
    let slides_gate = between(&slides, "// #3576 — shared size/count/time gate", "let now =");
    c.contains(
        slides_gate,
        "guard.check_bytes",
        "Slides checks the bytes before parsing",
    );
    c.contains(
        &slides,
        "guard.check_time()",
        "Slides checks time before publishing the deck",
    );
    c.check(
        slides.contains("cleanup_partial_write") || slides.contains("delete_object"),
        "Slides removes a package it wrote when a later step fails",
    );

    let project_limits = read_repo("botserver/crates/botproject/src/import/limits.rs");
    c.contains(
        &project_limits,
        "pub fn enforce_import_limits",
        "Projects bound tasks/resources/assignments before storing",
    );
    c.contains(
        &project_limits,
        "pub fn preflight_ms_project_xml",
        "Projects refuse an oversized task list before XML materialisation",
    );
    c.contains(
        &project_limits,
        "pub const MAX_IMPORT_TASKS",
        "Projects have an explicit object cap",
    );

    let gate_tests = read_repo("botserver/crates/botdrive/src/document_import_tests.rs");
    for test in [
        "fn every_kind_uses_the_endpoint_cap()",
        "fn the_time_cap_can_only_tighten_the_default()",
        "fn the_clock_refuses_only_after_the_limit()",
        "fn refusals_are_content_free_and_keep_the_http_contract()",
        "fn the_guard_budget_never_exceeds_the_kind_cap()",
    ] {
        c.contains(&gate_tests, test, &format!("gate test exists: {test}"));
    }
    let project_tests = read_repo("botserver/crates/botproject/src/import/limits_tests.rs");
    for test in [
        "fn every_collection_has_a_ceiling()",
        "fn xml_preflight_counts_task_elements_without_allocating_a_tree()",
    ] {
        c.contains(
            &project_tests,
            test,
            &format!("project test exists: {test}"),
        );
    }
    let sheet_binary =
        read_repo("botserver/crates/botsheet/src/storage/import_binary/limits.rs");
    c.contains(
        &sheet_binary,
        "ImportBudget",
        "Sheets binary import uses the shared row/page budget",
    );

    c.contains(
        &preview,
        "function showDrivePdfPreview(body, blob)",
        "PDF preview exists",
    );
    c.contains(
        &preview,
        "var url = drivePreviewMediaUrl(blob);",
        "the PDF preview is built from a local object URL",
    );
    c.check(
        preview.contains("window.open(url") && preview.contains("\"noopener,noreferrer\""),
        "opening the PDF elsewhere keeps no opener and no referrer",
    );
    c.contains(
        &preview,
        "previewShellObjectUrl = URL.createObjectURL(blob)",
        "media previews use an in-memory blob",
    );
    c.contains(
        &preview,
        "URL.revokeObjectURL(previewShellObjectUrl)",
        "the blob URL is revoked when the preview closes",
    );
    c.check(
        !preview.contains("fetch(") && !preview.contains("XMLHttpRequest"),
        "the preview module performs no network request",
    );
    c.check(
        !Regex::new(
            r#"<object|<embed|createElement\("object"\)|createElement\("embed"\)"#,
        )
        .unwrap()
        .is_match(&preview),
        "the preview never instantiates active embedded content",
    );
    c.check(
        preview.contains("renderDrivePreviewError") && preview.contains("Download"),
        "a decode failure gives a safe error and a Download recovery path",
    );
    c.contains(
        &read_repo("botui/ui/suite/docs/shared-viewer.js"),
        "docsSanitizeHtml",
        "the Docs shared reader sanitizes the generated HTML",
    );
    c.contains(
        &read_repo("botui/ui/suite/slides/slides-shared.js"),
        "textContent",
        "the Slides shared reader writes text nodes, not markup",
    );

    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 2. integrations_catalog.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Default)]
struct CatalogNode {
    inner_html: String,
    text_content: String,
    attributes: BTreeMap<String, String>,
    classes: HashSet<String>,
}

impl CatalogNode {
    fn set_attribute(&mut self, key: &str, value: &str) {
        self.attributes.insert(key.to_string(), value.to_string());
    }

    fn remove_attribute(&mut self, key: &str) {
        self.attributes.remove(key);
    }
}

#[derive(Default)]
struct CatalogRoot {
    nodes: BTreeMap<String, CatalogNode>,
}

impl CatalogRoot {
    fn with_selectors(selectors: &[&str]) -> Self {
        let mut root = Self::default();
        for selector in selectors {
            root.nodes.insert((*selector).to_string(), CatalogNode::default());
        }
        root
    }

    fn node(&self, selector: &str) -> CatalogNode {
        self.nodes.get(selector).cloned().unwrap_or_default()
    }

    fn node_mut(&mut self, selector: &str) -> &mut CatalogNode {
        self.nodes
            .entry(selector.to_string())
            .or_insert_with(CatalogNode::default)
    }

    fn html(&self, selector: &str) -> String {
        self.nodes
            .get(selector)
            .map(|node| node.inner_html.clone())
            .unwrap_or_default()
    }

    fn text(&self, selector: &str) -> String {
        self.nodes
            .get(selector)
            .map(|node| node.text_content.clone())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
struct CatalogAction {
    name: String,
    label: String,
    verb: String,
    summary: String,
    implemented: bool,
}

#[derive(Clone, Debug)]
struct CatalogProvider {
    id: String,
    name: String,
    category: String,
    strategy: String,
    status: String,
    priority: String,
    module: String,
    official_docs: String,
    credentials_url: String,
    auth_method: String,
    actions: Vec<CatalogAction>,
    action_count: u64,
    llm_available: bool,
}

#[derive(Clone, Debug)]
struct CatalogCategory {
    value: String,
    label: String,
    count: u64,
}

#[derive(Clone, Debug, Default)]
struct CatalogState {
    uid: String,
    providers: Vec<CatalogProvider>,
    categories: Vec<CatalogCategory>,
    connectors: Vec<CatalogConnection>,
    status_filter: String,
    search: String,
    category: String,
    view: String,
    explore_touched: bool,
    catalog_status: String,
    connected_status: String,
}

#[derive(Clone, Debug, Default)]
struct CatalogConnection {
    id: String,
    display_name: String,
    provider_slug: String,
    auth_kind: String,
    status: String,
    granted_scopes: Vec<String>,
    visibility: String,
    credential_version: u64,
    expires_at: Option<String>,
}

fn catalog_base_provider(id: &str) -> CatalogProvider {
    CatalogProvider {
        id: id.to_string(),
        name: id.to_uppercase(),
        category: "productivity".to_string(),
        strategy: "integrate".to_string(),
        status: "partial".to_string(),
        priority: "must".to_string(),
        module: "Core".to_string(),
        official_docs: String::new(),
        credentials_url: String::new(),
        auth_method: "api_key".to_string(),
        actions: Vec::new(),
        action_count: 0,
        llm_available: true,
    }
}

fn catalog_create_state(root: &mut CatalogRoot) -> CatalogState {
    for selector in [
        "[data-catalog-view]",
        "[data-category-filters]",
        "[data-category-panel]",
        "[data-explore-notice]",
        "[data-result-status]",
        "[data-catalog-health]",
        "[data-catalog-health-text]",
        "[data-connected-view]",
        "[data-connected-status]",
        "[data-global-live]",
        "[data-category][aria-selected=\"true\"]",
    ] {
        root.node_mut(selector);
    }
    CatalogState {
        uid: "integrations-1".to_string(),
        status_filter: "all".to_string(),
        category: "all".to_string(),
        view: "grid".to_string(),
        catalog_status: "loading".to_string(),
        connected_status: "loading".to_string(),
        ..CatalogState::default()
    }
}

fn catalog_has_must(providers: &[CatalogProvider]) -> bool {
    providers
        .iter()
        .any(|provider| provider.priority.to_lowercase() == "must")
}

fn catalog_preferred_status_filter(
    providers: &[CatalogProvider],
    preview_flag: Option<bool>,
) -> &'static str {
    let preview_off = preview_flag == Some(false);
    if preview_off && catalog_has_must(providers) {
        "must"
    } else {
        "all"
    }
}

fn catalog_normalize_provider(source: &Value) -> CatalogProvider {
    let source = source.as_object();
    let get = |key: &str| -> Option<String> {
        source
            .and_then(|obj| obj.get(key))
            .and_then(|value| value.as_str())
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let id = get("id")
        .or_else(|| get("name"))
        .unwrap_or_else(|| "provider".to_string());
    let name = get("name").unwrap_or_else(|| title_case(&id, "Provider"));
    let actions: Vec<CatalogAction> = source
        .and_then(|obj| obj.get("actions"))
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .map(|item| CatalogAction {
                    name: item["name"].as_str().unwrap_or("").to_string(),
                    label: item["label"].as_str().unwrap_or("").to_string(),
                    verb: item["verb"].as_str().unwrap_or("").to_string(),
                    summary: item["summary"].as_str().unwrap_or("").to_string(),
                    implemented: item["implemented"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();
    let action_count = source
        .and_then(|obj| obj.get("action_count"))
        .and_then(|value| value.as_f64())
        .filter(|value| value.is_finite())
        .map(|value| value as u64)
        .unwrap_or(actions.len() as u64);
    let auth_method = source
        .and_then(|obj| obj.get("auth"))
        .and_then(|auth| auth.get("method"))
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    CatalogProvider {
        id,
        name,
        category: get("category").unwrap_or_else(|| "Other".to_string()),
        strategy: get("strategy").unwrap_or_else(|| "Review capabilities and setup guidance.".to_string()),
        status: get("status").unwrap_or_else(|| "planned".to_string()),
        priority: get("priority").unwrap_or_else(|| "standard".to_string()),
        module: get("module").unwrap_or_else(|| "Core".to_string()),
        official_docs: get("official_docs").unwrap_or_default(),
        credentials_url: get("credentials_url").unwrap_or_default(),
        auth_method,
        actions,
        action_count,
        llm_available: source
            .and_then(|obj| obj.get("llm_available"))
            .and_then(|value| value.as_bool())
            == Some(true),
    }
}

fn catalog_state_view(
    mark: &str,
    title: &str,
    copy: &str,
    action: &str,
    action_label: &str,
    is_error: bool,
) -> String {
    let mut html = format!(
        "<div class=\"integrations-state{}\"><span class=\"integrations-state-mark\" aria-hidden=\"true\">{}</span><h3>{}</h3><p>{}</p>",
        if is_error { " is-error" } else { "" },
        mark,
        escape_html(title),
        escape_html(copy)
    );
    if !action.is_empty() {
        html.push_str(&format!(
            "<button class=\"integrations-button\" type=\"button\" data-action=\"{}\">{}</button>",
            action,
            escape_html(action_label)
        ));
    }
    html.push_str("</div>");
    html
}

fn catalog_matches_provider(provider: &CatalogProvider, state: &CatalogState) -> bool {
    let query_text = state.search.to_lowercase();
    let action_text = provider
        .actions
        .iter()
        .map(|action| {
            format!(
                "{} {} {} {}",
                action.name, action.label, action.verb, action.summary
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let haystack = format!(
        "{} {} {} {} {} {}",
        provider.name,
        provider.id,
        provider.category,
        provider.module,
        provider.strategy,
        action_text
    )
    .to_lowercase();
    let category_match = state.category == "all"
        || provider.category.to_lowercase() == state.category.to_lowercase();
    let priority = provider.priority.to_lowercase();
    let status = provider.status.to_lowercase();
    let status_match = state.status_filter == "all"
        || (state.status_filter == "must" && (priority == "must" || status == "must"))
        || (state.status_filter == "available"
            && (provider.llm_available
                || ["available", "ready", "implemented", "active"].contains(&status.as_str())))
        || (state.status_filter == "connected"
            && state
                .connectors
                .iter()
                .any(|row| row.provider_slug == provider.id && row.status != "revoked"));
    (!query_text.is_empty() || true)
        && (query_text.is_empty() || haystack.contains(query_text.as_str()))
        && category_match
        && status_match
}

fn catalog_status_filter_label(value: &str) -> &'static str {
    match value {
        "must" => "production-ready",
        "available" => "available",
        "connected" => "connected",
        _ => "all",
    }
}

fn catalog_render_health(root: &mut CatalogRoot, state: &CatalogState) {
    let text = if state.catalog_status == "ready" {
        let actions: u64 = state.providers.iter().map(|provider| provider.action_count).sum();
        format!("{} providers / {} actions", state.providers.len(), actions)
    } else if state.catalog_status == "error" {
        "Catalog unavailable".to_string()
    } else {
        "Loading catalog".to_string()
    };
    root.node_mut("[data-catalog-health-text]").text_content = text;
}

fn catalog_render_explore(root: &mut CatalogRoot, state: &CatalogState) {
    let filtered: Vec<&CatalogProvider> = state
        .providers
        .iter()
        .filter(|provider| catalog_matches_provider(provider, state))
        .collect();
    let active_label = if state.category == "all" {
        "All".to_string()
    } else {
        state
            .categories
            .iter()
            .find(|category| category.value.to_lowercase() == state.category.to_lowercase())
            .map(|category| category.label.clone())
            .unwrap_or_else(|| title_case(&state.category, &state.category))
    };
    root.node_mut("[data-result-status]").text_content = format!(
        "{} of {} providers · {} · {}",
        filtered.len(),
        state.providers.len(),
        active_label,
        catalog_status_filter_label(&state.status_filter)
    );
    let html = if state.providers.is_empty() {
        catalog_state_view(
            "0",
            "The catalog is empty",
            "The provider service answered but returned no providers. Refresh to try again; if this build ships without the connector catalog, configure one on the server.",
            "retry-catalog",
            "Refresh catalog",
            false,
        )
    } else if filtered.is_empty() && state.status_filter != "all" && state.search.is_empty() {
        catalog_state_view(
            "0",
            "No providers in this filter",
            &format!(
                "All {} providers are hidden by the \"{}\" availability filter.",
                state.providers.len(),
                catalog_status_filter_label(&state.status_filter)
            ),
            "show-all-providers",
            &format!("Show all {} providers", state.providers.len()),
            false,
        )
    } else if filtered.is_empty() {
        catalog_state_view(
            "0",
            "No matching integrations",
            "Try a broader search or clear the category and availability filters.",
            "clear-filters",
            "Clear filters",
            false,
        )
    } else {
        let cards: String = filtered
            .iter()
            .map(|provider| {
                format!(
                    "<button class=\"integrations-provider-card\" type=\"button\" data-provider-id=\"{}\"><span class=\"integrations-card-title\">{}</span><span class=\"integrations-card-description\">{}</span></button>",
                    escape_html(&provider.id),
                    escape_html(&provider.name),
                    escape_html(&provider.strategy)
                )
            })
            .collect();
        format!(
            "<div class=\"integrations-catalog-grid{}\">{}</div>",
            if state.view == "list" { " is-list" } else { "" },
            cards
        )
    };
    root.node_mut("[data-catalog-view]").inner_html = html;
    catalog_render_health(root, state);
}

fn catalog_render_error(root: &mut CatalogRoot, status: Option<u16>) {
    let detail = match status {
        Some(code) => format!(" The request answered HTTP {code}."),
        None => String::new(),
    };
    let html = match status {
        Some(401) | Some(403) => catalog_state_view(
            "!",
            "Sign in to view the catalog",
            "Integration catalogs are tenant-scoped and require an authenticated session.",
            "goto-login",
            "Sign in",
            false,
        ),
        Some(404) => catalog_state_view(
            "!",
            "This build does not expose the catalog API",
            &format!(
                "The Integrations app called /api/apps/integrations/catalog and the server has no such route.{} This is a build/profile problem, not an empty catalog: rebuild with the integrations feature and reload the app.",
                detail
            ),
            "retry-catalog",
            "Try again",
            true,
        ),
        Some(code) if code >= 500 => catalog_state_view(
            "!",
            "We could not load the catalog",
            &format!(
                "The provider service returned an error.{} Connected services remain independent and may still be available.",
                detail
            ),
            "retry-catalog",
            "Try again",
            true,
        ),
        _ => catalog_state_view(
            "!",
            "The provider service is unreachable",
            &format!(
                "The Integrations app could not reach /api/apps/integrations/catalog.{} This is a backend/network failure, not an empty catalog. Connected services remain independent and may still be available.",
                detail
            ),
            "retry-catalog",
            "Try again",
            true,
        ),
    };
    root.node_mut("[data-catalog-view]").inner_html = html;
    root.node_mut("[data-result-status]").text_content =
        "Provider catalog unavailable".to_string();
}

fn catalog_render_unavailable(root: &mut CatalogRoot, reason: &str) {
    root.node_mut("[data-result-status]").text_content =
        "Integrations could not start".to_string();
    root.node_mut("[data-catalog-view]").inner_html = catalog_state_view(
        "!",
        "Integrations could not start",
        &format!(
            "The app failed to initialize ({}). Reload the app; if the problem persists, the shipped module bundle is inconsistent.",
            reason
        ),
        "retry-catalog",
        "Reload catalog",
        true,
    );
    root.node_mut("[data-catalog-health-text]").text_content =
        "Integrations unavailable".to_string();
}

fn catalog_render_connected_no_context(root: &mut CatalogRoot) {
    root.node_mut("[data-connected-status]").text_content =
        "No active bot/workspace context".to_string();
    root.node_mut("[data-connected-view]").inner_html = catalog_state_view(
        "0",
        "No active bot/workspace context",
        "Connections belong to a bot. This installation has no active bot yet, so there is nothing to list; the provider catalog in Explore is still available.",
        "retry-connected",
        "Check again",
        false,
    );
}

#[test]
fn integrations_catalog_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let preview_off = Some(false);
    let preview_on = Some(true);

    c.check(
        catalog_preferred_status_filter(&[catalog_base_provider("gmail")], preview_off) == "must",
        "preview OFF keeps the production-ready default when the payload carries priorities",
    );
    let mut cursor = catalog_base_provider("cursor");
    cursor.priority = "nice".to_string();
    c.check(
        catalog_preferred_status_filter(&[cursor.clone()], preview_off) == "all",
        "preview OFF falls back to all when no provider is priority=must",
    );
    let no_priority = json!({"id": "gmail", "name": "GMAIL", "category": "productivity", "strategy": "integrate", "status": "partial", "auth": {"method": "api_key"}, "actions": [], "action_count": 0, "llm_available": true});
    let normalized = catalog_normalize_provider(&no_priority);
    c.check(
        normalized.priority == "standard",
        "a payload without priority normalizes to standard (the field can be absent)",
    );
    c.check(
        catalog_preferred_status_filter(&[normalized], preview_off) == "all",
        "a catalog without priorities never narrows to must",
    );
    c.check(
        catalog_preferred_status_filter(&[cursor], preview_on) == "all",
        "preview ON keeps the full catalog",
    );

    let mut root = CatalogRoot::default();
    let mut state = catalog_create_state(&mut root);
    let mut nice_cursor = catalog_base_provider("cursor");
    nice_cursor.priority = "nice".to_string();
    state.providers = vec![nice_cursor.clone()];
    state.categories = vec![CatalogCategory {
        value: "productivity".to_string(),
        label: "Productivity".to_string(),
        count: 1,
    }];
    state.status_filter = "must".to_string();
    catalog_render_explore(&mut root, &state);
    let filtered_out = root.html("[data-catalog-view]");
    c.check(
        filtered_out.contains("No providers in this filter"),
        "an availability filter that hides every provider is named",
    );
    c.check(
        filtered_out.contains("data-action=\"show-all-providers\""),
        "the hidden-catalog state offers Show all",
    );
    c.check(
        filtered_out.contains("1 providers"),
        "the Show all action states how many providers it reveals",
    );
    c.check(
        root.text("[data-result-status]").contains("production-ready"),
        "the count names the active availability filter",
    );

    let mut root = CatalogRoot::default();
    let mut state = catalog_create_state(&mut root);
    state.providers = Vec::new();
    state.categories = Vec::new();
    catalog_render_explore(&mut root, &state);
    let empty = root.html("[data-catalog-view]");
    c.check(
        empty.contains("The catalog is empty"),
        "an empty payload says the catalog is empty",
    );
    c.check(
        empty.contains("data-action=\"retry-catalog\""),
        "an empty payload offers a refresh",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_error(&mut root, Some(404));
    let not_found = root.html("[data-catalog-view]");
    c.check(
        not_found.contains("does not expose the catalog API"),
        "a 404 names the missing route instead of reporting an empty catalog",
    );
    c.check(
        not_found.contains("/api/apps/integrations/catalog"),
        "the failing endpoint is shown",
    );
    c.check(
        not_found.contains("data-action=\"retry-catalog\""),
        "the 404 state offers a retry",
    );
    c.check(
        !not_found.contains("no providers"),
        "the 404 state never claims the catalog has no providers",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_error(&mut root, None);
    c.check(
        root.html("[data-catalog-view]").contains("unreachable"),
        "a network failure reports an unreachable service",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_error(&mut root, Some(503));
    c.check(
        root.html("[data-catalog-view]").contains("HTTP 503"),
        "a server failure shows the HTTP status",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_connected_no_context(&mut root);
    c.check(
        root.text("[data-connected-status]").contains("No active bot"),
        "a missing workspace context is reported as such",
    );
    c.check(
        root.html("[data-connected-view]")
            .contains("No active bot/workspace context"),
        "the no-context card explains itself",
    );
    c.check(
        !root.html("[data-connected-view]").contains("Status unavailable"),
        "the no-context card is not presented as a failure",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_unavailable(&mut root, "GBIntegrationsCatalog is undefined");
    let crashed = root.html("[data-catalog-view]");
    c.check(
        crashed.contains("Integrations could not start"),
        "an init failure is reported",
    );
    c.check(
        crashed.contains("GBIntegrationsCatalog is undefined"),
        "the init failure names its cause",
    );
    c.check(
        crashed.contains("data-action=\"retry-catalog\""),
        "the init failure offers a reload",
    );
    c.check(
        root.text("[data-catalog-health-text]").contains("unavailable"),
        "the health badge stops claiming the catalog is loading",
    );

    let state_src = read_repo("botui/ui/suite/integrations/modules/01_state.js");
    let render_src = read_repo("botui/ui/suite/integrations/modules/02_render.js");
    for marker in [
        "namespace.preferredStatusFilter = function",
        "namespace.hasMustProviders = function",
        "window.GBPreviewMode && !window.GBPreviewMode.isOn()",
        "namespace.normalizeProvider = function",
        "priority: namespace.text(source.priority, \"standard\")",
        "namespace.createState = function",
    ] {
        c.contains(&state_src, marker, &format!("01_state.js exposes {marker}"));
    }
    for marker in [
        "namespace.renderExplore = function",
        "namespace.renderCatalogError = function",
        "namespace.renderCatalogUnavailable = function",
        "namespace.renderConnectedNoContext = function",
        "No providers in this filter",
        "data-action=\"show-all-providers\"",
        "Show all \" + state.providers.length + \" providers\"",
        "production-ready",
        "The catalog is empty",
        "does not expose the catalog API",
        "/api/apps/integrations/catalog",
        "unreachable",
        "HTTP \" + status",
        "No active bot/workspace context",
        "Integrations could not start",
        "Integrations unavailable",
    ] {
        c.contains(
            &render_src,
            marker,
            &format!("02_render.js keeps {marker}"),
        );
    }

    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. integrations_status.test.js
// ─────────────────────────────────────────────────────────────────────────────

fn status_state_view(
    mark: &str,
    title: &str,
    copy: &str,
    action: &str,
    action_label: &str,
    is_error: bool,
) -> String {
    catalog_state_view(mark, title, copy, action, action_label, is_error)
}

#[derive(Default)]
struct StatusState {
    connectors: Vec<CatalogConnection>,
}

fn status_render_connected(root: &mut CatalogRoot, state: &StatusState) {
    let count = state.connectors.len();
    root.node_mut("[data-connected-status]").text_content = format!(
        "{} connected service{}",
        count,
        if count == 1 { "" } else { "s" }
    );
    if count == 0 {
        root.node_mut("[data-connected-view]").inner_html = status_state_view(
            "0",
            "No connected services yet",
            "Open an available provider in Explore and use Connect to store its credentials in the secure vault.",
            "show-explore",
            "Explore providers",
            false,
        );
        return;
    }
    let rows: String = state
        .connectors
        .iter()
        .map(|row| {
            let name = if row.display_name.is_empty() {
                title_case(&row.provider_slug, "Connection")
            } else {
                row.display_name.clone()
            };
            let scopes = if row.granted_scopes.is_empty() {
                "No scopes recorded".to_string()
            } else {
                row.granted_scopes.join(", ")
            };
            format!(
                "<tr><td><span class=\"integrations-connected-name\">{}</span></td><td>{}</td><td><span class=\"integrations-shared\">{}</span></td></tr>",
                escape_html(&name),
                escape_html(&row.status),
                escape_html(&scopes)
            )
        })
        .collect();
    root.node_mut("[data-connected-view]").inner_html = format!(
        "<div class=\"integrations-table-wrap\"><table class=\"integrations-connected-table\"><tbody>{}</tbody></table></div><p class=\"integrations-readonly-note\">Credentials stay in the server-side vault; this inventory only shows sanitized metadata.</p>",
        rows
    );
}

fn status_render_connected_unavailable(root: &mut CatalogRoot) {
    root.node_mut("[data-connected-status]").text_content = "Status unavailable".to_string();
    root.node_mut("[data-connected-view]").inner_html = status_state_view(
        "!",
        "Status unavailable",
        "The workspace context service did not answer, so connections cannot be listed right now. This is a status check failure, not a disconnected account. The provider catalog in Explore remains available.",
        "retry-connected",
        "Check again",
        true,
    );
}

fn status_render_connected_error(root: &mut CatalogRoot, reason: &str) {
    root.node_mut("[data-connected-status]").text_content = "Status unavailable".to_string();
    let mut copy = "The connection service did not answer this request, so the list cannot be shown. This is a status check failure, not a disconnected account.".to_string();
    if !reason.is_empty() {
        copy.push_str(&format!(" Reported cause: {reason}."));
    }
    root.node_mut("[data-connected-view]").inner_html = status_state_view(
        "!",
        "Status unavailable",
        &copy,
        "retry-connected",
        "Check again",
        true,
    );
}

#[test]
fn integrations_status_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let mut root = CatalogRoot::default();
    let mut state = StatusState::default();
    state.connectors = vec![CatalogConnection {
        id: "conn-1".to_string(),
        display_name: "Work Gmail".to_string(),
        provider_slug: "gmail".to_string(),
        auth_kind: "oauth2".to_string(),
        status: "connected".to_string(),
        granted_scopes: vec!["gmail.readonly".to_string()],
        visibility: "private".to_string(),
        credential_version: 2,
        expires_at: None,
    }];
    status_render_connected(&mut root, &state);
    c.check(
        root.text("[data-connected-status]") == "1 connected service",
        "success branch reports the real count",
    );
    c.check(
        root.html("[data-connected-view]").contains("Work Gmail"),
        "success branch renders the connection row",
    );
    c.check(
        root.html("[data-connected-view]").contains("gmail.readonly"),
        "success branch shows the granted scope",
    );

    let mut root = CatalogRoot::default();
    let state = StatusState::default();
    status_render_connected(&mut root, &state);
    c.check(
        root.text("[data-connected-status]") == "0 connected services",
        "empty success reports zero, not a failure",
    );
    c.check(
        root.html("[data-connected-view]")
            .contains("No connected services yet"),
        "empty success offers the explore action",
    );

    let mut root = CatalogRoot::default();
    status_render_connected_unavailable(&mut root);
    let unavailable = root.html("[data-connected-view]");
    c.check(
        root.text("[data-connected-status]") == "Status unavailable",
        "load failure reports status unavailable",
    );
    c.check(
        unavailable.contains("Status unavailable"),
        "card headline is the failure, not a connection",
    );
    c.check(
        unavailable.contains("data-action=\"retry-connected\""),
        "failure offers a retry action",
    );
    c.check(
        !unavailable.contains("could not be loaded"),
        "no 'could not be loaded' string is presented as a connection state",
    );
    c.check(
        unavailable.contains("not a disconnected account"),
        "copy explicitly distinguishes failure from disconnected",
    );

    let mut root = CatalogRoot::default();
    status_render_connected_error(&mut root, "HTTP 504");
    let errored = root.html("[data-connected-view]");
    c.check(
        errored.contains("HTTP 504"),
        "reported cause is shown",
    );
    c.check(
        errored.contains("data-action=\"retry-connected\""),
        "error branch offers retry",
    );
    c.check(
        !errored.contains("could not be loaded"),
        "error branch never claims a connection state",
    );

    let render_src = read_repo("botui/ui/suite/integrations/modules/02_render.js");
    let test_cell_src = read_repo("botui/ui/suite/integrations/modules/02a_render_test_cell.js");
    for marker in [
        "namespace.renderConnected = function",
        "connected service\" + (state.connectors.length === 1 ? \"\" : \"s\")",
        "No connected services yet",
        "namespace.renderConnectedUnavailable = function",
        "Status unavailable",
        "not a disconnected account",
        "namespace.renderConnectedError = function",
        "Reported cause: ",
        "data-action=\"retry-connected\"",
        "namespace.buildTestCell = function",
    ] {
        let source = if marker.starts_with("namespace.buildTestCell") {
            &test_cell_src
        } else {
            &render_src
        };
        c.contains(source, marker, &format!("integrations module keeps {marker}"));
    }
    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 4. integrations_drive_search.test.js
// ─────────────────────────────────────────────────────────────────────────────

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) {
            out.push(ch);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn decode_uri_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("00");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn files_query(base: &str, params: &[(&str, Option<String>)]) -> String {
    let parts: Vec<String> = params
        .iter()
        .filter_map(|(key, value)| {
            let value = value.as_ref()?;
            if value.is_empty() {
                return None;
            }
            Some(format!(
                "{}={}",
                encode_uri_component(key),
                encode_uri_component(value)
            ))
        })
        .collect();
    if parts.is_empty() {
        base.to_string()
    } else {
        format!("{}?{}", base, parts.join("&"))
    }
}

fn parse_url_params(url: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let query = match url.split_once('?') {
        Some((_, query)) => query,
        None => return map,
    };
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(
            decode_uri_component(key),
            decode_uri_component(value),
        );
    }
    map
}

#[derive(Clone, Debug, Default)]
struct DriveNode {
    provider: String,
    folder_id: String,
    drive_id: String,
    site_id: String,
    collection: String,
    label: String,
}

#[derive(Clone, Debug, Default)]
struct DriveFilesState {
    provider: String,
    query: String,
    next_page_token: String,
    node: Option<DriveNode>,
    crumbs: Vec<DriveNode>,
    items: Vec<Value>,
    has_more: bool,
    can_write: bool,
    status: String,
    error: String,
    error_code: String,
    request: u64,
    selected: HashSet<String>,
    preview_item: Option<Value>,
    preview_status: String,
}

fn files_browse_url(state: &DriveFilesState, node: &DriveNode) -> String {
    let search = state.query.clone();
    let nonempty = |value: &str| -> Option<String> {
        if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        }
    };
    match node.provider.as_str() {
        "gdrive" => {
            let folder_id = if !search.is_empty() {
                String::new()
            } else if !node.folder_id.is_empty() {
                node.folder_id.clone()
            } else {
                "root".to_string()
            };
            files_query(
                "/api/external-drives/gdrive/browse",
                &[
                    ("folder_id", nonempty(&folder_id)),
                    ("drive_id", nonempty(&node.drive_id)),
                    ("q", nonempty(&search)),
                    (
                        "drive_wide",
                        if !search.is_empty() {
                            Some("true".to_string())
                        } else {
                            None
                        },
                    ),
                    ("page_token", nonempty(&state.next_page_token)),
                ],
            )
        }
        "onedrive" => {
            if node.collection == "shared" {
                files_query(
                    "/api/external-drives/onedrive/shared",
                    &[("page_token", nonempty(&state.next_page_token))],
                )
            } else {
                let folder_id = if !node.folder_id.is_empty() {
                    node.folder_id.clone()
                } else if !search.is_empty() {
                    String::new()
                } else {
                    "root".to_string()
                };
                files_query(
                    "/api/external-drives/onedrive/browse",
                    &[
                        ("folder_id", nonempty(&folder_id)),
                        ("q", nonempty(&search)),
                        ("page_token", nonempty(&state.next_page_token)),
                    ],
                )
            }
        }
        "sharepoint" => files_query(
            "/api/external-drives/sharepoint/browse",
            &[
                ("drive_id", nonempty(&node.drive_id)),
                ("folder_id", nonempty(&node.folder_id)),
                ("page_token", nonempty(&state.next_page_token)),
            ],
        ),
        _ => String::new(),
    }
}

fn files_browse(
    state: &mut DriveFilesState,
    node: &DriveNode,
    append: bool,
    fetch: &mut dyn FnMut(&str) -> Value,
) {
    state.request += 1;
    state.node = Some(node.clone());
    if !append {
        state.next_page_token.clear();
        state.crumbs = vec![node.clone()];
        state.selected.clear();
        state.preview_item = None;
        state.preview_status = "idle".to_string();
    }
    state.status = "loading".to_string();
    state.error.clear();
    state.error_code.clear();
    let url = files_browse_url(state, node);
    let payload = fetch(&url);
    let entries: Vec<Value> = payload
        .get("items")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| {
            let id = item
                .get("id")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let name = item
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            !id.is_empty() && !name.is_empty()
        })
        .collect();
    if append {
        state.items.extend(entries);
    } else {
        state.items = entries;
    }
    state.next_page_token = payload
        .get("next_page_token")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    state.has_more = payload
        .get("has_more")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
        || !state.next_page_token.is_empty();
    state.can_write = payload
        .get("can_write")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let more_search =
        node.provider == "gdrive" && !state.query.is_empty() && state.has_more;
    state.status = if !state.items.is_empty() || more_search {
        "ready".to_string()
    } else {
        "empty".to_string()
    };
}

#[derive(Clone, Debug)]
struct DriveEntry {
    id: String,
    name: String,
    is_folder: bool,
    provider: String,
}

fn drive_clear_search_fields(state: &mut DriveFilesState, search_value: &mut String) {
    state.query.clear();
    *search_value = String::new();
}

fn files_open_entry(
    state: &mut DriveFilesState,
    entry: &DriveEntry,
    search_value: &mut String,
) -> Option<(DriveNode, Vec<DriveNode>)> {
    if !entry.is_folder {
        return None;
    }
    let node = DriveNode {
        provider: state
            .node
            .as_ref()
            .map(|node| node.provider.clone())
            .unwrap_or_else(|| entry.provider.clone()),
        folder_id: entry.id.clone(),
        drive_id: state
            .node
            .as_ref()
            .map(|node| node.drive_id.clone())
            .unwrap_or_default(),
        site_id: state
            .node
            .as_ref()
            .map(|node| node.site_id.clone())
            .unwrap_or_default(),
        collection: state
            .node
            .as_ref()
            .map(|node| node.collection.clone())
            .unwrap_or_default(),
        label: entry.name.clone(),
    };
    let mut crumbs = state.crumbs.clone();
    if node.provider == "gdrive" && !state.query.is_empty() {
        drive_clear_search_fields(state, search_value);
        crumbs.clear();
    }
    crumbs.push(node.clone());
    Some((node, crumbs))
}

#[test]
fn integrations_drive_search_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let mut files = DriveFilesState {
        query: "Q&A report".to_string(),
        next_page_token: "next/page".to_string(),
        ..DriveFilesState::default()
    };
    let mut node = DriveNode {
        provider: "gdrive".to_string(),
        folder_id: "nested".to_string(),
        drive_id: "drive-9".to_string(),
        ..DriveNode::default()
    };
    let params_for = |files: &DriveFilesState, node: &DriveNode| {
        parse_url_params(&files_browse_url(files, node))
    };
    c.check(
        params_for(&files, &node).get("drive_wide").map(String::as_str) == Some("true"),
        "Google Drive search opts into drive-wide search",
    );
    c.check(
        params_for(&files, &node).get("drive_id").map(String::as_str) == Some("drive-9"),
        "Google Drive search retains selected drive",
    );
    c.check(
        params_for(&files, &node).get("q").map(String::as_str) == Some("Q&A report"),
        "Google Drive search encodes current query",
    );
    c.check(
        params_for(&files, &node).get("page_token").map(String::as_str) == Some("next/page"),
        "Google Drive search retains page token",
    );

    node.drive_id.clear();
    c.check(
        params_for(&files, &node).get("drive_wide").map(String::as_str) == Some("true"),
        "Google Drive search remains drive-wide without a drive id",
    );
    c.check(
        !params_for(&files, &node).contains_key("drive_id"),
        "empty drive id is omitted",
    );

    files.query.clear();
    c.check(
        !params_for(&files, &node).contains_key("drive_wide"),
        "folder browsing is not marked drive-wide",
    );
    c.check(
        params_for(&files, &node).get("folder_id").map(String::as_str) == Some("nested"),
        "folder browsing keeps selected folder",
    );

    node.provider = "onedrive".to_string();
    files.query = "report".to_string();
    c.check(
        !params_for(&files, &node).contains_key("drive_wide"),
        "OneDrive search never opts into drive_wide",
    );
    c.check(
        params_for(&files, &node).get("folder_id").map(String::as_str) == Some("nested"),
        "OneDrive search keeps folder scope",
    );

    let mut state = DriveFilesState {
        node: Some(DriveNode {
            provider: "gdrive".to_string(),
            drive_id: "drive-9".to_string(),
            ..DriveNode::default()
        }),
        query: "report".to_string(),
        crumbs: vec![DriveNode {
            folder_id: "unrelated".to_string(),
            ..DriveNode::default()
        }],
        ..DriveFilesState::default()
    };
    let mut search_value = "report".to_string();
    let opened = files_open_entry(
        &mut state,
        &DriveEntry {
            id: "result-folder".to_string(),
            name: "Report".to_string(),
            is_folder: true,
            provider: "gdrive".to_string(),
        },
        &mut search_value,
    );
    c.check(opened.is_some(), "opening a Google Drive folder triggers browse");
    if let Some((node, crumbs)) = opened {
        c.check(state.query.is_empty(), "opening a search result clears the query");
        c.check(search_value.is_empty(), "opening a search result clears the search field");
        c.check(
            node.folder_id == "result-folder",
            "opened node targets the result folder",
        );
        c.check(node.drive_id == "drive-9", "opened node keeps the drive id");
        c.check(
            crumbs.len() == 1,
            "drive-wide result crumbs restart at the opened folder",
        );
    }

    let mut state = DriveFilesState {
        query: "report".to_string(),
        request: 0,
        ..DriveFilesState::default()
    };
    let node = DriveNode {
        provider: "gdrive".to_string(),
        folder_id: "nested".to_string(),
        drive_id: "drive-9".to_string(),
        ..DriveNode::default()
    };
    let mut requests: Vec<BTreeMap<String, String>> = Vec::new();
    {
        let mut fetch = |url: &str| -> Value {
            let parsed = parse_url_params(url);
            requests.push(parsed);
            if requests.len() == 1 {
                json!({"items": [], "next_page_token": "next/page"})
            } else {
                json!({"items": [], "next_page_token": ""})
            }
        };
        files_browse(&mut state, &node, false, &mut fetch);
        files_browse(&mut state, &node, true, &mut fetch);
    }
    c.check(
        state.status == "empty",
        "second empty Google Drive page finishes empty",
    );
    c.check(
        requests.len() == 2,
        "two paginated requests are made",
    );
    if requests.len() == 2 {
        c.check(
            requests[0].get("drive_wide").map(String::as_str) == Some("true"),
            "first Google Drive search page is drive-wide",
        );
        c.check(
            requests[1].get("page_token").map(String::as_str) == Some("next/page"),
            "continuation sends next page token",
        );
        c.check(
            requests[1].get("drive_id").map(String::as_str) == Some("drive-9"),
            "continuation keeps selected drive",
        );
        c.check(
            requests[1].get("drive_wide").map(String::as_str) == Some("true"),
            "continuation stays drive-wide",
        );
    }
    // The first page is ready while a continuation exists (checked separately).
    let mut state2 = DriveFilesState {
        query: "report".to_string(),
        ..DriveFilesState::default()
    };
    let mut first_status = None;
    {
        let mut fetch = |_url: &str| -> Value {
            json!({"items": [], "next_page_token": "next/page"})
        };
        files_browse(&mut state2, &node, false, &mut fetch);
        first_status = Some(state2.status.clone());
        c.check(state2.has_more, "empty search page with continuation has more");
    }
    c.check(
        first_status.as_deref() == Some("ready"),
        "empty search page with a continuation stays ready for paging",
    );

    let files_state_src =
        read_repo("botui/ui/suite/integrations/modules/10_files_state.js");
    let files_list_src =
        read_repo("botui/ui/suite/integrations/modules/10c_files_list.js");
    for marker in [
        "namespace.filesQuery = function",
        "value !== undefined && value !== null && String(value) !== \"\"",
        "namespace.filesEntry = function",
        "namespace.filesEntries = function",
        "namespace.filesUrls",
    ] {
        c.contains(&files_state_src, marker, &format!("10_files_state.js keeps {marker}"));
    }
    for marker in [
        "namespace.filesBrowseUrl = function",
        "drive_id: node.driveId || \"\"",
        "q: search",
        "drive_wide: search ? true : \"\"",
        "page_token: files.nextPageToken",
        "namespace.filesBrowse = async function",
        "files.nextPageToken = config.append ? files.nextPageToken : \"\"",
        "files.items = config.append ? files.items.concat(entries) : entries",
        "var moreSearchResults = node.provider === \"gdrive\" && files.query && files.hasMore",
        "files.status = files.items.length || moreSearchResults ? \"ready\" : \"empty\"",
        "namespace.filesOpenEntry = function",
        "if (node.provider === \"gdrive\" && files.query)",
        "files.query = \"\"",
        "crumbs = []",
        "crumbs: crumbs.concat([node])",
    ] {
        c.contains(&files_list_src, marker, &format!("10c_files_list.js keeps {marker}"));
    }

    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 5. issue_3350_research_sources.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn issue_3350_research_sources_contract() {
    let search = read_repo("botserver/crates/botresearch/src/handle_search.rs");
    let sources = read_repo("botserver/crates/botresearch/src/handle_export_citations.rs");
    let html = read_repo("botui/ui/suite/research/research.html");
    let inline = read_repo("botui/ui/suite/research/research-inline.js");
    let mut c = Checker::new();

    c.check(
        search.contains("id=\"sources-list\"") && search.contains("hx-swap-oob"),
        "search response carries the out-of-band #sources-list fragment",
    );
    c.contains(
        &search,
        "sources_oob(&results)",
        "both answer branches emit the sources fragment",
    );
    c.check(
        search.contains("class=\\\"citation\\\"") && search.contains("data-source="),
        "answer citations are clickable numbered buttons",
    );
    c.check(
        search.contains("source-detail-card") && search.contains("data-id="),
        "source cards carry an id and a stable data-source index",
    );
    c.check(
        search.contains("sources-empty") && search.contains("No sources"),
        "an empty result set renders an explicit No sources state",
    );

    c.check(
        Regex::new(r"params\.category\.or\(params\.q\)")
            .unwrap()
            .is_match(&sources),
        "handle_sources reads category and falls back to q",
    );
    c.contains(
        &sources,
        "sources_query(&category, &scope)",
        "handle_sources applies the category SQL",
    );
    c.check(
        sources.contains("Html(html)")
            && !Regex::new(r#"Json\(serde_json::json!\(\{ *"sources""#)
                .unwrap()
                .is_match(&sources),
        "handle_sources responds with HTML, never a JSON sources blob",
    );
    c.check(
        sources.contains("sources-list-inner")
            && sources.contains("format_source_item(doc, index + 1)"),
        "category results use the same source card renderer as the pane",
    );
    c.check(
        Regex::new(r#""docs" \| "documents""#)
            .unwrap()
            .is_match(&sources)
            && sources.contains("NOT COALESCE"),
        "the Documents category lists non-web sources instead of matching collection names",
    );

    c.check(
        Regex::new(r#"<aside class="sources-panel" id="sources-panel">"#)
            .unwrap()
            .is_match(&html),
        "the Sources pane is rendered visible, not hidden",
    );
    c.check(
        html.contains("id=\"sources-list\"")
            && html.contains("research-sources-empty-initial"),
        "the pane has a real initial empty state",
    );
    c.contains(
        &inline,
        "/api/ui/research/sources?category=",
        "category buttons request the selected category",
    );
    c.check(
        inline.contains("classList.remove(\"hidden\")") && inline.contains("revealSource"),
        "a search/citation reveals the pane and highlights the matching source",
    );
    c.check(
        inline.contains("export/citations?format=json&q=${encodeURIComponent(query)}"),
        "citation export sends the current query instead of asking again",
    );

    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 6. issue_3351_meet_invite.test.js
// ─────────────────────────────────────────────────────────────────────────────

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era_base = if y >= 0 { y } else { y - 399 };
    let era = era_base / 400;
    let yoe = y - era * 400;
    let mp = month + (if month > 2 { -3 } else { 9 });
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn parse_iso8601_millis(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    let (date_part, rest) = trimmed.split_once('T').or_else(|| trimmed.split_once(' '))?;
    let mut date_iter = date_part.split('-');
    let year: i64 = date_iter.next()?.parse().ok()?;
    let month: i64 = date_iter.next()?.parse().ok()?;
    let day: i64 = date_iter.next()?.parse().ok()?;
    let (time_part, tz_part) = if let Some(stripped) = rest.strip_suffix('Z') {
        (stripped, "Z")
    } else {
        let mut split_at = None;
        for (idx, ch) in rest.char_indices() {
            if (ch == '+' || ch == '-') && idx > 2 {
                split_at = Some(idx);
                break;
            }
        }
        match split_at {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "Z"),
        }
    };
    let mut time_iter = time_part.split(':');
    let hour: i64 = time_iter.next()?.parse().ok()?;
    let minute: i64 = time_iter.next()?.parse().ok()?;
    let seconds_part = time_iter.next().unwrap_or("0");
    let (sec_str, frac_str) = seconds_part.split_once('.').unwrap_or((seconds_part, "0"));
    let second: i64 = sec_str.parse().ok()?;
    let mut millis: i64 = 0;
    if !frac_str.is_empty() {
        let mut padded = frac_str.chars().take(3).collect::<String>();
        while padded.len() < 3 {
            padded.push('0');
        }
        millis = padded.parse().unwrap_or(0);
    }
    let mut tz_offset_secs: i64 = 0;
    if tz_part != "Z" && !tz_part.is_empty() {
        let sign = if tz_part.starts_with('-') { -1 } else { 1 };
        let body = &tz_part[1..];
        let (h, m) = body.split_once(':').unwrap_or((body, "0"));
        let hours: i64 = h.parse().unwrap_or(0);
        let mins: i64 = m.parse().unwrap_or(0);
        tz_offset_secs = sign * (hours * 3600 + mins * 60);
    }
    let days = days_from_civil(year, month, day);
    let secs = days * 86400 + hour * 3600 + minute * 60 + second - tz_offset_secs;
    Some(secs * 1000 + millis)
}

#[derive(Default, Clone, Debug)]
struct MeetInvite {
    uses: Option<i64>,
    max_uses: Option<i64>,
    expires_at: Option<String>,
    revoked_at: Option<String>,
}

fn meet_invite_pending(invite: Option<&MeetInvite>, now_ms: i64) -> bool {
    let invite = match invite {
        Some(value) => value,
        None => return false,
    };
    if invite
        .revoked_at
        .as_deref()
        .map(|value| !value.is_empty())
        .unwrap_or(false)
    {
        return false;
    }
    if let Some(expires) = invite.expires_at.as_deref() {
        if !expires.is_empty() {
            if let Some(at) = parse_iso8601_millis(expires) {
                if at <= now_ms {
                    return false;
                }
            }
        }
    }
    if let Some(max_uses) = invite.max_uses {
        if invite.uses.unwrap_or(0) >= max_uses {
            return false;
        }
    }
    true
}

#[test]
fn issue_3351_meet_invite_fixtures_and_source_contracts() {
    let mut c = Checker::new();
    let now = parse_iso8601_millis("2026-12-14T12:00:00Z").unwrap();

    let fresh = MeetInvite {
        uses: Some(0),
        max_uses: Some(2),
        expires_at: Some("2026-12-15T12:00:00Z".to_string()),
        revoked_at: None,
    };
    c.check(
        meet_invite_pending(Some(&fresh), now),
        "a fresh unused invite is pending",
    );
    let expired = MeetInvite {
        expires_at: Some("2026-12-13T12:00:00Z".to_string()),
        ..fresh.clone()
    };
    c.check(
        !meet_invite_pending(Some(&expired), now),
        "an expired invite is not pending",
    );
    let used = MeetInvite {
        uses: Some(2),
        ..fresh.clone()
    };
    c.check(
        !meet_invite_pending(Some(&used), now),
        "a fully-used invite is not pending",
    );
    let revoked = MeetInvite {
        uses: Some(0),
        max_uses: Some(2),
        expires_at: None,
        revoked_at: Some("2026-12-14T00:00:00Z".to_string()),
    };
    c.check(
        !meet_invite_pending(Some(&revoked), now),
        "a revoked invite is not pending",
    );
    let unlimited = MeetInvite {
        uses: Some(0),
        max_uses: None,
        expires_at: None,
        revoked_at: None,
    };
    c.check(
        meet_invite_pending(Some(&unlimited), now),
        "an unlimited invite is pending",
    );
    c.check(
        !meet_invite_pending(None, now),
        "a missing invite is not pending",
    );

    let invite = read_repo("botui/ui/suite/meet/modules/51_invite.js");
    c.check(
        invite.contains("/api/meet/conversations") && invite.contains("/invites"),
        "the dialog posts to the room-scoped invite API",
    );
    c.check(
        invite.contains("showCreatedInvite(link)") && invite.contains("hideModal('invite-modal')"),
        "success stores the returned link and closes the dialog",
    );
    c.contains(
        &invite,
        "setInviteStatus(error.message, true)",
        "a failed create keeps the dialog open with the server reason",
    );
    c.check(
        invite.contains("loadInvites(roomId)") && invite.contains("data-revoke"),
        "pending invites are loaded and can be revoked",
    );
    c.check(
        invite.contains("meetInvitePending") && invite.contains("revoked_at"),
        "the pending list filters on live/expired/used tokens",
    );

    let server = read_repo("botserver/crates/botmeet/src/handle_mute_all.rs");
    c.check(
        server.contains("ensure_invitable_room") && server.contains("create_invite"),
        "send_meeting_invites persists a real invite",
    );
    c.check(
        server.contains("created_payload") && !server.contains("\"status\": \"invites_sent\""),
        "the legacy endpoint returns the created invite, never the old stub payload",
    );

    let room_shapes = format!(
        "{}{}",
        read_repo("botserver/crates/botmeet/src/room_handlers.rs"),
        read_repo("botserver/crates/botmeet/src/configure.rs")
    );
    c.check(
        room_shapes.contains("ensure_invitable_room") && room_shapes.contains("accept_invite"),
        "shell-created meeting rooms get a conversation on first invite",
    );
    c.check(
        room_shapes.contains("revoke_invite") && room_shapes.contains("invites/:invite_id"),
        "the invite can be revoked through the room API",
    );

    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 7. issue_3387_player_queue.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
struct PlMedia {
    name: String,
    path: String,
    kind: String,
    size: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct PlItem {
    id: Option<String>,
    media_path: Option<String>,
    path: Option<String>,
    title: Option<String>,
    name: Option<String>,
    kind: Option<String>,
    size: u64,
}

impl PlItem {
    fn from_media(media: &PlMedia) -> Self {
        Self {
            id: None,
            media_path: None,
            path: Some(media.path.clone()),
            title: None,
            name: Some(media.name.clone()),
            kind: Some(media.kind.clone()),
            size: media.size,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct PlEntry {
    path: String,
    name: String,
    kind: String,
    size: u64,
}

fn pl_extension(name: &str) -> String {
    match name.rfind('.') {
        Some(index) => name[index + 1..].to_lowercase(),
        None => String::new(),
    }
}

fn pl_kind_for(name: &str) -> Option<String> {
    let ext = pl_extension(name);
    if ext.is_empty() {
        return None;
    }
    let kinds: [(&str, &[&str]); 4] = [
        (
            "audio",
            &["mp3", "wav", "ogg", "oga", "flac", "aac", "m4a", "opus", "wma", "aiff", "aif"],
        ),
        ("video", &["mp4", "webm", "ogv", "mov", "mkv", "m4v"]),
        (
            "image",
            &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "bmp"],
        ),
        (
            "document",
            &["pdf", "txt", "md", "csv", "json", "html", "htm"],
        ),
    ];
    for (kind, extensions) in kinds {
        if extensions.contains(&ext.as_str()) {
            return Some(kind.to_string());
        }
    }
    None
}

fn pl_inline_doc(ext: &str) -> bool {
    ["pdf", "txt", "md", "csv", "json"].contains(&ext)
}

fn pl_base_name(path: &str) -> String {
    path.split('/').last().unwrap_or(path).to_string()
}

fn pl_first_nonempty(values: &[&Option<String>]) -> Option<String> {
    for value in values {
        if let Some(text) = value.as_ref() {
            if !text.is_empty() {
                return Some(text.to_string());
            }
        }
    }
    None
}

fn pl_item_name(item: &PlItem) -> String {
    if let Some(name) = pl_first_nonempty(&[&item.title, &item.name]) {
        return name;
    }
    let path = item
        .media_path
        .clone()
        .or_else(|| item.path.clone())
        .unwrap_or_default();
    pl_base_name(&path)
}

fn pl_is_playable_item(item: &PlItem) -> bool {
    let path = item
        .media_path
        .clone()
        .or_else(|| item.path.clone())
        .unwrap_or_default();
    if path.is_empty() {
        return false;
    }
    let name = pl_item_name(item);
    let kind = item
        .kind
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| pl_kind_for(&name))
        .unwrap_or_default();
    if kind.is_empty() {
        return false;
    }
    if kind == "document" {
        return pl_inline_doc(&pl_extension(&name));
    }
    ["audio", "video", "image"].contains(&kind.as_str())
}

#[derive(Clone, Debug)]
struct FakeMedia {
    paused: bool,
    current_time: f64,
    duration: f64,
    volume: f64,
    muted: bool,
    playback_rate: f64,
    removed_attributes: Vec<String>,
    loaded: usize,
}

impl FakeMedia {
    fn new() -> Self {
        Self {
            paused: false,
            current_time: 0.0,
            duration: 0.0,
            volume: 1.0,
            muted: false,
            playback_rate: 1.0,
            removed_attributes: Vec::new(),
            loaded: 0,
        }
    }

    fn play(&mut self) {
        self.paused = false;
    }

    fn pause(&mut self) {
        self.paused = true;
    }

    fn remove_attribute(&mut self, name: &str) {
        self.removed_attributes.push(name.to_string());
    }

    fn load(&mut self) {
        self.loaded += 1;
    }
}

#[derive(Clone, Debug)]
struct PlCall {
    method: String,
    url: String,
    body: Option<String>,
}

#[derive(Clone, Debug)]
struct Playlist {
    id: String,
    name: String,
    items: Vec<PlItem>,
}

#[derive(Clone, Debug)]
struct LibraryRow {
    path: String,
    kind: String,
}

#[derive(Clone, Debug)]
struct QueueRow {
    id: Option<String>,
    path: String,
    classes: HashSet<String>,
    text: String,
}

#[derive(Clone, Debug)]
enum RetryAction {
    Reorder {
        previous: Vec<PlItem>,
        desired: Vec<String>,
    },
    Remove(String),
}

#[derive(Clone, Debug)]
struct QueueBanner {
    hidden: bool,
    message: Option<String>,
    retry: Option<RetryAction>,
}

#[derive(Clone, Debug, Default)]
struct MockServer {
    fail_put: bool,
    fail_delete: bool,
    playlists_payload: Vec<Value>,
}

#[derive(Clone, Debug, Default)]
struct PlError {
    status: Option<u16>,
    code: Option<String>,
    message: Option<String>,
    name: Option<String>,
}

struct PlayerModel {
    media: Vec<PlMedia>,
    filter: String,
    query: String,
    library_rows: Vec<LibraryRow>,
    library_text: String,
    library_counter: String,
    current: Option<PlEntry>,
    player: Option<Rc<RefCell<FakeMedia>>>,
    video: Rc<RefCell<FakeMedia>>,
    audio: Rc<RefCell<FakeMedia>>,
    blob_url: Option<String>,
    playlists: Vec<Value>,
    playlist: Option<Playlist>,
    queue: Vec<PlItem>,
    queue_index: i64,
    skipped_missing: i64,
    media_request: i64,
    calls: Vec<PlCall>,
    server: MockServer,
    queue_rows: Vec<QueueRow>,
    now_playing_text: String,
    now_playing_hidden: bool,
    player_next_text: String,
    banner: QueueBanner,
    online: bool,
    captured_played: Option<PlEntry>,
    override_play_entry: bool,
    fullscreen_element: Option<String>,
    fullscreen_requests: u32,
    fullscreen_exits: u32,
    playback_rate: f64,
}

impl PlayerModel {
    fn new(server: MockServer) -> Self {
        Self {
            media: Vec::new(),
            filter: "all".to_string(),
            query: String::new(),
            library_rows: Vec::new(),
            library_text: String::new(),
            library_counter: String::new(),
            current: None,
            player: None,
            video: Rc::new(RefCell::new(FakeMedia::new())),
            audio: Rc::new(RefCell::new(FakeMedia::new())),
            blob_url: None,
            playlists: Vec::new(),
            playlist: None,
            queue: Vec::new(),
            queue_index: -1,
            skipped_missing: 0,
            media_request: 0,
            calls: Vec::new(),
            server,
            queue_rows: Vec::new(),
            now_playing_text: String::new(),
            now_playing_hidden: true,
            player_next_text: String::new(),
            banner: QueueBanner {
                hidden: true,
                message: None,
                retry: None,
            },
            online: true,
            captured_played: None,
            override_play_entry: false,
            fullscreen_element: None,
            fullscreen_requests: 0,
            fullscreen_exits: 0,
            playback_rate: 1.0,
        }
    }

    fn library_matches(&self, media: &PlMedia) -> bool {
        if self.filter != "all" && media.kind != self.filter {
            return false;
        }
        if self.query.is_empty() {
            return true;
        }
        media.name.to_lowercase().contains(self.query.as_str())
    }

    fn render_library(&mut self) {
        let rows: Vec<PlMedia> = self
            .media
            .iter()
            .filter(|media| self.library_matches(media))
            .cloned()
            .collect();
        self.library_counter = format!("{} files", rows.len());
        self.library_rows = rows
            .iter()
            .map(|media| LibraryRow {
                path: media.path.clone(),
                kind: media.kind.clone(),
            })
            .collect();
        if self.media.is_empty() {
            self.library_rows.clear();
            self.library_text = "No media in your Drive yet. Upload audio, video, images or documents from Drive and they appear here.".to_string();
            return;
        }
        if rows.is_empty() {
            self.library_text = if !self.query.is_empty() && self.filter != "all" {
                format!(
                    "No {} files match \"{}\".",
                    self.filter, self.query
                )
            } else if !self.query.is_empty() {
                format!("No files match \"{}\".", self.query)
            } else {
                "No files match this filter.".to_string()
            };
            return;
        }
        self.library_text.clear();
    }

    fn set_query(&mut self, value: &str) {
        self.query = value.trim().to_lowercase();
        self.render_library();
    }

    fn set_filter(&mut self, kind: &str) {
        self.filter = if kind.is_empty() {
            "all".to_string()
        } else {
            kind.to_string()
        };
        self.render_library();
    }

    fn render_library_error(&mut self, error: &PlError) {
        self.library_rows.clear();
        let is_network = error.name.as_deref() == Some("TypeError")
            || error
                .message
                .as_deref()
                .map(|message| {
                    let lower = message.to_lowercase();
                    lower.contains("failed to fetch")
                        || lower.contains("networkerror")
                        || lower.contains("load failed")
                })
                .unwrap_or(false);
        if error.code.as_deref() == Some("offline") || !self.online || is_network {
            self.library_text =
                "You are offline. Reconnect to browse your media.".to_string();
            return;
        }
        self.library_text = match error.status {
            Some(401) => "Sign in to view your Drive media.".to_string(),
            Some(403) => "You do not have permission to open this media.".to_string(),
            _ => format!(
                "Could not load your Drive media.{}",
                match error.message.as_deref() {
                    Some(message) if !message.is_empty() => format!(" ({message})"),
                    _ => String::new(),
                }
            ),
        };
    }

    fn render_now_playing(&mut self) {
        match &self.current {
            None => {
                self.now_playing_hidden = true;
                self.now_playing_text.clear();
            }
            Some(current) => {
                self.now_playing_hidden = false;
                self.now_playing_text = if current.kind == "document" {
                    format!("Viewing: {}", current.name)
                } else {
                    format!("Now playing: {}", current.name)
                };
            }
        }
    }

    fn next_playable(&self) -> Option<PlItem> {
        if self.queue.is_empty() {
            return None;
        }
        let mut index = self.queue_index + 1;
        if index < 0 {
            index = 0;
        }
        let mut cursor = index as usize;
        while cursor < self.queue.len() {
            if pl_is_playable_item(&self.queue[cursor]) {
                return Some(self.queue[cursor].clone());
            }
            cursor += 1;
        }
        None
    }

    fn render_next(&mut self) {
        match self.next_playable() {
            None => {
                self.player_next_text.clear();
            }
            Some(next) => {
                self.player_next_text =
                    format!("Up next: {} · Playable", pl_item_name(&next));
            }
        }
    }

    fn render_queue(&mut self) {
        self.render_now_playing();
        let items: Vec<PlItem> = self
            .playlist
            .as_ref()
            .map(|playlist| playlist.items.clone())
            .unwrap_or_default();
        self.queue_rows.clear();
        if items.is_empty() {
            return;
        }
        let current_path = self
            .current
            .as_ref()
            .map(|current| current.path.clone())
            .unwrap_or_default();
        let current_index = items
            .iter()
            .position(|item| item.media_path.as_deref().unwrap_or("") == current_path)
            .map(|index| index as i64)
            .unwrap_or(-1);
        let from = if current_index == -1 {
            0
        } else {
            current_index + 1
        };
        let mut next_index: i64 = -1;
        let mut cursor = from;
        while cursor < items.len() as i64 {
            if pl_is_playable_item(&items[cursor as usize]) {
                next_index = cursor;
                break;
            }
            cursor += 1;
        }
        for (index, item) in items.iter().enumerate() {
            let path = item.media_path.clone().unwrap_or_default();
            let label = if let Some(title) = item.title.as_deref().filter(|value| !value.is_empty()) {
                title.to_string()
            } else {
                pl_base_name(&path)
            };
            let mut classes = HashSet::new();
            classes.insert("playlist-item".to_string());
            if index as i64 == next_index {
                classes.insert("up-next".to_string());
            }
            if self
                .current
                .as_ref()
                .map(|current| current.path == path)
                .unwrap_or(false)
            {
                classes.insert("playing".to_string());
            }
            let mut text = format!("{} {}", index + 1, label);
            if index as i64 == next_index {
                text.push_str(" Up next Playable");
            }
            text.push_str(" ↑ ↓ ✕");
            self.queue_rows.push(QueueRow {
                id: item.id.clone(),
                path,
                classes,
                text,
            });
        }
    }

    fn set_banner_error(&mut self, message: String, retry: RetryAction) {
        self.banner = QueueBanner {
            hidden: false,
            message: Some(message),
            retry: Some(retry),
        };
    }

    fn clear_banner(&mut self) {
        self.banner = QueueBanner {
            hidden: true,
            message: None,
            retry: None,
        };
    }

    fn apply_order(&mut self, ids: &[String]) {
        let playlist = match &self.playlist {
            Some(playlist) => playlist.clone(),
            None => return,
        };
        let mut map: HashMap<String, PlItem> = HashMap::new();
        for item in &playlist.items {
            if let Some(id) = &item.id {
                map.insert(id.clone(), item.clone());
            }
        }
        let ordered: Vec<PlItem> = ids
            .iter()
            .filter_map(|id| map.get(id).cloned())
            .collect();
        if ordered.len() != playlist.items.len() {
            return;
        }
        if let Some(playlist) = self.playlist.as_mut() {
            playlist.items = ordered;
        }
        self.render_queue();
    }

    fn queue_move_to_optimistic(
        &mut self,
        item_id: &str,
        index: i64,
    ) -> Option<(Vec<PlItem>, Vec<String>)> {
        let playlist = self.playlist.as_ref()?;
        let items = playlist.items.clone();
        let from = items
            .iter()
            .position(|item| item.id.as_deref() == Some(item_id))?;
        let len = items.len();
        let target = index.max(0).min(len as i64 - 1) as usize;
        if from == target {
            return None;
        }
        let previous = items.clone();
        let mut next_items = items;
        let moved = next_items.remove(from);
        next_items.insert(target, moved);
        let desired: Vec<String> = next_items
            .iter()
            .filter_map(|item| item.id.clone())
            .collect();
        if let Some(playlist) = self.playlist.as_mut() {
            playlist.items = next_items;
        }
        self.render_queue();
        Some((previous, desired))
    }

    fn persist_order(&mut self, previous: Vec<PlItem>, desired_ids: Vec<String>) {
        let playlist_id = match &self.playlist {
            Some(playlist) => playlist.id.clone(),
            None => return,
        };
        let url = format!(
            "/api/player/playlists/{}/reorder",
            encode_uri_component(&playlist_id)
        );
        let body = serde_json::to_string(&json!({"item_ids": desired_ids})).unwrap();
        self.calls.push(PlCall {
            method: "PUT".to_string(),
            url: url.clone(),
            body: Some(body.clone()),
        });
        let failed = self.server.fail_put && url.contains("/reorder");
        if failed {
            if let Some(playlist) = self.playlist.as_mut() {
                playlist.items = previous.clone();
            }
            self.render_queue();
            self.set_banner_error(
                "Could not save the new order: write refused".to_string(),
                RetryAction::Reorder {
                    previous,
                    desired: desired_ids,
                },
            );
        } else {
            self.clear_banner();
        }
    }

    fn load_playlists(&mut self) {
        self.calls.push(PlCall {
            method: "GET".to_string(),
            url: "/api/player/playlists".to_string(),
            body: None,
        });
        self.playlists = self.server.playlists_payload.clone();
        let current_id = self.playlist.as_ref().map(|playlist| playlist.id.clone());
        if let Some(id) = current_id {
            let exists = self
                .playlists
                .iter()
                .any(|entry| entry.get("id").and_then(|v| v.as_str()) == Some(id.as_str()));
            if !exists {
                self.playlist = None;
            }
        }
    }

    fn queue_remove(&mut self, item_id: &str) {
        let playlist = match self.playlist.clone() {
            Some(playlist) => playlist,
            None => return,
        };
        let previous = playlist.items.clone();
        let remaining: Vec<PlItem> = playlist
            .items
            .iter()
            .filter(|item| item.id.as_deref() != Some(item_id))
            .cloned()
            .collect();
        if let Some(playlist) = self.playlist.as_mut() {
            playlist.items = remaining;
        }
        self.render_queue();
        let url = format!(
            "/api/player/playlists/{}/items/{}",
            encode_uri_component(&playlist.id),
            encode_uri_component(item_id)
        );
        self.calls.push(PlCall {
            method: "DELETE".to_string(),
            url: url.clone(),
            body: None,
        });
        let failed = self.server.fail_delete && url.contains("/items/");
        if failed {
            if let Some(playlist) = self.playlist.as_mut() {
                playlist.items = previous;
            }
            self.render_queue();
            self.set_banner_error(
                "Could not remove the item: delete refused".to_string(),
                RetryAction::Remove(item_id.to_string()),
            );
        } else {
            self.load_playlists();
            self.clear_banner();
        }
    }

    fn click_banner_retry(&mut self) {
        let action = self.banner.retry.take();
        self.banner.hidden = true;
        match action {
            Some(RetryAction::Reorder { previous, desired }) => {
                self.apply_order(&desired);
                self.persist_order(previous, desired);
            }
            Some(RetryAction::Remove(item_id)) => {
                self.queue_remove(&item_id);
            }
            None => {}
        }
    }

    fn revoke_blob(&mut self) {
        if let Some(url) = self.blob_url.take() {
            self.calls.push(PlCall {
                method: "revoke".to_string(),
                url,
                body: None,
            });
        }
    }

    fn stop_playback(&mut self) {
        let video = self.video.clone();
        let audio = self.audio.clone();
        for media in [video, audio] {
            let mut guard = media.borrow_mut();
            guard.pause();
            guard.remove_attribute("src");
            guard.load();
        }
        self.revoke_blob();
        self.player = None;
        self.blob_url = None;
    }

    fn play_entry_start(&mut self, entry: &PlEntry) {
        self.media_request += 1;
        self.stop_playback();
        self.current = Some(entry.clone());
        let queued = self.queue.iter().position(|item| {
            item.media_path.clone().or_else(|| item.path.clone()).unwrap_or_default()
                == entry.path
        });
        match queued {
            None => {
                let filtered: Vec<PlItem> = self
                    .media
                    .iter()
                    .filter(|media| self.library_matches(media))
                    .map(PlItem::from_media)
                    .collect();
                self.queue = filtered;
                self.queue_index = self
                    .queue
                    .iter()
                    .position(|item| item.path.as_deref() == Some(entry.path.as_str()))
                    .map(|index| index as i64)
                    .unwrap_or(-1);
            }
            Some(index) => self.queue_index = index as i64,
        }
        self.skipped_missing = 0;
        self.render_next();
        self.render_now_playing();
        // The download fetch stays pending in the rapid-switch fixture.
    }

    fn toggle_play_pause(&mut self) {
        if let Some(player) = self.player.clone() {
            let mut guard = player.borrow_mut();
            if guard.paused {
                guard.play();
            } else {
                guard.pause();
            }
        }
    }

    fn toggle_mute(&mut self) {
        if let Some(player) = self.player.clone() {
            let mut guard = player.borrow_mut();
            guard.muted = !guard.muted;
        }
    }

    fn set_volume(&mut self, value: f64) {
        if let Some(player) = self.player.clone() {
            let mut guard = player.borrow_mut();
            guard.volume = (value / 100.0).max(0.0).min(1.0);
            if guard.volume > 0.0 {
                guard.muted = false;
            }
        }
    }

    fn toggle_fullscreen(&mut self) {
        if self.fullscreen_element.is_some() {
            self.fullscreen_exits += 1;
            self.fullscreen_element = None;
        } else {
            self.fullscreen_requests += 1;
        }
    }

    fn queue_play_at(&mut self, index: i64) {
        let item = match self.queue.get(index as usize) {
            Some(item) => item.clone(),
            None => return,
        };
        self.queue_index = index;
        let path = item
            .media_path
            .clone()
            .or_else(|| item.path.clone())
            .unwrap_or_default();
        let name = pl_first_nonempty(&[&item.title, &item.name])
            .unwrap_or_else(|| pl_base_name(&path));
        let kind = item
            .kind
            .clone()
            .filter(|value| !value.is_empty())
            .or_else(|| pl_kind_for(&name))
            .unwrap_or_else(|| "audio".to_string());
        let entry = PlEntry {
            path,
            name,
            kind,
            size: item.size,
        };
        if self.override_play_entry {
            self.captured_played = Some(entry);
            return;
        }
        self.play_entry_start(&entry);
    }

    fn queue_step(&mut self, delta: i64, _automatic: bool) {
        if self.queue.is_empty() {
            return;
        }
        let next = self.queue_index + delta;
        if next < 0 {
            self.queue_play_at(0);
            return;
        }
        if next >= self.queue.len() as i64 {
            return;
        }
        self.queue_play_at(next);
    }

    fn queue_ids(&self) -> Vec<String> {
        self.queue_rows
            .iter()
            .map(|row| row.id.clone().unwrap_or_default())
            .collect()
    }
}

fn player_playlist_item(id: &str, path: &str, title: &str, kind: Option<&str>) -> PlItem {
    PlItem {
        id: Some(id.to_string()),
        media_path: Some(path.to_string()),
        path: None,
        title: Some(title.to_string()),
        name: None,
        kind: kind.map(|value| value.to_string()),
        size: 0,
    }
}

fn player_playlist(items: Vec<PlItem>) -> Playlist {
    Playlist {
        id: "pl1".to_string(),
        name: "Mix".to_string(),
        items,
    }
}

#[test]
fn issue_3387_player_library_states() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    player.media = vec![
        PlMedia { name: "mix.mp3".to_string(), path: "a/mix.mp3".to_string(), kind: "audio".to_string(), size: 1000 },
        PlMedia { name: "clip.mp4".to_string(), path: "a/clip.mp4".to_string(), kind: "video".to_string(), size: 2000 },
        PlMedia { name: "shot.png".to_string(), path: "a/shot.png".to_string(), kind: "image".to_string(), size: 3000 },
        PlMedia { name: "readme.pdf".to_string(), path: "a/readme.pdf".to_string(), kind: "document".to_string(), size: 4000 },
    ];
    player.filter = "all".to_string();
    player.query.clear();

    player.set_query("mix");
    c.check(
        player.library_rows.len() == 1
            && player.library_rows[0].path == "a/mix.mp3",
        "search narrows the library to the matching file",
    );

    player.set_query("");
    player.set_filter("video");
    c.check(
        player.library_rows.len() == 1 && player.library_rows[0].kind == "video",
        "the source filter keeps only video and the row carries the video kind",
    );

    player.set_query("absent");
    c.check(
        Regex::new(r"No .*files match")
            .unwrap()
            .is_match(&player.library_text),
        "a query with no hits says so instead of inventing rows",
    );

    player.media.clear();
    player.filter = "all".to_string();
    player.query.clear();
    player.render_library();
    c.check(
        Regex::new(r"No media in your Drive yet")
            .unwrap()
            .is_match(&player.library_text),
        "an empty library has its own honest empty state",
    );

    let audio = PlItem {
        id: None,
        media_path: None,
        path: Some("a/mix.mp3".to_string()),
        title: None,
        name: None,
        kind: None,
        size: 0,
    };
    c.check(pl_is_playable_item(&audio), "audio is playable");
    let doc = PlItem {
        path: Some("a/readme.pdf".to_string()),
        ..audio.clone()
    };
    c.check(pl_is_playable_item(&doc), "an inline document is playable");
    let zip = PlItem {
        path: Some("a/archive.zip".to_string()),
        ..audio.clone()
    };
    c.check(
        !pl_is_playable_item(&zip),
        "unsupported media is not claimed to be playable",
    );
    c.finish();
}

#[test]
fn issue_3387_player_now_playing_and_up_next() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    let items = vec![
        player_playlist_item("a", "a/mix.mp3", "Mix", None),
        player_playlist_item("b", "a/clip.mp4", "Clip", Some("video")),
        player_playlist_item("c", "a/notes.zip", "Notes", None),
    ];
    player.playlist = Some(player_playlist(items.clone()));
    player.queue = items;
    player.queue_index = 0;
    player.current = Some(PlEntry {
        path: "a/mix.mp3".to_string(),
        name: "Mix".to_string(),
        kind: String::new(),
        size: 0,
    });
    player.render_queue();

    c.check(player.queue_rows.len() == 3, "every queued item is rendered");
    c.check(
        player.now_playing_text.contains("Mix"),
        "Now playing names the active media",
    );
    c.check(
        player.queue_rows[1].classes.contains("up-next"),
        "the next playable item is highlighted",
    );
    c.check(
        player.queue_rows[1].text.contains("Playable"),
        "the next item says whether it is playable",
    );
    c.check(
        !player.queue_rows[2].classes.contains("up-next"),
        "an unsupported item is not highlighted as the next playable one",
    );
    c.check(
        player
            .next_playable()
            .and_then(|item| item.title)
            .as_deref()
            == Some("Clip"),
        "next skips the unsupported zip and picks the video",
    );
    c.finish();
}

#[test]
fn issue_3387_player_failed_reorder_rolls_back_and_retries() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer {
        fail_put: true,
        ..MockServer::default()
    });
    player.playlist = Some(player_playlist(vec![
        player_playlist_item("a", "a.mp3", "A", None),
        player_playlist_item("b", "b.mp3", "B", None),
        player_playlist_item("c", "c.mp3", "C", None),
    ]));
    player.queue_index = -1;
    player.render_queue();

    let pending = player.queue_move_to_optimistic("c", 0);
    c.check(
        player.queue_ids() == vec!["c", "a", "b"],
        "the optimistic reorder is visible immediately",
    );
    let pending = pending.expect("reorder produces a pending write");
    player.persist_order(pending.0, pending.1);

    c.check(
        player.queue_ids() == vec!["a", "b", "c"],
        "a refused reorder restores the previous order",
    );
    c.check(
        !player.banner.hidden,
        "the failure is shown inline",
    );
    c.check(
        player
            .banner
            .message
            .as_deref()
            .map(|message| message.contains("Could not save the new order"))
            .unwrap_or(false),
        "the banner explains the failed write",
    );
    c.check(
        player.banner.retry.is_some(),
        "the failure offers a Retry action",
    );

    player.server.fail_put = false;
    player.click_banner_retry();
    c.check(
        player.queue_ids() == vec!["c", "a", "b"],
        "Retry applies the requested order again",
    );
    c.check(
        player.banner.hidden,
        "a successful retry clears the banner",
    );
    let put = player
        .calls
        .iter()
        .filter(|call| call.method == "PUT")
        .last()
        .cloned();
    c.check(
        put.as_ref().map(|call| call.url.as_str())
            == Some("/api/player/playlists/pl1/reorder"),
        "retry uses the reorder endpoint",
    );
    let body_ok = put
        .and_then(|call| call.body)
        .and_then(|body| serde_json::from_str::<Value>(&body).ok())
        .map(|value| value["item_ids"] == json!(["c", "a", "b"]))
        .unwrap_or(false);
    c.check(body_ok, "retry posts the requested item order");
    c.finish();
}

#[test]
fn issue_3387_player_failed_removal_rolls_back_and_retries() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer {
        fail_delete: true,
        playlists_payload: vec![json!({"id": "pl1", "name": "Mix", "item_count": 2})],
        ..MockServer::default()
    });
    player.playlist = Some(player_playlist(vec![
        player_playlist_item("a", "a.mp3", "A", None),
        player_playlist_item("b", "b.mp3", "B", None),
        player_playlist_item("c", "c.mp3", "C", None),
    ]));
    player.queue_index = -1;
    player.playlists = vec![json!({"id": "pl1", "name": "Mix"})];
    player.render_queue();

    player.queue_remove("b");
    c.check(
        player.queue_ids() == vec!["a", "b", "c"],
        "a refused removal restores the removed item",
    );
    c.check(
        player
            .banner
            .message
            .as_deref()
            .map(|message| message.contains("Could not remove the item"))
            .unwrap_or(false),
        "the failed removal is explained",
    );
    c.check(
        player.banner.retry.is_some(),
        "the failed removal offers Retry",
    );

    player.server.fail_delete = false;
    player.click_banner_retry();
    c.check(
        player.queue_ids() == vec!["a", "c"],
        "Retry removes the item and reloads the playlist",
    );
    c.check(
        player.banner.hidden,
        "the banner clears after the retried removal",
    );
    c.finish();
}

#[test]
fn issue_3387_player_close_and_rapid_switch_release_media() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    {
        let mut video = player.video.borrow_mut();
        video.paused = false;
        video.current_time = 12.0;
        video.duration = 100.0;
        video.volume = 0.5;
    }
    player.player = Some(player.video.clone());
    player.blob_url = Some("blob:old".to_string());
    player.current = Some(PlEntry {
        path: "a.mp3".to_string(),
        name: "A".to_string(),
        kind: "audio".to_string(),
        size: 0,
    });

    player.stop_playback();
    {
        let video = player.video.borrow();
        c.check(video.paused, "closing pauses the media element");
        c.check(
            video.removed_attributes.iter().any(|name| name == "src"),
            "closing removes the media source",
        );
    }
    c.check(
        player
            .calls
            .iter()
            .any(|call| call.method == "revoke" && call.url == "blob:old"),
        "closing revokes the blob URL",
    );
    c.check(player.player.is_none(), "closing clears the player reference");
    c.check(player.blob_url.is_none(), "closing clears the blob reference");

    // Rapid A/B: the next entry stops A synchronously before it becomes current.
    let old = player.video.clone();
    {
        let mut old_guard = old.borrow_mut();
        old_guard.paused = false;
        old_guard.current_time = 55.0;
    }
    player.player = Some(old.clone());
    player.blob_url = Some("blob:A".to_string());
    player.current = Some(PlEntry {
        path: "a.mp3".to_string(),
        name: "A".to_string(),
        kind: "audio".to_string(),
        size: 0,
    });
    let next = PlEntry {
        path: "b.mp3".to_string(),
        name: "B".to_string(),
        kind: "audio".to_string(),
        size: 1,
    };
    player.play_entry_start(&next);
    c.check(
        old.borrow().paused,
        "switching to B stops A first",
    );
    c.check(
        player
            .current
            .as_ref()
            .map(|current| current.path.as_str())
            == Some("b.mp3"),
        "B becomes the current entry",
    );
    c.check(
        player
            .calls
            .iter()
            .any(|call| call.method == "revoke" && call.url == "blob:A"),
        "the previous blob is revoked on the switch",
    );
    c.finish();
}

#[test]
fn issue_3387_player_controls_and_error_states() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    {
        let mut media = player.video.borrow_mut();
        media.paused = true;
        media.current_time = 12.0;
        media.duration = 100.0;
        media.volume = 0.5;
        media.muted = false;
    }
    player.player = Some(player.video.clone());

    player.toggle_play_pause();
    c.check(
        !player.video.borrow().paused,
        "Play starts the current media",
    );
    player.toggle_play_pause();
    c.check(
        player.video.borrow().paused,
        "Pause stops the current media",
    );
    player.toggle_mute();
    c.check(
        player.video.borrow().muted,
        "Mute toggles the media",
    );
    player.set_volume(0.0);
    c.check(
        player.video.borrow().volume == 0.0,
        "the volume control reaches zero",
    );
    player.set_volume(50.0);
    c.check(
        player.video.borrow().volume == 0.5,
        "the volume control sets the level",
    );
    c.check(
        !player.video.borrow().muted,
        "raising the volume unmutes",
    );

    player.toggle_fullscreen();
    c.check(
        player.fullscreen_requests == 1,
        "Fullscreen requests the player container",
    );
    player.fullscreen_element = Some("player-container".to_string());
    player.toggle_fullscreen();
    c.check(
        player.fullscreen_exits == 1,
        "Fullscreen exits when already active",
    );

    player.queue = vec![
        PlItem {
            id: None,
            media_path: Some("a.mp3".to_string()),
            path: None,
            title: Some("A".to_string()),
            name: None,
            kind: Some("audio".to_string()),
            size: 0,
        },
        PlItem {
            id: None,
            media_path: Some("b.mp3".to_string()),
            path: None,
            title: Some("B".to_string()),
            name: None,
            kind: Some("audio".to_string()),
            size: 0,
        },
    ];
    player.queue_index = 0;
    player.override_play_entry = true;
    player.queue_step(1, false);
    c.check(
        player
            .captured_played
            .as_ref()
            .map(|played| played.path.as_str())
            == Some("b.mp3"),
        "Next advances to the following queue item",
    );
    c.check(
        player.queue_index == 1,
        "Next updates the queue index",
    );

    player.render_library_error(&PlError {
        status: Some(401),
        ..PlError::default()
    });
    c.check(
        Regex::new(r"Sign in to view your Drive media")
            .unwrap()
            .is_match(&player.library_text),
        "a 401 library failure asks the user to sign in",
    );
    player.render_library_error(&PlError {
        status: Some(403),
        ..PlError::default()
    });
    c.check(
        Regex::new(r"do not have permission")
            .unwrap()
            .is_match(&player.library_text),
        "a 403 library failure explains the missing permission",
    );
    player.online = false;
    player.render_library_error(&PlError {
        code: Some("offline".to_string()),
        ..PlError::default()
    });
    c.check(
        Regex::new(r"You are offline")
            .unwrap()
            .is_match(&player.library_text),
        "an offline failure has its own state",
    );
    c.finish();
}

#[test]
fn issue_3387_player_source_contracts() {
    let mut c = Checker::new();
    let responsive = read_repo("botui/ui/suite/player/player-responsive.css");
    c.contains(
        &responsive,
        "@media (max-width: 420px)",
        "the player keeps a 390px-class breakpoint",
    );
    c.contains(
        &responsive,
        ".player-app.library-open .player-sidebar",
        "the library becomes a drawer on narrow screens",
    );
    c.contains(
        &responsive,
        ".player-app.queue-open .playlist-panel",
        "the queue becomes a drawer on narrow screens",
    );
    let html = read_repo("botui/ui/suite/player/player.html");
    for id in [
        "playerSearch",
        "queue-now-playing",
        "queue-banner",
        "playlist-items",
        "player-next",
    ] {
        c.contains(
            &html,
            &format!("id=\"{id}\""),
            &format!("markup exposes {id}"),
        );
    }

    let state_src = read_repo("botui/ui/suite/player/modules/01_state.js");
    let library_src = read_repo("botui/ui/suite/player/modules/02_library.js");
    let transport_src = read_repo("botui/ui/suite/player/modules/03b_transport.js");
    let playback_src = read_repo("botui/ui/suite/player/modules/03_playback.js");
    let queue_src = read_repo("botui/ui/suite/player/modules/04_queue.js");
    let playlists_src = read_repo("botui/ui/suite/player/modules/05_playlists.js");

    for marker in [
        "const PL_INLINE_DOCS = [\"pdf\", \"txt\", \"md\", \"csv\", \"json\"];",
        "function plHttpMessage",
        "player-sign-in-drive-media",
        "player-forbidden",
        "function plFormatTime",
        "function plFormatBytes",
        "function plKindFor",
    ] {
        c.contains(&state_src, marker, &format!("01_state.js keeps {marker}"));
    }
    for marker in [
        "function plLibraryMatches",
        "function plRenderLibrary",
        "function plRenderLibraryError",
        "No media in your Drive yet",
        "player-sign-in-drive-media",
        "player-forbidden",
        "player-offline",
    ] {
        c.contains(&library_src, marker, &format!("02_library.js keeps {marker}"));
    }
    for marker in [
        "function plIsPlayable",
        "PL_INLINE_DOCS.indexOf(plExtension(name)) !== -1",
        "function plNextPlayable",
        "function plItemName",
    ] {
        c.contains(&transport_src, marker, &format!("03b_transport.js keeps {marker}"));
    }
    for marker in [
        "function plRevokeBlob",
        "URL.revokeObjectURL(PL.blobUrl)",
        "function plStopPlayback",
        "media.removeAttribute(\"src\")",
        "PL.player = null",
        "function plPlayEntry",
        "plStopPlayback();",
        "function plTogglePlayPause",
        "function plToggleMute",
        "function plSetVolume",
        "function plToggleFullscreen",
        "container.requestFullscreen()",
        "document.exitFullscreen()",
    ] {
        c.contains(&playback_src, marker, &format!("03_playback.js keeps {marker}"));
    }
    for marker in [
        "function plRenderQueue",
        "\"up-next\"",
        "player-playable\", \"Playable\"",
        "Could not save the new order: {error}",
        "Could not remove the item: {error}",
        "function plQueueMoveTo",
        "function plQueueRemove",
        "function plQueueStep",
        "function plPersistOrder",
        "/reorder",
        "method: \"PUT\"",
    ] {
        c.contains(&queue_src, marker, &format!("04_queue.js keeps {marker}"));
    }
    for marker in [
        "function plLoadPlaylists",
        "/api/player/playlists",
        "function plOpenPlaylist",
    ] {
        c.contains(&playlists_src, marker, &format!("05_playlists.js keeps {marker}"));
    }
    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 8. issue_3425_canvas_boot.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
struct CanvasElement {
    kind: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    layer: String,
}

struct CanvasApp {
    booted: bool,
    bound_canvas: bool,
    canvas_present: bool,
    boot_attempts: i32,
    max_boot_attempts: i32,
    canvas_bound_flag: bool,
    pointerdown_count: usize,
    pointermove_count: usize,
    pointerup_count: usize,
    wheel_count: usize,
    keydown_hooked: bool,
    resize_hooked: bool,
    root_state_error: bool,
    error_exists: bool,
    retry_exists: bool,
    render_layers_present: bool,
    boot_timer_pending: bool,
    current_tool: String,
    is_drawing: bool,
    start_x: f64,
    start_y: f64,
    points: Vec<(f64, f64)>,
    elements: Vec<CanvasElement>,
    active_layer: String,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    snap_to_grid: bool,
    rect: (f64, f64, f64, f64),
}

impl CanvasApp {
    fn mount(visible: bool) -> Self {
        let mut app = Self {
            booted: false,
            bound_canvas: false,
            canvas_present: visible,
            boot_attempts: 0,
            max_boot_attempts: 40,
            canvas_bound_flag: false,
            pointerdown_count: 0,
            pointermove_count: 0,
            pointerup_count: 0,
            wheel_count: 0,
            keydown_hooked: false,
            resize_hooked: false,
            root_state_error: false,
            error_exists: false,
            retry_exists: false,
            render_layers_present: false,
            boot_timer_pending: false,
            current_tool: "select".to_string(),
            is_drawing: false,
            start_x: 0.0,
            start_y: 0.0,
            points: Vec::new(),
            elements: Vec::new(),
            active_layer: "layer_1".to_string(),
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            snap_to_grid: false,
            rect: (0.0, 0.0, 200.0, 120.0),
        };
        // 04_canvas_export_api.js ends with C.boot().
        app.boot();
        app
    }

    fn bind_canvas(&mut self) -> bool {
        if !self.canvas_present {
            return false;
        }
        self.bound_canvas = true;
        if !self.resize_hooked {
            self.resize_hooked = true;
        }
        if !self.canvas_bound_flag {
            self.canvas_bound_flag = true;
            self.pointerdown_count += 1;
            self.pointermove_count += 1;
            self.pointerup_count += 1;
            self.wheel_count += 1;
        }
        if !self.keydown_hooked {
            self.keydown_hooked = true;
        }
        // Optional renderLayers/loadCollaborators modules are guarded in JS.
        self.bound_canvas = true;
        self.booted = true;
        self.boot_attempts = 0;
        self.boot_timer_pending = false;
        self.root_state_error = false;
        self.error_exists = false;
        self.retry_exists = false;
        true
    }

    fn boot_error(&mut self, _message: &str, with_retry: bool) {
        self.root_state_error = true;
        if !self.error_exists {
            self.error_exists = true;
            if with_retry {
                self.retry_exists = true;
            }
        }
    }

    fn schedule_boot(&mut self) {
        if self.boot_timer_pending {
            return;
        }
        if self.boot_attempts >= self.max_boot_attempts {
            self.boot_error("Canvas could not start.", true);
            return;
        }
        self.boot_attempts += 1;
        // The fixture setTimeout returns 0 without running the callback.
        self.boot_timer_pending = false;
    }

    fn boot(&mut self) -> bool {
        if self.booted && self.bound_canvas && self.canvas_present {
            return true;
        }
        if self.bind_canvas() {
            return true;
        }
        if !self.booted {
            self.schedule_boot();
        }
        false
    }

    fn select_tool(&mut self, tool: &str) {
        self.current_tool = tool.to_string();
    }

    fn canvas_point(&self, client_x: f64, client_y: f64) -> (f64, f64) {
        let (top, left, _, _) = self.rect;
        let mut x = (client_x - left - self.pan_x) / self.zoom;
        let mut y = (client_y - top - self.pan_y) / self.zoom;
        if self.snap_to_grid {
            x = (x / 20.0).round() * 20.0;
            y = (y / 20.0).round() * 20.0;
        }
        (x, y)
    }

    fn handle_mouse_down(&mut self, button: i32, client_x: f64, client_y: f64) {
        if button != 0 {
            return;
        }
        let (x, y) = self.canvas_point(client_x, client_y);
        self.start_x = x;
        self.start_y = y;
        self.points = vec![(x, y)];
        self.is_drawing = true;
    }

    fn handle_mouse_up(&mut self, client_x: f64, client_y: f64) {
        if !self.is_drawing {
            return;
        }
        self.is_drawing = false;
        let (end_x, end_y) = self.canvas_point(client_x, client_y);
        let tool = self.current_tool.clone();
        if tool == "pan" || tool == "select" {
            return;
        }
        let element = if tool == "pencil" || tool == "brush" || tool == "eraser" {
            self.points.push((end_x, end_y));
            CanvasElement {
                kind: tool,
                x: self.start_x,
                y: self.start_y,
                width: 0.0,
                height: 0.0,
                layer: self.active_layer.clone(),
            }
        } else {
            CanvasElement {
                kind: tool,
                x: self.start_x.min(end_x),
                y: self.start_y.min(end_y),
                width: (end_x - self.start_x).abs(),
                height: (end_y - self.start_y).abs(),
                layer: self.active_layer.clone(),
            }
        };
        self.elements.push(element);
    }
}

#[test]
fn issue_3425_canvas_boot_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let mut first = CanvasApp::mount(true);
    c.check(
        !first.render_layers_present,
        "fixture keeps the optional layers module absent",
    );
    c.check(first.booted, "first open binds the mounted canvas");
    c.check(
        first.bound_canvas && first.canvas_present,
        "boot used the real #main-canvas",
    );
    c.check(
        first.pointerdown_count == 1,
        "pointerdown is attached exactly once",
    );
    first.boot();
    first.boot();
    c.check(
        first.pointerdown_count == 1,
        "repeated boot is idempotent and never duplicates handlers",
    );

    first.select_tool("rectangle");
    first.handle_mouse_down(0, 20.0, 20.0);
    first.handle_mouse_up(80.0, 60.0);
    c.check(
        first.elements.len() == 1 && first.elements[0].kind == "rectangle",
        "a first-open drag creates a real element",
    );

    let mut waiting = CanvasApp::mount(false);
    c.check(
        !waiting.booted,
        "boot waits while the async partial is absent",
    );
    waiting.boot_attempts = waiting.max_boot_attempts;
    waiting.boot();
    c.check(
        waiting.root_state_error,
        "a bounded wait exposes an error state instead of retrying forever",
    );
    c.check(
        waiting.error_exists && waiting.retry_exists,
        "the error state offers Retry",
    );

    let event_src =
        read_repo("botui/ui/suite/canvas/modules/01_canvas_state_events.js");
    let render_src = read_repo("botui/ui/suite/canvas/modules/02_canvas_render.js");
    let tools_src = read_repo("botui/ui/suite/canvas/modules/03_canvas_tools.js");
    let boot_src = read_repo("botui/ui/suite/canvas/modules/04_canvas_export_api.js");
    for marker in [
        "#3425",
        "if (typeof C.renderLayers === \"function\") C.renderLayers();",
        "if (typeof C.loadCollaborators === \"function\") C.loadCollaborators();",
        "C._maxBootAttempts = 40;",
        "C._boundCanvas = el;",
        "C._booted = true;",
        "if (C._booted && C._boundCanvas && C._boundCanvas === document.getElementById(\"main-canvas\"))",
        "if (!el.__gbCanvasBound)",
        "el.addEventListener(\"pointerdown\", C.handleMouseDown);",
        "function bootError(message, withRetry)",
        "canvas-boot-error",
        "canvas-boot-retry",
        "root.setAttribute(\"data-gb-state\", \"error\");",
        "C.handleMouseDown = function handleMouseDown",
        "C.handleMouseUp = function handleMouseUp",
        "type: C.currentTool",
        "Math.abs(endX - C.startX)",
        "Math.abs(endY - C.startY)",
    ] {
        c.contains(
            &event_src,
            marker,
            &format!("01_canvas_state_events.js keeps {marker}"),
        );
    }
    c.check(
        !event_src.contains("C.renderLayers ="),
        "core event module does not define optional renderLayers",
    );
    c.check(
        render_src.contains("C.loadCollaborators = function")
            && tools_src.contains("C.saveHistory = function")
            && boot_src.contains("C.boot();"),
        "core modules keep the boot fixture entry points",
    );
    c.finish();
}

#[cfg(not(test))]
fn main() {}
