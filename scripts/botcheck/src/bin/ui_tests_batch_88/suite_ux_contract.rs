use super::support::{file_exists, read, repo_root, require_text, suite};
use regex::Regex;
use std::collections::BTreeSet;

fn matches(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            false
        }
    }
}

fn captures(text: &str, pattern: &str) -> Vec<String> {
    let re = match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return Vec::new();
        }
    };
    re.captures_iter(text)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

fn find_span(text: &str, pattern: &str) -> Option<(usize, usize)> {
    match Regex::new(pattern) {
        Ok(re) => re.find(text).map(|m| (m.start(), m.end())),
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            None
        }
    }
}

fn named_by_id(rel: &str, ids: &[&str]) {
    let text = suite(rel);
    let mut label_for = BTreeSet::new();
    if let Ok(re) = Regex::new(r#"<label\b[^>]*\bfor\s*=\s*"([^"]+)""#) {
        for cap in re.captures_iter(&text) {
            if let Some(value) = cap.get(1) {
                label_for.insert(value.as_str().to_string());
            }
        }
    }
    for id in ids {
        let pattern = format!(r#"<(?:input|select|textarea)\b[^>]*\bid="{}""#, regex::escape(id));
        let span = match find_span(&text, &pattern) {
            Some(value) => value,
            None => {
                assert!(false, "{rel}: field #{id} exists");
                continue;
            }
        };
        let tag_start = match text[..span.0 + 1].rfind('<') {
            Some(value) => value,
            None => {
                assert!(false, "{rel}: field #{id} tag start");
                continue;
            }
        };
        let tag_end = match text[span.0..].find('>') {
            Some(offset) => span.0 + offset + 1,
            None => {
                assert!(false, "{rel}: field #{id} tag end");
                continue;
            }
        };
        let tag = &text[tag_start..tag_end];
        let named = label_for.contains(*id) || matches(tag, r#"\baria-label(?:ledby)?\s*="#);
        assert!(named, "{rel}: field #{id} has an accessible name");
    }
}

fn table_tags(text: &str) -> Vec<(usize, String)> {
    let re = match Regex::new(r"<table\b([^>]*)>") {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "bad table regex: {error}");
            return Vec::new();
        }
    };
    re.captures_iter(text)
        .filter_map(|cap| {
            let whole = cap.get(0)?;
            let attrs = cap.get(1)?;
            Some((whole.start(), attrs.as_str().to_string()))
        })
        .collect()
}

#[test]
fn ux_contract_registry_routes_and_designer_surface() {
    let registry = suite("js/window-manager/01_registry.js");
    let re = match Regex::new(r#"\{ id: "([^"]+)".*?hxGet: "([^"]+)""#) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "registry regex: {error}");
            return;
        }
    };
    let mut entries = Vec::new();
    for line in registry.lines() {
        if let Some(cap) = re.captures(line) {
            if let (Some(id), Some(route)) = (cap.get(1), cap.get(2)) {
                entries.push((id.as_str().to_string(), route.as_str().to_string()));
            }
        }
    }
    assert!(entries.len() > 60, "registry exposes the supported app entries");
    let mut missing = Vec::new();
    for (id, route) in &entries {
        if !route.starts_with('/') {
            continue;
        }
        let rest = route.trim_start_matches('/');
        let clean = match rest.split('?').next() {
            Some(value) => value,
            None => rest,
        };
        let path = repo_root().join("botui/ui").join(clean);
        if !path.is_file() {
            missing.push(format!("{id} -> {route}"));
        }
    }
    assert!(missing.is_empty(), "every registry route resolves: {missing:?}");
    let mut designer: Option<&str> = None;
    for (id, route) in &entries {
        if id == "designer" {
            designer = Some(route.as_str());
        }
    }
    assert_eq!(
        designer,
        Some("/suite/designer.html"),
        "designer stays on the dialog-designer surface"
    );
    let designer_html = suite("designer.html");
    assert!(matches(&designer_html, r"<link[^>]+stylesheet[^>]+designer\.css"));
    assert!(matches(&designer_html, r"designer-container"));
}

