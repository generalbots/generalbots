use super::support::OrAssert;
use super::policy_allowlists_match_the_snapshot::{
    EXPECTED_DOCS, EXPECTED_PROJECT, EXPECTED_SHEETS, EXPECTED_SLIDES,
};
use super::support::{matches, read, regex, require_match, require_text};
use std::fs;
use std::path::{Path, PathBuf};

const DRIVE_WRITE: &str = "botserver/crates/botdrive/src/drive_handlers/transfer.rs";
const DRIVE_OPEN: &str = "botserver/crates/botdrive/src/drive_handlers/open_file.rs";
const DRIVE_HTML: &str = "botui/ui/suite/drive/drive.html";
const DOCS_IMPORT: &str = "botserver/crates/botdocs/src/handlers_api/import.rs";
const DOCS_OPEN: &str = "botserver/crates/botdocs/src/handlers_api/open_from_drive.rs";
const DOC_GATE: &str = "botserver/crates/botdocs/src/doc_format_gate.rs";
const SHEET_IMPORT: &str = "botserver/crates/botsheet/src/handlers/export_import.rs";
const SHEET_PARSER: &str = "botserver/crates/botsheet/src/storage/import/mod.rs";
const SHEET_LOAD: &str = "botserver/crates/botsheet/src/handlers/crud.rs";
const SLIDES_IMPORT: &str = "botserver/crates/botslides/src/handlers/import.rs";
const SLIDES_INIT: &str = "botui/ui/suite/slides/modules/99_init.js";
const PROJECT_IMPORT: &str = "botserver/crates/botproject/src/handlers/get_timeline.rs";
const PROJECT_FORMAT: &str = "botserver/crates/botproject/src/handlers/forbidden.rs";
const PROJECT_MPP: &str = "botserver/crates/botproject/src/import/import_ms_project_mpp.rs";
const PROJECT_DISPATCH: &str = "botserver/crates/botproject/src/import/import.rs";
const MAIL_COMPOSE: &str = "botui/ui/suite/mail/modules/02_panels_compose.js";
const MAIL_SEND: &str = "botserver/crates/botemail/src/handlers/messages/send_email.rs";

fn walk_rs(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk_rs(&path));
        } else if path.extension().and_then(|v| v.to_str()) == Some("rs") {
            found.push(path);
        }
    }
    found
}

