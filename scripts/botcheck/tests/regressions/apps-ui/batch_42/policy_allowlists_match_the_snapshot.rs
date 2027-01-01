use super::support::{read, regex, require_text};
use std::collections::BTreeSet;

const POLICY: &str = "botserver/crates/botsecurity-core/src/upload_policy.rs";

pub(super) const EXPECTED_DRIVE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "pdf", "zip", "gz", "rar", "7z",
    "xz", "bz2", "docx", "xlsx", "pptx", "odt", "ods", "odp", "doc", "xls", "ppt", "csv", "txt",
    "md", "markdown", "json", "xml", "rtf", "mp4", "m4v", "mov", "webm", "mkv", "avi", "mp3",
    "wav", "ogg", "oga", "m4a", "flac", "log", "yaml", "yml", "toml", "ini", "sql", "rs", "ts",
    "css", "py", "bas", "ast", "bin", "dat", "html", "htm", "svg", "mpp",
];
const EXPECTED_CHAT: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "pdf", "docx", "xlsx", "pptx", "doc", "xls", "ppt",
    "csv", "txt", "md", "markdown", "json", "zip", "gz", "mp3", "wav", "ogg", "oga", "m4a",
    "mp4", "webm", "mov",
];
pub(super) const EXPECTED_DOCS: &[&str] = &["docx", "odt", "rtf", "md", "markdown", "html", "htm", "txt", "pdf"];
pub(super) const EXPECTED_SHEETS: &[&str] = &["xlsx", "xls", "ods", "csv", "tsv", "txt"];
pub(super) const EXPECTED_SLIDES: &[&str] = &["pptx", "md", "markdown", "json"];
pub(super) const EXPECTED_PROJECT: &[&str] = &["xml", "mpp", "csv", "json"];

