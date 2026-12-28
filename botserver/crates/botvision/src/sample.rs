//! Deterministic, idempotent sample-tenant fixture for Vision (#4788).
//!
//! The fixture provides two PNG images and one PDF for Drive plus three
//! analysis rows: one completed OCR/layout record with evidence and text, and
//! explicit unsupported object and license-plate records. Every row uses a
//! deterministic UUID derived from the branch and `ON CONFLICT DO NOTHING`,
//! and only runs when the dedicated sample branch exists.

use base64::Engine;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Jsonb, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use crate::evidence;

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
/// Dedicated sample bot bound to the sample branch.
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
/// The sample Vision documents are user-scoped, matching the Vision UI's
/// `/api/files/*?scope=user` contract and `botdrive::user_scope` resolution.
pub fn sample_drive_bucket() -> String {
    format!("user-{SAMPLE_USER_ID}")
}

pub fn sample_drive_key(file_name: &str) -> String {
    format!("users/{SAMPLE_USER_ID}/vision/{file_name}")
}

const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

const SAMPLE_RECEIPT_PNG: &[u8] =
    include_bytes!("../../../../botui/ui/suite/vision/fixtures/sample-receipt.png");
const SAMPLE_SHELF_PNG: &[u8] =
    include_bytes!("../../../../botui/ui/suite/vision/fixtures/sample-shelf.png");
const SAMPLE_INVOICE_PDF: &[u8] =
    include_bytes!("../../../../botui/ui/suite/vision/fixtures/sample-invoice.pdf");

/// One deterministic fixture document, safe to upload to the sample Drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleDocument {
    pub file_name: &'static str,
    pub mime_type: &'static str,
    pub bytes: &'static [u8],
}

/// The two images and one PDF that make up the Vision sample fixture.
pub fn sample_documents() -> [SampleDocument; 3] {
    [
        SampleDocument {
            file_name: "sample-receipt.png",
            mime_type: "image/png",
            bytes: SAMPLE_RECEIPT_PNG,
        },
        SampleDocument {
            file_name: "sample-shelf.png",
            mime_type: "image/png",
            bytes: SAMPLE_SHELF_PNG,
        },
        SampleDocument {
            file_name: "sample-invoice.pdf",
            mime_type: "application/pdf",
            bytes: SAMPLE_INVOICE_PDF,
        },
    ]
}

/// Deterministic fixture UUID in the same namespace as botsampledata packs.
pub fn sample_row_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:vision:{key}").as_bytes(),
    )
}

/// One analysis row the fixture seeds for a branch.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleAnalysis {
    pub id: Uuid,
    pub image_url: String,
    pub kind: &'static str,
    pub status: &'static str,
    pub filename: &'static str,
    pub evidence: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

fn data_url(bytes: &[u8], mime_type: &str) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{mime_type};base64,{encoded}")
}

fn evidence_json(bytes: &[u8], declared_mime: &str, ocr_text: Option<&str>) -> serde_json::Value {
    let measured = evidence::inspect(bytes, Some(declared_mime.to_string()));
    let mut value = serde_json::to_value(measured).unwrap_or_else(|error| {
        log::warn!("vision sample fixture: evidence serialization failed: {error}");
        serde_json::Value::Null
    });
    if let (Some(text), Some(object)) = (ocr_text, value.as_object_mut()) {
        object.insert("ocr_text".to_string(), serde_json::Value::String(text.to_string()));
    }
    value
}

/// The deterministic analysis rows for one branch.
pub fn sample_analyses(branch: Uuid) -> Vec<SampleAnalysis> {
    let base = DateTime::<Utc>::from_timestamp(1_768_471_200, 0).unwrap_or_else(Utc::now);
    let ocr_text = "SAMPLE RECEIPT 1001\nTwo sample items, total 42.00";
    let rows = [
        (
            "run-ocr-receipt",
            SAMPLE_RECEIPT_PNG,
            "ocr",
            "completed",
            "sample-receipt.png",
            Some(ocr_text),
            0,
        ),
        (
            "run-objects-shelf",
            SAMPLE_SHELF_PNG,
            "objects",
            "unsupported",
            "sample-shelf.png",
            None,
            60,
        ),
        (
            "run-plates-shelf",
            SAMPLE_SHELF_PNG,
            "plates",
            "unsupported",
            "sample-shelf.png",
            None,
            120,
        ),
    ];
    rows.into_iter()
        .map(|(key, bytes, kind, status, filename, text, offset)| SampleAnalysis {
            id: sample_row_id(branch, key),
            image_url: data_url(bytes, "image/png"),
            kind,
            status,
            filename,
            evidence: evidence_json(bytes, "image/png", text),
            created_at: base + chrono::Duration::seconds(offset),
        })
        .collect()
}

fn sample_branch_exists(conn: &mut PgConnection) -> Result<bool, diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let row: CountRow = sql_query("SELECT COUNT(*) AS n FROM branches WHERE id = $1")
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .get_result(conn)?;
    Ok(row.n > 0)
}