#[test]
fn importer_gates_and_dispatch_arms_are_present() {
    let docs_import = read(DOCS_IMPORT);
    let docs_open = read(DOCS_OPEN);
    let doc_gate = read(DOC_GATE);
    let sheet_import = read(SHEET_IMPORT);
    let sheet_parser = read(SHEET_PARSER);
    let sheet_load = read(SHEET_LOAD);
    let slides_import = read(SLIDES_IMPORT);
    let slides_init = read(SLIDES_INIT);
    let project_import = read(PROJECT_IMPORT);
    let project_format = read(PROJECT_FORMAT);
    let project_dispatch = read(PROJECT_DISPATCH);

    let drive_write = read(DRIVE_WRITE);
    require_match(&drive_write, r"validate_upload\(\s*UploadClass::Drive", "Drive write policy");
    require_text(&drive_write, "/api/files/write", "Drive write route");

    require_match(&docs_import, r"validate_upload\(\s*UploadClass::DocumentImport", "Docs import policy");
    for (pattern, label) in [
        (r#""docx"\s*=>\s*convert_docx_to_html"#, "docx"),
        (r#""odt"\s*=>\s*odt_zip_to_html"#, "odt"),
        (r#""rtf"\s*=>\s*rtf_to_html"#, "rtf"),
        (r#""md"\s*\|\s*"markdown"\s*=>"#, "md/markdown"),
        (r#""html"\s*\|\s*"htm"\s*=>\s*return\s+"html""#, "html/htm"),
        (r#""txt"\s*=>\s*return\s+"txt""#, "txt"),
        (r#""pdf"\s*=>\s*crate::import_pdf::pdf_to_editor_html"#, "pdf"),
    ] {
        require_match(&docs_import, pattern, &format!("Docs converter arm {label}"));
    }
    require_match(&docs_import, r#""doc"\s*\|\s*"unsupported"\s*=>"#, "Docs refuses legacy .doc");
    assert!(!matches(&docs_open, r"validate_upload|UploadClass::DocumentImport"));
    require_match(&docs_open, r#""docx"\s*\|\s*"doc"\s*\|\s*"odt"\s*\|\s*"rtf""#, "Docs Drive-open ext list");
    require_text(&docs_open, "accept_docx", "Docs Drive-open DOCX gate");
    require_match(&doc_gate, r"DetectedFormat::Docx\s*=>\s*Ok", "DOCX magic accepted");

    require_match(&sheet_import, r"validate_upload\(\s*UploadClass::SpreadsheetImport", "Sheets import policy");
    for (pattern, label) in [
        (r#""xlsx"\s*\|\s*"xlsm"\s*=>"#, "xlsx"),
        (r#""xls"\s*\|\s*"xlsb"\s*=>"#, "xls"),
        (r#""ods"\s*=>\s*odf::parse_ods_to_worksheets"#, "ods"),
        (r#""csv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b','"#, "csv"),
        (r#""tsv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b'\\t'"#, "tsv"),
        (r#"ext == "tsv" \|\| ext == "txt""#, "txt"),
    ] {
        require_match(&sheet_parser, pattern, &format!("Sheets parser arm {label}"));
    }
    assert!(!matches(&sheet_load, r"validate_upload|UploadClass::SpreadsheetImport"));
    require_match(&sheet_load, r#""xlsb"\s*=>\s*\{\s*let import = drive_xlsb::read"#, "Sheets Drive-load XLSB binary reader");
    require_match(&sheet_load, r#""xlsx"\s*\|\s*"xls"\s*\|\s*"ods"\s*\|\s*"xlsm""#, "Sheets Drive-load OOXML ext list");

    require_match(&slides_import, r"validate_upload\(\s*UploadClass::PresentationImport", "Slides import policy");
    require_text(&slides_import, "\"md\" | \"markdown\" =>", "Slides markdown arm");
    require_text(&slides_import, "slides_from_markdown", "Slides markdown converter");
    require_match(&slides_import, r#""json"\s*=>"#, "Slides json arm");
    require_match(&slides_import, r#"(?s)"pptx"\s*=>\s*\{.*?crate::pptx::load_pptx"#, "Slides pptx arm");
    assert!(!matches(&slides_import, r#""odp"\s*=>"#), "Slides has no odp arm");
    require_text(&slides_init, "'/api/slides/import'", "Slides Drive-open uses import endpoint");

    require_match(&project_import, r"validate_upload\(\s*UploadClass::ProjectImport", "Project import policy");
    for needle in [
        "Some(\"xml\")",
        "Some(\"mpp\")",
        "Some(\"csv\")",
        "Some(\"json\")",
        "ImportFormat::MsProjectXml",
    ] {
        require_text(&project_import, needle, "Project format mapping");
    }
    for needle in [
        ".ends_with(\".mpp\")",
        ".ends_with(\".csv\")",
        ".ends_with(\".json\")",
        "ImportFormat::MsProjectXml",
    ] {
        require_text(&project_format, needle, "Project filename format mapping");
    }
    require_match(&project_dispatch, r"ImportFormat::MsProjectMpp => self\.import_ms_project_mpp", "Project MPP dispatch");
}

#[test]
fn project_mpp_guard_refuses_before_building_a_project() {
    let source = read(PROJECT_MPP);
    let start = source
        .find("pub(super) fn import_ms_project_mpp")
        .or_assert("mpp guard function");
    let rest = &source[start..];
    let end = rest.find("pub(super) fn import_json").unwrap_or(rest.len());
    let guard = &rest[..end];
    let message_re = regex(r#"MPP_UNSUPPORTED_MESSAGE: &str = "([^"]+)""#);
    let message = message_re
        .captures(&source)
        .and_then(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .unwrap_or_default();
    require_text(guard, "Err(MPP_UNSUPPORTED_MESSAGE.to_string())", "mpp guard refuses");
    require_text(&source, "MPP_SUPPORT_MATRIX", "mpp guard tracks version inventory");
    assert!(!guard.contains("Project {"), "mpp guard never builds a Project");
    assert!(!guard.contains("import_data"), "mpp guard never persists a Project");
    assert!(
        message.contains("File > Save As > XML") && message.contains("No project was created."),
        "unsupported message offers XML path and states nothing created: {message}"
    );
}

fn format_arm_patterns(app: &str, ext: &str) -> Vec<&'static str> {
    match (app, ext) {
        ("docs", "docx") => vec![r#""docx"\s*=>\s*convert_docx_to_html"#],
        ("docs", "odt") => vec![r#""odt"\s*=>\s*odt_zip_to_html"#],
        ("docs", "rtf") => vec![r#""rtf"\s*=>\s*rtf_to_html"#],
        ("docs", "md") | ("docs", "markdown") => vec![
            r#""md"\s*\|\s*"markdown"\s*=>\s*return\s+"markdown""#,
            r#""markdown"\s*=>\s*markdown_to_html"#,
        ],
        ("docs", "html") | ("docs", "htm") => vec![
            r#""html"\s*\|\s*"htm"\s*=>\s*return\s+"html""#,
            r#""html"\s*=>\s*String::from_utf8_lossy"#,
        ],
        ("docs", "txt") => vec![
            r#""txt"\s*=>\s*return\s+"txt""#,
            r#""txt"\s*=>\s*\{"#,
        ],
        ("docs", "pdf") => vec![r#""pdf"\s*=>\s*crate::import_pdf::pdf_to_editor_html"#],
        ("sheets", "xlsx") => vec![r#""xlsx"\s*\|\s*"xlsm"\s*=>"#],
        ("sheets", "xls") => vec![r#""xls"\s*\|\s*"xlsb"\s*=>"#],
        ("sheets", "ods") => vec![r#""ods"\s*=>\s*odf::parse_ods_to_worksheets"#],
        ("sheets", "csv") => vec![r#""csv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b','"#],
        ("sheets", "tsv") => vec![r#""tsv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b'\\t'"#],
        ("sheets", "txt") => vec![r#"ext == "tsv" \|\| ext == "txt""#],
        ("slides", "pptx") => vec![r#"(?s)"pptx"\s*=>\s*\{.*?crate::pptx::load_pptx"#],
        ("slides", "md") | ("slides", "markdown") => vec![r#""md"\s*\|\s*"markdown"\s*=>"#],
        ("slides", "json") => vec![r#""json"\s*=>"#],
        ("project", "xml") => vec![r"ImportFormat::MsProjectXml\s*=>\s*self\.import_ms_project_xml"],
        ("project", "mpp") => vec![r"ImportFormat::MsProjectMpp\s*=>\s*self\.import_ms_project_mpp"],
        ("project", "csv") => vec![r"ImportFormat::Csv\s*=>\s*self\.import_csv"],
        ("project", "json") => vec![r"ImportFormat::Json\s*=>\s*self\.import_json"],
        _ => Vec::new(),
    }
}

#[test]
fn every_allowed_format_has_a_real_importer_arm() {
    let docs = read(DOCS_IMPORT);
    let sheets = read(SHEET_PARSER);
    let slides = read(SLIDES_IMPORT);
    let project = read(PROJECT_DISPATCH);
    let apps: [(&str, &[&str], &str); 4] = [
        ("docs", EXPECTED_DOCS, docs.as_str()),
        ("sheets", EXPECTED_SHEETS, sheets.as_str()),
        ("slides", EXPECTED_SLIDES, slides.as_str()),
        ("project", EXPECTED_PROJECT, project.as_str()),
    ];
    for (app, allowed, source) in apps {
        for ext in allowed {
            let arms = format_arm_patterns(app, ext);
            assert!(!arms.is_empty(), "no arm snapshot for {app} .{ext}");
            for pattern in arms {
                require_match(source, pattern, &format!("importer arm {app} .{ext}"));
            }
        }
    }
    assert!(!matches(&slides, r#""odp"\s*=>"#), "no importer arm pretends .odp works");
}

#[test]
fn mail_has_no_shared_upload_policy_gate() {
    let mail_dir = super::support::repo_root().join("botserver/crates/botemail/src");
    let mail_policy_re = r"upload_policy|UploadClass|validate_upload|ExtensionNotAllowed|allows_extension";
    let hits: Vec<PathBuf> = walk_rs(&mail_dir)
        .into_iter()
        .filter(|file| {
            fs::read_to_string(file)
                .map(|text| matches(&text, mail_policy_re))
                .unwrap_or(false)
        })
        .collect();
    assert!(hits.is_empty(), "Mail has no shared upload-policy gate: {hits:?}");

    let compose = read(MAIL_COMPOSE);
    let compose_start = compose.find("function attachFile()").or_assert("attachFile function");
    let compose_rest = &compose[compose_start..];
    let compose_end = compose_rest.find("input.click();").or_assert("attachFile click");
    let compose_block = &compose_rest[..compose_end];
    assert!(!matches(compose_block, r"\baccept\b"), "file input has no accept allowlist");
    require_text(compose_block, "pending.push(file)", "composer queues every selected file");

    let send = read(MAIL_SEND);
    assert!(!matches(&send, r"validate_upload|mime_for_extension|allows_extension|ExtensionNotAllowed"));
    require_text(&send, "for attachment in &request.attachments", "send path has no extension check");
}

#[test]
fn explorer_routes_and_picker_accept_filter_are_stable() {
    let drive_open = read(DRIVE_OPEN);
    let route_re = regex(
        r##"\n\s*((?:"[a-z0-9]+"\s*\|\s*)*"[a-z0-9]+")\s*=>\s*\(\s*\n?\s*"([a-z-]+)""##,
    );
    let ext_re = regex(r#""([a-z0-9]+)""#);
    let mut open_routes = std::collections::BTreeMap::new();
    for cap in route_re.captures_iter(&drive_open) {
        let exts = cap.get(1).map_or("", |m| m.as_str());
        let app = cap.get(2).map_or("", |m| m.as_str());
        for ext_match in ext_re.captures_iter(exts) {
            if let Some(ext) = ext_match.get(1) {
                open_routes.insert(ext.as_str().to_string(), app.to_string());
            }
        }
    }
    let expected_routes = [
        ("docx", "docs"),
        ("doc", "docs"),
        ("xlsx", "sheets"),
        ("xls", "sheets"),
        ("pptx", "slides"),
        ("ppt", "slides"),
        ("pdf", "docs"),
        ("csv", "sheets"),
        ("odt", "docs"),
        ("ods", "sheets"),
        ("rtf", "docs"),
        ("xml", "editor"),
        ("json", "editor"),
        ("md", "editor"),
        ("png", "photo-editor"),
        ("jpg", "photo-editor"),
        ("gif", "photo-editor"),
        ("webp", "photo-editor"),
        ("bmp", "photo-editor"),
        ("svg", "canvas"),
    ];
    for (ext, app) in expected_routes {
        assert_eq!(
            open_routes.get(ext).map(String::as_str),
            Some(app),
            "Explorer opens .{ext} in {app}"
        );
    }
    for ext in ["odp", "tsv"] {
        assert!(!open_routes.contains_key(ext), "no dedicated open route for .{ext}");
    }
    // #4267 — native Microsoft Project plans open in Project's MPP14 preview
    // flow through the shared capability check.
    assert_eq!(
        open_routes.get("mpp").map(String::as_str),
        Some("project"),
        "Explorer opens .mpp in Project"
    );
    assert_eq!(
        open_routes.values().filter(|app| app.as_str() == "project").count(),
        1,
        "Project owns only the native .mpp open route"
    );

    let drive_html = read(DRIVE_HTML);
    let accept_re = regex(r#"<input type="file" id="file-input"[^>]*accept="([^"]+)""#);
    let accept = accept_re
        .captures(&drive_html)
        .and_then(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .or_assert("Explorer file picker accept filter");
    for ext in ["odt", "ods", "odp", "xml", "rtf", "tsv"] {
        assert!(!accept.contains(&format!(".{ext}")), "picker omits .{ext}");
    }
}
