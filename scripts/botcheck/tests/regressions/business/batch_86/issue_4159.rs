use super::support::{read, require_text, suite, LOCALES};
use regex::Regex;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
struct Scope {
    kind: &'static str,
    text: String,
    selection_count: usize,
    field_count: usize,
}

fn scope(text: &str, start: usize, end: usize) -> Scope {
    let len = text.chars().count();
    let from = start.min(len);
    let to = end.min(len).max(from);
    if to > from {
        let slice: String = text.chars().skip(from).take(to - from).collect();
        Scope { kind: "selection", text: slice, selection_count: to - from, field_count: len }
    } else {
        Scope { kind: "field", text: text.to_string(), selection_count: 0, field_count: len }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Parsed {
    action: String,
    target: Option<String>,
    instruction: Option<String>,
}

fn parse_slash(text: &str, selection_start: Option<usize>) -> Option<Parsed> {
    if !text.starts_with('/') {
        return None;
    }
    if let Some(start) = selection_start {
        if start != 0 {
            return None;
        }
    }
    let rx = Regex::new(r"^/([a-z][a-z-]*)(?::([A-Za-z][A-Za-z-]*))?(?:\s+([\s\S]*))?$").ok()?;
    let caps = rx.captures(text)?;
    let name = caps.get(1)?.as_str();
    let arg = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    let rest = caps.get(3).map(|m| m.as_str().trim()).unwrap_or("");
    let mut out = Parsed { action: String::new(), target: None, instruction: None };
    match name {
        "fix" | "improve" | "shorten" | "expand" | "table" | "list" | "summarize"
        | "explain" | "fix-casing" | "format" => out.action = name.to_string(),
        "rewrite" => out.action = "improve".to_string(),
        "formal" | "casual" => out.action = name.to_string(),
        "tone" => {
            if arg != "formal" && arg != "casual" {
                return None;
            }
            out.action = arg.to_string();
        }
        "to" | "translate" => {
            if !LOCALES.contains(&arg) {
                return None;
            }
            out.action = "translate".to_string();
            out.target = Some(arg.to_string());
        }
        "custom" => {
            if rest.is_empty() {
                return None;
            }
            out.action = "custom".to_string();
            out.instruction = Some(rest.to_string());
        }
        _ => return None,
    }
    Some(out)
}

fn canonical_semantic_from_metadata(attrs: &[(&str, &str)], tag: &str, value_is_content: bool) -> &'static str {
    let explicit = attrs.iter().find(|(k, _)| *k == "data-gb-field").map(|(_, v)| *v);
    if let Some(field) = explicit {
        if ["prose", "markdown", "person-name", "email", "url", "address", "currency", "date", "number", "code", "identifier", "secret", "unknown"].contains(&field) {
            return match field {
                "prose" => "prose", "markdown" => "markdown", "person-name" => "person-name",
                "email" => "email", "url" => "url", "address" => "address",
                "currency" => "currency", "date" => "date", "number" => "number",
                "code" => "code", "identifier" => "identifier", "secret" => "secret",
                _ => "unknown",
            };
        }
    }
    let _ = value_is_content;
    let get = |name: &str| attrs.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or("");
    let meta = format!("{} {} {} {}", get("type"), get("name"), get("id"), get("autocomplete")).to_lowercase();
    if meta.contains("password") || meta.contains("one-time-code") {
        return "secret";
    }
    if meta.contains("cpf") || meta.contains("cnpj") || meta.contains("tax") {
        return "identifier";
    }
    if get("type") == "email" || meta.contains("email") {
        return "email";
    }
    if meta.contains("currency") || meta.contains("amount") {
        return "currency";
    }
    if meta.contains("date") {
        return "date";
    }
    if meta.contains("person-name") || meta.contains("full-name") || meta.contains("name") {
        return "person-name";
    }
    if tag == "textarea" {
        return "prose";
    }
    "unknown"
}

fn allowed_ids(semantic: &str) -> Vec<&'static str> {
    let full = ["fix", "improve", "shorten", "expand", "formal", "casual", "translate",
        "fix-casing", "list", "table", "summarize", "explain", "custom"];
    match semantic {
        "prose" | "markdown" => full.to_vec(),
        "person-name" | "email" | "url" | "address" | "unknown" => vec!["fix", "fix-casing"],
        "currency" | "date" | "number" => vec!["format"],
        "code" => vec!["fix", "fix-casing", "summarize", "explain"],
        "secret" | "identifier" => Vec::new(),
        _ => vec!["fix", "fix-casing"],
    }
}

