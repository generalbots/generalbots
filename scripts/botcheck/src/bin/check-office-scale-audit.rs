//! Offline static audit of the office large-file / low-memory readiness work.
//!
//! Port of scripts/check_office_scale_audit.py (#2534). Read-only: never
//! builds botserver, never starts a browser and never mutates the tree. The
//! only child processes are the read-only office-memory and mobile-office
//! self-tests, run with cwd at the audited root.
//!
//! Usage: check-office-scale-audit [--root PATH]

use regex::Regex;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const REL_WINDOW: &str = "botserver/crates/botsheet/src/handlers/window.rs";
const REL_XLSX: &str = "botserver/crates/botsheet/src/storage/import/xlsx.rs";
const REL_IMPORT_MOD: &str = "botserver/crates/botsheet/src/storage/import/mod.rs";
const REL_BUDGET: &str = "botserver/crates/botsheet/src/scale/budget.rs";
const REL_PLANNER: &str = "botserver/crates/botsheet/src/scale/planner.rs";
const REL_RECALC: &str = "botserver/crates/botsheet/src/scale/recalc.rs";
const REL_ADMISSION: &str = "botserver/crates/botsheet/src/handlers/admission.rs";
const REL_EXPORT_IMPORT: &str = "botserver/crates/botsheet/src/handlers/export_import.rs";
const REL_POLICY: &str = "botserver/crates/botcore/src/shared/memory_admission/policy.rs";
const REL_ERROR: &str = "botserver/crates/botcore/src/shared/memory_admission/error.rs";
const REL_GB_BUDGET: &str = "botserver/crates/botcore/src/shared/memory_admission/budget.rs";
const REL_OFFICE_MEMORY: &str = "scripts/check_office_memory.py";
const REL_MOBILE_JS: &str = "botui/ui/suite/tests/webtest-ui-mobile-office.js";
const REL_SLO: &str = "ops/office-slo.yaml";
const REL_CI: &str = ".github/workflows/ci.yml";

const SOURCES: [&str; 15] = [
    REL_WINDOW,
    REL_XLSX,
    REL_IMPORT_MOD,
    REL_BUDGET,
    REL_PLANNER,
    REL_RECALC,
    REL_ADMISSION,
    REL_EXPORT_IMPORT,
    REL_POLICY,
    REL_ERROR,
    REL_GB_BUDGET,
    REL_OFFICE_MEMORY,
    REL_MOBILE_JS,
    REL_SLO,
    REL_CI,
];

const USAGE: &str = "usage: check-office-scale-audit [-h] [--root ROOT]";

struct Check {
    name: &'static str,
    ok: bool,
    detail: String,
}

impl Check {
    fn new(name: &'static str, ok: bool, detail: String) -> Self {
        Self { name, ok, detail }
    }
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    let text = fs::read_to_string(root.join(rel))
        .map_err(|exc| format!("cannot read {rel}: {exc}"))?;
    if text.trim().is_empty() {
        return Err(format!("{rel} is empty - audit would be vacuous"));
    }
    Ok(text)
}

fn line_of(text: &str, needle: &str) -> Option<usize> {
    for (number, line) in text.lines().enumerate() {
        if line.contains(needle) {
            return Some(number + 1);
        }
    }
    None
}

fn locator(rel: &str, text: &str, needle: &str) -> String {
    match line_of(text, needle) {
        Some(number) => format!("{rel}:{number}"),
        None => format!("{rel}:?"),
    }
}

fn starts_with(chars: &[char], index: usize, needle: &str) -> bool {
    let mut position = index;
    for expected in needle.chars() {
        match chars.get(position) {
            Some(&actual) if actual == expected => position += 1,
            _ => return false,
        }
    }
    true
}

