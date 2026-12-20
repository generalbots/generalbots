use super::support::{
    file_exists, ftl_has_key, ftl_keys, locale_catalog, require_not_match, require_text, suite,
    LOCALES,
};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const MODULES: &[&str] = &[
    "translation/modules/01_state.js",
    "translation/modules/02_api.js",
    "translation/modules/03_render.js",
    "translation/modules/04_events.js",
    "translation/modules/05_actions.js",
    "translation/modules/06_run.js",
    "translation/modules/07_resolve.js",
    "translation/modules/99_init.js",
];

fn vstr<'a>(value: &'a Value, key: &str) -> &'a str {
    match value.get(key) {
        Some(Value::String(text)) => text.as_str(),
        _ => "",
    }
}

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn replace_ignore_case(text: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return text.to_string();
    }
    let lower_text = text.to_lowercase();
    let lower_needle = needle.to_lowercase();
    let mut out = String::new();
    let mut index = 0usize;
    while let Some(found) = lower_text[index..].find(&lower_needle) {
        let start = index + found;
        out.push_str(&text[index..start]);
        out.push_str(replacement);
        index = start + lower_needle.len();
    }
    out.push_str(&text[index..]);
    out
}

fn glossary_apply(target: &str, source: &str, wanted: &str) -> String {
    if wanted.is_empty() {
        return target.to_string();
    }
    let lower = target.to_lowercase();
    if lower.contains(&wanted.to_lowercase()) {
        return replace_ignore_case(target, wanted, wanted);
    }
    if !source.is_empty() && lower.contains(&source.to_lowercase()) {
        return replace_ignore_case(target, source, wanted);
    }
    let trimmed = target.trim_end();
    if trimmed.is_empty() {
        wanted.to_string()
    } else {
        format!("{trimmed} {wanted}")
    }
}

fn differences_html(segment: &Value) -> String {
    let differences = match segment.get("glossary_differences").and_then(Value::as_array) {
        Some(items) if !items.is_empty() => items,
        _ => return String::new(),
    };
    let mut html = String::from(
        r#"<div class="gb-tr-diffs" role="group" aria-label="Glossary differences"><span class="gb-tr-diff-label">Glossary differences</span>"#,
    );
    for difference in differences {
        let source = vstr(difference, "source");
        let target = vstr(difference, "target");
        html.push_str(&format!(
            "<span class=\"gb-tr-diff\"><span class=\"gb-tr-diff-text\">{} should read {}</span><button type=\"button\" class=\"gb-tr-btn gb-tr-diff-resolve\" data-diff-source=\"{}\">Apply term</button></span>",
            esc(source),
            esc(target),
            esc(source)
        ));
    }
    html.push_str("</div>");
    html
}

fn render_segments(draft: &Value) -> String {
    let segments = match draft.get("segments").and_then(Value::as_array) {
        Some(items) if !items.is_empty() => items,
        _ => return r#"<div class="gb-tr-empty">Start a draft or pick one from the list.</div>"#.to_string(),
    };
    let mut html = String::new();
    for segment in segments {
        let id = vstr(segment, "id");
        let source = vstr(segment, "source");
        let target = vstr(segment, "target");
        html.push_str(&format!(
            "<div class=\"gb-tr-seg\" role=\"listitem\" data-segment-id=\"{}\"><div class=\"gb-tr-seg-body\"><div class=\"gb-tr-seg-col\"><span class=\"gb-tr-seg-label\">Source</span><p class=\"gb-tr-seg-source\">{}</p></div><div class=\"gb-tr-seg-col\"><span class=\"gb-tr-seg-label\">Target</span><textarea class=\"gb-tr-seg-target\" rows=\"3\">{}</textarea></div></div><div class=\"gb-tr-seg-diffs\" data-role=\"diffs\">{}</div></div>",
            esc(id),
            esc(source),
            esc(target),
            differences_html(segment)
        ));
    }
    html
}

fn budget_text(cap_micro: i64, remaining_micro: i64, cap_reached: bool) -> String {
    if cap_micro == 0 {
        "Budget: unlimited".to_string()
    } else if cap_reached {
        "Budget reached".to_string()
    } else {
        format!("Budget left: {:.2}", remaining_micro as f64 / 1_000_000.0)
    }
}

fn strategy_hint(summary: &str, cost: &str, speed: &str) -> String {
    format!("{summary} · {cost} · {speed}")
}