fn quoted(text: &str) -> Vec<String> {
    let re = regex(r#""([^"]+)""#);
    re.captures_iter(text)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

fn extract_policy_list(policy: &str, name: &str) -> Option<Vec<String>> {
    if name == "DRIVE_EXTENSIONS" {
        let start = policy.find("const DRIVE_EXTENSIONS")?;
        let rest = &policy[start..];
        let end = rest.find("];")?;
        return Some(quoted(&rest[..end]));
    }
    let needle = format!("static {name}");
    let start = policy.find(&needle)?;
    let rest = &policy[start..];
    let end = rest.find("};")?;
    let block = &rest[..end];
    let re = regex(r"(?s)extensions:\s*&\[([\s\S]*?)\]");
    let captured = re.captures(block)?;
    Some(quoted(captured.get(1)?.as_str()))
}

fn check_set(name: &str, actual: &[String], expected: &[&str]) {
    let actual_set: BTreeSet<&str> = actual.iter().map(String::as_str).collect();
    let expected_set: BTreeSet<&str> = expected.iter().copied().collect();
    let missing: Vec<&str> = expected
        .iter()
        .copied()
        .filter(|item| !actual_set.contains(item))
        .collect();
    let extra: Vec<&str> = actual
        .iter()
        .map(String::as_str)
        .filter(|item| !expected_set.contains(item))
        .collect();
    let duplicates: Vec<String> = actual
        .iter()
        .enumerate()
        .filter(|(index, item)| actual[..*index].iter().any(|prev| prev == *item))
        .map(|(_, item)| item.to_string())
        .collect();
    assert!(
        missing.is_empty() && extra.is_empty() && duplicates.is_empty(),
        "{name} ({} entries): missing={missing:?} extra={extra:?} duplicate={duplicates:?}",
        actual.len()
    );
}

#[test]
fn policy_allowlists_match_the_snapshot() {
    let policy = read(POLICY);
    assert!(policy.len() > 500, "policy file is present");
    let lists = [
        ("Drive allowlist", "DRIVE_EXTENSIONS", EXPECTED_DRIVE),
        ("Chat attachment allowlist", "CHAT_LIMITS", EXPECTED_CHAT),
        ("Docs import allowlist", "DOC_IMPORT_LIMITS", EXPECTED_DOCS),
        ("Sheets import allowlist", "SHEET_IMPORT_LIMITS", EXPECTED_SHEETS),
        ("Slides import allowlist", "SLIDES_IMPORT_LIMITS", EXPECTED_SLIDES),
        ("Project import allowlist", "PROJECT_IMPORT_LIMITS", EXPECTED_PROJECT),
    ];
    for (label, constant, expected) in lists {
        let actual = extract_policy_list(&policy, constant).unwrap_or_default();
        check_set(label, &actual, expected);
    }
    for (variant, constant) in [
        ("Drive", "DRIVE_LIMITS"),
        ("DocumentImport", "DOC_IMPORT_LIMITS"),
        ("SpreadsheetImport", "SHEET_IMPORT_LIMITS"),
        ("PresentationImport", "SLIDES_IMPORT_LIMITS"),
        ("ProjectImport", "PROJECT_IMPORT_LIMITS"),
    ] {
        require_text(
            &policy,
            &format!("UploadClass::{variant} => &{constant},"),
            "limits_for class table",
        );
    }
    require_text(
        &policy,
        "if !extension.is_empty() && !limits.allows_extension(&extension)",
        "validate_upload enforces allowlist",
    );
}

#[test]
fn compatibility_matrix_matches_shipped_policy() {
    let policy = read(POLICY);
    let sets = [
        ("drive", extract_policy_list(&policy, "DRIVE_EXTENSIONS").unwrap_or_default()),
        ("docs", extract_policy_list(&policy, "DOC_IMPORT_LIMITS").unwrap_or_default()),
        ("sheets", extract_policy_list(&policy, "SHEET_IMPORT_LIMITS").unwrap_or_default()),
        ("slides", extract_policy_list(&policy, "SLIDES_IMPORT_LIMITS").unwrap_or_default()),
        ("project", extract_policy_list(&policy, "PROJECT_IMPORT_LIMITS").unwrap_or_default()),
    ];
    let rows: [(&str, &[&str]); 19] = [
        ("docx", &["docx"]),
        ("doc (legacy)", &["doc"]),
        ("xlsx", &["xlsx"]),
        ("xls (legacy)", &["xls"]),
        ("pptx", &["pptx"]),
        ("ppt (legacy)", &["ppt"]),
        ("mpp", &["mpp"]),
        ("csv", &["csv"]),
        ("tsv", &["tsv"]),
        ("xml", &["xml"]),
        ("json", &["json"]),
        ("odt", &["odt"]),
        ("ods", &["ods"]),
        ("odp", &["odp"]),
        ("rtf", &["rtf"]),
        ("pdf", &["pdf"]),
        (
            "images (png/jpg/gif/webp/bmp/tif/svg)",
            &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "svg"],
        ),
        ("md/markdown", &["md", "markdown"]),
        ("txt", &["txt"]),
    ];
    let cols = ["drive", "mail", "docs", "sheets", "slides", "project"];
    for (row_label, keys) in rows {
        for app in cols {
            let actual = cell(app, keys, &sets);
            let expected_cell = if app == "mail" {
                "Y*".to_string()
            } else {
                let expected: &[&str] = match app {
                    "drive" => EXPECTED_DRIVE,
                    "docs" => EXPECTED_DOCS,
                    "sheets" => EXPECTED_SHEETS,
                    "slides" => EXPECTED_SLIDES,
                    "project" => EXPECTED_PROJECT,
                    _ => &[],
                };
                let present = keys.iter().copied().all(|key| expected.contains(&key));
                if present {
                    "Y".to_string()
                } else {
                    ".".to_string()
                }
            };
            assert_eq!(actual, expected_cell, "matrix row {row_label} / {app}");
        }
    }
}

fn cell(app: &str, keys: &[&str], sets: &[(&str, Vec<String>)]) -> String {
    if app == "mail" {
        return "Y*".to_string();
    }
    let Some((_, list)) = sets.iter().find(|(name, _)| *name == app) else {
        return ".".to_string();
    };
    let present = keys
        .iter()
        .copied()
        .filter(|key| list.iter().any(|item| item.as_str() == *key))
        .count();
    if present == keys.len() {
        "Y".to_string()
    } else {
        ".".to_string()
    }
}
