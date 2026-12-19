//! Offline static audit of the #2499 structured-KB projection.
//!
//! Source-text checks only: no cargo, no network, no browser. Every assertion
//! is non-vacuous: a missing struct, function or test makes it FAIL rather than
//! pass. `--root` (or `KB_PROJECTION_AUDIT_ROOT`) allows a source-copy override.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::{env, fs, process::ExitCode};

const FILES: [(&str, &str); 7] = [
    ("chunk", "botserver/crates/botcore/src/kb/structured/chunk.rs"),
    ("upsert", "botserver/crates/botcore/src/kb/structured/upsert.rs"),
    ("citation", "botserver/crates/botcore/src/kb/structured/citation.rs"),
    ("vector_index", "botserver/crates/botcore/src/kb/structured/vector_index.rs"),
    ("adapter", "botserver/crates/botcore/src/kb/structured/vector_index/adapter.rs"),
    ("state", "botserver/crates/botdocs/src/state.rs"),
    ("crud", "botserver/crates/botdocs/src/handlers_api/crud.rs"),
];

const CITATION_TESTS: [(&str, &str); 5] = [
    ("source_ref_address_includes_page_when_present", "page duplication regression"),
    ("source_ref_address_formats_every_kind_without_page", "address formats"),
    ("source_ref_address_appends_page_for_every_kind", "address formats"),
    ("citation_label_is_locale_neutral", "locale neutrality"),
    ("citation_label_preserves_version_verbatim", "version verbatim"),
];

struct Audit {
    results: Vec<(String, bool, String)>,
}

impl Audit {
    fn new() -> Self {
        Self { results: Vec::new() }
    }

    fn check(&mut self, name: impl Into<String>, ok: bool, detail: impl Into<String>) {
        self.results.push((name.into(), ok, detail.into()));
    }

    fn passed(&self) -> usize {
        self.results.iter().filter(|(_, ok, _)| *ok).count()
    }

    fn report(&self) -> ExitCode {
        for (name, ok, detail) in &self.results {
            let status = if *ok { "PASS" } else { "FAIL" };
            if detail.is_empty() { println!("{status} {name}"); } else { println!("{status} {name} — {detail}"); }
        }
        println!("{}/{} assertions passed", self.passed(), self.results.len());
        if self.passed() == self.results.len() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }
}

fn format_py_list(items: &[String]) -> String {
    let rendered: Vec<String> = items.iter().map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'"))).collect();
    format!("[{}]", rendered.join(", "))
}

fn format_optional_fields(fields: &Option<Vec<String>>) -> String {
    match fields { Some(values) => format_py_list(values), None => "None".to_string() }
}

fn load_sources(root: &Path) -> (BTreeMap<&'static str, String>, Vec<String>) {
    let mut texts = BTreeMap::new();
    let mut missing = Vec::new();
    for (key, relative) in FILES {
        match fs::read_to_string(root.join(relative)) {
            Ok(text) => { texts.insert(key, text); }
            Err(_) => { texts.insert(key, String::new()); missing.push(relative.to_string()); }
        }
    }
    (texts, missing)
}

fn fn_body<'a>(text: &'a str, signature: &str) -> Result<(Option<&'a str>, Option<&'a str>), regex::Error> {
    let pattern = format!("(?s){signature}");
    let re = Regex::new(&pattern)?;
    let Some(matched) = re.find(text) else { return Ok((None, None)); };
    let opening = matched.end().saturating_sub(1);
    let mut depth = 0i32;
    for (index, byte) in text.bytes().enumerate().skip(opening) {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    let body = text.get(opening + 1..index).unwrap_or("");
                    let signature_text = text.get(matched.start()..matched.end()).unwrap_or("");
                    return Ok((Some(body), Some(signature_text)));
                }
            }
            _ => {}
        }
    }
    let signature_text = text.get(matched.start()..matched.end()).unwrap_or("");
    Ok((None, Some(signature_text)))
}

