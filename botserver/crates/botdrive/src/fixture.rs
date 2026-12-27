//! Deterministic Drive MVP sample fixture (#4740).
//!
//! Adds the objects and index rows the three Drive MVP use cases need on a
//! fresh sample tenant: folders, PDF/CSV/PNG files, a public share link, a
//! shared row, a starred file and a trashed file. It never removes the
//! fiscal objects (`faturas/`, `financeiro/`) seeded by `botsampledata`.
//!
//! Every row id and the public token are derived from the tenant/branch/bot/
//! user scope plus a fixed key, and every write is guarded by an existence
//! check or `ON CONFLICT DO NOTHING`, so rerunning never duplicates data and
//! another tenant gets its own disjoint rows/objects.

use base64::Engine;
use botlib::db_pool::DbPool;
use botlib::traits::DriveRepository;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Text, Uuid as SqlUuid};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const FIXTURE_NAMESPACE: &str = "generalbots.drive.mvp.4740";
const SAMPLE_PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// Tenant/branch/bot/user scope for the deterministic fixture.
#[derive(Debug, Clone)]
pub struct DriveFixtureScope {
    pub branch_id: Uuid,
    pub user_id: Uuid,
    pub org_slug: String,
    pub branch_slug: String,
    pub bot_name: String,
    pub user_email: String,
}

#[derive(Debug, Clone)]
struct FixtureFile {
    key: String,
    name: String,
    bytes: Vec<u8>,
    mime: &'static str,
    file_type: &'static str,
    indexed: bool,
}

#[derive(Debug, Clone)]
struct FixtureLayout {
    bucket: String,
    prefix: String,
    files: Vec<FixtureFile>,
    folder_markers: Vec<String>,
    star_key: String,
    share_key: String,
    link_key: String,
    trash_original: String,
    trash_key: String,
    trash_bytes: Vec<u8>,
}

/// Stable UUID derived from the fixture namespace, the tenant scope and a key.
pub fn fixture_uuid(scope_key: &str, key: &str) -> Uuid {
    let mut hasher = Sha256::new();
    hasher.update(FIXTURE_NAMESPACE.as_bytes());
    hasher.update([0u8]);
    hasher.update(scope_key.as_bytes());
    hasher.update([0u8]);
    hasher.update(key.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    // RFC 4122 version 5 / variant 1 shape keeps the id UUID-valid.
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

fn fixture_token(scope_key: &str, key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"token:");
    hasher.update(scope_key.as_bytes());
    hasher.update([0u8]);
    hasher.update(key.as_bytes());
    hex::encode(&hasher.finalize()[..16])
}

fn scope_key(scope: &DriveFixtureScope) -> String {
    format!(
        "{}:{}:{}:{}:{}",
        scope.branch_id, scope.user_id, scope.org_slug, scope.bot_name, scope.branch_slug
    )
}

fn sample_pdf() -> Vec<u8> {
    let stream = "BT /F1 18 Tf 72 720 Td (Sample quarterly summary) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            stream.len(),
            stream
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, body).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objects.len() + 1,
            xref
        )
        .as_bytes(),
    );
    out
}

fn sample_png() -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(SAMPLE_PNG_BASE64)
        .map_err(|e| format!("sample png decode failed: {e}"))
}

fn sample_csv() -> Vec<u8> {
    b"period,product,revenue,branch\n2026-Q1,Sample Widget,1200.00,Sample Branch\n2026-Q2,Sample Widget,1500.00,Sample Branch\n".to_vec()
}

