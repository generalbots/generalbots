//! Offline static audit of the office-suite enterprise surface (#2476).
//!
//! Port of scripts/check_office_enterprise_audit.py. Read-only guard: never
//! builds, starts a server, contacts the network or drives a browser. Exit 0
//! when every assertion passes, 1 otherwise.

use regex::Regex;
use std::collections::HashSet;
use std::env;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: check-office-enterprise-audit [--root PATH] [--self-test]";

const REL_REGISTRY: &str = "botserver/src/apps/registry/entries.rs";
const REL_OFFICE_ENDPOINTS: &str =
    "botserver/src/apps/commands/verb_endpoints/table/office_endpoints.rs";
const REL_INVENTORY_DIR: &str = "botserver/src/core/bot";
const REL_DOCS_LIB: &str = "botserver/crates/botdocs/src/lib.rs";
const REL_DOCS_SHARE_MODAL: &str = "botserver/crates/botdocs/src/ui_fragments/mod.rs";

const APPS: [&str; 3] = ["docs", "sheet", "slides"];
const LOCALES: [&str; 10] = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"];
const LOCALE_DIR: &str = "botlib/locales";

const OFFICE_NAMESPACES: [&str; 29] = [
    "docs-nav.ftl", "docs-structure.ftl", "docs-layout.ftl", "docs-model.ftl",
    "docs-review.ftl", "docs-forms.ftl", "docs-equations.ftl", "docs-language.ftl",
    "docs-large.ftl", "docs-tables.ftl",
    "sheet-a11y.ftl", "sheet-audit.ftl", "sheet-charting.ftl", "sheet-controls.ftl",
    "sheet-functions.ftl", "sheet-ingest.ftl", "sheet-reporting.ftl",
    "sheet-structured.ftl", "sheet-validation.ftl",
    "slides-analytics.ftl", "slides-animation.ftl", "slides-charts.ftl",
    "slides-delivery.ftl", "slides-diagrams.ftl", "slides-insert.ftl",
    "slides-masters.ftl", "slides-object-model.ftl", "slides-outline.ftl",
    "slides-table-media.ftl",
];

const REQUIRED_ROUTES: [(&str, &str); 8] = [
    ("GET", "api/docs/export/pdf"),
    ("GET", "api/docs/export/docx"),
    ("GET", "api/docs/export/md"),
    ("GET", "api/docs/export/html"),
    ("GET", "api/docs/export/txt"),
    ("POST", "api/sheet/export"),
    ("POST", "api/slides/export"),
    ("POST", "api/sheet/share"),
];
const REQUIRED_VERBS: [&str; 3] = ["sheet.export", "sheet.share", "slides.export"];

const SHARING_SOURCES: [&str; 8] = [
    "botserver/crates/botdocs/src/storage_drive.rs",
    "botserver/crates/botdocs/src/handlers_api/ast.rs",
    "botserver/crates/botdocs/src/access_control/model.rs",
    "botserver/crates/botdocs/src/access_control/decision.rs",
    "botserver/crates/botdocs/src/shared_link.rs",
    "botserver/src/main_module/routes/collab_routes/dto.rs",
    "botserver/src/main_module/routes/collab_routes/permissions.rs",
    "botserver/src/security/office_owner.rs",
];

const I18N_ATTR_PATTERN: &str =
    "\\bdata-i18n(?:-placeholder|-title|-aria-label)?\\s*=\\s*[\"']([^\"']+)[\"']";
const CDN_HOST_PATTERN: &str = r#"(?i:(?:https?:)?//[^/\s"'()<>]+(?:unpkg|jsdelivr|cdnjs|cloudflare|googleapis|jquery|bootstrapcdn|esm\.sh|skypack|bootcdn|cdn)\b)|(?i:\b(?:unpkg\.com|cdn\.jsdelivr\.net|cdnjs\.cloudflare\.com|ajax\.googleapis\.com|code\.jquery\.com|cdn\.bootstrapcdn\.com|esm\.sh|cdn\.skypack\.dev)\b)"#;

