//! Drive XLSB imports use the binary reader after tenant lookup and admission.
//! The retained original is only a source snapshot for sibling XLSX saves.

use crate::handlers::import_hardening::{audit_hostile_upload, ResponseError};
use crate::storage::import_binary::{parse_binary_with_report, BinaryImport};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botsecurity_core::upload_policy::{self, UploadClass};

/// ZIP magic alone does not distinguish binary workbooks from XLSX.
pub(super) fn drive_format(name: &str, bytes: &[u8]) -> String {
    let ext = name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if bytes.starts_with(b"PK\x03\x04") && !matches!(ext.as_str(), "ods" | "xlsx" | "xls" | "xlsb")
    {
        "xlsx".to_owned()
    } else {
        ext
    }
}

pub(super) fn read(
    bytes: &[u8],
    file_name: &str,
    headers: &HeaderMap,
) -> Result<BinaryImport, ResponseError> {
    // Drive may contain files predating today's upload gate. Validate the
    // original archive again and reject unsafe content before parsing it.
    upload_policy::validate_upload(UploadClass::SpreadsheetImport, file_name, "", bytes)
        .map_err(|error| upload_policy::rejection_json(&error, headers))?;
    let policy = upload_policy::HostileFilePolicy {
        allow_sheet_embedded_workbooks: true,
        ..Default::default()
    };
    audit_hostile_upload(
        bytes,
        &file_name.to_ascii_lowercase(),
        headers,
        "botsheet::drive_xlsb",
        &policy,
    )?;
    // A dual-format archive must never be eligible for OOXML in-place
    // patching through the binary import path.
    if crate::storage::xlsx_source::is_ooxml_package(bytes) {
        let error = upload_policy::UploadError::TypeMismatch {
            expected: "xlsb".to_owned(),
            detected: "xlsx".to_owned(),
        };
        return Err(upload_policy::rejection_json(&error, headers));
    }
    parse_binary_with_report(bytes, "xlsb").map_err(|error| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": error.message() })),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xlsb_zip_magic_preserves_binary_routing_and_sibling_save() {
        let signature = b"PK\x03\x04";
        for name in ["book.xlsb", "book.XLSB"] {
            assert_eq!(drive_format(name, signature), "xlsb");
        }
        assert_eq!(drive_format("book.xlsx", signature), "xlsx");
        assert_eq!(drive_format("book.ods", signature), "ods");
        assert_eq!(drive_format("book.unknown", signature), "xlsx");
        assert!(crate::storage::retains_snapshot("xlsb"));
        assert_eq!(
            crate::storage::sibling_xlsx_path("book.xlsb"),
            "book.gbsheet.xlsx"
        );
    }

    #[test]
    fn xlsb_drive_read_rejects_disguised_non_zip_before_parsing() {
        let result = read(b"%PDF-1.4", "book.xlsb", &HeaderMap::new());
        assert!(matches!(result, Err((StatusCode::BAD_REQUEST, _))));
    }
}
