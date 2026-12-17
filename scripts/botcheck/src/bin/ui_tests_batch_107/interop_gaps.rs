use super::support::{between, count_matches, read, repo_root, require_text};
use std::fs;
use std::path::{Path, PathBuf};

const BOOK: &str = "botbook/src/08-rest-api-tools/document-processing.md";
const DOCS_LIB: &str = "botserver/crates/botdocs/src/lib.rs";
const DOCS_IMPORT: &str = "botserver/crates/botdocs/src/handlers_api/import.rs";
const ODT_BUILDER: &str = "botserver/crates/botdocs/src/utils_ooxml.rs";
const PDF_WRITER: &str = "botserver/crates/botdocs/src/pdf/writer.rs";
const IMPORT_SECURITY: &str = "botserver/crates/botdocs/src/import_security.rs";
const PASTE_HTML: &str = "botserver/crates/botsheet/src/handlers/paste_html.rs";
const UPLOAD_HOSTILE: &str = "botserver/crates/botsecurity-core/src/upload_hostile.rs";

const OFFICE_CRATES: &[&str] = &[
    "botserver/crates/botdocs/src",
    "botserver/crates/botsheet/src",
    "botserver/crates/botslides/src",
];
const WOPI_DIRS: &[&str] = &[
    "botserver/src",
    "botserver/crates",
    "botlib/src",
    "botui/ui/suite",
];
const VALIDATOR_DIRS: &[&str] = &[
    "botserver/crates/botdocs/src",
    "botserver/crates/botsheet/src",
    "botserver/crates/botslides/src",
    ".github/workflows",
];
const SKIP_DIRS: &[&str] = &[
    "vendor",
    "node_modules",
    "target",
    "tests",
    "webtest-office-fidelity",
];

struct Scan {
    files: usize,
    bytes: usize,
    hits: Vec<String>,
}

fn contains(rel: &str, needle: &str, label: &str) {
    let src = read(rel);
    require_text(&src, needle, &format!("{label} in {rel}"));
}

fn slash_path(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        parts.push(component.as_os_str().to_string_lossy().into_owned());
    }
    parts.join("/")
}

fn token_present(lower: &str, token: &str) -> bool {
    if token != "wopi" {
        return lower.contains(token);
    }
    // Current botui/ui/suite/js/collab-conflict.js defines `newOpId`, whose
    // lowercase text contains "wopi". Match the standalone token so the
    // WOPI-route absence guard is not a false positive.
    let mut start = 0;
    while let Some(offset) = lower[start..].find(token) {
        let at = start + offset;
        let before_ok = match lower[..at].chars().next_back() {
            Some(ch) => !(ch.is_ascii_alphanumeric() || ch == '_'),
            None => true,
        };
        let after_at = at + token.len();
        let after_ok = match lower[after_at..].chars().next() {
            Some(ch) => !(ch.is_ascii_alphanumeric() || ch == '_'),
            None => true,
        };
        if before_ok && after_ok {
            return true;
        }
        start = after_at;
    }
    false
}

fn walk(
    dir: &Path,
    rel: &Path,
    extensions: &[&str],
    lower_tokens: &[String],
    scan: &mut Scan,
) {
    let read_dir = match fs::read_dir(dir) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return;
        }
    };
    let mut entries: Vec<fs::DirEntry> = Vec::new();
    for entry in read_dir {
        match entry {
            Ok(value) => entries.push(value),
            Err(error) => {
                assert!(false, "{}: {error}", dir.display());
                return;
            }
        }
    }
    entries.sort_by(|left, right| left.file_name().cmp(&right.file_name()));
    for entry in entries {
        let full = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "{}: {error}", full.display());
                continue;
            }
        };
        if file_type.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(&full, &rel.join(&name), extensions, lower_tokens, scan);
            }
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let extension = match full.extension().and_then(|value| value.to_str()) {
            Some(value) => format!(".{value}"),
            None => String::new(),
        };
        if !extensions.contains(&extension.as_str()) {
            continue;
        }
        let text = match fs::read_to_string(&full) {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "{}: {error}", full.display());
                continue;
            }
        };
        let lower = text.to_lowercase();
        scan.files += 1;
        scan.bytes += lower.encode_utf16().count();
        let rel_path = slash_path(&rel.join(&name));
        for token in lower_tokens {
            if token_present(&lower, token) {
                scan.hits.push(format!("{rel_path} :: {token}"));
            }
        }
    }
}

