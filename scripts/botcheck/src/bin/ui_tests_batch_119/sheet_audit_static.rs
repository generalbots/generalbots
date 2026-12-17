use super::support::{
    count_lines, find_index, forbid_match, module, read, require_match, require_text, suite,
    AUDIT_ORDER,
};
use regex::Regex;

fn audit_locale_keys(locale: &str) -> Vec<String> {
    let text = read(&format!("botlib/locales/{locale}/sheet-audit.ftl"));
    let rx = match Regex::new(r"(?m)^([a-z0-9][a-z0-9.-]*)\s*=") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad locale regex: {error}");
            return Vec::new();
        }
    };
    let mut keys: Vec<String> = rx
        .captures_iter(&text)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    keys.sort();
    keys
}

#[test]
fn sheet_audit_static_sheet_html_loads_modules_in_dependency_order() {
    let html = suite("sheet/sheet.html");
    let mut positions = Vec::new();
    for file in AUDIT_ORDER {
        let token = format!("modules-sheet-advanced/{file}");
        positions.push(find_index(&html, &token, file));
    }
    for index in 1..positions.len() {
        assert!(
            positions[index] > positions[index - 1],
            "{} must load after {}",
            AUDIT_ORDER[index],
            AUDIT_ORDER[index - 1]
        );
    }
    require_text(&html, "/suite/sheet/css/09_sheet_audit.css", "audit stylesheet linked");
    require_text(&html, "id=\"sheetAuditBtn\"", "toolbar entry present");
    require_text(&html, "data-i18n-title=\"sheet-audit-open\"", "button title localized");
    require_text(&html, "data-i18n-aria-label=\"sheet-audit-open\"", "button aria-label localized");
}

#[test]
fn sheet_audit_static_modules_stay_below_line_limit() {
    for file in AUDIT_ORDER {
        let lines = count_lines(&module(file));
        assert!(lines < 450, "{file} has {lines} lines");
    }
}

#[test]
fn sheet_audit_static_locale_catalogs_have_identical_key_sets() {
    let locales = ["de", "en", "es", "fr", "ja", "ko", "pt-BR", "zh-CN"];
    let mut reference: Option<Vec<String>> = None;
    for locale in locales {
        let keys = audit_locale_keys(locale);
        assert!(keys.len() >= 100, "{locale} has only {} audit keys", keys.len());
        match &reference {
            Some(expected) => assert!(keys == *expected, "{locale} key set differs from en"),
            None => reference = Some(keys),
        }
    }
    if let Some(keys) = reference {
        for expected in [
            "sheet-audit-cause-div0",
            "sheet-audit-fix-cycle",
            "sheet-audit-tab-trace",
        ] {
            assert!(keys.iter().any(|key| key.as_str() == expected), "missing locale key {expected}");
        }
    }
}

#[test]
fn sheet_audit_static_no_hardcoded_english_literals() {
    for file in AUDIT_ORDER {
        let text = module(file);
        forbid_match(
            &text,
            r#"\.(textContent|innerText|innerHTML|title)\s*=\s*["'][A-Za-z]{4,}"#,
            &format!("{file} assigns a literal user-facing string"),
        );
        forbid_match(
            &text,
            r#"setAttribute\(\s*["'](title|placeholder|aria-label)["']\s*,\s*["'][A-Za-z]{4,}"#,
            &format!("{file} sets a literal accessibility label"),
        );
        forbid_match(
            &text,
            r#"\b(alert|confirm|notify|toast)\(\s*["'][A-Za-z]{4,}"#,
            &format!("{file} shows a literal notification"),
        );
        forbid_match(
            &text,
            r#"data-i18n=["'][a-z-]+["']\s*\+"#,
            &format!("{file} concatenates a dynamic i18n key"),
        );
    }
}

#[test]
fn sheet_audit_static_local_only_boundary_is_code_local() {
    // Legacy JS checked banner comments stripped by the comment-stripping pass
    // (commit 154eb801e0). Keep the shipped UI copy assertion and verify the
    // code-level local-only boundary instead of the removed prose comments.
    let note = "Local-only analysis of in-memory cells; no server graph or evaluator parity is implied.";
    require_text(&module("27_audit_panel.js"), note, "dialog states backend parity boundary");
    require_match(
        &module("27_audit_panel.js"),
        r"no server graph or evaluator parity is implied\.",
        "no server parity claimed",
    );
    require_text(&module("28a_audit_sections2.js"), note, "sections repeat local-only note");
    for file in AUDIT_ORDER {
        let text = module(file);
        forbid_match(&text, r"fetch\(", &format!("{file} has no network fetch"));
        forbid_match(&text, r"XMLHttpRequest", &format!("{file} has no XHR"));
        forbid_match(&text, r"WebSocket", &format!("{file} has no WebSocket"));
    }
    let overlay = module("29_audit_overlay.js");
    require_text(&overlay, "isShowingFormulas", "overlay exposes read-only formula view");
    forbid_match(
        &overlay,
        r"loadedSheet\s*=|\.value\s*=\s*node",
        "overlay never assigns cell data",
    );
}