fn struct_fields(text: &str, name: &str) -> Result<Option<Vec<String>>, regex::Error> {
    let pattern = format!("(?s)pub struct {}\\b.*?\\{{(.*?)\\n\\}}", regex::escape(name));
    let re = Regex::new(&pattern)?;
    let Some(captures) = re.captures(text) else { return Ok(None); };
    let Some(inner) = captures.get(1) else { return Ok(None); };
    let field_re = Regex::new(r"(?m)^\s*pub\s+([A-Za-z_]\w*)\s*:")?;
    let fields = field_re.captures_iter(inner.as_str()).filter_map(|caps| caps.get(1).map(|found| found.as_str().to_string())).collect();
    Ok(Some(fields))
}

fn same_set(fields: &[String], expected: &[&str]) -> bool {
    let actual: BTreeSet<&str> = fields.iter().map(String::as_str).collect();
    let expected: BTreeSet<&str> = expected.iter().copied().collect();
    actual == expected
}

fn audit_acl_order(audit: &mut Audit, chunk: &str) -> Result<(), regex::Error> {
    let (body, _) = fn_body(chunk, r"pub fn allows\b.*?\{")?;
    let Some(body) = body else {
        audit.check("acl_fail_closed_tenant_first", false, "AclMetadata::allows body not found");
        return Ok(());
    };
    let tenant_re = Regex::new(r"(?s)if\s+self\.tenant_id\s*!=\s*Self::tenant_of\(user\)\s*\{\s*return false;\s*\}")?;
    let public_re = Regex::new(r"if\s+self\.is_public\s*\{")?;
    let tenant = tenant_re.find(body);
    let public = public_re.find(body);
    let mut allow_lists = Vec::new();
    for field in ["allowed_users", "allowed_roles", "allowed_groups"] {
        allow_lists.push(Regex::new(&format!(r"\b{}\b", regex::escape(field)))?.find(body));
    }
    let ok = if let (Some(tenant), Some(public)) = (tenant, public) {
        let lists_ok = allow_lists.iter().all(|item| match item {
            Some(found) => tenant.start() < found.start(),
            None => false,
        });
        tenant.start() < public.start() && lists_ok
    } else {
        false
    };
    let detail = if ok { "tenant denial precedes public branch and every allow-list" } else { "tenant mismatch must deny BEFORE is_public / allow-list branches" };
    audit.check("acl_fail_closed_tenant_first", ok, detail);
    Ok(())
}

fn audit_payload_shapes(audit: &mut Audit, texts: &BTreeMap<&'static str, String>) -> Result<(), regex::Error> {
    let upsert = texts.get("upsert").map_or("", String::as_str);
    let fields = struct_fields(upsert, "UpsertPoint")?;
    let ok = matches!(&fields, Some(values) if same_set(values, &["id", "vector", "payload"]));
    audit.check("upsert_point_no_content_field", ok, format!("fields={}", format_optional_fields(&fields)));

    let adapter = texts.get("adapter").map_or("", String::as_str);
    let fields = struct_fields(adapter, "QdrantPayload")?;
    let ok = match &fields {
        Some(values) => {
            same_set(values, &["stable_id", "tenant_id", "document_path", "section", "citation", "acl"])
                && values.iter().any(|field| field == "citation")
                && values.iter().any(|field| field == "acl")
                && !values.iter().any(|field| field == "content")
        }
        None => false,
    };
    audit.check("qdrant_payload_citation_acl_no_content", ok, format!("fields={}", format_optional_fields(&fields)));

    let vector_index = texts.get("vector_index").map_or("", String::as_str);
    let fields = struct_fields(vector_index, "SearchHit")?;
    let ok = match &fields {
        Some(values) => {
            same_set(values, &["id", "source", "section", "score"])
                && !values.iter().any(|field| field == "content")
        }
        None => false,
    };
    audit.check("search_hit_citation_only", ok, format!("fields={}", format_optional_fields(&fields)));
    Ok(())
}