/// Seeds the Vision sample fixture when the dedicated sample branch exists.
/// Safe to call on every Vision request: it is idempotent and touches only
/// deterministic sample-branch rows.
pub fn ensure_sample_fixture(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    if !sample_branch_exists(conn)? {
        return Ok(());
    }
    let confidence = Decimal::new(0, 2);
    let labels = json!([]);
    for row in sample_analyses(SAMPLE_BRANCH_ID) {
        let parameters = json!({
            "filename": row.filename,
            "source": "sample-fixture",
        });
        sql_query(
            "INSERT INTO vision_analysis
                (id, image_url, kind, status, labels, confidence, parameters, evidence,
                 created_at, branch_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(row.id)
        .bind::<Text, _>(&row.image_url)
        .bind::<Text, _>(row.kind)
        .bind::<Text, _>(row.status)
        .bind::<Jsonb, _>(labels.clone())
        .bind::<Numeric, _>(confidence)
        .bind::<Jsonb, _>(parameters.clone())
        .bind::<Jsonb, _>(row.evidence.clone())
        .bind::<Timestamptz, _>(row.created_at)
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .execute(conn)?;
    }
    Ok(())
}

/// Uploads the three fixture documents to the sample user's Drive folder.
/// Shared bootstrap calls this after the Drive client is ready; reruns skip
/// objects that already exist. No document leaves the local stack.
pub async fn seed_drive_documents(
    pool: &botcore::shared::utils::DbPool,
    drive: &dyn botlib::traits::DriveRepository,
) -> Result<usize, String> {
    let mut conn = pool.get().map_err(|error| format!("Pool error: {error}"))?;
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let exists: i64 = sql_query("SELECT COUNT(*) AS n FROM bots WHERE id = $1")
        .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
        .get_result::<CountRow>(&mut conn)
        .map_err(|error| format!("probe sample bot: {error}"))?
        .n;
    drop(conn);
    if exists == 0 {
        return Ok(0);
    }
    let bucket = sample_drive_bucket();
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|error| format!("create bucket {bucket}: {error}"))?;
    let mut created = 0usize;
    for document in sample_documents() {
        let key = sample_drive_key(document.file_name);
        if drive
            .object_exists(&bucket, &key)
            .await
            .unwrap_or(false)
        {
            continue;
        }
        drive
            .put_object(
                &bucket,
                &key,
                document.bytes.to_vec(),
                Some(document.mime_type),
            )
            .await
            .map_err(|error| format!("seed {}: {error}", document.file_name))?;
        created += 1;
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_ids_are_deterministic_and_scoped_to_the_sample_branch() {
        let first = sample_row_id(SAMPLE_BRANCH_ID, "run-ocr-receipt");
        let again = sample_row_id(SAMPLE_BRANCH_ID, "run-ocr-receipt");
        assert_eq!(first, again);
        assert_ne!(first, sample_row_id(SAMPLE_BRANCH_ID, "run-objects-shelf"));
        assert_ne!(
            first,
            sample_row_id(Uuid::from_u128(1), "run-ocr-receipt"),
            "another branch maps to a different row id"
        );
    }

    #[test]
    fn fixture_documents_are_two_images_and_one_pdf() {
        let documents = sample_documents();
        assert_eq!(documents.len(), 3);
        let images: Vec<&SampleDocument> = documents
            .iter()
            .filter(|document| document.mime_type.starts_with("image/"))
            .collect();
        assert_eq!(images.len(), 2);
        assert_eq!(images[0].bytes, SAMPLE_RECEIPT_PNG);
        assert_eq!(images[1].bytes, SAMPLE_SHELF_PNG);
        let receipt = evidence::inspect(SAMPLE_RECEIPT_PNG, Some("image/png".to_string()));
        assert_eq!((receipt.width, receipt.height), (Some(64), Some(32)));
        let shelf = evidence::inspect(SAMPLE_SHELF_PNG, Some("image/png".to_string()));
        assert_eq!((shelf.width, shelf.height), (Some(80), Some(48)));
        let pdf = documents
            .iter()
            .find(|document| document.mime_type == "application/pdf")
            .unwrap_or(&documents[2]);
        assert!(pdf.bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf.bytes.len() > 100);
    }

    #[test]
    fn drive_fixture_uses_the_user_scope_bucket_and_key() {
        let bucket = sample_drive_bucket();
        assert_eq!(bucket, format!("user-{SAMPLE_USER_ID}"));
        assert_eq!(
            sample_drive_key("sample-receipt.png"),
            format!("users/{SAMPLE_USER_ID}/vision/sample-receipt.png")
        );
        assert!(!bucket.ends_with(".gborg"));
        assert!(!sample_drive_key("sample-receipt.png").contains("sample.gbai"));
    }

    #[test]
    fn analysis_rows_carry_evidence_hash_and_explicit_unsupported_states() {
        let rows = sample_analyses(SAMPLE_BRANCH_ID);
        assert_eq!(rows.len(), 3);
        let completed = rows
            .iter()
            .find(|row| row.status == "completed")
            .unwrap_or(&rows[0]);
        assert_eq!(completed.kind, "ocr");
        assert_eq!(
            completed.evidence.get("ocr_text").and_then(|value| value.as_str()),
            Some("SAMPLE RECEIPT 1001\nTwo sample items, total 42.00")
        );
        assert_eq!(
            completed.evidence.get("sha256").and_then(|value| value.as_str()),
            Some(evidence::sha256_hex(SAMPLE_RECEIPT_PNG).as_str())
        );
        let unsupported: Vec<&SampleAnalysis> = rows
            .iter()
            .filter(|row| row.status == "unsupported")
            .collect();
        assert_eq!(unsupported.len(), 2);
        assert_eq!(unsupported[0].kind, "objects");
        assert_eq!(unsupported[1].kind, "plates");
        for row in unsupported {
            assert!(row.image_url.starts_with("data:image/png;base64,"));
            assert_eq!(
                row.evidence.get("sha256").and_then(|value| value.as_str()),
                Some(evidence::sha256_hex(SAMPLE_SHELF_PNG).as_str())
            );
            assert!(row.evidence.get("ocr_text").is_none());
        }
    }
}