fn masked(text: &str) -> String {
    let source: Vec<char> = text.chars().collect();
    let mut out = source.clone();
    let mut index = 0usize;
    let length = source.len();
    while index < length {
        if source[index] == '"' {
            index += 1;
            while index < length {
                if source[index] == '\\' {
                    index += 2;
                } else if source[index] == '"' {
                    index += 1;
                    break;
                } else {
                    index += 1;
                }
            }
            continue;
        }
        if starts_with(&source, index, "//") {
            while index < length && source[index] != '\n' {
                out[index] = ' ';
                index += 1;
            }
            continue;
        }
        if starts_with(&source, index, "/*") {
            out[index] = ' ';
            out[index + 1] = ' ';
            index += 2;
            let mut depth = 1usize;
            while index < length && depth > 0 {
                if starts_with(&source, index, "/*") {
                    out[index] = ' ';
                    out[index + 1] = ' ';
                    index += 2;
                    depth += 1;
                } else if starts_with(&source, index, "*/") {
                    out[index] = ' ';
                    out[index + 1] = ' ';
                    index += 2;
                    depth -= 1;
                } else {
                    if source[index] != '\n' {
                        out[index] = ' ';
                    }
                    index += 1;
                }
            }
            continue;
        }
        index += 1;
    }
    out.into_iter().collect()
}

fn find_chars(haystack: &[char], needle: &str) -> Option<usize> {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() {
        return Some(0);
    }
    if needle_chars.len() > haystack.len() {
        return None;
    }
    let last = haystack.len() - needle_chars.len();
    (0..=last).find(|&start| haystack[start..start + needle_chars.len()] == needle_chars[..])
}

fn find_char_from(haystack: &[char], start: usize, target: char) -> Option<usize> {
    if start >= haystack.len() {
        return None;
    }
    (start..haystack.len()).find(|&index| haystack[index] == target)
}

fn body(text: &str, signature: &str) -> Result<String, String> {
    let source: Vec<char> = masked(text).chars().collect();
    let at = find_chars(&source, signature)
        .ok_or_else(|| format!("item not found: {signature}"))?;
    let opened = find_char_from(&source, at, '{')
        .ok_or_else(|| format!("item has no body: {signature}"))?;
    let mut depth = 0i32;
    let mut index = opened;
    let length = source.len();
    while index < length {
        if source[index] == '{' {
            depth += 1;
        } else if source[index] == '}' {
            depth -= 1;
            if depth == 0 {
                return Ok(source[opened..=index].iter().collect());
            }
        }
        index += 1;
    }
    Err(format!("unbalanced body: {signature}"))
}

fn int_const(text: &str, name: &str) -> Option<i64> {
    let pattern = format!(r"\b{}\s*:\s*u32\s*=\s*([\d_]+)\s*;", regex::escape(name));
    let regex = Regex::new(&pattern).ok()?;
    let captures = regex.captures(text)?;
    let digits = captures.get(1)?.as_str().replace('_', "");
    digits.parse::<i64>().ok()
}

fn spawn_reader<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut reader) = pipe {
            let _ = reader.read_to_end(&mut buffer);
        }
        buffer
    })
}

fn run_offline(root: &Path, argv: &[String]) -> (i32, String) {
    let program = match argv.first() {
        Some(value) => value.as_str(),
        None => "",
    };
    let mut child = match Command::new(program)
        .args(argv.iter().skip(1))
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(exc) => return (-1, format!("cannot execute {program}: {exc}")),
    };
    let out_reader = spawn_reader(child.stdout.take());
    let err_reader = spawn_reader(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if started.elapsed() >= Duration::from_secs(120) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(exc) => {
                let _ = child.kill();
                let _ = child.wait();
                return (-1, format!("cannot execute {program}: {exc}"));
            }
        }
    };
    let out_bytes = out_reader.join().unwrap_or_default();
    let err_bytes = err_reader.join().unwrap_or_default();
    let Some(status) = status else {
        return (
            -1,
            format!("cannot execute {program}: timed out after 120 seconds"),
        );
    };
    let returncode = status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out_bytes);
    let stderr = String::from_utf8_lossy(&err_bytes);
    let combined = format!("{stdout}{stderr}");
    (returncode, combined.trim().to_string())
}

fn source<'a>(
    sources: &'a BTreeMap<&'static str, String>,
    rel: &'static str,
) -> Result<&'a str, String> {
    match sources.get(rel) {
        Some(text) => Ok(text.as_str()),
        None => Err(format!("cannot read {rel}: missing")),
    }
}

