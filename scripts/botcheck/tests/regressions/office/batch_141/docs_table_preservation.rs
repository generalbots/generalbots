use super::support::{read, require_text, suite};
use rquickjs::{Context, Runtime};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[test]
fn docs_table_preservation_source_contracts() {
    let model = suite("docs/modules/33_tables_model.js");
    let commit = suite("docs/modules/33b_tables_commit.js");
    let ops = suite("docs/modules/34_tables_ops.js");
    let format = suite("docs/modules/34b_tables_format.js");

    for needle in [
        "function buildModel", "function modelToTable", "model.extras.push",
        "model.sections.push", "model.order.push", "ref.rowSpan > 1",
        "ref.colSpan > 1", "if (ref.scope) cell.setAttribute(\"scope\"",
        "cell.innerHTML = ref.html || \"&nbsp;\"", "rowSections", "rowSectionIdx",
        "sectionAttrs: { thead: [], tbody: [], tfoot: [] }",
    ] {
        require_text(&model, needle, &format!("table model carries {needle}"));
    }
    for needle in [
        "function applyModel", "tableUndo.push", "tableRedo.length = 0",
        "applyTableHistory(\"undo\")", "applyTableHistory(\"redo\")",
        "beforeHtml !== afterHtml", "tableUndo.length > 30",
        "window.gbFormat = function (command)", "NS.save()",
    ] {
        require_text(&commit, needle, &format!("table commit carries {needle}"));
    }
    for needle in [
        "OPS.insertRow", "OPS.deleteRow", "OPS.insertCol", "OPS.deleteCol",
        "OPS.merge", "OPS.split", "docs-tables-no-merge", "docs-tables-no-split",
        "ref.rowSpan", "ref.colSpan", "model.rowSections", "model.rowSectionIdx",
    ] {
        require_text(&ops, needle, &format!("table ops carries {needle}"));
    }
    for needle in [
        "OPS.toggleShading", "docs-cell-shade", "OPS.vAlign", "docs-cell-valign-",
        "OPS.setColumnWidth", "OPS.autofit", "docs-tbl-fit-", "data-docs-tbl-fit",
        "function stripWidths", "function distributeColumns", "OPS.sort",
        "docs-tables-sort-spans", "rawScope === \"table\"", "function parseNumberText",
        "function parseDateText", "function compareSortValues", "return desc ? -cmp : cmp",
        "localeCompare", "descending", "table-layout",
    ] {
        require_text(&format, needle, &format!("table format carries {needle}"));
    }
}

#[derive(Clone, Debug)]
struct Row {
    key: String,
    cells: Vec<String>,
    group: usize,
    spans: bool,
}

fn parse_number(text: &str) -> Option<f64> {
    let mut raw: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    let mut negative = false;
    if raw.starts_with('(') && raw.ends_with(')') {
        negative = true;
        raw = raw[1..raw.len() - 1].to_string();
    }
    for symbol in ["R$", "US$", "$", "€", "£", "¥", "₹", "USD", "EUR", "BRL", "GBP", "JPY"] {
        raw = raw.replace(symbol, "");
    }
    if raw.ends_with('%') {
        raw = raw.trim_end_matches('%').to_string();
    }
    let value: f64 = raw.parse().ok()?;
    Some(if negative { -value } else { value })
}

fn parse_date(text: &str) -> Option<String> {
    let raw = text.trim();
    let parts: Vec<&str> = raw.split('-').collect();
    if parts.len() == 3 && parts[0].len() == 4 {
        let y: i32 = parts[0].parse().ok()?;
        let m: i32 = parts[1].parse().ok()?;
        let d: i32 = parts[2].parse().ok()?;
        if (1..=12).contains(&m) && (1..=31).contains(&d) {
            return Some(format!("{y:04}-{m:02}-{d:02}"));
        }
    }
    None
}