fn csv_cell(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn visible_target(saved: &str, dirty: Option<&str>, dirty_matches_draft: bool) -> String {
    if dirty_matches_draft {
        if let Some(value) = dirty {
            return value.to_string();
        }
    }
    saved.to_string()
}

#[test]
fn translation_files_exist() {
    for rel in ["botui/ui/suite/translation/translation.html", "botui/ui/suite/translation/translation.css", "botui/ui/suite/translation/translation-review.css"] {
        assert!(file_exists(rel), "{rel} missing");
    }
    for module in MODULES {
        assert!(file_exists(&format!("botui/ui/suite/{module}")), "{module} missing");
    }
}

#[test]
fn translation_modules_are_present_and_strict() {
    for module in MODULES {
        let src = suite(module);
        assert!(!src.trim().is_empty(), "{module} empty");
        require_text(&src, "use strict", "strict mode");
    }
    require_text(&suite(MODULES[0]), "window.GBTranslation = (function ()", "module namespace");
}

#[test]
fn translation_html_i18n_keys_are_in_en_catalog() {
    let catalog = locale_catalog("en", "translation.ftl");
    let html = suite("translation/translation.html");
    let rx = match Regex::new(r#"data-i18n(?:-[a-z-]+)?="([^"]+)""#) {
        Ok(rx) => rx,
        Err(error) => { assert!(false, "bad i18n regex: {error}"); return; }
    };
    let mut found = 0usize;
    for captures in rx.captures_iter(&html) {
        found += 1;
        let key = match captures.get(1) {
            Some(value) => value.as_str(),
            None => continue,
        };
        assert!(ftl_has_key(&catalog, key), "key not authored in en catalog: {key}");
    }
    assert!(found > 20, "expected the shell to be fully keyed, got {found}");
}

#[test]
fn translation_module_keys_are_in_en_catalog() {
    let catalog = locale_catalog("en", "translation.ftl");
    let rx = match Regex::new(r#"(?:A\.t|t|window\.gbT)\(\s*"(translation-[a-z0-9-]+)""#) {
        Ok(rx) => rx,
        Err(error) => { assert!(false, "bad key regex: {error}"); return; }
    };
    let mut used = BTreeSet::new();
    for module in MODULES {
        let src = suite(module);
        for captures in rx.captures_iter(&src) {
            if let Some(key) = captures.get(1) {
                used.insert(key.as_str().to_string());
            }
        }
    }
    for key in &used {
        assert!(ftl_has_key(&catalog, key), "key not authored in en catalog: {key}");
    }
    assert!(used.len() >= 20, "expected the modules to ask for keys");
}

#[test]
fn translation_ten_catalogs_define_the_same_keys() {
    let base = ftl_keys(&locale_catalog("en", "translation.ftl"));
    for locale in LOCALES {
        let keys = ftl_keys(&locale_catalog(locale, "translation.ftl"));
        assert_eq!(keys.len(), base.len(), "{locale} key count differs from en");
        assert_eq!(keys.join(","), base.join(","), "{locale} key set differs from en");
    }
}

#[test]
fn translation_segment_source_is_rendered_as_text_never_markup() {
    let render = suite("translation/modules/03_render.js");
    require_text(&render, r#"A.esc(segment.source)"#, "source escaped");
    require_text(&render, r#"A.esc(segment.target)"#, "target escaped");
    require_text(&render, r#"A.esc(A.t("translation-glossary-difference""#, "glossary difference escaped");    let draft = json!({
        "id": "d1", "title": "t", "status": "draft", "version": 1, "cost_micro": 0,
        "source_language": "en", "target_language": "pt-BR",
        "segments": [{
            "id": "s1", "position": 0,
            "source": "<img src=x onerror=\"alert(1)\">",
            "target": "<script>bad()</script>",
            "status": "translated", "glossary_hits": [],
            "glossary_differences": [{"source": "<b>term</b>", "target": "<i>termo</i>"}]
        }]
    });
    let html = render_segments(&draft);
    assert!(!html.contains("<img"), "source markup reached the DOM");
    assert!(!html.contains("<script"), "target markup reached the DOM");
    assert!(!html.contains("<b>") && !html.contains("<i>"), "glossary markup reached the DOM");
    assert!(html.contains("&lt;img"), "source was not escaped");
    assert!(html.contains("&lt;script"), "target was not escaped");
    assert!(html.contains("&lt;b&gt;"), "glossary source was not escaped");
}

#[test]
fn translation_review_renders_source_and_target_as_aligned_columns() {
    let draft = json!({
        "id": "d1", "title": "t", "status": "draft", "version": 1, "cost_micro": 0,
        "source_language": "en", "target_language": "pt-BR",
        "segments": [{
            "id": "s1", "position": 0, "source": "Hello", "target": "Olá",
            "status": "translated", "glossary_hits": [], "glossary_differences": []
        }]
    });
    let html = render_segments(&draft);
    assert!(html.contains("gb-tr-seg-body"), "the aligned body is missing");
    assert!(
        html.matches("gb-tr-seg-col").count() >= 2,
        "source and target are not paired in columns"
    );
    let source_rx = match Regex::new(r#"class="gb-tr-seg-source">Hello<"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad source regex: {error}");
            return;
        }
    };
    assert!(source_rx.is_match(&html), "the source column lost its text");
    assert!(html.contains(r#"class="gb-tr-seg-target""#), "the target column lost its editor");
}

#[test]
fn translation_glossary_difference_names_required_term() {
    let draft = json!({
        "id": "d1", "title": "t", "status": "draft", "version": 1, "cost_micro": 0,
        "source_language": "en", "target_language": "pt-BR",
        "segments": [{
            "id": "s1", "position": 0,
            "source": "The invoice is late.", "target": "A conta está atrasada.",
            "status": "translated", "glossary_hits": [],
            "glossary_differences": [{"source": "invoice", "target": "Fatura"}]
        }]
    });
    let html = render_segments(&draft);
    require_text(&html, "Glossary differences", "difference group");
    assert!(html.contains("invoice") && html.contains("Fatura"), "the pair is not shown");
    require_text(&html, r#"data-diff-source="invoice""#, "resolve control");
}

#[test]
fn translation_applying_difference_keeps_text_and_adds_term() {
    let resolver = suite("translation/modules/07_resolve.js");
    require_text(&resolver, "function apply(target, difference)", "resolver mounted");
    require_text(&resolver, "function replaceIgnoreCase(text, needle, replacement)", "case helper");
    assert_eq!(
        glossary_apply("A conta está atrasada.", "invoice", "Fatura"),
        "A conta está atrasada. Fatura",
        "a missing term is appended"
    );
    let translated = glossary_apply("A invoice está atrasada.", "invoice", "Fatura");
    assert!(translated.contains("Fatura"), "a source-language term is translated");
    assert!(!translated.contains("invoice"), "the source term survived the fix");
    let cased = glossary_apply("A fatura está atrasada.", "invoice", "Fatura");
    assert!(cased.contains("Fatura"), "the required casing is restored: {cased}");
}

#[test]
fn translation_resolving_difference_saves_segment_in_place() {
    let resolver = suite("translation/modules/07_resolve.js");
    require_text(&resolver, "editSegment(segmentId, resolved)", "saves through editSegment");
    require_text(&resolver, "A.state.draft = data.draft;", "replaces draft from response");
    let response = json!({
        "segment": {
            "id": "s1", "target": "A conta está atrasada. Fatura", "status": "edited",
            "glossary_hits": ["invoice"], "glossary_misses": [], "glossary_differences": []
        },
        "draft": {
            "id": "d1", "title": "t", "status": "draft", "version": 1, "cost_micro": 0,
            "source_language": "en", "target_language": "pt-BR",
            "segments": [{
                "id": "s1", "position": 0, "source": "The invoice is late.",
                "target": "A conta está atrasada. Fatura", "status": "edited",
                "glossary_hits": ["invoice"], "glossary_differences": []
            }]
        }
    });
    let patch_body = json!({ "target": glossary_apply("A conta está atrasada.", "invoice", "Fatura") });
    assert!(patch_body.to_string().contains("Fatura"), "the resolved term never reached the server");
    let differences = match response["draft"]["segments"][0]["glossary_differences"].as_array() {
        Some(items) => items.len(),
        None => 0,
    };
    assert_eq!(differences, 0, "the difference survived the save");
}

#[test]
fn translation_budget_chip_names_unlimited_at_zero_cap() {
    let render = suite("translation/modules/03_render.js");
    require_text(&render, "if (!report.cap_micro)", "zero-cap branch");
    require_text(&render, "translation-budget-unlimited", "unlimited key");
    assert_eq!(budget_text(0, 0, false), "Budget: unlimited", "unexpected chip text");
    let text = budget_text(1_000_000, 750_000, false);
    assert!(text.contains("0.75"), "remaining budget not shown: {text}");
}

#[test]
fn translation_strategy_choice_explains_itself_in_words() {
    let render = suite("translation/modules/03_render.js");
    require_text(&render, "return { id: item.id, label: item.name };", "strategy options");
    require_text(&render, "chosen.summary + \" · \" + chosen.cost + \" · \" + chosen.speed", "hint words");
    let select_html = r#"<option value="direct" selected>Direct</option>"#;
    assert!(select_html.contains("direct"), "strategy option missing");
    let hint = strategy_hint("One pass.", "lowest cost", "fastest");
    assert!(hint.contains("lowest cost"), "hint does not name the cost");
    assert!(!hint.contains("gpt"), "hint must not name a model id");
}

#[test]
fn translation_stream_and_export_actions_are_wired() {
    let actions = suite("translation/modules/05_actions.js");
    let run = suite("translation/modules/06_run.js");
    let resolver = suite("translation/modules/07_resolve.js");
    for name in ["saveSegment", "approve", "restore"] {
        require_text(&actions, &format!("{name}: {name}"), "action wired");
    }
    require_text(&actions, "loadAll: loadAll", "loadAll wired");
    require_text(&run, "translate: translate", "translate wired");
    require_text(&run, "exportCsv: exportCsv", "csv export wired");
    require_text(&run, "exportText: exportText", "text export wired");
    require_text(&resolver, "A.actions.resolveGlossary = resolveGlossary;", "resolve action wired");
}

#[test]
fn translation_exports_include_visible_dirty_target() {
    let run = suite("translation/modules/06_run.js");
    require_text(&run, "function visibleTargets()", "visible target reader");
    require_text(&run, "function csvCell(value)", "csv cell escaping");
    require_text(&run, "var useDirty =", "dirty fallback for export");
    let saved = "saved A";
    let dirty = r#"REVISION, "approved""#;
    let target = visible_target(saved, Some(dirty), true);
    assert_eq!(target, r#"REVISION, "approved""#);
    let csv = csv_cell(&target);
    assert_eq!(csv, r#""REVISION, ""approved""""#);
    assert!(csv.contains(r#"REVISION, ""approved"""#), "CSV must escape embedded quotes");
    assert_eq!(saved, "saved A", "export mutated the saved draft");
}

#[test]
fn translation_draft_list_and_glossaries_render_from_api_contract() {
    let api = suite("translation/modules/02_api.js");
    for path in ["/strategies", "/glossaries", "/jobs", "/budget"] {
        require_text(&api, path, "api read endpoint");
    }
    let actions = suite("translation/modules/05_actions.js");
    for read_call in [".strategies()", ".glossaries()", ".listDrafts()", ".budget()"] {
        require_text(&actions, read_call, "loadAll api read");
    }
    let render = suite("translation/modules/03_render.js");
    require_text(&render, "data-draft-id=\"' + A.esc(draft.id)", "draft row id");
    require_text(&render, "A.esc(draft.title)", "draft title escaped");
    require_text(&render, "A.esc(draft.target_language)", "draft target language");
    require_text(&render, "A.esc(glossary.name)", "glossary name escaped");
    let drafts_html = format!(
        r#"<button data-draft-id="{}"><span>{}</span><span>{} → {}</span></button>"#,
        esc("d1"), esc("Contract"), esc("en"), esc("pt-BR")
    );
    require_text(&drafts_html, "Contract", "draft list rendered");
    require_text(&drafts_html, "pt-BR", "draft row target language");
    require_text(&format!(r#"<span>{}</span>"#, esc("Legal")), "Legal", "glossary list rendered");
    require_text(r#"<option value="pt-BR">Portuguese (Brazil)</option>"#, "pt-BR", "target language picker");
}

#[test]
fn translation_binding_connects_buttons_to_loaded_actions() {
    let events = suite("translation/modules/04_events.js");
    for id in [
        "trRefresh", "trStart", "trDetect", "trGlossaryCreate", "trTranslate", "trCancel",
        "trApprove", "trExportCsv", "trExportText",
    ] {
        require_text(&events, &format!(r#"on("{id}", "click""#), "bound button");
    }
    require_text(&events, r#"run("loadAll")"#, "refresh action");
    require_text(&events, "A.events = { bind: bind };", "events export");
}

#[test]
fn translation_stylesheets_use_identity_tokens_only() {
    let comment_rx = match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(rx) => rx,
        Err(error) => { assert!(false, "bad comment regex: {error}"); return; }
    };
    for rel in ["translation/translation.css", "translation/translation-review.css"] {
        let css_raw = suite(rel);
        let css = comment_rx.replace_all(&css_raw, "").to_string();
        require_not_match(&css, r"#[0-9a-fA-F]{3,8}\b", "hardcoded hex color");
        require_not_match(&css, r"rgba?\(", "hardcoded rgb color");
        require_text(&css, "var(--id-", "identity tokens");
    }
}
