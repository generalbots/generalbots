//! Offline static audit of the office-interop / ODF import paths (#2463).
//!
//! Port of scripts/check_office_interop_audit.py. Read-only: it never builds
//! botserver, starts a browser or mutates the tree. Exit 0 on a clean audit,
//! 1 on any violation.

use regex::Regex;
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: check-office-interop-audit [--root PATH] [--self-test]";

const REL_ROUTING: &str = "botserver/crates/botsheet/src/storage/import/mod.rs";
const REL_XLSX: &str = "botserver/crates/botsheet/src/storage/import/xlsx.rs";
const REL_ODF: &str = "botserver/crates/botsheet/src/storage/import/odf.rs";
const REL_ODF_TESTS: &str = "botserver/crates/botsheet/src/storage/import/odf/tests.rs";
const REL_HOSTILE: &str = "botserver/crates/botsecurity-core/src/upload_hostile.rs";
const REL_UPLOAD_ERROR: &str = "botserver/crates/botsecurity-core/src/upload_error.rs";
const REL_IMPORT_HANDLER: &str = "botserver/crates/botsheet/src/handlers/export_import.rs";

const REL_SHEET_UI: &str = "botui/ui/suite/sheet/sheet.html";
const REL_FIDELITY_RUST: &str = "scripts/botcheck/tests/regressions/office/batch_106/folder_root.rs";
const REL_FIDELITY_RUST_DIR: &str = "scripts/botcheck/tests/regressions/office/batch_106";

const ODF_REGRESSION_TESTS: [&str; 7] = [
    "refuses_a_package_with_too_many_entries",
    "refuses_a_package_exceeding_the_uncompressed_size_limit",
    "refuses_a_content_xml_exceeding_the_size_limit",
    "refuses_an_overlong_mimetype",
    "refuses_too_many_worksheets",
    "clamps_cell_text_to_the_text_limit",
    "refuses_a_self_closing_embedded_object_element",
];
const MIN_TESTS: usize = 5;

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