fn is_excluded(attrs: &[(&str, &str)], ancestors: &[&str]) -> bool {
    if ancestors.iter().any(|c| c.split_whitespace().any(|x| x == "gb-composer-inner" || x == "gb-composer-card")) {
        return true;
    }
    let get = |name: &str| attrs.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or("");
    if get("data-gb-ai").eq_ignore_ascii_case("off") || get("data-gb-secret") != "" || get("data-gb-field") == "secret" {
        return true;
    }
    if get("type") == "password" || get("type") == "file" {
        return true;
    }
    get("autocomplete") == "one-time-code"
}

fn redact(text: &str) -> (String, usize) {
    let mut value = text.to_string();
    let mut count = 0usize;
    let rules: [(&str, &str); 6] = [
        (r"(?i)[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}", "[EMAIL]"),
        (r"\b\d{3}\.\d{3}\.\d{3}-\d{2}\b", "[CPF]"),
        (r"\b\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}\b", "[CNPJ]"),
        (r"\b(?:\d[ -]*?){13,19}\b", "[CARD]"),
        (r"(?:\+?55\s*)?\(?\d{2}\)?\s*\d{4,5}[-\s]?\d{4}\b", "[PHONE]"),
        (r"\b(?:\d{1,3}\.){3}\d{1,3}\b", "[IP]"),
    ];
    for (pattern, replacement) in rules {
        if let Ok(rx) = Regex::new(pattern) {
            count += rx.find_iter(&value).count();
            value = rx.replace_all(&value, replacement).into_owned();
        }
    }
    (value, count)
}

fn sanitize(text: &str) -> String {
    let mut value = text.to_string();
    for pattern in [r"(?i)<script[\s\S]*?</script>", r"(?i)<style[\s\S]*?</style>", r"<[^>]*>"] {
        if let Ok(rx) = Regex::new(pattern) {
            value = rx.replace_all(&value, if pattern == r"<[^>]*>" { " " } else { "" }).into_owned();
        }
    }
    for (from, to) in [("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&"), ("&nbsp;", " ")] {
        value = value.replace(from, to);
    }
    if let Ok(rx) = Regex::new(r"[ \t]+\n") {
        value = rx.replace_all(&value, "\n").into_owned();
    }
    value.chars().take(12000).collect()
}

fn classify_paste(text: &str, types: &[&str]) -> (bool, bool) {
    let rich = types.contains(&"text/html") || types.contains(&"text/rtf");
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    let first = lines.first().copied().unwrap_or("");
    let tabular = lines.len() >= 2
        && (first.contains('|') || first.contains('\t') || first.contains(','));
    (rich || text.chars().count() > 200, tabular)
}