fn audit_search_filter_order(audit: &mut Audit, vector_index: &str) -> Result<(), regex::Error> {
    let (body, _) = fn_body(vector_index, r"pub fn search\b.*?\{")?;
    let Some(body) = body else {
        audit.check("search_tenant_then_acl_before_scoring", false, "InMemoryKbIndex::search body not found");
        return Ok(());
    };
    let tenant_re = Regex::new(r"organization\.as_deref\(\)\s*==\s*Some\(point\.tenant_id\.as_str\(\)\)")?;
    let acl_re = Regex::new(r"point\.acl\.allows\(user\)")?;
    let score_re = Regex::new(r"\bcosine\(query_embedding")?;
    let ok = if let (Some(tenant), Some(acl), Some(score)) = (tenant_re.find(body), acl_re.find(body), score_re.find(body)) {
        body.matches(".filter(").count() >= 2 && tenant.start() < acl.start() && acl.start() < score.start()
    } else {
        false
    };
    let detail = if ok { "tenant filter -> acl.allows(user) filter -> cosine scoring" } else { "search must filter tenant, then allows(user), BEFORE scoring" };
    audit.check("search_tenant_then_acl_before_scoring", ok, detail);
    Ok(())
}

fn find_from(haystack: &str, needle: &str, start: i64) -> i64 {
    if start < 0 { return -1; }
    match haystack.get(start as usize..).and_then(|rest| rest.find(needle)) {
        Some(offset) => offset as i64 + start,
        None => -1,
    }
}

fn audit_save_hooks(audit: &mut Audit, texts: &BTreeMap<&'static str, String>) -> Result<(), regex::Error> {
    let crud = texts.get("crud").map_or("", String::as_str);
    let mut hooked = Vec::new();
    let mut bad = Vec::new();
    for name in ["handle_docs_save", "handle_create_document", "handle_save_document"] {
        let pattern = format!(r"pub async fn {name}\b.*?\{{");
        let (body, _) = fn_body(crud, &pattern)?;
        let Some(body) = body.filter(|text| text.contains("project_to_kb")) else {
            bad.push(format!("{name}:no-hook"));
            continue;
        };
        let save = body.find("save_document_to_drive").map_or(-1, |i| i as i64);
        let hook = body.find("project_to_kb").map_or(-1, |i| i as i64);
        let error = find_from(body, "return Err", save);
        if !(0 <= save && save < error && error < hook) {
            bad.push(format!("{name}:hook-before-save-success"));
        } else {
            hooked.push(name.to_string());
        }
    }
    let ok = hooked.len() == 3 && bad.is_empty();
    let detail = if ok {
        format!("3 successful-save paths: {}", hooked.join(","))
    } else {
        format!("bad={}", format_py_list(if !bad.is_empty() { bad.as_slice() } else { hooked.as_slice() }))
    };
    audit.check("project_to_kb_on_three_successful_saves", ok, detail);

    let state = texts.get("state").map_or("", String::as_str);
    let (body, signature) = fn_body(state, r"pub fn project_to_kb\b.*?\{")?;
    let Some(body) = body else {
        audit.check("project_to_kb_log_and_continue", false, "project_to_kb body not found");
        return Ok(());
    };
    let guard_re = Regex::new(r"if\s+let\s+Err\(e\)\s*=\s*\(self\.kb_indexer\)\(points\)")?;
    let warn_re = Regex::new(r"log::warn!\(")?;
    let guard = guard_re.find(body);
    let warn = warn_re.find(body);
    let signature_ok = matches!(signature, Some(text) if !text.contains("Result"));
    let ok = signature_ok
        && matches!((guard, warn), (Some(guard), Some(warn)) if guard.start() < warn.start())
        && !body.contains("return Err")
        && !body.contains("unwrap");
    let detail = if ok { "indexer error logged with warn!, save returns unit" } else { "projection failure must be logged and swallowed, not returned" };
    audit.check("project_to_kb_log_and_continue", ok, detail);
    Ok(())
}

fn audit_stable_ids(audit: &mut Audit, texts: &BTreeMap<&'static str, String>) {
    let chunk = texts.get("chunk").map_or("", String::as_str);
    let upsert = texts.get("upsert").map_or("", String::as_str);
    let ok = chunk.contains("pub fn stable_id(")
        && upsert.contains("id: self.point_id()")
        && upsert.contains("self.id.clone()");
    let detail = if ok { "stable_id() -> point_id() -> UpsertPoint.id" } else { "stable id chain broken" };
    audit.check("stable_id_flows_to_upsert_point", ok, detail);
}