#[derive(Debug)]
struct AuditError(String);

impl fmt::Display for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

struct Check {
    name: String,
    ok: bool,
    detail: String,
}

fn check(name: impl Into<String>, ok: bool, detail: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        ok,
        detail: detail.into(),
    }
}

fn compile(pattern: &str) -> Result<Regex, AuditError> {
    Regex::new(pattern).map_err(|error| AuditError(format!("invalid regex: {error}")))
}

fn default_root() -> PathBuf {
    let raw = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match fs::canonicalize(&raw) {
        Ok(path) => path,
        Err(_) => raw,
    }
}

fn resolve_root(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn read(root: &Path, rel: &str) -> Result<String, AuditError> {
    let text = fs::read_to_string(root.join(rel))
        .map_err(|error| AuditError(format!("cannot read {rel}: {error}")))?;
    if text.trim().is_empty() {
        return Err(AuditError(format!("{rel} is empty - audit would be vacuous")));
    }
    Ok(text)
}

fn read_lossy(path: &Path, rel: &str) -> Result<String, AuditError> {
    let bytes = fs::read(path).map_err(|error| AuditError(format!("cannot read {rel}: {error}")))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn line_of(text: &str, needle: &str) -> Option<usize> {
    for (number, line) in text.lines().enumerate() {
        if line.contains(needle) {
            return Some(number + 1);
        }
    }
    None
}

fn opt_line(line: Option<usize>) -> String {
    match line {
        Some(number) => number.to_string(),
        None => "None".to_string(),
    }
}

fn locator(rel: &str, text: &str, needle: &str) -> String {
    match line_of(text, needle) {
        Some(number) => format!("{rel}:{number}"),
        None => format!("{rel}:?"),
    }
}

fn py_list(items: &[String]) -> String {
    let body: Vec<String> = items
        .iter()
        .map(|item| {
            format!(
                "'{}'",
                item.replace('\\', "\\\\").replace('\'', "\\'")
            )
        })
        .collect();
    format!("[{}]", body.join(", "))
}

fn join_limited(items: &[String], limit: usize) -> String {
    items
        .iter()
        .take(limit)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

fn app_title(app: &str) -> &str {
    match app {
        "docs" => "Docs",
        "sheet" => "Sheets",
        "slides" => "Slides",
        other => other,
    }
}

fn app_entry(app: &str) -> String {
    format!("botui/ui/suite/{app}/{app}.html")
}

fn app_spec<'a>(text: &'a str, app_id: &str) -> Option<(&'a str, usize)> {
    let needle = format!("id: \"{app_id}\"");
    let at = text.find(&needle)?;
    let search_from = at + needle.len();
    let tail = text.get(search_from..).unwrap_or("");
    let end = match tail.find("AppSpec") {
        Some(offset) => search_from + offset,
        None => (at + 2000).min(text.len()),
    };
    let mut end = end.min(text.len());
    while end > at && !text.is_char_boundary(end) {
        end -= 1;
    }
    let body = text.get(at..end)?;
    let line = text
        .as_bytes()
        .get(..at)
        .map(|prefix| prefix.iter().filter(|&&b| b == b'\n').count() + 1)
        .unwrap_or(1);
    Some((body, line))
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), AuditError> {
    let entries = fs::read_dir(dir)
        .map_err(|error| AuditError(format!("cannot read {}: {error}", dir.display())))?;
    for entry in entries {
        let entry = entry
            .map_err(|error| AuditError(format!("cannot read {}: {error}", dir.display())))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| AuditError(format!("cannot stat {}: {error}", path.display())))?;
        if file_type.is_dir() {
            collect_files(&path, out)?;
        } else if file_type.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn rel_posix(path: &Path, root: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel
            .components()
            .filter_map(|component| match component {
                Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

fn after_string(text: &str, i: usize) -> Result<usize, AuditError> {
    let bytes = text.as_bytes();
    let mut j = i + 1;
    while j < bytes.len() {
        if bytes[j] == b'\\' {
            j += 2;
            continue;
        }
        if bytes[j] == b'"' {
            return Ok(j + 1);
        }
        j += 1;
    }
    Err(AuditError(format!("unterminated string literal at offset {i}")))
}

/// Blank // and /* */ comments without touching string literals, preserving
/// offsets and length so line numbers stay accurate.
fn mask_comments(text: &str) -> Result<String, AuditError> {
    let src = text.as_bytes();
    let mut out = src.to_vec();
    let n = src.len();
    let mut i = 0usize;
    while i < n {
        if src[i] == b'"' {
            i = after_string(text, i)?;
            continue;
        }
        if i + 1 < n && src[i] == b'/' && src[i + 1] == b'/' {
            while i < n && src[i] != b'\n' {
                out[i] = b' ';
                i += 1;
            }
            continue;
        }
        if i + 1 < n && src[i] == b'/' && src[i + 1] == b'*' {
            out[i] = b' ';
            out[i + 1] = b' ';
            i += 2;
            let mut depth = 1usize;
            while i < n && depth > 0 {
                if i + 1 < n && src[i] == b'/' && src[i + 1] == b'*' {
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                    depth += 1;
                } else if i + 1 < n && src[i] == b'*' && src[i + 1] == b'/' {
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                    depth -= 1;
                } else {
                    if src[i] != b'\n' {
                        out[i] = b' ';
                    }
                    i += 1;
                }
            }
            if depth > 0 {
                return Err(AuditError("unterminated block comment".to_string()));
            }
            continue;
        }
        i += 1;
    }
    String::from_utf8(out).map_err(|error| AuditError(format!("masked source: {error}")))
}

fn balanced_blocks(masked: &str, pattern: &Regex) -> Result<Vec<(usize, String)>, AuditError> {
    let bytes = masked.as_bytes();
    let mut blocks = Vec::new();
    for matched in pattern.find_iter(masked) {
        let start = matched.end().saturating_sub(1);
        if start >= bytes.len() {
            continue;
        }
        let opener = bytes[start];
        let closer = if opener == b'(' { b')' } else { b'}' };
        let mut depth: isize = 0;
        let mut j = start;
        let mut end = None;
        while j < bytes.len() {
            if bytes[j] == b'"' {
                j = after_string(masked, j)?;
                continue;
            }
            if bytes[j] == opener {
                depth += 1;
            } else if bytes[j] == closer {
                depth -= 1;
                if depth == 0 {
                    end = Some(j + 1);
                    break;
                }
            }
            j += 1;
        }
        let end = end.ok_or_else(|| {
            AuditError(format!(
                "unbalanced '{}{}' at offset {start}",
                opener as char, closer as char
            ))
        })?;
        let block = masked
            .get(matched.start()..end)
            .ok_or_else(|| AuditError(format!("invalid block slice at offset {start}")))?
            .to_string();
        blocks.push((matched.start(), block));
    }
    Ok(blocks)
}

/// Mirror of check_office_verb_bindings.parse_inventory: parse the
/// endpoint_inventory Rust sources for (method, normalized path) pairs.
fn parse_inventory(dir: &Path) -> Result<HashSet<(String, String)>, AuditError> {
    let mut routes = HashSet::new();
    if !dir.is_dir() {
        return Ok(routes);
    }
    let endpoint_re = compile(r"\bApiEndpoint\s*\{")?;
    let method_re = compile(r#"\bmethod\s*:\s*"([^"]+)""#)?;
    let path_re = compile(r#"\bpath\s*:\s*"([^"]+)""#)?;
    let mut files = Vec::new();
    collect_files(dir, &mut files)?;
    files.sort();
    for path in files {
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let rel = rel_posix(&path, dir);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !rel.contains("endpoint_inventory") || name.contains("tests") {
            continue;
        }
        let text = fs::read_to_string(&path)
            .map_err(|error| AuditError(format!("cannot read {rel}: {error}")))?;
        let masked = mask_comments(&text)?;
        for (offset, block) in balanced_blocks(&masked, &endpoint_re)? {
            let method = method_re
                .captures(&block)
                .and_then(|caps| caps.get(1))
                .map(|m| m.as_str().to_string());
            let route = path_re
                .captures(&block)
                .and_then(|caps| caps.get(1))
                .map(|m| m.as_str().to_string());
            match (method, route) {
                (Some(method), Some(route)) => {
                    routes.insert((method, route.trim_start_matches('/').to_string()));
                }
                _ => {
                    let line = masked
                        .as_bytes()
                        .get(..offset)
                        .map(|prefix| prefix.iter().filter(|&&b| b == b'\n').count() + 1)
                        .unwrap_or(1);
                    return Err(AuditError(format!(
                        "{name}:{line}: ApiEndpoint lacks method/path"
                    )));
                }
            }
        }
    }
    Ok(routes)
}

fn english_keys(root: &Path) -> Result<HashSet<String>, AuditError> {
    let dir = root.join(LOCALE_DIR).join("en");
    if !dir.is_dir() {
        return Err(AuditError(format!("{LOCALE_DIR}/en is not a directory")));
    }
    let key_re = compile(r"(?m)^([A-Za-z0-9_.-]+)\s*=")?;
    let entries = fs::read_dir(&dir)
        .map_err(|error| AuditError(format!("cannot read {LOCALE_DIR}/en: {error}")))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| AuditError(format!("cannot read {LOCALE_DIR}/en: {error}")))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("ftl") {
            files.push(path);
        }
    }
    files.sort();
    let mut keys = HashSet::new();
    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let rel = format!("{LOCALE_DIR}/en/{name}");
        let text = fs::read_to_string(&path)
            .map_err(|error| AuditError(format!("cannot read {rel}: {error}")))?;
        for caps in key_re.captures_iter(&text) {
            if let Some(matched) = caps.get(1) {
                keys.insert(matched.as_str().to_string());
            }
        }
    }
    if keys.len() < 1000 {
        return Err(AuditError(format!(
            "{LOCALE_DIR}/en has only {} keys - audit would be vacuous",
            keys.len()
        )));
    }
    Ok(keys)
}

fn office_files(root: &Path, locale: &str) -> Result<HashSet<String>, AuditError> {
    let dir = root.join(LOCALE_DIR).join(locale);
    if !dir.is_dir() {
        return Err(AuditError(format!("{LOCALE_DIR}/{locale} is not a directory")));
    }
    let prefix_re = compile(r"^(docs|sheet|slides)-")?;
    let entries = fs::read_dir(&dir)
        .map_err(|error| AuditError(format!("cannot read {LOCALE_DIR}/{locale}: {error}")))?;
    let mut names = HashSet::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| AuditError(format!("cannot read {LOCALE_DIR}/{locale}: {error}")))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".ftl") && prefix_re.is_match(&name) {
            names.insert(name);
        }
    }
    Ok(names)
}

fn asset_files(root: &Path, app: &str) -> Result<Vec<PathBuf>, AuditError> {
    let dir = root.join("botui").join("ui").join("suite").join(app);
    if !dir.is_dir() {
        return Err(AuditError(format!("botui/ui/suite/{app} is not a directory")));
    }
    let mut all = Vec::new();
    collect_files(&dir, &mut all)?;
    let mut out = Vec::new();
    for path in all {
        let ext = path.extension().and_then(|part| part.to_str()).unwrap_or("");
        if !matches!(ext, "html" | "js" | "css") {
            continue;
        }
        let size = fs::metadata(&path)
            .map_err(|error| AuditError(format!("cannot stat {}: {error}", path.display())))?
            .len();
        if size > 0 {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

fn audit(root: &Path) -> Result<(Vec<Check>, Vec<String>), AuditError> {
    let mut checks: Vec<Check> = Vec::new();
    let mut gaps: Vec<String> = Vec::new();

    let registry = read(root, REL_REGISTRY)?;

    // 1. REGISTRY: the three office apps ship as catalog entries.
    for app in APPS {
        match app_spec(&registry, app) {
            None => checks.push(check(
                format!("registry.{app}"),
                false,
                format!("{REL_REGISTRY}: no AppSpec with id '{app}'"),
            )),
            Some((body, line)) => {
                let title = Regex::new(r#"\btitle:\s*"([^"]+)""#)
                    .ok()
                    .and_then(|re| re.captures(body))
                    .and_then(|caps| caps.get(1))
                    .map(|m| m.as_str().to_string());
                let description = Regex::new(r#"\bdescription:\s*"([^"]+)""#)
                    .ok()
                    .and_then(|re| re.captures(body))
                    .and_then(|caps| caps.get(1))
                    .map(|m| m.as_str().to_string());
                let title_ok = title.as_deref() == Some(app_title(app));
                let desc_ok = description
                    .as_ref()
                    .map(|value| value.trim().chars().count() >= 20)
                    .unwrap_or(false);
                let title_disp = title.clone().unwrap_or_else(|| "?".to_string());
                let desc_disp = match &description {
                    Some(value) => format!("{}...", value.chars().take(60).collect::<String>()),
                    None => "?".to_string(),
                };
                checks.push(check(
                    format!("registry.{app}"),
                    title_ok && desc_ok,
                    format!(
                        "{REL_REGISTRY}:{line} id='{app}' title='{title_disp}' description='{desc_disp}'"
                    ),
                ));
            }
        }
    }

    // 2. I18N: entry files use catalog-backed keys only; app roots use gbT.
    let en_keys = english_keys(root)?;
    let i18n_re = compile(I18N_ATTR_PATTERN)?;
    for app in APPS {
        let rel = app_entry(app);
        let text = read(root, &rel)?;
        let keys: HashSet<String> = i18n_re
            .captures_iter(&text)
            .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
            .collect();
        let attrs = text.matches("data-i18n").count();
        let mut auto: Vec<String> = keys
            .iter()
            .filter(|key| key.starts_with("auto-"))
            .cloned()
            .collect();
        auto.sort();
        let mut unresolved: Vec<String> = keys
            .iter()
            .filter(|key| !en_keys.contains(*key))
            .cloned()
            .collect();
        unresolved.sort();
        let first = line_of(&text, "data-i18n");
        let ok = attrs >= 20 && keys.len() >= 15 && auto.is_empty() && unresolved.is_empty();
        let mut detail = format!(
            "{rel}:{} {attrs} data-i18n attributes, {} distinct keys, {} not in en catalogs, {} auto-* keys",
            opt_line(first),
            keys.len(),
            unresolved.len(),
            auto.len()
        );
        if !unresolved.is_empty() {
            detail.push_str(&format!(
                "; unresolved={}",
                py_list(&unresolved.iter().take(5).cloned().collect::<Vec<_>>())
            ));
        }
        if !auto.is_empty() {
            detail.push_str(&format!(
                "; auto={}",
                py_list(&auto.iter().take(5).cloned().collect::<Vec<_>>())
            ));
        }
        checks.push(check(format!("i18n.entry.{app}"), ok, detail));

        let assets = asset_files(root, app)?;
        let mut with_gbt = 0usize;
        let mut with_attr = 0usize;
        for path in &assets {
            if path.extension().and_then(|ext| ext.to_str()) != Some("js") {
                continue;
            }
            let asset_rel = rel_posix(path, root);
            let content = read_lossy(path, &asset_rel)?;
            if content.contains("gbT(") {
                with_gbt += 1;
            }
            if content.contains("data-i18n") {
                with_attr += 1;
            }
        }
        checks.push(check(
            format!("i18n.js.{app}"),
            assets.len() >= 20 && with_gbt > 0 && with_attr > 0,
            format!(
                "botui/ui/suite/{app}: {} assets, {with_gbt} JS with gbT(), {with_attr} JS with data-i18n",
                assets.len()
            ),
        ));
    }

    // 3. LOCALES: each catalog carries the office namespaces.
    let mut all_missing: Vec<String> = Vec::new();
    for locale in LOCALES {
        let names = office_files(root, locale)?;
        let mut missing: Vec<String> = Vec::new();
        for name in OFFICE_NAMESPACES {
            if !names.contains(name) {
                missing.push(name.to_string());
            }
        }
        missing.sort();
        all_missing.extend(
            missing
                .iter()
                .map(|name| format!("{LOCALE_DIR}/{locale}/{name}")),
        );
        let mut detail = format!(
            "{LOCALE_DIR}/{locale}: {} office namespaces, {} required files missing",
            names.len(),
            missing.len()
        );
        if !missing.is_empty() {
            detail.push_str(&format!(": {}", join_limited(&missing, 5)));
        }
        checks.push(check(
            format!("locales.{locale}"),
            missing.is_empty() && names.len() >= OFFICE_NAMESPACES.len(),
            detail,
        ));
    }
    if !all_missing.is_empty() {
        checks.push(check(
            "locales.all-8",
            false,
            format!(
                "missing catalog files: {}",
                join_limited(&all_missing, 8)
            ),
        ));
    } else {
        checks.push(check(
            "locales.all-8",
            true,
            format!(
                "all {} office namespaces in {} locales ({} files)",
                OFFICE_NAMESPACES.len(),
                LOCALES.len(),
                OFFICE_NAMESPACES.len() * LOCALES.len()
            ),
        ));
    }

    // 4. ROUTES: reuse the endpoint-inventory parser.
    let routes = parse_inventory(&root.join(REL_INVENTORY_DIR))?;
    checks.push(check(
        "routes.inventory-parsed",
        routes.len() >= 500,
        format!("{REL_INVENTORY_DIR}: parsed {} ApiEndpoint pairs", routes.len()),
    ));
    let mut absent: Vec<(String, String)> = Vec::new();
    for (method, path) in REQUIRED_ROUTES {
        if !routes.contains(&(method.to_string(), path.to_string())) {
            absent.push((method.to_string(), path.to_string()));
        }
    }
    let mut absent_detail = format!(
        "endpoint inventory has {}/{} office export/share routes",
        REQUIRED_ROUTES.len() - absent.len(),
        REQUIRED_ROUTES.len()
    );
    if !absent.is_empty() {
        let repr = absent
            .iter()
            .map(|(method, path)| format!("('{method}', '{path}')"))
            .collect::<Vec<_>>()
            .join(", ");
        absent_detail.push_str(&format!("; missing=[{repr}]"));
    }
    checks.push(check(
        "routes.office-export-share",
        absent.is_empty(),
        absent_detail,
    ));
    let bindings = read(root, REL_OFFICE_ENDPOINTS)?;
    let mut unbound: Vec<String> = Vec::new();
    for verb in REQUIRED_VERBS {
        let pattern = format!("bind\\(\\s*\"{}\"", regex::escape(verb));
        let re = compile(&pattern)?;
        if !re.is_match(&bindings) {
            unbound.push(verb.to_string());
        }
    }
    let mut bind_detail = format!(
        "{REL_OFFICE_ENDPOINTS}: {}/{} export/share verbs bound",
        REQUIRED_VERBS.len() - unbound.len(),
        REQUIRED_VERBS.len()
    );
    if !unbound.is_empty() {
        bind_detail.push_str(&format!("; missing={}", py_list(&unbound)));
    }
    checks.push(check(
        "routes.office-export-share-verbs",
        unbound.is_empty(),
        bind_detail,
    ));

    // 5. SHARING: audited ACL handlers and Docs share hooks still exist.
    let mut present = 0usize;
    let mut sharing_recorded = false;
    for rel in SHARING_SOURCES {
        match read(root, rel) {
            Ok(_) => present += 1,
            Err(_) => {
                checks.push(check(
                    "sharing.acl-sources",
                    false,
                    format!("{rel} missing or empty"),
                ));
                sharing_recorded = true;
                break;
            }
        }
    }
    if !sharing_recorded {
        checks.push(check(
            "sharing.acl-sources",
            true,
            format!(
                "{present}/{} sharing/ACL sources present",
                SHARING_SOURCES.len()
            ),
        ));
    }
    let docs_lib = read(root, REL_DOCS_LIB)?;
    let share_modal = read(root, REL_DOCS_SHARE_MODAL)?;
    let hooks: [(&str, &str, &str, &str); 2] = [
        (
            "docs share-modal route",
            REL_DOCS_SHARE_MODAL,
            share_modal.as_str(),
            "/suite/docs/modals/share",
        ),
        (
            "docs shared-link route",
            REL_DOCS_LIB,
            docs_lib.as_str(),
            "/api/docs/shared/:token",
        ),
    ];
    let mut hook_parts: Vec<String> = Vec::new();
    let mut missing_hooks: Vec<String> = Vec::new();
    for (label, rel, text, needle) in hooks {
        hook_parts.push(format!("{label}@{}", locator(rel, text, needle)));
        if !text.contains(needle) {
            missing_hooks.push(label.to_string());
        }
    }
    let mut hooks_detail = format!("Docs share routes: {}", hook_parts.join("; "));
    if !missing_hooks.is_empty() {
        hooks_detail.push_str(&format!("; missing={}", py_list(&missing_hooks)));
    }
    checks.push(check(
        "sharing.docs-hooks",
        missing_hooks.is_empty(),
        hooks_detail,
    ));

    // 6. ASSETS: local assets only in the three office app roots.
    let mut scanned: Vec<(String, String)> = Vec::new();
    for app in APPS {
        for path in asset_files(root, app)? {
            let rel = rel_posix(&path, root);
            let content = read_lossy(&path, &rel)?;
            scanned.push((rel, content));
        }
    }
    let cdn_host = compile(CDN_HOST_PATTERN)?;
    let mut cdn_hits: Vec<String> = Vec::new();
    for (rel, source) in &scanned {
        for matched in cdn_host.find_iter(source) {
            let line = source
                .as_bytes()
                .get(..matched.start())
                .map(|prefix| prefix.iter().filter(|&&b| b == b'\n').count() + 1)
                .unwrap_or(1);
            let hit: String = matched.as_str().chars().take(60).collect();
            cdn_hits.push(format!("{rel}:{line}:{hit}"));
        }
    }
    let hits_summary = if cdn_hits.is_empty() {
        "none".to_string()
    } else {
        cdn_hits
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ")
    };
    checks.push(check(
        "assets.no-cdn",
        scanned.len() >= 200 && cdn_hits.is_empty(),
        format!(
            "scanned {} office app assets; CDN hits: {hits_summary}",
            scanned.len()
        ),
    ));

    // Documented GAP evidence.
    let gap_specs: [(&str, &str, &str); 2] = [
        ("odt-export", "/api/docs/export/odt", "api/docs/export/odt"),
        (
            "docs-shared-link",
            "/api/docs/shared/:token",
            "api/docs/shared/:token",
        ),
    ];
    for (label, source_path, normalized) in gap_specs {
        let quoted = format!("\"{source_path}\"");
        let line = line_of(&docs_lib, &quoted);
        let in_inventory = routes.contains(&("GET".to_string(), normalized.to_string()))
            || routes.contains(&("POST".to_string(), normalized.to_string()));
        let ok = line.is_some() && !in_inventory;
        checks.push(check(
            format!("gaps.{label}-evidence"),
            ok,
            format!(
                "{REL_DOCS_LIB}:{} registers {source_path}; present in endpoint inventory={}",
                opt_line(line),
                if in_inventory { "True" } else { "False" }
            ),
        ));
        if ok {
            if let Some(line) = line {
                gaps.push(format!(
                    "{label}: {REL_DOCS_LIB}:{line} registers {source_path} but '{normalized}' is absent from the endpoint inventory - not yet CI-observable"
                ));
            }
        }
    }

    Ok((checks, gaps))
}

fn self_test() -> bool {
    let mut failures = 0usize;
    let mut check_name = |name: &str, condition: bool| {
        if !condition {
            eprintln!("check_office_enterprise_audit --self-test: FAIL - {name}");
            failures += 1;
        }
    };
    check_name(
        "line_of finds needle",
        line_of("alpha\nneedle\n", "needle") == Some(2),
    );
    check_name(
        "locator reports missing as ?",
        locator("rel.rs", "alpha\n", "needle") == "rel.rs:?",
    );
    let fixture = "id: \"docs\", title: \"Docs\", description: \"abcdefghijklmnopqrstuvwxyz\", AppSpec";
    match app_spec(fixture, "docs") {
        Some((body, line)) => {
            check_name("app_spec body includes title", body.contains("title: \"Docs\""));
            check_name("app_spec line", line == 1);
        }
        None => check_name("app_spec finds entry", false),
    }
    check_name("app_spec missing returns None", app_spec("", "docs").is_none());
    match mask_comments("a // x\nb /* y /* z */ q */ \"//k\"") {
        Ok(masked) => check_name(
            "mask_comments blanks comments, keeps strings",
            !masked.contains("// x")
                && !masked.contains("y")
                && masked.contains("\"//k\"")
                && masked.matches('\n').count() == 1,
        ),
        Err(_) => check_name("mask_comments succeeds", false),
    }
    check_name(
        "mask_comments rejects unterminated block",
        mask_comments("a /* open").is_err(),
    );
    match compile(r"\bApiEndpoint\s*\{") {
        Ok(re) => match balanced_blocks(
            "ApiEndpoint { method: \"GET\", path: \"/api/x\" }",
            &re,
        ) {
            Ok(blocks) => check_name(
                "balanced_blocks captures endpoint",
                blocks.len() == 1 && blocks.iter().any(|(_, block)| block.contains("\"GET\"")),
            ),
            Err(_) => check_name("balanced_blocks captures endpoint", false),
        },
        Err(_) => check_name("endpoint regex compiles", false),
    }
    match compile(CDN_HOST_PATTERN) {
        Ok(cdn) => {
            check_name("cdn detects unpkg", cdn.is_match("https://unpkg.com/x.js"));
            check_name(
                "cdn ignores xml namespace",
                !cdn.is_match("http://schemas.openxmlformats.org/spreadsheetml"),
            );
        }
        Err(_) => check_name("cdn regex compiles", false),
    }
    if failures == 0 {
        println!("check_office_enterprise_audit --self-test: OK");
    }
    failures == 0
}

fn run() -> ExitCode {
    let mut root = default_root();
    let mut selftest = false;
    let args: Vec<String> = env::args().skip(1).collect();
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        eprintln!("{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
            "--self-test" => selftest = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other => match other.strip_prefix("--root=") {
                Some(value) => root = PathBuf::from(value),
                None => {
                    eprintln!("error: unrecognized argument: {other}");
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                }
            },
        }
        index += 1;
    }
    if selftest {
        return if self_test() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let root = resolve_root(&root);
    let (checks, gaps) = match audit(&root) {
        Ok(result) => result,
        Err(error) => {
            println!("FAIL audit input error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let failed_count = checks.iter().filter(|item| !item.ok).count();
    let passed = checks.len() - failed_count;
    println!("=== Office suite enterprise surface audit (#2476) ===");
    println!(
        "  root: {} | assertions: {} | passed: {passed}",
        root.display(),
        checks.len()
    );
    for item in &checks {
        println!(
            "  {} {}: {}",
            if item.ok { "PASS" } else { "FAIL" },
            item.name,
            item.detail
        );
    }
    for gap in &gaps {
        println!("  GAP  {gap}");
    }
    println!(
        "RESULT: {} ({passed}/{} assertions, {} documented GAPs, no browser evidence claimed)",
        if failed_count > 0 { "FAIL" } else { "PASS" },
        checks.len(),
        gaps.len()
    );
    if failed_count > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    run()
}