fn compare_values(a: &str, b: &str, kind: &str) -> Ordering {
    if a.is_empty() || b.is_empty() {
        return if a == b {
            Ordering::Equal
        } else if a.is_empty() {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    if kind == "numeric" {
        return match (parse_number(a), parse_number(b)) {
            (Some(left), Some(right)) => left.partial_cmp(&right).unwrap_or(Ordering::Equal),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => compare_text(a, b),
        };
    }
    if kind == "date" {
        return match (parse_date(a), parse_date(b)) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => compare_text(a, b),
        };
    }
    compare_text(a, b)
}

fn compare_text(a: &str, b: &str) -> Ordering {
    let left = a.to_lowercase();
    let right = b.to_lowercase();
    left.cmp(&right)
}

fn sort_rows(rows: &[Row], col: usize, kind: &str, desc: bool, scope_table: bool) -> Option<Vec<Row>> {
    if rows.iter().any(|row| row.spans) {
        return None;
    }
    let sort_slice = |slice: &[Row]| -> Vec<Row> {
        let mut indexed: Vec<(usize, Row)> = slice.iter().cloned().enumerate().collect();
        indexed.sort_by(|(ai, a), (bi, b)| {
            let mut cmp = compare_values(&a.cells[col], &b.cells[col], kind);
            if desc {
                cmp = cmp.reverse();
            }
            if cmp == Ordering::Equal {
                ai.cmp(bi)
            } else {
                cmp
            }
        });
        indexed.into_iter().map(|(_, row)| row).collect()
    };
    if scope_table {
        return Some(sort_slice(rows));
    }
    let mut groups: BTreeMap<usize, Vec<Row>> = BTreeMap::new();
    for row in rows {
        groups.entry(row.group).or_default().push(row.clone());
    }
    let mut out = Vec::new();
    for group in 0..groups.len() {
        if let Some(rows) = groups.get(&group) {
            out.extend(sort_slice(rows));
        }
    }
    Some(out)
}

#[derive(Clone, Debug)]
struct FitState {
    policy: String,
    style: BTreeMap<String, String>,
    cols: Vec<String>,
    nested_cols: Vec<String>,
    colspan: Option<String>,
}

fn apply_fit(mut state: FitState, mode: &str, width: Option<i64>) -> FitState {
    state.policy = mode.to_string();
    match mode {
        "contents" => {
            state.style.remove("width");
            state.style.insert("table-layout".to_string(), "auto".to_string());
        }
        "page" => {
            state.style.insert("width".to_string(), "100%".to_string());
            state.style.insert("table-layout".to_string(), "auto".to_string());
        }
        "fixed" => {
            if let Some(px) = width {
                state.style.insert("width".to_string(), format!("{}px", px));
            }
            state.style.insert("table-layout".to_string(), "fixed".to_string());
        }
        "distribute" => {
            state.style.insert("table-layout".to_string(), "fixed".to_string());
            let count = state.cols.len().max(1);
            let each = format!("{}%", 100 / count);
            state.cols = vec![each; state.cols.len()];
        }
        _ => {}
    }
    state
}

fn fresh_fit() -> FitState {
    let mut style = BTreeMap::new();
    style.insert("margin-left".to_string(), "20px".to_string());
    style.insert("width".to_string(), "82%".to_string());
    style.insert("background".to_string(), "#0f766e".to_string());
    FitState {
        policy: String::new(),
        style,
        cols: vec!["80%".to_string(), "20%".to_string()],
        nested_cols: vec!["33%".to_string()],
        colspan: Some("2".to_string()),
    }
}

#[test]
fn docs_table_sorting_and_fit_model() {
    let numeric = vec![
        Row { key: "Ten".to_string(), cells: vec!["Ten".to_string(), "10".to_string()], group: 0, spans: false },
        Row { key: "Two".to_string(), cells: vec!["Two".to_string(), "2".to_string()], group: 0, spans: false },
        Row { key: "One".to_string(), cells: vec!["One".to_string(), "1".to_string()], group: 0, spans: false },
    ];
    let sorted = sort_rows(&numeric, 1, "numeric", false, true).unwrap_or_default();
    let names: Vec<&str> = sorted.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(names, vec!["One", "Two", "Ten"], "numeric sort orders 1,2,10");

    let dates = vec![
        Row { key: "Dec".to_string(), cells: vec!["2024-12-01".to_string()], group: 0, spans: false },
        Row { key: "Jan".to_string(), cells: vec!["2023-01-15".to_string()], group: 0, spans: false },
        Row { key: "Feb".to_string(), cells: vec!["2024-02-10".to_string()], group: 0, spans: false },
    ];
    let dates_sorted = sort_rows(&dates, 0, "date", false, true).unwrap_or_default();
    let date_order: Vec<&str> = dates_sorted.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(date_order, vec!["Jan", "Feb", "Dec"], "date sort chronological");

    let texts = vec![
        Row { key: "banana".to_string(), cells: vec!["banana".to_string()], group: 0, spans: false },
        Row { key: "Apple".to_string(), cells: vec!["Apple".to_string()], group: 0, spans: false },
        Row { key: "cherry".to_string(), cells: vec!["cherry".to_string()], group: 0, spans: false },
    ];
    let texts_sorted = sort_rows(&texts, 0, "text", false, true).unwrap_or_default();
    let text_order: Vec<&str> = texts_sorted.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(text_order, vec!["Apple", "banana", "cherry"], "text sort is case-insensitive");

    let scoped = vec![
        Row { key: "A3".to_string(), cells: vec!["3".to_string()], group: 0, spans: false },
        Row { key: "A1".to_string(), cells: vec!["1".to_string()], group: 0, spans: false },
        Row { key: "B4".to_string(), cells: vec!["4".to_string()], group: 1, spans: false },
        Row { key: "B2".to_string(), cells: vec!["2".to_string()], group: 1, spans: false },
    ];
    let grouped = sort_rows(&scoped, 0, "numeric", false, false).unwrap_or_default();
    let group_values: Vec<&str> = grouped.iter().map(|row| row.cells[0].as_str()).collect();
    assert_eq!(group_values, vec!["1", "3", "2", "4"], "group scope sorts each tbody independently");
    let table_wide = sort_rows(&scoped, 0, "numeric", false, true).unwrap_or_default();
    let table_values: Vec<&str> = table_wide.iter().map(|row| row.cells[0].as_str()).collect();
    assert_eq!(table_values, vec!["1", "2", "3", "4"], "table scope sorts complete records across groups");

    let with_span = vec![
        Row { key: "Wide".to_string(), cells: vec!["Wide".to_string()], group: 0, spans: true },
        Row { key: "Apple".to_string(), cells: vec!["Apple".to_string()], group: 0, spans: false },
    ];
    assert!(sort_rows(&with_span, 0, "numeric", false, true).is_none(), "sort rejects spans");

    let contents = apply_fit(fresh_fit(), "contents", None);
    assert_eq!(contents.policy, "contents");
    assert!(!contents.style.contains_key("width"), "autofit contents clears table width");
    assert_eq!(contents.style.get("margin-left").map(|v| v.as_str()), Some("20px"));
    let page = apply_fit(fresh_fit(), "page", None);
    assert_eq!(page.style.get("width").map(|v| v.as_str()), Some("100%"));
    let fixed = apply_fit(fresh_fit(), "fixed", Some(300));
    assert_eq!(fixed.style.get("width").map(|v| v.as_str()), Some("300px"));
    assert_eq!(fixed.style.get("table-layout").map(|v| v.as_str()), Some("fixed"));
    let distributed = apply_fit(fresh_fit(), "distribute", None);
    assert_eq!(distributed.style.get("table-layout").map(|v| v.as_str()), Some("fixed"));
    assert_eq!(distributed.cols, vec!["50%".to_string(), "50%".to_string()]);
    assert_eq!(distributed.nested_cols, vec!["33%".to_string()], "nested colgroup untouched");
    assert_eq!(distributed.colspan.as_deref(), Some("2"), "merged colspan preserved");
}

/// #4208 runtime DOM regression.
///
/// Executes the shipped Docs table modules inside QuickJS against the shared
/// `mini_dom` fixture (no browser). Each operation runs on a fresh table and
/// compares serialized structure (`article.innerHTML`), rendered layout
/// signature, keyboard focus, saved content and accessibility (a11y)
/// references in isolation and after one undo/redo step. The fixture also
/// checks querySelector-visible node identities, spans, scope and IDREFs.
#[test]
fn docs_table_dom_operations_round_trip_structure_layout_focus_saved_content_and_a11y() {
    let mini_dom = read("botui/tests/lib/mini_dom.js");
    let scenario_base = read("scripts/botcheck/tests/fixtures/docs_table_fixtures/docs_table_dom_base.js");
    let scenario = read("scripts/botcheck/tests/fixtures/docs_table_fixtures/docs_table_dom.js");
    let sources = [
        ("33_tables_model.js", read("botui/ui/suite/docs/modules/33_tables_model.js")),
        ("33b_tables_commit.js", read("botui/ui/suite/docs/modules/33b_tables_commit.js")),
        ("34_tables_ops.js", read("botui/ui/suite/docs/modules/34_tables_ops.js")),
        ("34b_tables_format.js", read("botui/ui/suite/docs/modules/34b_tables_format.js")),
        ("36_tables_a11y.js", read("botui/ui/suite/docs/modules/36_tables_a11y.js")),
    ];

    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            assert!(false, "quickjs runtime: {error}");
            return;
        }
    };
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = match Context::full(&runtime) {
        Ok(context) => context,
        Err(error) => {
            assert!(false, "quickjs context: {error}");
            return;
        }
    };
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>("var module = { exports: {} }; var exports = module.exports;")
            .map_err(|error| format!("init module shim: {error}"))?;
        ctx.eval::<(), _>(mini_dom.as_str())
            .map_err(|error| format!("load mini_dom.js: {error}"))?;
        ctx.eval::<(), _>("globalThis.createDocument = module.exports.createDocument;")
            .map_err(|error| format!("read createDocument: {error}"))?;
        ctx.eval::<(), _>(scenario_base.as_str())
            .map_err(|error| format!("load docs table DOM base: {error}"))?;
        ctx.eval::<(), _>(scenario.as_str())
            .map_err(|error| format!("load docs table DOM scenario: {error}"))?;
        for (name, source) in &sources {
            ctx.eval::<(), _>(source.as_str())
                .map_err(|error| format!("load {name}: {error}"))?;
        }
        ctx.eval::<(), _>("globalThis.__RESULT__ = JSON.stringify(globalThis.__runDocs4208());")
            .map_err(|error| format!("run docs table DOM scenario: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        assert!(false, "{error}");
        return;
    }
    let raw = match context.with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''")) {
        Ok(raw) => raw,
        Err(error) => {
            assert!(false, "read docs table DOM result: {error}");
            return;
        }
    };
    let result: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "docs table DOM result is not JSON: {error} ({raw})");
            return;
        }
    };
    let failures: Vec<String> = result
        .get("failures")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    assert!(failures.is_empty(), "docs table DOM failures: {failures:?}");
    let passed = result.get("passed").and_then(Value::as_u64).unwrap_or(0);
    assert!(passed >= 2000, "expected rounded DOM comparisons, got {passed}");
    let cases = result.get("cases").and_then(Value::as_u64).unwrap_or(0);
    assert_eq!(cases, 20, "all isolated table edit cases must run");
}