fn scan_sources(rel_dirs: &[&str], extensions: &[&str], tokens: &[&str]) -> Scan {
    let lower_tokens: Vec<String> = tokens
        .iter()
        .map(|token| token.to_lowercase())
        .collect();
    let root = repo_root();
    let mut scan = Scan {
        files: 0,
        bytes: 0,
        hits: Vec::new(),
    };
    for rel_dir in rel_dirs {
        let dir: PathBuf = root.join(rel_dir);
        assert!(dir.exists(), "scan root must ship: {rel_dir}");
        walk(&dir, Path::new(rel_dir), extensions, &lower_tokens, &mut scan);
    }
    scan
}

fn assert_absent(scan: &Scan, what: &str) {
    assert!(
        scan.files > 20,
        "non-vacuity: {what} scan covered only {} files",
        scan.files
    );
    assert!(
        scan.bytes > 20000,
        "non-vacuity: {what} scan read only {} bytes",
        scan.bytes
    );
    let preview: Vec<String> = scan.hits.iter().take(6).cloned().collect();
    assert_eq!(
        scan.hits.len(),
        0,
        "{what} must still be absent; found: {}",
        preview.join(" | ")
    );
}

#[test]
fn no_wopi_office_for_the_web_route_only_generic_docs_router_ships() {
    contains(BOOK, "| WOPI / Office for the web / Office Online | Not implemented |", "book discloses the WOPI gap");
    // Legacy JS expected "No `wopi` reference exists in `botserver/src`";
    // the BotBook now phrases the same disclosure without "exists".
    contains(BOOK, "No `wopi` reference in `botserver/src`", "book pins the scanned source trees");
    contains(DOCS_LIB, "pub fn configure_docs_routes()", "docs router ships");
    contains(DOCS_LIB, "\"/api/docs/import\"", "generic import route ships");
    contains(DOCS_LIB, "\"/api/docs/export/docx\"", "generic export route ships");
    let docs_lib = read(DOCS_LIB);
    assert!(count_matches(&docs_lib, ".route(") + 1 > 30,
        "non-vacuity: docs router must register many routes");

    let scan = scan_sources(
        WOPI_DIRS,
        &[".rs", ".js", ".html"],
        &["wopi", "checkfileinfo", "wopisrc", "x-wopi", "coolwsd"],
    );
    assert_absent(&scan, "a WOPI / Office-for-the-web route");
}

#[test]
fn no_google_workspace_import_connector_or_conversion_report() {
    // Legacy JS expected a longer wording ("with a conversion report"); the
    // BotBook now names the connector without that phrase.
    contains(BOOK, "| Google Workspace import/export connector | Not implemented |", "book discloses the Google connector gap");
    contains(DOCS_LIB, "\"/api/docs/import\"", "generic import route ships");
    contains(DOCS_IMPORT, "pub async fn handle_import_document(", "generic import handler ships");
    contains(DOCS_IMPORT, "\"odt\" => odt_zip_to_html(effective)", "ODF import dispatch ships");
    contains(PASTE_HTML, "Excel and Google Sheets put an HTML table flavour on the clipboard.",
        "clipboard-paste fallback is the only Google-adjacent path");

    let scan = scan_sources(
        OFFICE_CRATES,
        &[".rs"],
        &[
            "googleapis",
            "google_drive",
            "google_docs",
            "google_sheets_import",
            "drive.files",
            "conversion_report",
            "conversionreport",
            "google_oauth",
        ],
    );
    assert_absent(&scan, "a Google Workspace import connector");
}

#[test]
fn no_font_substitution_metric_fallback_or_embedded_fonts_on_export() {
    // Legacy JS expected the longer "Font substitution, metric-compatible
    // fallback, font embedding on export" row and a font_object() helper.
    // Current equivalents: the shortened BotBook row and base-14 Helvetica
    // loop in the PDF writer.
    contains(BOOK, "| Font substitution, metric fallback, font embedding | Not implemented |", "book discloses the font gap");
    contains(PDF_WRITER, "base-14 Helvetica is not embedded (no glyph subsetter)", "built-in Helvetica policy is shipped");
    contains(PDF_WRITER,
        "for (offset, base_font) in [\"Helvetica\", \"Helvetica-Bold\", \"Helvetica-Oblique\", \"Courier\"]",
        "PDF font object loop is shipped");
    contains(PDF_WRITER, "/BaseFont /{base_font}", "Helvetica font object is emitted");
    contains(DOCS_LIB, "\"/api/docs/export/pdf\"", "PDF export route ships");

    let scan = scan_sources(
        OFFICE_CRATES,
        &[".rs"],
        &[
            "font_substitut",
            "substitute_font",
            "font_fallback",
            "fallback_font",
            "metric_compatible",
            "font_embed",
            "embed_font",
            "font_embedding",
        ],
    );
    assert_absent(&scan, "font substitution / embedding");
}