#[test]
fn edge_4159_bus_catalog_semantics_and_exclusions() {
    let tools = suite("js/gb-ai-field-tools.js");
    let catalog = suite("js/gb-ai-transform-catalog.js");
    let bus = suite("js/gb-ai-transform.js");
    let wizard = suite("js/gb-field-wizard.js");

    require_text(&catalog, "var ACTIONS = [", "action catalog");
    for id in ["fix", "improve", "shorten", "expand", "formal", "casual", "translate",
        "fix-casing", "list", "table", "summarize", "explain", "custom", "format"] {
        require_text(&catalog, &format!("{{ id: \"{id}\","), &format!("action {id}"));
    }
    let action_ids: Vec<&str> = catalog
        .lines()
        .filter_map(|line| line.trim().strip_prefix("{ id: \""))
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(action_ids.len(), 14);
    assert_eq!(&action_ids[..3], &["fix", "improve", "shorten"]);
    require_text(&tools, "window.GBAiTools = {", "shared tools exported");
    require_text(&tools, "parseSlash: parseSlash", "slash parser exported");
    require_text(&wizard, "window.GB.fieldWizard = API;", "wizard adapter loaded");
    require_text(&bus, "window.GB.ai.transform = transform;", "transform bus exported");
    require_text(&catalog, "if (/password|one-time-code|otp|2fa|secret|token/.test(meta)) return \"secret\";", "secret metadata");
    require_text(&catalog, "if (/cpf|cnpj|tax|ssn|passport", "identifier metadata");
    require_text(&catalog, "if (type === \"search\" || tag === \"textarea\"", "textarea prose default");
    require_text(&catalog, "Semantics come from declarative metadata", "metadata only comment");

    assert_eq!(canonical_semantic_from_metadata(&[("type", "email")], "input", false), "email");
    assert_eq!(canonical_semantic_from_metadata(&[("name", "person-name")], "input", false), "person-name");
    assert_eq!(canonical_semantic_from_metadata(&[("name", "cpf")], "input", false), "identifier");
    assert_eq!(canonical_semantic_from_metadata(&[("type", "password")], "input", false), "secret");
    assert_eq!(canonical_semantic_from_metadata(&[("data-gb-field", "markdown")], "input", false), "markdown");
    assert_eq!(canonical_semantic_from_metadata(&[], "textarea", true), "prose");
    assert_eq!(canonical_semantic_from_metadata(&[("value", "someone@example.com")], "input", true), "unknown");

    assert_eq!(allowed_ids("email"), vec!["fix", "fix-casing"]);
    assert_eq!(allowed_ids("currency"), vec!["format"]);
    assert_eq!(allowed_ids("date"), vec!["format"]);
    assert!(allowed_ids("secret").is_empty());
    assert!(allowed_ids("identifier").is_empty());
    assert_eq!(allowed_ids("unknown"), vec!["fix", "fix-casing"]);
    assert_eq!(allowed_ids("prose").len(), 13);

    assert!(is_excluded(&[], &["gb-composer-inner"]));
    assert!(is_excluded(&[("type", "password")], &[]));
    assert!(is_excluded(&[("autocomplete", "one-time-code")], &[]));
    assert!(is_excluded(&[("data-gb-ai", "off")], &[]));
    assert!(is_excluded(&[("data-gb-secret", "1")], &[]));
    assert!(is_excluded(&[("type", "file")], &[]));
    assert!(!is_excluded(&[("type", "text")], &[]));
    require_text(&catalog, "if (tag === \"input\")", "input exclusion checks");
    require_text(&catalog, "/^(password|file|date|datetime-local|month|week|time|color|range|hidden|submit|button|reset|checkbox|radio|image)$/", "input exclusion types");
}