fn build_layout(scope: &DriveFixtureScope) -> Result<FixtureLayout, String> {
    let branch = (!scope.branch_slug.trim().is_empty()).then_some(scope.branch_slug.as_str());
    let org = (!scope.org_slug.trim().is_empty()).then_some(scope.org_slug.as_str());
    let location =
        botbasic_core::utils::resolve_bot_drive_location(&scope.bot_name, branch, org);
    let bucket = location.bucket.clone();
    let prefix = location.drive_prefix();
    let file = |rel: &str,
                bytes: Vec<u8>,
                mime: &'static str,
                file_type: &'static str,
                indexed: bool| {
        let key = format!("{prefix}{rel}");
        let name = rel.rsplit('/').next().unwrap_or(rel).to_string();
        FixtureFile {
            key,
            name,
            bytes,
            mime,
            file_type,
            indexed,
        }
    };
    let folder_markers = vec![
        format!("{prefix}Projects/"),
        format!("{prefix}Projects/planning/"),
        format!("{prefix}Reports/"),
        format!("{prefix}Images/"),
    ];
    let pdf = file(
        "Reports/quarterly-summary.pdf",
        sample_pdf(),
        "application/pdf",
        "pdf",
        true,
    );
    let csv = file(
        "Reports/quarterly-sales.csv",
        sample_csv(),
        "text/csv",
        "csv",
        true,
    );
    let png = file(
        "Images/sample-chart.png",
        sample_png()?,
        "image/png",
        "png",
        true,
    );
    let trash_original = format!("{prefix}Reports/archived-report.txt");
    let trash_key = format!(
        ".trash/{}/mvp-fixture/Reports/archived-report.txt",
        scope.user_id
    );
    let star_key = csv.key.clone();
    let share_key = csv.key.clone();
    let link_key = pdf.key.clone();
    Ok(FixtureLayout {
        bucket,
        prefix,
        files: vec![pdf, csv, png],
        folder_markers,
        star_key,
        share_key,
        link_key,
        trash_original,
        trash_key,
        trash_bytes: b"Archived sample report\n".to_vec(),
    })
}

async fn ensure_object(
    drive: &dyn DriveRepository,
    bucket: &str,
    key: &str,
    bytes: &[u8],
    mime: &str,
) -> Result<(), String> {
    match drive.object_exists(bucket, key).await {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(e) => return Err(format!("probe {bucket}/{key}: {e}")),
    }
    drive
        .put_object(bucket, key, bytes.to_vec(), Some(mime))
        .await
        .map_err(|e| format!("put {bucket}/{key}: {e}"))
}

async fn seed_objects(
    drive: &dyn DriveRepository,
    layout: &FixtureLayout,
) -> Result<bool, String> {
    drive
        .create_bucket_if_not_exists(&layout.bucket)
        .await
        .map_err(|e| format!("create bucket {}: {e}", layout.bucket))?;
    for marker in &layout.folder_markers {
        ensure_object(drive, &layout.bucket, marker, &[], "inode/directory").await?;
    }
    for file in &layout.files {
        ensure_object(drive, &layout.bucket, &file.key, &file.bytes, file.mime).await?;
    }
    // The trashed fixture is only seeded while its original key is absent;
    // once a user restores it, rerunning the seed must not put it back.
    let original_exists = drive
        .object_exists(&layout.bucket, &layout.trash_original)
        .await
        .map_err(|e| format!("probe trash original: {e}"))?;
    if !original_exists {
        ensure_object(
            drive,
            &layout.bucket,
            &layout.trash_key,
            &layout.trash_bytes,
            "text/plain",
        )
        .await?;
    }
    Ok(original_exists)
}

struct DriveFileRow<'a> {
    key: &'a str,
    name: &'a str,
    file_type: &'a str,
    mime: &'a str,
    size: i64,
    indexed: bool,
}

fn insert_drive_file(
    conn: &mut diesel::PgConnection,
    scope: &DriveFixtureScope,
    scope_id: &str,
    row: &DriveFileRow<'_>,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO drive_files (id, file_path, file_type, last_modified, file_size, indexed, \
            fail_count, user_id, scope, branch_id, path, name, mime_type, created_at, updated_at) \
         VALUES ($1, $2, $3, NOW(), $4, $5, 0, $6, 'bot', $7, $2, $8, $9, NOW(), NOW()) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_uuid(scope_id, &format!("drive_file:{}", row.key)))
    .bind::<Text, _>(row.key)
    .bind::<Text, _>(row.file_type)
    .bind::<BigInt, _>(row.size)
    .bind::<Bool, _>(row.indexed)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(row.name)
    .bind::<Text, _>(row.mime)
    .execute(conn)
    .map_err(|e| format!("insert drive_files row for {}: {e}", row.key))?;
    Ok(())
}