#[test]
fn no_embedded_object_ole_roundtrip_and_no_pdf_form_fill() {
    contains(BOOK, "| Embedded objects / OLE round-trip | Not implemented |", "book discloses the embedded-object gap");
    contains(BOOK, "| PDF form fill and save | Not implemented |", "book discloses the PDF form-fill gap");
    contains(IMPORT_SECURITY, "Non-XML parts (images, embedded fonts,",
        "import pass explicitly skips non-XML parts");
    contains("botserver/crates/botsheet/src/storage/import/odf.rs", "fn is_embedded_object_path(",
        "the only embedded-object code detects parts to refuse");
    contains("botserver/crates/botsheet/src/storage/import/odf/tests.rs", "refuses_an_embedded_object_part",
        "embedded-object refusal is what is tested");
    // Legacy JS pinned a font_object() helper that was refactored into
    // write_pdf's font loop; assert the shipped writer entry point instead.
    contains(PDF_WRITER, "pub fn write_pdf(pages: &[Page])", "PDF writer ships without a form path");
    contains(DOCS_LIB, "\"/api/docs/export/pdf\"", "PDF export route ships");

    let scan = scan_sources(
        OFFICE_CRATES,
        &[".rs"],
        &[
            "ole_object",
            "object_roundtrip",
            "roundtrip_embedded",
            "preserve_embedded",
            "acroform",
            "form_fill",
            "fill_form",
            "formfield",
            "widget_annotation",
        ],
    );
    assert_absent(&scan, "an embedded-object round-trip or PDF form-fill handler");
}

#[test]
fn blocked_no_odf_1_3_conformance_claim_and_no_libreoffice_roundtrip_validator() {
    // Legacy JS expected "There is no ODF 1.3 conformance claim and no
    // LibreOffice round-trip validator in the repository."; the BotBook now
    // discloses the ODF 1.2-only package status instead.
    contains(BOOK, "| ODF exports: ODT, ODS, ODP | Implemented as hand-built ODF 1.2 packages |",
        "book discloses ODF 1.2-only packages and no ODF 1.3 claim");
    contains(ODT_BUILDER, "office:version=\"1.2\">", "ODT builder still declares ODF 1.2");
    contains(ODT_BUILDER, "manifest:version=\"1.2\">", "ODT manifest still declares 1.2");
    contains(DOCS_LIB, "\"/api/docs/export/odt\"", "ODF export route ships");

    let scan = scan_sources(
        VALIDATOR_DIRS,
        &[".rs", ".yml"],
        &[
            "soffice",
            "libreoffice --headless",
            "libreoffice-headless",
            "libreoffice_validator",
            "odf_validator",
            "odfvalidator",
            "round-trip validator",
            "roundtrip validator",
            "validate_odf",
        ],
    );
    assert_absent(&scan, "a LibreOffice round-trip validator");
}

#[test]
fn malware_scan_fails_closed_not_configured_is_typed_rejection_never_clean() {
    contains(UPLOAD_HOSTILE, "pub fn inspect_hostile_upload_with_scanner(", "hostile-file gate ships");
    contains(UPLOAD_HOSTILE, "pub fn malware_decision(", "malware decision helper ships");
    contains(UPLOAD_HOSTILE, "require_malware_scanner: true,", "default policy requires a scanner");
    contains(UPLOAD_HOSTILE, "None => MalwareScanDecision::NotConfigured,",
        "a missing hook reports NotConfigured, not Clean");
    contains(UPLOAD_HOSTILE, "Infected { scanner: String, signature: String }",
        "infected signature is a typed decision");

    let hostile = read(UPLOAD_HOSTILE);
    let gate = between(
        &hostile,
        "pub fn malware_decision(",
        "/// Inspects a zip container with the default policy.",
        "malware_decision gate",
    );
    require_text(
        &gate,
        "MalwareScanDecision::NotConfigured if require_scanner && !missing_scanner_allowed =>",
        "NotConfigured must be gated on require_scanner and the scanner-presence switch",
    );
    require_text(
        &gate,
        "Err(UploadError::MalwareScannerMissing)",
        "missing scanner must produce a typed rejection",
    );
    require_text(
        &gate,
        "Err(UploadError::MalwareDetected",
        "infected payload must be refused",
    );
    require_text(
        &gate,
        "Err(UploadError::MalwareScanFailed)",
        "a failed scan must be refused",
    );
}