#[test]
fn ux_contract_blocking_dialogs_and_source_guards() {
    let campaigns = suite("campaigns/campaigns.html");
    assert!(!matches(&campaigns, r"(^|[^.\w$])alert\s*\("), "campaigns has no bare alert()");
    assert!(!matches(&campaigns, r"(^|[^.\w$])confirm\s*\("), "campaigns has no bare confirm()");
    assert!(matches(&campaigns, r"GBModal\.confirm"), "campaigns deletion uses the suite dialog");
    assert!(
        matches(&campaigns, r"list-modal-status") && matches(&campaigns, r#"role="alert""#),
        "campaign save reports inline, not in a blocking alert"
    );
    assert!(
        !matches(&suite("recycle/recycle.js"), r"window\.confirm|globalThis\.confirm"),
        "recycle bin never falls back to a native confirm"
    );
    let native_guard = read("scripts/botcheck/src/bin/check-native-dialogs.rs");
    for snippet in ["Native dialog guard", "--self-test", "--check", "SCAN_ROOT"] {
        require_text(&native_guard, snippet, "native dialog guard (Python check replaced by Rust bin)");
    }
    let mobile_guard = read("scripts/botcheck/src/bin/check-mobile-budget.rs");
    for snippet in [
        "Mobile-form-factor ratchet",
        "Shrink-only baseline. Lower counts are always accepted; raising one fails --check.",
        "--self-test",
        "--check",
    ] {
        require_text(&mobile_guard, snippet, "mobile budget guard (Python check replaced by Rust bin)");
    }
    let baseline = read("scripts/mobile_budget_baseline.json");
    let parsed = match serde_json::from_str::<serde_json::Value>(&baseline) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "mobile baseline json: {error}");
            return;
        }
    };
    let counts = match parsed.get("counts").and_then(serde_json::Value::as_object) {
        Some(value) => value,
        None => {
            assert!(false, "mobile baseline counts object");
            return;
        }
    };
    for metric in ["vh100", "hover_only", "sub44", "bp_space"] {
        assert!(counts.get(metric).and_then(serde_json::Value::as_i64).is_some(), "baseline metric {metric}");
    }
}

#[test]
fn ux_contract_sample_content_and_live_registry_ids() {
    for (rel, needle, label) in [
        ("migration/modules/07_exec_preview.js", "preview", "migration preview is explicitly gated"),
        ("automations/automations-runs.js", "Preview only. Nothing is sent or executed.", "automation preview says it is not execution"),
        ("pos/pos.js", "sampleMode", "POS sample mode is explicit state"),
        ("pos/pos.html", "pos-sample-banner", "POS shows the sample banner where it is visible"),
        ("migration/modules/07_exec_preview.js", "REVIEW ONLY", "preview fixture is explicitly gated to review"),
    ] {
        require_text(&suite(rel), needle, label);
    }
    assert!(
        matches(
            &suite("pos/pos.html"),
            r#"(?i)role="status"[^>]*aria-live="polite"[^>]*sample|sample[^>]*role="status""#
        ),
        "POS sample banner is announced as status"
    );
    let registry = suite("js/window-manager/01_registry.js");
    assert!(!matches(&registry, r"(APP_ALIASES|APP_ALIAS_PARAMS|PIN_ALIASES|REMOVED_APPS)\s*="));
    let ownership = read("botserver/src/apps/registry/ownership_guard_tests.rs");
    assert!(!ownership.contains("RETIRED_IDS"), "server guard tests carry no retired-id table");
    let launcher = read("botserver/src/apps/registry/launcher_split_tests.rs");
    assert!(!launcher.contains("removed_apps_are_not_registered"), "server tests assert only live registry ids");
}

#[test]
fn ux_contract_forms_and_named_grids() {
    named_by_id("mail/mail.html", &["new-label-name", "new-label-color"]);
    named_by_id(
        "tax/tax.html",
        &["nfeDestinatario", "nfeCfop", "nfeProdutosDesc", "nfeProdutosValor", "nfeIcms"],
    );
    named_by_id("pos/pos.html", &["posSearch"]);
    named_by_id("xrm/xrm.html", &["opps-check-all"]);
    assert!(!matches(&suite("tax/tax.html"), r">\s*Destinatário\s*<"));

    for rel in ["hr/hr.html", "banking/banking.html", "handoff/handoff.html", "xrm/xrm.html"] {
        let text = suite(rel);
        let tables = table_tags(&text);
        assert!(!tables.is_empty(), "{rel}: has at least one data grid");
        let mut unnamed: Vec<usize> = Vec::new();
        for (start, attrs) in &tables {
            if matches(attrs.as_str(), r#"\baria-label(?:ledby)?\s*="#) {
                continue;
            }
            let mut end = (*start + 300).min(text.len());
            while end > *start && !text.is_char_boundary(end) {
                end -= 1;
            }
            if !text[*start..end].contains("<caption") {
                unnamed.push(*start);
            }
        }
        assert!(unnamed.is_empty(), "{rel}: every grid has a caption or accessible name");
    }
    assert!(matches(&read("botui/ui/suite/js/data-table.js"), r"data-gb-table|aria-sort"));
}