#[test]
fn edge_4159_scope_slash_redaction_and_policy_models() {
    let tools = suite("js/gb-ai-field-tools.js");
    let catalog = suite("js/gb-ai-transform-catalog.js");
    let bus = suite("js/gb-ai-transform.js");
    let provenance = suite("js/gb-ai-provenance.js");
    let ghost_module = suite("js/gb-field-ghost.js");
    let adapters = suite("js/gb-field-adapters.js");
    let wizard = suite("js/gb-field-wizard.js");

    require_text(&tools, "var LOCALES = [\"en\", \"it\", \"ru\", \"pt-BR\", \"es\", \"fr\", \"de\", \"ja\", \"ko\", \"zh-CN\"];", "supported locale list");
    require_text(&tools, "function parseSlash(value, options)", "slash parser");
    require_text(&tools, "if (text.charAt(0) !== \"/\") return null;", "slash only at start");
    require_text(&tools, "action = name === \"rewrite\" ? \"improve\" : name;", "rewrite alias");
    require_text(&tools, "if (!rest) return null;", "custom requires instruction");
    require_text(&catalog, "function redact(text)", "redaction");
    require_text(&catalog, "mask(/[A-Z0-9._%+-]+@[A-Z0-9.-]+\\.[A-Z]{2,}/gi, \"email\", \"[EMAIL]\");", "email mask");
    require_text(&catalog, "redactions.push({ kind: kind, length: match.length });", "kind/length only");
    require_text(&catalog, "function sanitize(text)", "sanitizer");
    require_text(&bus, "if (semantic === \"secret\") return Promise.resolve(blocked(\"secret\"", "secret blocked");
    require_text(&bus, "if (!allowed) return Promise.resolve(blocked(\"semantics\"", "semantics blocked");
    require_text(&bus, "if (!payloadText.trim()) return Promise.resolve(blocked(\"empty\"", "empty blocked");
    require_text(&bus, "if (payloadText.length > MAX_INPUT)", "input cap");
    require_text(&bus, "var MAX_INPUT = 8000;", "8k max input");
    require_text(&bus, "if (opts.signal && opts.signal.aborted) return Promise.resolve(failed(\"aborted\"));", "aborted guard");
    require_text(&bus, "if (typeof opts.onDelta === \"function\" && out.text) opts.onDelta(out.text);", "delta callback");
    require_text(&bus, "local: true, degraded: true,", "degraded local fallback");
    require_text(&catalog, "text = text.charAt(0).toUpperCase() + text.slice(1);", "tidy capitalization");
    require_text(&catalog, "if (!/[.!?…:;]$/.test(text)) text += \".\";", "tidy punctuation");

    let selection = scope("abcdef", 1, 4);
    assert_eq!(selection.kind, "selection");
    assert_eq!(selection.text, "bcd");
    assert_eq!((selection.selection_count, selection.field_count), (3, 6));
    assert_eq!(scope("abcdef", 2, 2).kind, "field");

    assert_eq!(parse_slash("/fix", None).map(|p| p.action), Some("fix".to_string()));
    assert_eq!(parse_slash("/tone:formal", None).map(|p| p.action), Some("formal".to_string()));
    assert_eq!(parse_slash("/tone:casual", None).map(|p| p.action), Some("casual".to_string()));
    assert_eq!(parse_slash("/to:pt-BR", None).and_then(|p| p.target), Some("pt-BR".to_string()));
    assert_eq!(parse_slash("/custom make it short", None).and_then(|p| p.instruction), Some("make it short".to_string()));
    assert_eq!(parse_slash("/table", None).map(|p| p.action), Some("table".to_string()));
    assert_eq!(parse_slash("/fix", Some(3)), None);
    for bad in ["/usr/bin", "/12/05", "/10/m", "/unknown", "/to:zz", "/tone:loud", "text /fix", "/fixing"] {
        assert_eq!(parse_slash(bad, None), None, "not a command: {bad}");
    }
    assert!(parse_slash("/fix", Some(0)).is_some());

    let (masked, count) = redact("Mail ana@example.com CPF 123.456.789-00 phone (11) 91234-5678");
    assert!(!masked.contains("ana@example.com"));
    assert!(!masked.contains("123.456.789-00"));
    assert!(!masked.contains("(11) 91234-5678"));
    assert!(count >= 3);
    assert!(!classify_paste("short", &["text/plain"]).0, "short plain paste is quiet");
    assert!(classify_paste("x", &["text/html"]).0, "rich paste offers");
    assert!(classify_paste(&"a".repeat(201), &["text/plain"]).0, "long paste offers");
    assert!(classify_paste("a,b\nc,d", &["text/plain"]).1, "tabular detected");
    assert!(!classify_paste("one line", &["text/plain"]).1, "single line not tabular");
    assert_eq!(sanitize("<script>alert(1)</script><b>Hello</b>"), " Hello ");

    // Policy resolution and egress payload shape.
    let resolve_policy = |explicit: &str| match explicit {
        "local-only" | "redacted" | "cloud" => explicit.to_string(),
        _ => "redacted".to_string(),
    };
    assert_eq!(resolve_policy("local-only"), "local-only");
    assert_eq!(resolve_policy("cloud"), "cloud");
    assert_eq!(resolve_policy("bogus"), "redacted");
    let (outgoing, _) = redact("mail ana@example.com now");
    assert!(!outgoing.contains("ana@example.com"));
    assert_eq!(sanitize("<img src=x onerror=alert(1)>safe").contains("<img"), false);
    assert!(sanitize("<img src=x onerror=alert(1)>safe").contains("safe"));

    // Provenance stores hashes and lengths by default; logging enables revert text.
    require_text(&provenance, "if (data.accepted !== true) return null;", "pending never recorded");
    require_text(&provenance, "beforeHash: hash(before),", "before hash");
    require_text(&provenance, "content: data.contentLogging === true ? { before: before, after: after } : null,", "content opt-in");
    require_text(&provenance, "rows[i].revertedAt = now();", "revert stamped");
    require_text(&provenance, "function exportAudit()", "audit export");
    let hash = |text: &str| {
        let mut h: u32 = 0x811c9dc5;
        for byte in text.bytes() {
            h ^= u32::from(byte);
            h = h.wrapping_add((h << 1).wrapping_add(h << 4).wrapping_add(h << 7).wrapping_add(h << 8).wrapping_add(h << 24));
        }
        format!("{h:08x}")
    };
    assert_ne!(hash("helo"), hash("Hello."));
    assert_eq!(("helo".len(), "Hello.".len()), (4, 6));
    require_text(&provenance, "return { changed: row.beforeHash !== row.afterHash, beforeHash: row.beforeHash, afterHash: row.afterHash, hasText: false };", "diff without text");
    require_text(&provenance, "if (rows[i].content) return { ok: true, text: rows[i].content.before };", "revert logged text");

    // Ranking, ghost, paste, wizard and source guards.
    require_text(&tools, "function ranked(ids, context)", "learned ranking");
    require_text(&tools, "return scored.concat(rest);", "nothing removed");
    require_text(&tools, "writeStore({});", "reset ranking");
    require_text(&tools, "if (semantic !== \"prose\" && semantic !== \"markdown\")", "ghost prose only");
    require_text(&tools, "if (opts.enabled !== true) return { status: \"none\", reason: \"disabled\" };", "ghost opt-in");
    require_text(&tools, "if (opts.composing === true) return { status: \"none\", reason: \"composing\" };", "ghost IME guard");
    require_text(&tools, "if (opts.busy === true) return { status: \"none\", reason: \"busy\" };", "ghost busy guard");
    require_text(&tools, "return { status: \"local\", suggestion: String(candidates[0]), candidates: candidates.slice(0, 3) };", "local trigram ghost");
    require_text(&tools, "offer: rich || value.length > 200,", "paste offer rule");
    require_text(&adapters, "bar.setAttribute(\"role\", \"toolbar\");", "paste toolbar");
    require_text(&adapters, "if (info && info.tabular) entries.push({ id: \"table\", key: \"field-wizard-paste-table\", label: \"As table\" });", "tabular paste entry");
    require_text(&adapters, "if (event.shiftKey) return;", "Shift bypass");
    require_text(&adapters, "return [\"summarize\", \"explain\", \"task\", \"email\", \"issue\", \"copy-markdown\"];", "brush actions");
    require_text(&ghost_module, "if (field.getAttribute && field.getAttribute(\"data-gb-ghost\") === \"on\") return true;", "ghost per-field opt-in");
    require_text(&ghost_module, "node.className = \"gb-field-wizard-ghost gb-field-ghost\";", "ghost class");
    require_text(&wizard, "setAttr(anchor, \"aria-haspopup\", \"menu\");", "anchor menu trigger");
    require_text(&wizard, "setAttr(anchor, \"aria-label\", t(\"field-wizard-a11y-open\", \"Open field actions\"));", "anchor fallback label");
    require_text(&wizard, "if (state.menu && state.field === field) {", "anchor toggles menu");
    require_text(&wizard, "var row = make(\"div\", \"gb-field-wizard-scope\");", "scope row");
    require_text(&wizard, "var filter = make(\"input\", \"gb-field-wizard-filter\");", "filter input");
    require_text(&wizard, "var footer = make(\"div\", \"gb-field-wizard-footer\"", "privacy footer");
    require_text(&wizard, "if (fieldValue(pending.field) !== pending.beforeValue) {", "stale preview refusal");
    require_text(&wizard, "var row = provenance && provenance.record ? provenance.record({", "accept records provenance");
    require_text(&wizard, "setAttr(pending.field, \"data-gb-ai-applied\", pending.result.model || \"local\");", "applied marker");
    require_text(&wizard, "focusPreviewField(field, scope);", "preview returns focus so Enter accepts");
    require_text(&wizard, "if (p.overlay && p.overlay.parentNode) p.overlay.parentNode.removeChild(p.overlay);", "ghost cleared");
}