fn opt_i64(value: Option<i64>) -> String {
    match value {
        Some(number) => number.to_string(),
        None => "None".to_string(),
    }
}

fn parse_number_capture(
    captures: &regex::Captures<'_>,
    index: usize,
) -> Option<i64> {
    captures
        .get(index)?
        .as_str()
        .replace('_', "")
        .parse::<i64>()
        .ok()
}

fn audit(root: &Path) -> Result<Vec<Check>, String> {
    let mut sources: BTreeMap<&'static str, String> = BTreeMap::new();
    for rel in SOURCES {
        let text = read(root, rel)?;
        sources.insert(rel, text);
    }
    let window = source(&sources, REL_WINDOW)?;
    let xlsx = source(&sources, REL_XLSX)?;
    let import_mod = source(&sources, REL_IMPORT_MOD)?;
    let budget_src = source(&sources, REL_BUDGET)?;
    let planner = source(&sources, REL_PLANNER)?;
    let recalc = source(&sources, REL_RECALC)?;
    let admission = source(&sources, REL_ADMISSION)?;
    let routes = source(&sources, REL_EXPORT_IMPORT)?;
    let policy = source(&sources, REL_POLICY)?;
    let error = source(&sources, REL_ERROR)?;
    let gb_budget = source(&sources, REL_GB_BUDGET)?;
    let memory_py = source(&sources, REL_OFFICE_MEMORY)?;
    let mobile_js = source(&sources, REL_MOBILE_JS)?;
    let slo_yaml = source(&sources, REL_SLO)?;
    let ci = source(&sources, REL_CI)?;
    let mut checks: Vec<Check> = Vec::new();

    // 1. Windowed reads: hard caps + refuse oversized windows.
    let rows_cap = int_const(window, "MAX_WINDOW_ROWS");
    let cols_cap = int_const(window, "MAX_WINDOW_COLS");
    checks.push(Check::new(
        "window.cap_constants",
        rows_cap == Some(1_000) && cols_cap == Some(256),
        format!(
            "{} rows={} (want 1000), {} cols={} (want 256)",
            locator(REL_WINDOW, window, "MAX_WINDOW_ROWS"),
            opt_i64(rows_cap),
            locator(REL_WINDOW, window, "MAX_WINDOW_COLS"),
            opt_i64(cols_cap)
        ),
    ));
    let range_body = body(window, "pub fn parse_window_range")?;
    checks.push(Check::new(
        "window.refuses_oversized_window",
        range_body.contains("rows > MAX_WINDOW_ROWS")
            && range_body.contains("cols > MAX_WINDOW_COLS")
            && range_body.contains("return None"),
        format!(
            "{} guard rows>cols caps inside parse_window_range",
            locator(REL_WINDOW, window, "pub fn parse_window_range")
        ),
    ));
    let handler_body = body(window, "pub async fn handle_sheet_window")?;
    checks.push(Check::new(
        "window.handler_uses_guard",
        handler_body.contains("parse_window_range(&raw_range).ok_or_else(")
            && handler_body.contains("Invalid window range")
            && handler_body.contains("bounded_window_tiles(range)?"),
        format!(
            "{} handler rejects a failed parse and plans only bounded tiles",
            locator(REL_WINDOW, window, "pub async fn handle_sheet_window")
        ),
    ));

    // 2. Streaming import: no whole-workbook DOM before the budget check.
    let scan_body = body(xlsx, "fn count_rows_streaming")?;
    checks.push(Check::new(
        "streaming.count_rows_streaming_exists",
        scan_body.contains("ZipArchive::new")
            && scan_body.contains("[0u8; 8192]")
            && scan_body.contains("entry.read(&mut buffer)")
            && scan_body.contains("b\"<row \""),
        format!(
            "{} bounded 8 KiB chunked row scan",
            locator(REL_XLSX, xlsx, "fn count_rows_streaming")
        ),
    ));
    let scan_line = line_of(xlsx, "let rows = count_rows_streaming(bytes, budget.max_rows);");
    let check_line = line_of(xlsx, "if let Err(error) = budget.check(ImportSize {");
    let dom_line = line_of(xlsx, "umya_spreadsheet::reader::xlsx::read_reader(");
    let scan_before_dom = match (scan_line, check_line, dom_line) {
        (Some(scan), Some(check), Some(dom)) => scan < check && check < dom,
        _ => false,
    };
    checks.push(Check::new(
        "streaming.scan_precedes_dom",
        scan_before_dom,
        format!(
            "{} streaming scan -> {} budget check -> {} DOM read",
            locator(
                REL_XLSX,
                xlsx,
                "let rows = count_rows_streaming"
            ),
            locator(REL_XLSX, xlsx, "if let Err(error) = budget.check"),
            locator(REL_XLSX, xlsx, "read_reader(")
        ),
    ));
    let cap_line = line_of(xlsx, "ensure_within_cell_cap(data.len(), sheet.name())?;");
    let insert_line = line_of(xlsx, "data.insert(");
    let cap_regex = Regex::new(r"MAX_IMPORT_CELLS_PER_SHEET:\s*usize\s*=\s*([\d_]+)")
        .map_err(|error| format!("invalid regex: {error}"))?;
    let cap_value = cap_regex
        .captures(xlsx)
        .and_then(|captures| parse_number_capture(&captures, 1));
    let cap_before_insert = match (cap_line, insert_line) {
        (Some(cap), Some(insert)) => cap < insert,
        _ => false,
    };
    checks.push(Check::new(
        "streaming.per_sheet_cell_cap",
        cap_value == Some(250_000) && cap_before_insert,
        format!(
            "{} cap={} before {} cell insert",
            locator(REL_XLSX, xlsx, "MAX_IMPORT_CELLS_PER_SHEET"),
            opt_i64(cap_value),
            locator(REL_XLSX, xlsx, "ensure_within_cell_cap(data.len()")
        ),
    ));
    let import_entry = body(import_mod, "pub fn import_spreadsheet_bytes(")?;
    let import_fn = body(import_mod, "pub fn import_spreadsheet_bytes_with_report(")?;
    let import_budget = import_fn.find("budget.check(ImportSize {");
    let xlsx_dispatch = import_fn.find("parse_xlsx_to_worksheets(bytes, \"xlsx\")?");
    let budget_before_dispatch = match (import_budget, xlsx_dispatch) {
        (Some(budget), Some(dispatch)) => budget < dispatch,
        _ => false,
    };
    checks.push(Check::new(
        "streaming.reachable_from_import_path",
        import_entry.contains("import_spreadsheet_bytes_with_report(bytes, filename, owner_id)")
            && import_mod.contains("pub use xlsx::parse_xlsx_to_worksheets;")
            && budget_before_dispatch,
        format!(
            "{} import path dispatches to the streaming XLSX parser",
            locator(REL_IMPORT_MOD, import_mod, "pub fn import_spreadsheet_bytes")
        ),
    ));

    // 3. Scale planner: rows/cols/formulas priced, over-budget refused.
    let budget_struct = body(budget_src, "pub struct MemoryBudget")?;
    let classify_body = body(budget_src, "pub fn classify")?;
    let tier_body = body(budget_src, "pub const fn for_tier")?;
    let axes_ok = [
        "max_cells",
        "max_formulas",
        "tile_rows",
        "tile_cols",
        "max_window_tiles",
    ]
    .iter()
    .all(|field| budget_struct.contains(*field));
    checks.push(Check::new(
        "scale.budget_axes_rows_cols_formulas",
        axes_ok
            && classify_body.contains("budget.max_cells")
            && classify_body.contains("budget.max_formulas")
            && tier_body.contains("tile_rows:")
            && tier_body.contains("tile_cols:")
            && planner.contains("step_by(budget.tile_rows as usize)")
            && planner.contains("step_by(budget.tile_cols as usize)"),
        format!(
            "{} MemoryBudget axes; {} classify; {} tier geometry",
            locator(REL_BUDGET, budget_src, "pub struct MemoryBudget"),
            locator(REL_BUDGET, budget_src, "pub fn classify"),
            locator(REL_BUDGET, budget_src, "pub const fn for_tier")
        ),
    ));
    let within_body = body(budget_src, "pub fn within_cells_and_formulas")?;
    let recalc_body = body(recalc, "pub fn estimate_recalc")?;
    let plan_body = body(planner, "pub fn plan_window")?;
    let error_body = body(budget_src, "pub enum BudgetError")?;
    let error_variants_ok = [
        "InvalidBudget",
        "RecalcOverBudget",
        "TooManyCells",
        "TooManyFormulas",
        "TooManyTiles",
    ]
    .iter()
    .all(|name| error_body.contains(*name));
    checks.push(Check::new(
        "scale.explicit_over_budget_refusals",
        within_body.contains("BudgetError::TooManyCells")
            && within_body.contains("BudgetError::TooManyFormulas")
            && error_variants_ok
            && recalc_body.contains("BudgetError::RecalcOverBudget")
            && plan_body.contains("requested_tiles > budget.max_window_tiles")
            && plan_body.contains("BudgetError::TooManyTiles"),
        format!(
            "{} cells/formulas, {} recalc, {} tiles all fail closed",
            locator(
                REL_BUDGET,
                budget_src,
                "pub fn within_cells_and_formulas"
            ),
            locator(REL_RECALC, recalc, "pub fn estimate_recalc"),
            locator(REL_PLANNER, planner, "pub fn plan_window")
        ),
    ));
    let gb_check = body(gb_budget, "pub fn check")?;
    let gb_names_ok = ["TooLarge", "TooManyRows", "TooManyPages"]
        .iter()
        .all(|name| gb_budget.contains(*name));
    checks.push(Check::new(
        "scale.import_budget_rejects_over_budget",
        gb_check.contains("size.bytes > self.max_bytes")
            && gb_check.contains("size.rows > self.max_rows")
            && gb_check.contains("size.pages > self.max_pages")
            && gb_names_ok
            && import_mod.contains("budget.check(ImportSize {")
            && xlsx.contains("budget.check(ImportSize {"),
        format!(
            "{} pure bytes/rows/pages gate used by {} and {}",
            locator(REL_GB_BUDGET, gb_budget, "pub fn check"),
            REL_IMPORT_MOD,
            REL_XLSX
        ),
    ));

    // 4. Admission: work classes, wired routes, typed refusals.
    let classes = body(policy, "pub enum WorkClass")?;
    checks.push(Check::new(
        "admission.work_classes_exist",
        classes.contains("SheetsImport")
            && classes.contains("OfficeExport")
            && policy.contains("const ALL")
            && policy.contains("Self::SheetsImport")
            && policy.contains("Self::OfficeExport"),
        format!(
            "{} declares SheetsImport and OfficeExport",
            locator(REL_POLICY, policy, "pub enum WorkClass")
        ),
    ));
    let export_regex = Regex::new(r"admit\(\s*WorkClass::OfficeExport")
        .map_err(|error| format!("invalid regex: {error}"))?;
    let import_regex = Regex::new(r"admit\(\s*WorkClass::SheetsImport")
        .map_err(|error| format!("invalid regex: {error}"))?;
    let exports = export_regex.find_iter(routes).count();
    let imports = import_regex.find_iter(routes).count();
    checks.push(Check::new(
        "admission.routes_gated",
        exports == 1 && imports == 1,
        format!(
            "{} one guarded dispatch per entry point (export={}, import={})",
            locator(REL_EXPORT_IMPORT, routes, "WorkClass::OfficeExport"),
            exports,
            imports
        ),
    ));
    let variants = body(error, "pub enum AdmissionError")?;
    let statuses = body(error, "pub fn status_code")?;
    let codes = body(error, "pub fn code")?;
    let admission_variants_ok = ["PayloadTooLarge", "BudgetExceeded", "Busy"]
        .iter()
        .all(|name| variants.contains(*name));
    let codes_ok = [
        "office_payload_too_large",
        "office_memory_budget_exceeded",
        "office_busy",
    ]
    .iter()
    .all(|code| codes.contains(*code));
    checks.push(Check::new(
        "admission.typed_refusal_contract",
        admission_variants_ok
            && statuses.contains("PAYLOAD_TOO_LARGE")
            && statuses.contains("INSUFFICIENT_STORAGE")
            && statuses.contains("TOO_MANY_REQUESTS")
            && codes_ok,
        format!(
            "{} variants + 413/507/429 + stable codes",
            locator(REL_ERROR, error, "pub enum AdmissionError")
        ),
    ));
    let reject_body = body(admission, "fn reject(error: AdmissionError)")?;
    checks.push(Check::new(
        "admission.reject_mapping_tested",
        reject_body.contains("error.status_code()")
            && reject_body.contains("error.json_body()")
            && admission.contains("fn reject_maps_each_typed_error_to_413_507_429()")
            && admission.contains("office_memory_budget_exceeded")
            && admission.contains("office_busy"),
        format!(
            "{} maps typed errors; {} pins the table",
            locator(REL_ADMISSION, admission, "fn reject(error"),
            locator(
                REL_ADMISSION,
                admission,
                "fn reject_maps_each_typed_error"
            )
        ),
    ));

    // 5. CI guards: corpus soak (20) + mobile-office suite (57).
    let ci_commands = [
        "python3 scripts/office_largefile_corpus.py --self-test",
        "python3 scripts/check_office_memory.py --self-test",
        "python3 scripts/check_office_memory.py --check",
        "node botui/ui/suite/tests/webtest-ui-mobile-office.js",
    ];
    let missing_ci: Vec<&str> = ci_commands
        .iter()
        .copied()
        .filter(|command| !ci.contains(*command))
        .collect();
    let missing_display = if missing_ci.is_empty() {
        "none".to_string()
    } else {
        missing_ci.join(", ")
    };
    checks.push(Check::new(
        "ci.guard_steps_present",
        missing_ci.is_empty()
            && ci.contains("Guard: Office large-file corpus and memory ceilings (#2530)")
            && ci.contains("Suite UI standards guards (#2335)"),
        format!(
            "{} missing: {}",
            locator(REL_CI, ci, "check_office_memory.py --check"),
            missing_display
        ),
    ));
    checks.push(Check::new(
        "ci.corpus_declaration_has_20_cycles",
        memory_py.contains("soak.get(\"cycles\") != 20")
            && slo_yaml.contains("cgroup_reference_mb: 4096")
            && slo_yaml.contains("min_size_mb: 5")
            && slo_yaml.contains("max_size_mb: 100")
            && slo_yaml.contains("synthetic_only: true"),
        format!(
            "{} pins 20 soak cycles; {} declares 5-100 MB / 4 GB",
            locator(REL_OFFICE_MEMORY, memory_py, "soak.get(\"cycles\")"),
            REL_SLO
        ),
    ));
    let memory_script = root.join(REL_OFFICE_MEMORY).to_string_lossy().into_owned();
    let memory_argv = vec!["python3".to_string(), memory_script, "--self-test".to_string()];
    let (memory_rc, memory_out) = run_offline(root, &memory_argv);
    let selftest_regex = Regex::new(r"self-test:\s*(\d+)/(\d+) checks passed")
        .map_err(|error| format!("invalid regex: {error}"))?;
    let count = match selftest_regex.captures(&memory_out) {
        Some(captures) => {
            let left = captures
                .get(1)
                .and_then(|value| value.as_str().parse::<i64>().ok())
                .unwrap_or(-1);
            let right = captures
                .get(2)
                .and_then(|value| value.as_str().parse::<i64>().ok())
                .unwrap_or(-1);
            if left == right {
                left
            } else {
                -1
            }
        }
        None => -1,
    };
    let last_line = memory_out.lines().last().unwrap_or("no output");
    checks.push(Check::new(
        "ci.office_memory_selftest_20",
        memory_rc == 0 && count == 20,
        format!(
            "{REL_OFFICE_MEMORY} -> rc={memory_rc} count={count}/20; {last_line}"
        ),
    ));
    let mobile_modules = [
        "00_harness",
        "10_docs_runtime",
        "11_slides_runtime",
        "12_desktop_gating",
        "13_sheet_overflow",
        "20_static_gaps",
    ];
    let mobile_modules_ok = mobile_modules.iter().all(|module| {
        let needle = format!("require(\"./webtest-ui-mobile-office/{module}\")");
        mobile_js.contains(needle.as_str())
    });
    checks.push(Check::new(
        "ci.mobile_office_source_intact",
        mobile_modules_ok && mobile_js.contains("harness.finish();"),
        format!(
            "{} loads shipped mobile IIFE modules and finishes",
            locator(REL_MOBILE_JS, mobile_js, "harness.finish();")
        ),
    ));
    let mobile_script = root.join(REL_MOBILE_JS).to_string_lossy().into_owned();
    let mobile_argv = vec!["node".to_string(), mobile_script];
    let (mobile_rc, mobile_out) = run_offline(root, &mobile_argv);
    let totals_regex =
        Regex::new(r"TOTAL:\s*(\d+)\s*\|\s*PASS:\s*(\d+)\s*\|\s*FAIL:\s*(\d+)")
            .map_err(|error| format!("invalid regex: {error}"))?;
    let (total, passed, failed) = match totals_regex.captures(&mobile_out) {
        Some(captures) => (
            captures
                .get(1)
                .and_then(|value| value.as_str().parse::<i64>().ok())
                .unwrap_or(-1),
            captures
                .get(2)
                .and_then(|value| value.as_str().parse::<i64>().ok())
                .unwrap_or(-1),
            captures
                .get(3)
                .and_then(|value| value.as_str().parse::<i64>().ok())
                .unwrap_or(-1),
        ),
        None => (-1, -1, -1),
    };
    checks.push(Check::new(
        "ci.mobile_office_selftest_57",
        mobile_rc == 0 && total >= 57 && passed == total && failed == 0,
        format!(
            "{REL_MOBILE_JS} -> rc={mobile_rc} total={total} pass={passed} fail={failed}"
        ),
    ));

    Ok(checks)
}