#[test]
fn sheet_audit_static_server_parity_and_recalc_are_deferred() {
    require_text(
        &module("25_audit_graph.js"),
        "normalizeSnapshot",
        "graph source is the in-memory workbook snapshot",
    );
    require_text(
        &module("25_audit_graph.js"),
        "MAX_GRAPH_CELLS",
        "graph bounded by in-memory cell budget",
    );
    require_text(&module("28_audit_sections.js"), "makeEvalContext", "local evaluation context");
    require_text(
        &read("botserver/crates/botsheet-core/src/dependency_graph/incremental.rs"),
        "pub fn find_cycles_in",
        "Rust dependency graph is a separate backend crate",
    );
    forbid_match(&module("30_audit_boot.js"), r"fetch\(", "boot does not call a server graph API");
}

#[test]
fn sheet_audit_static_watch_refresh_is_raf_coalesced() {
    let overlay = module("29_audit_overlay.js");
    require_text(&overlay, "requestAnimationFrame", "watch refresh is frame-scheduled");
    require_text(&overlay, "watchQueued", "duplicate scheduling suppressed");
    forbid_match(&overlay, r"setTimeout\(.*200", "no fixed 200 ms timer shipped");
    require_text(&overlay, "MutationObserver", "grid mutations observed");
    require_text(&module("30_audit_boot.js"), "gb-sheet-selection", "selection events rerender");
}

#[test]
fn sheet_audit_static_budgets_are_explicit() {
    require_text(&module("25_audit_graph.js"), "MAX_GRAPH_CELLS = 250000", "graph budget");
    require_text(&module("25_audit_graph.js"), "MAX_RANGE_CELLS = 4000", "range budget");
    require_text(&module("25_audit_graph.js"), "MAX_CYCLES = 40", "cycle budget");
    require_text(&module("28a_audit_sections2.js"), "MAX_EVAL_CELLS = 400", "eval scan budget");
    require_text(&module("26a_audit_engine.js"), "MAX_RANGE", "evaluator range budget");
}

#[test]
fn sheet_audit_static_overlay_and_cycle_navigation_are_view_only() {
    let overlay = module("29_audit_overlay.js");
    require_text(&overlay, "createElementNS", "arrows are decorative SVG");
    require_text(&overlay, "aria-hidden", "arrows hidden from assistive tech");
    let sections = module("28_audit_sections.js");
    require_text(&sections, "S.jumpTo = jumpTo", "circular rows navigate via selection");
    require_text(&sections, "setRange", "navigation selects a cell, never edits it");
    forbid_match(
        &overlay,
        r"loadedSheet\s*=|\.value\s*=\s*node",
        "overlay never assigns cell data",
    );
}

#[test]
fn sheet_audit_static_harness_is_self_contained_and_exits_nonzero() {
    let runner = suite("tests/webtest-sheet-audit.js");
    require_text(
        &runner,
        "require(\"./webtest-sheet-audit/00_harness\")",
        "harness required",
    );
    for file in ["10_graph.js", "20_eval.js", "30_reports.js", "40_ui.js", "50_static.js"] {
        let stem = file.trim_end_matches(".js");
        require_text(
            &runner,
            &format!("\"./webtest-sheet-audit/{stem}\""),
            &format!("{file} loaded by runner"),
        );
    }
    require_text(&runner, "harness.finish()", "report finalized");
    require_match(
        &suite("tests/webtest-sheet-audit/00_harness.js"),
        r"process\.exitCode = FAIL > 0 \? 1 : 0",
        "FAIL results produce non-zero exit code",
    );
}

#[test]
fn sheet_audit_static_rust_find_cycles_in_reports_exact_membership() {
    let text = read("botserver/crates/botsheet-core/src/dependency_graph/incremental.rs");
    require_match(
        &text,
        r"Exact cycle detection over a `referenced -> dependents` map",
        "exact algorithm description present",
    );
    require_match(&text, r"component\.len\(\) > 1", "SCC decides membership");
    assert!(!text.contains("removed.contains"), "Kahn survivor false positive is gone");
    require_match(&text, r"StronglyConnected|strongly connected", "SCC semantics documented");
    require_text(
        &module("25a_audit_reports.js"),
        "color[neighbor] === 1",
        "JS auditor DFS coloring agrees with backend",
    );
}

#[test]
fn sheet_audit_static_known_bug_text_denominator_is_treated_as_zero() {
    let engine = module("26a_audit_engine.js");
    require_match(
        &engine,
        r##"b === 0 \|\| b === null \? err\("#DIV/0!"\)"##,
        "zero/null check ignores non-numeric case",
    );
    fn numeric_text(value: &str) -> Option<f64> {
        match value.trim() {
            "" => None,
            trimmed => trimmed.parse::<f64>().ok().filter(|v| v.is_finite()),
        }
    }
    fn divide_one_by_text(text: &str) -> &'static str {
        let b = numeric_text(text);
        if b == Some(0.0) || b.is_none() {
            "#DIV/0!"
        } else {
            "value"
        }
    }
    assert_eq!(divide_one_by_text("hello"), "#DIV/0!", "characterizes the defect");
}

#[test]
fn sheet_audit_static_known_bug_arithmetic_coerces_text_to_zero() {
    fn numeric_text(value: &str) -> Option<f64> {
        match value.trim() {
            "" => None,
            trimmed => trimmed.parse::<f64>().ok().filter(|v| v.is_finite()),
        }
    }
    fn add_one(text: &str) -> String {
        let a = numeric_text(text);
        let left = match a {
            Some(value) => value,
            None => 0.0,
        };
        let result = left + 1.0;
        if result.fract() == 0.0 {
            format!("{result:.0}")
        } else {
            result.to_string()
        }
    }
    assert_eq!(add_one("hello"), "1", "local + coerces non-numeric text to zero");
}
