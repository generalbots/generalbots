use super::sharepoint_transfer::{
    conflict, error_message, file_name, safe_id, safe_key,
};
use super::support::{require_json, require_match, require_text, string_of, suite};

const CONTRACT: &str =
    "botui/ui/suite/tests/webtest-integrations-sharepoint-transfer/contract.json";

#[test]
fn sharepoint_conflict_policy_is_a_closed_vocabulary() {
    assert_eq!(conflict(None), "skip");
    assert_eq!(conflict(Some("overwrite")), "overwrite");
    assert_eq!(conflict(Some("keep_both")), "keep_both");
    assert_eq!(conflict(Some("merge")), "skip");
    let module = suite("integrations/modules/10h_files_sharepoint.js");
    require_text(
        &module,
        "return value === \"overwrite\" || value === \"keep_both\" ? value : \"skip\";",
        "unknown conflict policy falls back to skip",
    );
}

#[test]
fn sharepoint_unsafe_ids_and_prefixes_disable_import_with_reason() {
    assert_eq!(safe_id("a/b"), "", "unsafe list refused");
    assert_eq!(safe_id("../etc"), "", "parent list refused");
    assert!(safe_key("../etc", "contacts.csv").is_err(), "unsafe prefix refused");
    let module = suite("integrations/modules/10j_files_sharepoint_import.js");
    require_text(
        &module,
        "if (!namespace.filesSharepointSafeId(target.listId)) {",
        "safe list id gates capability",
    );
    require_text(
        &module,
        "if (!key || key.error) {",
        "unsafe destination key gates capability",
    );
    require_text(
        &module,
        "if (!namespace.filesSharepointSafeId(target.siteId) ||\n            !namespace.filesSharepointSafeId(target.listId)) {\n            return null;\n        }",
        "unsafe id yields no job",
    );
    require_text(
        &module,
        "if (!files || !target || !target.siteId || !target.listId || !destination || !key || key.error) {\n            return null;\n        }",
        "unsafe path yields no job",
    );
    require_text(
        &module,
        "enabled: false,\n                reason: t(\"integrations-files-sharepoint-list-invalid\",",
        "unsafe list has a reason",
    );
    require_text(
        &module,
        "enabled: false,\n                reason: t(\"integrations-files-sharepoint-path\",",
        "unsafe path has a reason",
    );
}

#[test]
fn sharepoint_list_name_yields_one_safe_csv_segment() {
    for name in [
        "",
        "Q3 Contacts",
        "Q3 / Contacts",
        "..hidden",
        "  ",
        "a\nb",
        &"x".repeat(260),
    ] {
        let file = file_name(name);
        assert!(
            file.to_ascii_lowercase().ends_with(".csv"),
            "csv extension for {name:?}"
        );
        assert!(
            !file.contains('/') && !file.contains('\\'),
            "no separator in {file:?}"
        );
        let key = match safe_key("imports", &file) {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "generated name refused: {error}");
                String::new()
            }
        };
        assert_eq!(key, format!("imports/{file}"));
    }
    assert_eq!(file_name(""), "sharepoint-list.csv");
    let module = suite("integrations/modules/10h_files_sharepoint.js");
    require_text(
        &module,
        "return \"sharepoint-list.csv\";",
        "nameless list fallback",
    );
    require_text(
        &module,
        "if (!/\\.csv$/i.test(name)) {",
        "csv extension appended",
    );
    require_text(
        &module,
        "namespace.filesSharepointFileName = fileName;",
        "file name exported",
    );
}

#[test]
fn sharepoint_fieldset_shows_conflict_policy_and_provenance_line() {
    let contract = require_json(CONTRACT);
    let request = match contract.get("request") {
        Some(value) => value,
        None => {
            assert!(false, "contract request missing");
            return;
        }
    };
    let list_name = string_of(request, "list_name", "request");
    let bucket = string_of(request, "destination_bucket", "request");
    let prefix = string_of(request, "destination_prefix", "request");
    let provenance = format!(
        "Contoso \u{00b7} {list_name} \u{00b7} 2 columns \u{2192} {bucket}/{prefix}"
    );
    assert!(provenance.contains("Contoso"));
    assert!(provenance.contains(&list_name));
    assert!(provenance.contains("2 columns"));
    let module = suite("integrations/modules/10j_files_sharepoint_import.js");
    require_text(&module, "fieldset.hidden = !isSharepoint;", "fieldset visibility");
    require_text(
        &module,
        "conflictSelect.value = namespace.filesConflict(files);",
        "conflict select synced",
    );
    require_text(
        &module,
        "provenance.textContent = namespace.filesSharepointProvenance(root);",
        "provenance line rendered",
    );
    require_text(
        &module,
        "\"{site} \u{00b7} {list} \u{00b7} {columns} columns \u{2192} {destination}\"",
        "provenance names site, list, column count and destination",
    );
    require_text(
        &module,
        "values.site = target.siteName || \"\u{2014}\",",
        "site name shown",
    );
}

#[test]
fn sharepoint_typed_failures_have_distinct_actionable_text() {
    let codes = [
        "not_connected",
        "not_configured",
        "provider_denied",
        "invalid_mapping",
        "path_refused",
        "too_large",
        "version_conflict",
    ];
    let mut seen: Vec<&str> = Vec::new();
    for code in codes {
        let message = error_message(code);
        assert!(!message.is_empty(), "{code} has text");
        assert_ne!(message, "The request failed.", "{code} is not generic");
        assert!(!seen.contains(&message), "{code} has distinct text");
        seen.push(message);
    }
    let module = suite("integrations/modules/10c_files_list.js");
    for (code, message) in [
        ("not_connected", "This workspace has not connected the account."),
        ("not_configured", "This deployment has no OAuth client for this provider."),
        ("provider_denied", "The grant does not cover this item."),
        ("invalid_mapping", "The column mapping does not match this list."),
        ("path_refused", "That destination path is not allowed."),
        ("too_large", "The selection is larger than the transfer limit."),
        ("version_conflict", "The remote item changed since it was read."),
    ] {
        require_text(
            &module,
            &format!("{code}: ["),
            &format!("typed map entry {code}"),
        );
        require_text(&module, message, &format!("actionable text for {code}"));
    }
    require_text(
        &module,
        "t(\"integrations-files-error-generic\", \"The request failed.\")",
        "generic fallback",
    );
}

#[test]
fn sharepoint_mapping_refusal_names_rejected_fields() {
    let fields = ["Owner", "Status"];
    let message = format!(
        "{} \u{00b7} {}",
        error_message("invalid_mapping"),
        fields.join(", ")
    );
    assert!(message.contains("Owner"));
    assert!(message.contains("Status"));
    assert!(message.contains("column mapping"));
    let module = suite("integrations/modules/10j_files_sharepoint_import.js");
    require_text(
        &module,
        "var details = error && error.body && Array.isArray(error.body.errors)",
        "mapping refusal reads body errors",
    );
    require_text(
        &module,
        "return message + \" \u{00b7} \" + fields.slice(0, 5).join(\", \");",
        "mapping refusal appends field names",
    );
    require_match(
        &module,
        r#"var fields = details\.map\(function \(entry\) \{\s*return namespace\.text\(entry && entry\.field, ""\);\s*\}\)\.filter\(function \(field\) \{\s*return !!field;\s*\}\);"#,
        "only named fields are appended",
    );
}