fn audit_citation_tests(audit: &mut Audit, citation: &str) -> Result<(), regex::Error> {
    for (name, category) in CITATION_TESTS {
        let pattern = format!(r"fn\s+{}\s*\(", regex::escape(name));
        let ok = Regex::new(&pattern)?.is_match(citation);
        audit.check(format!("test_{name}"), ok, category);
    }
    Ok(())
}

fn run_audits(texts: &BTreeMap<&'static str, String>, missing: &[String]) -> Result<Audit, regex::Error> {
    let mut audit = Audit::new();
    let missing_detail = if missing.is_empty() {
        "7 files".to_string()
    } else {
        format!("missing={}", format_py_list(missing))
    };
    audit.check("source_files_present", missing.is_empty(), missing_detail);
    audit_acl_order(&mut audit, texts.get("chunk").map_or("", String::as_str))?;
    audit_payload_shapes(&mut audit, texts)?;
    audit_search_filter_order(&mut audit, texts.get("vector_index").map_or("", String::as_str))?;
    audit_save_hooks(&mut audit, texts)?;
    audit_stable_ids(&mut audit, texts);
    audit_citation_tests(&mut audit, texts.get("citation").map_or("", String::as_str))?;
    Ok(audit)
}

fn good_fixture() -> BTreeMap<&'static str, String> {
    let mut texts = BTreeMap::new();
    texts.insert("chunk", "pub struct AclMetadata {}\nimpl AclMetadata {\n    pub fn allows(&self, user: &User) -> bool {\n        if self.tenant_id != Self::tenant_of(user) { return false; }\n        if self.is_public { return true; }\n        let _ = (&self.allowed_users, &self.allowed_roles, &self.allowed_groups);\n        true\n    }\n}\npub fn stable_id() -> String { String::new() }\n".to_string());
    texts.insert("upsert", "pub struct UpsertPoint {\n    pub id: String,\n    pub vector: Vec<f32>,\n    pub payload: Value,\n}\nfn point(&self) -> Self {\n    Self { id: self.point_id(), vector: Vec::new(), payload: self.id.clone() }\n}\n".to_string());
    texts.insert("adapter", "pub struct QdrantPayload {\n    pub stable_id: String,\n    pub tenant_id: String,\n    pub document_path: String,\n    pub section: String,\n    pub citation: Citation,\n    pub acl: AclMetadata,\n}\n".to_string());
    texts.insert("vector_index", "pub struct SearchHit {\n    pub id: String,\n    pub source: String,\n    pub section: String,\n    pub score: f32,\n}\npub fn search(&self, query_embedding: &[f32], organization: Option<&str>, user: &User) -> Vec<SearchHit> {\n    let tenant = organization.as_deref() == Some(point.tenant_id.as_str());\n    let acl = point.acl.allows(user);\n    let kept = points.filter(tenant).filter(acl);\n    let score = cosine(query_embedding, &point.vector);\n    Vec::new()\n}\n".to_string());
    texts.insert("state", "pub fn project_to_kb(&mut self, points: Vec<Point>) {\n    if let Err(e) = (self.kb_indexer)(points) {\n        log::warn!(\"kb projection failed: {e}\");\n    }\n}\n".to_string());
    texts.insert("crud", "pub async fn handle_docs_save(&mut self) { let saved = save_document_to_drive().await; if failed { return Err(Error::Save); } project_to_kb(saved); }\npub async fn handle_create_document(&mut self) { let saved = save_document_to_drive().await; if failed { return Err(Error::Save); } project_to_kb(saved); }\npub async fn handle_save_document(&mut self) { let saved = save_document_to_drive().await; if failed { return Err(Error::Save); } project_to_kb(saved); }\n".to_string());
    let mut citation = String::new();
    for (name, _) in CITATION_TESTS {
        citation.push_str(&format!("fn {name}() {{}}\n"));
    }
    texts.insert("citation", citation);
    texts
}