#[test]
fn ux_contract_integrations_workspace_browser_terminal_and_kyc() {
    let integrations = suite("integrations/integrations.html");
    let tabs = captures(&integrations, r#"data-tab="([^"]+)""#);
    let panels = captures(&integrations, r#"data-panel="([^"]+)""#);
    assert_eq!(tabs.len(), 7, "integrations declares seven tabs");
    assert!(tabs.iter().all(|tab| panels.contains(tab)), "every integration tab has its panel");
    assert!(integrations.contains("role=\"tablist\"") && integrations.contains("role=\"tabpanel\""));
    let events = suite("integrations/modules/04_events_b.js");
    require_text(&events, "aria-controls", "integration tabs receive reciprocal aria-controls");
    require_text(&events, "aria-labelledby", "detail dialog is named by its heading");
    assert!(matches(&events, r"ArrowRight|Home|End"), "integration tabs support keyboard navigation");

    let workspace = suite("workspace/workspace.html");
    assert!(matches(&workspace, r#"id="members-panel-toggle"[\s\S]*?aria-controls="members-panel-content""#));
    assert!(matches(&workspace, r#"id="members-panel-toggle"[\s\S]*?aria-expanded="false""#));
    assert!(matches(&workspace, r#"panel-toggle-label[^>]*data-i18n="workspace-members""#));
    assert!(matches(&workspace, r#"id="members-panel-content"[^>]*inert"#));
    let workspace_js = suite("workspace/workspace-inline.js");
    assert!(matches(&workspace_js, r"function setMembersPanel") && workspace_js.contains("aria-expanded"));
    assert!(matches(&workspace_js, r"content\.inert\s*=\s*!open"));

    let browser_tabs = suite("browser/browser-tabs.js");
    assert!(browser_tabs.contains("data-close=") && browser_tabs.contains("aria-label="));
    assert!(matches(&browser_tabs, r"event\.stopPropagation\(\)"));
    assert!(matches(&browser_tabs, r"if \(index < state\.activePage\) state\.activePage -= 1"));
    assert!(matches(&browser_tabs, r"focusTab\(Math\.min\(index"));
    let terminal = suite("js/terminal.js");
    assert!(terminal.contains("terminal-close-tab-confirm") && terminal.contains("end its shell session"));
    assert!(matches(&terminal, r"if \(index < this\.active\) this\.active -= 1"));
    assert!(matches(&terminal, r"this\.focusTab\(Math\.min\(index"));

    let kyc = suite("kyc/kyc.html");
    assert!(matches(&kyc, r#"id="kyc-signature-canvas"[\s\S]*?tabindex="0""#));
    assert!(kyc.contains("kyc-signature-keyboard-help"));
    assert!(kyc.contains("id=\"kyc-signature-review\"") && kyc.contains("kyc-signature-review-confirm"));
    assert!(kyc.contains("Typing a name here is not a signature"));
    assert!(kyc.contains("kyc-signature.js") || file_exists("botui/ui/suite/kyc/kyc-signature.js"));
}

#[test]
fn ux_contract_shared_interaction_requirements() {
    let bulk = suite("js/bulk-selection.js");
    assert!(matches(&bulk, r"function create") && bulk.contains("selectPage"));
    assert!(bulk.contains("offPageCount") && matches(&suite("xrm/xrm-records.js"), r"resultVersion|version"));
    assert!(file_exists("botui/ui/suite/js/activity/01_data.js"));
    let activity = suite("js/activity/01_data.js");
    assert!(matches(&activity, r#"id: "translation""#));
    assert!(matches(&activity, r"dry-run|Dry run"));
    let tour = suite("js/tour.js");
    assert!(tour.contains("isSuppressed") && tour.contains("isComplete"));
    assert!(suite("js/tour/01_progress.js").contains("resume"));
    let collab = suite("js/collab-undo-preview.js");
    assert!(collab.contains("conflicts") && collab.contains("needsReview"));
    assert!(collab.contains("undo-recovery"));
    let datetime = suite("js/gb-datetime.js");
    assert!(datetime.contains("parseDateOnly") && datetime.contains("dateOnlyValue"));
    assert!(datetime.contains("timeZoneName") && datetime.contains("allDay"));
    let live = suite("js/live-updates.js");
    assert!(live.contains("pending") && live.contains("setPaused"));
    let keyboard = suite("js/gb-keyboard.js");
    assert!(keyboard.contains("isComposing") && suite("js/window-manager/9x_keyboard_shortcuts.js").contains("composition"));
    let input_mode = suite("js/input-mode.js");
    assert!(matches(&input_mode, r"window\.GBInputMode|enter") && input_mode.contains("exitFullscreen"));
    assert!(file_exists("botui/ui/suite/js/review-draft.js"));
}