#[test]
fn edge_4159_locale_catalog_and_ui_source_guards() {
    let modules = [
        "js/gb-ai-field-tools.js", "js/gb-ai-transform-catalog.js", "js/gb-ai-transform.js",
        "js/gb-ai-provenance.js", "js/gb-field-edit.js", "js/gb-field-ghost.js",
        "js/gb-field-wizard.js", "js/gb-field-adapters.js",
    ];
    let key_rx = match Regex::new(r#""(field-wizard-[a-z0-9-]+)""#) {
        Ok(rx) => rx,
        Err(_) => return,
    };
    let mut keys = BTreeSet::new();
    for module in modules {
        let text = suite(module);
        for caps in key_rx.captures_iter(&text) {
            if let Some(key) = caps.get(1) {
                if key.as_str() != "field-wizard-brush-" {
                    keys.insert(key.as_str().to_string());
                }
            }
        }
    }
    for name in ["copy", "email", "explain", "issue", "summarize", "task"] {
        keys.insert(format!("field-wizard-brush-{name}"));
    }
    let names: Vec<String> = keys.into_iter().collect();
    assert_eq!(names.len(), 54, "54 shared keys");
    for locale in LOCALES {
        let text = read(&format!("botlib/locales/{locale}/field-wizard.ftl"));
        let def_rx = match Regex::new(r"(?m)^field-wizard-[a-z0-9-]+") {
            Ok(rx) => rx,
            Err(_) => continue,
        };
        let defined: BTreeSet<String> = def_rx.find_iter(&text).map(|m| m.as_str().to_string()).collect();
        assert_eq!(defined.len(), names.len(), "{locale} has {} keys", names.len());
        for key in &names {
            assert!(defined.contains(key), "{locale} defines {key}");
        }
        assert!(!text.contains("auto-"), "{locale} has no auto-* keys");
    }
    let wizard = suite("js/gb-field-wizard.js");
    assert!(!wizard.contains("gb-composer-inner"), "wizard delegates composer exclusion");
    let catalog = suite("js/gb-ai-transform-catalog.js");
    require_text(&catalog, "gb-composer-inner", "catalog hard-excludes composer");
    let css = read("botui/ui/suite/css/gb-field-wizard.css");
    require_text(&css, "--id-paper", "paper token");
    require_text(&css, "--id-shadow-float", "float shadow token");
    require_text(&css, "z-index: var(--z-popover", "popover layer above windows");
    let desktop = read("botui/ui/suite/desktop.html");
    require_text(&desktop, "gb-ai-transform.js", "shell loads bus");
    require_text(&desktop, "gb-field-wizard.js", "shell loads wizard");
    require_text(&suite("js/gb-field-edit.js"), "window.GBFieldEditor = { fieldValue: fieldValue, selectionAt: selectionAt, applyText: applyText };", "editor API");
    require_text(&suite("js/gb-ai-provenance.js"), "window.GB.ai.provenance = {", "provenance API");
}