fn seed_rows(
    conn: &mut diesel::PgConnection,
    scope: &DriveFixtureScope,
    scope_id: &str,
    layout: &FixtureLayout,
) -> Result<(), String> {
    for file in &layout.files {
        insert_drive_file(
            conn,
            scope,
            scope_id,
            &DriveFileRow {
                key: &file.key,
                name: &file.name,
                file_type: file.file_type,
                mime: file.mime,
                size: file.bytes.len() as i64,
                indexed: file.indexed,
            },
        )?;
    }
    for marker in &layout.folder_markers {
        let rel = marker.strip_prefix(&layout.prefix).unwrap_or(marker);
        let rel_trimmed = rel.trim_end_matches('/');
        let name = rel_trimmed.rsplit('/').next().unwrap_or(rel);
        insert_drive_file(
            conn,
            scope,
            scope_id,
            &DriveFileRow {
                key: marker,
                name,
                file_type: "folder",
                mime: "inode/directory",
                size: 0,
                indexed: false,
            },
        )?;
    }

    let uid = scope.user_id.to_string();
    // Starred file.
    diesel::sql_query(
        "INSERT INTO drive_stars (id, user_id, bucket, path) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (user_id, bucket, path) DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_uuid(scope_id, "star"))
    .bind::<Text, _>(&uid)
    .bind::<Text, _>(&layout.bucket)
    .bind::<Text, _>(&layout.star_key)
    .execute(conn)
    .map_err(|e| format!("insert star fixture: {e}"))?;

    // Shared row visible in the recipient's Shared tab.
    diesel::sql_query(
        "INSERT INTO drive_shares (id, owner_id, recipient_id, bucket, path, permissions) \
         VALUES ($1, $2, $3, $4, $5, 'read') ON CONFLICT (owner_id, recipient_id, bucket, path) \
         DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_uuid(scope_id, "share"))
    .bind::<Text, _>(&uid)
    .bind::<Text, _>(scope.user_email.to_lowercase())
    .bind::<Text, _>(&layout.bucket)
    .bind::<Text, _>(&layout.share_key)
    .execute(conn)
    .map_err(|e| format!("insert share fixture: {e}"))?;

    // Revocable public link row (deterministic token so reruns never mint two).
    diesel::sql_query(
        "INSERT INTO drive_public_links (id, owner_id, bucket, path, key, scope, share_token, revoked) \
         VALUES ($1, $2, $3, $4, $5, 'bot', $6, FALSE) ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_uuid(scope_id, "public-link"))
    .bind::<Text, _>(&uid)
    .bind::<Text, _>(&layout.bucket)
    .bind::<Text, _>(&layout.link_key)
    .bind::<Text, _>(&layout.link_key)
    .bind::<Text, _>(fixture_token(scope_id, "public-link"))
    .execute(conn)
    .map_err(|e| format!("insert public link fixture: {e}"))?;

    // Trashed file row, skipped once the original was restored.
    diesel::sql_query(
        "INSERT INTO drive_trash (id, user_id, bucket, path, original_path, is_dir, size) \
         VALUES ($1, $2, $3, $4, $5, FALSE, $6) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_uuid(scope_id, "trash"))
    .bind::<Text, _>(&uid)
    .bind::<Text, _>(&layout.bucket)
    .bind::<Text, _>(&layout.trash_key)
    .bind::<Text, _>(&layout.trash_original)
    .bind::<BigInt, _>(layout.trash_bytes.len() as i64)
    .execute(conn)
    .map_err(|e| format!("insert trash fixture: {e}"))?;
    Ok(())
}

/// Seeds the deterministic Drive MVP fixture for one tenant/branch scope.
pub async fn seed_drive_fixture(
    pool: &DbPool,
    drive: &dyn DriveRepository,
    scope: &DriveFixtureScope,
) -> Result<(), String> {
    let layout = build_layout(scope)?;
    let scope_id = scope_key(scope);
    let original_exists = seed_objects(drive, &layout).await?;

    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    seed_rows(&mut conn, scope, &scope_id, &layout)?;
    if original_exists {
        diesel::sql_query("DELETE FROM drive_trash WHERE id = $1")
            .bind::<SqlUuid, _>(fixture_uuid(&scope_id, "trash"))
            .execute(&mut conn)
            .map_err(|e| format!("clear restored trash fixture row: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;