fn self_test() -> Result<bool, Box<dyn std::error::Error>> {
    let base = good_fixture();
    let audit = run_audits(&base, &[])?;
    let mut ok = true;
    if audit.results.len() != 14 || audit.passed() != audit.results.len() {
        let failed: Vec<&str> = audit.results.iter().filter(|(_, passed, _)| !passed).map(|(name, _, _)| name.as_str()).collect();
        eprintln!("check_kb_projection_audit --self-test: FAIL — good fixture failed: {failed:?}");
        ok = false;
    }
    let mutations = [
        ("chunk", "        if self.tenant_id != Self::tenant_of(user) { return false; }\n", "", "acl_fail_closed_tenant_first"),
        ("upsert", "    pub payload: Value,\n}", "    pub payload: Value,\n    pub content: String,\n}", "upsert_point_no_content_field"),
        ("vector_index", "points.filter(tenant).filter(acl)", "points.filter(tenant)", "search_tenant_then_acl_before_scoring"),
        ("crud", "project_to_kb", "project_elsewhere", "project_to_kb_on_three_successful_saves"),
        ("state", "log::warn!", "log::error!", "project_to_kb_log_and_continue"),
        ("upsert", "self.id.clone()", "self.id.to_string()", "stable_id_flows_to_upsert_point"),
        ("citation", "fn source_ref_address_includes_page_when_present(", "fn renamed(", "test_source_ref_address_includes_page_when_present"),
    ];
    for (key, from, to, expected) in mutations {
        let mut texts = base.clone();
        if let Some(text) = texts.get_mut(key) { *text = text.replace(from, to); }
        let audit = run_audits(&texts, &[])?;
        if !audit.results.iter().any(|(name, passed, _)| name == expected && !passed) {
            eprintln!("check_kb_projection_audit --self-test: FAIL — mutation did not trip {expected}");
            ok = false;
        }
    }
    if ok { println!("check_kb_projection_audit --self-test: OK"); }
    Ok(ok)
}

fn expand_user(raw: &str) -> PathBuf {
    if let Ok(home) = env::var("HOME") {
        if !home.is_empty() && raw == "~" { return PathBuf::from(home); }
        if !home.is_empty() {
            if let Some(rest) = raw.strip_prefix("~/") { return PathBuf::from(home).join(rest); }
        }
    }
    PathBuf::from(raw)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => { result.pop(); }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

fn resolve_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() { path.to_path_buf() } else {
        match env::current_dir() { Ok(cwd) => cwd.join(path), Err(_) => path.to_path_buf() }
    };
    match fs::canonicalize(&absolute) { Ok(canonical) => canonical, Err(_) => normalize_path(&absolute) }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root_arg: Option<String> = None;
    let mut selftest = false;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--self-test" => selftest = true,
            "-h" | "--help" => {
                println!("usage: check-kb-projection-audit [-h] [--root ROOT] [--self-test]");
                return Ok(ExitCode::SUCCESS);
            }
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root_arg = Some(value.clone()),
                    None => {
                        eprintln!("check-kb-projection-audit: error: argument --root: expected one argument");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            _ if arg.starts_with("--root=") => root_arg = Some(arg["--root=".len()..].to_string()),
            other => {
                eprintln!("check-kb-projection-audit: error: unrecognized arguments: {other}");
                return Ok(ExitCode::from(2));
            }
        }
        index += 1;
    }
    if selftest {
        return Ok(if self_test()? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw_root = match root_arg {
        Some(value) if !value.is_empty() => Some(value),
        _ => env::var("KB_PROJECTION_AUDIT_ROOT").ok().filter(|value| !value.is_empty()),
    };
    let root = match raw_root {
        Some(value) => resolve_path(&expand_user(&value)),
        None => resolve_path(&default_root),
    };
    let (texts, missing) = load_sources(&root);
    let audit = run_audits(&texts, &missing)?;
    println!("root: {}", root.display());
    Ok(audit.report())
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-kb-projection-audit: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_test_passes() -> Result<(), Box<dyn std::error::Error>> {
        assert!(self_test()?);
        Ok(())
    }
}