fn read(root: &Path, rel: &str) -> Result<String, AuditError> {
    let text = fs::read_to_string(root.join(rel))
        .map_err(|error| AuditError(format!("cannot read {rel}: {error}")))?;
    if text.trim().is_empty() {
        return Err(AuditError(format!("{rel} is empty - audit would be vacuous")));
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

fn opt_line(line: Option<usize>) -> String {
    match line {
        Some(number) => number.to_string(),
        None => "None".to_string(),
    }
}

/// Blank // and /* */ comments while preserving offsets and length.
fn masked(text: &str) -> String {
    let src = text.as_bytes();
    let mut out = src.to_vec();
    let n = src.len();
    let mut i = 0usize;
    while i < n {
        if src[i] == b'"' {
            i += 1;
            while i < n {
                if src[i] == b'\\' {
                    i += 2;
                } else if src[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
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
            continue;
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Return the brace-balanced body of the fn whose signature contains it.
fn function_body(text: &str, signature: &str) -> Result<String, AuditError> {
    let src = masked(text);
    let at = src
        .find(signature)
        .ok_or_else(|| AuditError(format!("function not found: {signature}")))?;
    let open_at = src
        .get(at..)
        .and_then(|tail| tail.find('{'))
        .map(|offset| at + offset)
        .ok_or_else(|| AuditError(format!("function has no body: {signature}")))?;
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut depth: isize = 0;
    let mut i = open_at;
    while i < n {
        if bytes[i] == b'"' {
            i += 1;
            while i < n {
                if bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth -= 1;
            if depth == 0 {
                return src
                    .get(open_at..i + 1)
                    .map(|body| body.to_string())
                    .ok_or_else(|| AuditError(format!("unbalanced function body: {signature}")));
            }
        }
        i += 1;
    }
    Err(AuditError(format!("unbalanced function body: {signature}")))
}

fn has(text: &str, needle: &str) -> bool {
    text.contains(needle)
}

fn audit(root: &Path) -> Result<Vec<Check>, AuditError> {
    let mut checks: Vec<Check> = Vec::new();

    let routing = read(root, REL_ROUTING)?;
    let xlsx = read(root, REL_XLSX)?;
    let odf = read(root, REL_ODF)?;
    let tests = read(root, REL_ODF_TESTS)?;
    let hostile = read(root, REL_HOSTILE)?;
    let upload_error = read(root, REL_UPLOAD_ERROR)?;
    let handler = read(root, REL_IMPORT_HANDLER)?;

    // 1. ODS / ODT routing.
    let detect = function_body(&routing, "pub fn detect_spreadsheet_format")?;
    checks.push(check(
        "routing.discriminator_ods",
        has(&detect, "\"ods\"") && has(&detect, "content.xml") && has(&detect, "mimetype"),
        format!(
            "{REL_ROUTING}: detect_spreadsheet_format must mark ODF zips as \"ods\" via content.xml/mimetype"
        ),
    ));
    checks.push(check(
        "routing.discriminator_xlsx",
        has(&detect, "\"xlsx\"")
            && has(&detect, "xl/")
            && has(&detect, "[Content_Types].xml"),
        format!("{REL_ROUTING}: OOXML must be discriminated by xl/ / [Content_Types].xml"),
    ));
    checks.push(check(
        "routing.ods_to_odf_parser",
        has(&routing, "\"ods\" => odf::parse_ods_to_worksheets(bytes)?"),
        format!(
            "{REL_ROUTING}: detected ODS must dispatch to odf::parse_ods_to_worksheets, not parse_xlsx_to_worksheets"
        ),
    ));
    checks.push(check(
        "routing.ext_ods_fallback_to_odf",
        has(&routing, "ext == \"ods\"") && has(&routing, "odf::parse_ods_to_worksheets(bytes)?"),
        format!("{REL_ROUTING}: extension fallback for .ods must use the ODF parser"),
    ));
    checks.push(check(
        "routing.drive_open_ods_to_odf",
        has(&xlsx, "if ext == \"ods\"")
            && has(&xlsx, "return super::odf::parse_ods_to_worksheets(bytes);"),
        format!(
            "{REL_XLSX}: drive-open path must return through the ODF parser before the OOXML parse"
        ),
    ));
    checks.push(check(
        "routing.odf_mimetype_is_spreadsheet_only",
        has(&odf, "application/vnd.oasis.opendocument.spreadsheet")
            && has(&odf, "pub fn is_odf_spreadsheet")
            && has(&odf, "\"ODS import failed: not an ODF spreadsheet package\""),
        format!(
            "{REL_ODF}: ODT (non-spreadsheet mimetype) must be refused by the ODF path, never treated as a spreadsheet"
        ),
    ));
    checks.push(check(
        "routing.odt_refusal_test_present",
        has(&tests, "fn refuses_a_non_spreadsheet_odf_package()")
            && has(&tests, "!is_odf_spreadsheet(&bytes)")
            && has(&tests, "not an ODF spreadsheet"),
        format!("{REL_ODF_TESTS}: ODT refusal must be asserted with a named test"),
    ));

    // 2. Malware gate: explicit error, before the parser.
    checks.push(check(
        "malware.scan_failed_message",
        has(&upload_error, "the malware scan could not be completed")
            && has(&upload_error, "Self::MalwareScanFailed"),
        format!(
            "{REL_UPLOAD_ERROR}: MalwareScanFailed must emit the explicit \"the malware scan could not be completed\" message"
        ),
    ));
    checks.push(check(
        "malware.scanner_missing_message",
        has(&upload_error, "no malware scanner is configured")
            && has(&upload_error, "Self::MalwareScannerMissing"),
        format!("{REL_UPLOAD_ERROR}: unavailable scanner must emit an explicit message"),
    ));
    let decision = function_body(&hostile, "pub fn malware_decision_with")?;
    let wrapper = function_body(&hostile, "pub fn malware_decision")?;
    checks.push(check(
        "malware.decision_wrapper_delegates",
        has(&wrapper, "malware_decision_with("),
        format!("{REL_HOSTILE}: malware_decision must delegate to malware_decision_with"),
    ));
    checks.push(check(
        "malware.failed_decision_is_error",
        has(&decision, "MalwareScanDecision::Failed")
            && has(&decision, "Err(UploadError::MalwareScanFailed)"),
        format!("{REL_HOSTILE}: Failed decision must return Err(MalwareScanFailed)"),
    ));
    checks.push(check(
        "malware.not_configured_is_error",
        has(
            &decision,
            "MalwareScanDecision::NotConfigured if require_scanner",
        ) && has(&decision, "Err(UploadError::MalwareScannerMissing)"),
        format!(
            "{REL_HOSTILE}: NotConfigured must fail closed with Err(MalwareScannerMissing)"
        ),
    ));
    let default_policy = function_body(&hostile, "impl Default for HostileFilePolicy")?;
    checks.push(check(
        "malware.scanner_required_by_default",
        has(&default_policy, "require_malware_scanner: true"),
        format!("{REL_HOSTILE}: default policy must require a scanner (no opt-out)"),
    ));
    let inspect = function_body(&hostile, "pub fn inspect_hostile_upload_with_scanner")?;
    let decision_line = line_of(
        &inspect,
        "malware_decision(&malware_scan, policy.require_malware_scanner)?;",
    );
    let report_line = line_of(&inspect, "Ok(HostileFileReport {");
    checks.push(check(
        "malware.gate_fails_closed_before_report",
        matches!((decision_line, report_line), (Some(d), Some(r)) if d < r),
        format!(
            "{REL_HOSTILE}: malware_decision(...)? (line {}) must precede Ok(HostileFileReport) (line {}) - no success path without a scan",
            opt_line(decision_line),
            opt_line(report_line)
        ),
    ));
    let gate_line = line_of(&handler, "audit_hostile_upload(");
    let parser_line = line_of(&handler, "import_spreadsheet_bytes(effective");
    checks.push(check(
        "malware.handler_gate_precedes_parser",
        matches!((gate_line, parser_line), (Some(g), Some(p)) if g < p),
        format!(
            "{REL_IMPORT_HANDLER}: hostile-upload audit (line {}) must run before import_spreadsheet_bytes (line {})",
            opt_line(gate_line),
            opt_line(parser_line)
        ),
    ));

    // 3. ODF regression tests.
    let present: Vec<&str> = ODF_REGRESSION_TESTS
        .iter()
        .copied()
        .filter(|name| has(&tests, &format!("fn {name}()")))
        .collect();
    let joined = if present.is_empty() {
        "none".to_string()
    } else {
        present.join(", ")
    };
    checks.push(check(
        "odf_tests.seven_regressions_present",
        present.len() >= MIN_TESTS && present.len() == ODF_REGRESSION_TESTS.len(),
        format!(
            "{REL_ODF_TESTS}: expected all {} named regression tests, found {}: {}",
            ODF_REGRESSION_TESTS.len(),
            present.len(),
            joined
        ),
    ));

    // 4. Interop UI: local assets only.
    let sheet_ui = read(root, REL_SHEET_UI)?;
    checks.push(check(
        "ui.interop_import_marker",
        has(&sheet_ui, "id=\"sheetImportInput\"")
            && has(&sheet_ui, "accept=\".xlsx,.xls,.ods\""),
        format!("{REL_SHEET_UI}: Sheets ODS import entry point must be present"),
    ));

    let fidelity_dir = root.join(REL_FIDELITY_RUST_DIR);
    let mut modules: Vec<PathBuf> = Vec::new();
    if fidelity_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&fidelity_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let is_rs = path.extension().and_then(|ext| ext.to_str()) == Some("rs");
                let non_empty = fs::metadata(&path).map(|meta| meta.len() > 0).unwrap_or(false);
                if is_rs && path.is_file() && non_empty {
                    modules.push(path);
                }
            }
        }
    }
    modules.sort();
    checks.push(check(
        "ui.harness_files_present",
        modules.len() >= 5,
        format!(
            "{REL_FIDELITY_RUST_DIR}: expected >=5 non-empty interop fidelity Rust modules, found {}",
            modules.len()
        ),
    ));

    let mut ui_files: Vec<(String, String)> = vec![
        (REL_SHEET_UI.to_string(), sheet_ui),
        (REL_FIDELITY_RUST.to_string(), read(root, REL_FIDELITY_RUST)?),
    ];
    for path in &modules {
        let rel = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"));
        let text = fs::read_to_string(path)
            .map_err(|error| AuditError(format!("cannot read {rel}: {error}")))?;
        ui_files.push((rel, text));
    }
    let cdn_host = compile(CDN_HOST_PATTERN)?;
    let mut cdn_hits: Vec<String> = Vec::new();
    for (rel, source) in &ui_files {
        for matched in cdn_host.find_iter(source) {
            let line = source
                .as_bytes()
                .get(..matched.start())
                .map(|prefix| prefix.iter().filter(|&&b| b == b'\n').count() + 1)
                .unwrap_or(1);
            let hit: String = matched.as_str().chars().take(80).collect();
            cdn_hits.push(format!("{rel}:{line}:{hit}"));
        }
    }
    let hits_summary = if cdn_hits.is_empty() {
        "none".to_string()
    } else {
        cdn_hits.iter().take(5).cloned().collect::<Vec<_>>().join("; ")
    };
    checks.push(check(
        "ui.no_cdn_references",
        cdn_hits.is_empty() && ui_files.len() >= 7,
        format!(
            "checked {} interop UI files; CDN/unpkg hits: {}",
            ui_files.len(),
            hits_summary
        ),
    ));

    Ok(checks)
}

fn self_test() -> bool {
    let mut failures = 0usize;
    let mut check_name = |name: &str, condition: bool| {
        if !condition {
            eprintln!("check_office_interop_audit --self-test: FAIL - {name}");
            failures += 1;
        }
    };
    check_name(
        "line_of finds needle",
        line_of("alpha\nneedle\n", "needle") == Some(2),
    );
    check_name(
        "line_of missing returns None",
        line_of("alpha\n", "needle").is_none(),
    );
    let comment_src = "fn f() {\n  // ignored\n  let s = \"// kept\";\n}\n";
    let masked_src = masked(comment_src);
    check_name(
        "masked blanks comments, keeps strings and newlines",
        !masked_src.contains("ignored")
            && masked_src.contains("\"// kept\"")
            && masked_src.matches('\n').count() == comment_src.matches('\n').count(),
    );
    match function_body(
        "fn f() {\n  // }\n  let s = \"}\";\n  if x { y(); }\n}",
        "fn f",
    ) {
        Ok(body) => check_name(
            "function_body is brace balanced",
            body.starts_with("fn f") && body.ends_with('}'),
        ),
        Err(_) => check_name("function_body is brace balanced", false),
    }
    check_name(
        "function_body rejects missing function",
        function_body("fn g() {}", "fn f").is_err(),
    );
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
        println!("check_office_interop_audit --self-test: OK");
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
    let checks = match audit(&root) {
        Ok(checks) => checks,
        Err(error) => {
            println!("FAIL audit input error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let failed: Vec<&Check> = checks.iter().filter(|item| !item.ok).collect();
    println!("=== Office interop static audit (#2463) ===");
    println!("  root        : {}", root.display());
    println!("  assertions  : {}", checks.len());
    println!("  passed      : {}", checks.len() - failed.len());
    for item in &failed {
        println!("  FAIL {}: {}", item.name, item.detail);
    }
    println!(
        "RESULT: {}",
        if failed.is_empty() { "PASS" } else { "FAIL" }
    );
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    run()
}