fn default_root() -> PathBuf {
    let raw = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match fs::canonicalize(&raw) {
        Ok(canonical) => canonical,
        Err(_) => raw,
    }
}

fn parse_args(argv: &[String]) -> Result<(PathBuf, bool), String> {
    let mut root = default_root();
    let mut help = false;
    let mut index = 0usize;
    while index < argv.len() {
        let arg = &argv[index];
        if arg == "-h" || arg == "--help" {
            help = true;
        } else if arg == "--root" {
            let Some(value) = argv.get(index + 1) else {
                return Err("argument --root: expected one argument".to_string());
            };
            index += 1;
            root = PathBuf::from(value.as_str());
        } else if let Some(value) = arg.strip_prefix("--root=") {
            root = PathBuf::from(value);
        } else {
            return Err(format!("unrecognized arguments: {arg}"));
        }
        index += 1;
    }
    Ok((root, help))
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let (root, help) = match parse_args(&argv) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("{USAGE}");
            eprintln!("check-office-scale-audit: error: {error}");
            return ExitCode::from(2);
        }
    };
    if help {
        println!("{USAGE}");
        println!();
        println!("Offline static audit of the office large-file / low-memory readiness work.");
        println!("  --root ROOT  workspace root (point at a copy for non-vacuity probes)");
        return ExitCode::SUCCESS;
    }
    let checks = match audit(&root) {
        Ok(checks) => checks,
        Err(error) => {
            println!("FAIL audit input error: {error}");
            return ExitCode::from(1);
        }
    };
    let failed: Vec<&Check> = checks.iter().filter(|check| !check.ok).collect();
    println!("=== Office large-file / low-memory readiness audit (#2534) ===");
    println!(
        "  root: {} | assertions: {} | passed: {}",
        root.display(),
        checks.len(),
        checks.len() - failed.len()
    );
    for check in &checks {
        println!(
            "  {} {}: {}",
            if check.ok { "PASS" } else { "FAIL" },
            check.name,
            check.detail
        );
    }
    println!("RESULT: {}", if failed.is_empty() { "PASS" } else { "FAIL" });
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
