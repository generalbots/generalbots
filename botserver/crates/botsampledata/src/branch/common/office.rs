use super::*;
use botlib::traits::DriveRepository;
use crate::photos::{object_key, user_bucket};
use crate::sample::SAMPLE_USER_ID;

pub(super) struct DriveFileSpec<'a> {
    pub(super) module: &'a str,
    pub(super) key: &'a str,
    pub(super) path: &'a str,
    pub(super) ftype: &'a str,
    pub(super) name: &'a str,
    pub(super) mime: &'a str,
    pub(super) suffix: &'a str,
}

pub(super) struct DriveShareSpec<'a> {
    pub(super) module: &'a str,
    pub(super) key: &'a str,
    pub(super) path: &'a str,
    pub(super) recipient: &'a str,
    pub(super) permissions: &'a str,
}

struct DriveStarSpec<'a> {
    module: &'a str,
    key: &'a str,
    path: &'a str,
}

pub(super) fn seed(conn: &mut PgConnection, scope: &PackScope, run: Uuid) -> Result<usize, String> {
    let branch = scope.branch_id;
    let suffix = branch_suffix(branch);
    // drive_files.mime_type is VARCHAR(50). Keep its short aliases here.
    // The Drive objects below carry the full OOXML content types.
    let files = [
        (
            "docs-brief",
            "/docs/Sample Project Brief.md",
            "md",
            "Sample Project Brief.md",
            "text/markdown",
        ),
        (
            "sheet-tracker",
            "/sheets/Sample Tracker.xlsx",
            "xlsx",
            "Sample Tracker.xlsx",
            "application/xlsx",
        ),
        (
            "slides-recap",
            "/slides/Sample Recap.pptx",
            "pptx",
            "Sample Recap.pptx",
            "application/pptx",
        ),
        (
            "paper-note",
            "/papers/Sample Meeting Note.md",
            "md",
            "Sample Meeting Note.md",
            "text/markdown",
        ),
    ];
    let mut rows = 0usize;
    for (key, path, ftype, name, mime) in files {
        rows += insert_drive_file(
            conn,
            scope,
            run,
            &DriveFileSpec {
                module: "office",
                key,
                path,
                ftype,
                name,
                mime,
                suffix: &suffix,
            },
        )?;
    }
    rows += insert_drive_share(
        conn,
        scope,
        run,
        &DriveShareSpec {
            module: "office",
            key: "drive-share",
            path: "/docs/Sample Project Brief.md",
            recipient: "sample-colleague@example.com",
            permissions: "read",
        },
    )?;
    rows += insert_drive_star(
        conn,
        scope,
        run,
        &DriveStarSpec {
            module: "office",
            key: "drive-star",
            path: "/docs/Sample Project Brief.md",
        },
    )?;
    rows += collab::seed_office_fixtures(conn, scope, run)?;
    Ok(rows)
}

fn office_objects() -> [(&'static str, &'static [u8], &'static str); 9] {
    [
        (
            "/docs/Sample Project Brief.md",
            b"# Sample Project Brief\n\nA short planning brief for the sample workspace.\n",
            "text/markdown",
        ),
        (
            "/sheets/Sample Tracker.xlsx",
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../botsampledocs/cases/XLSX-CLOSE-01.xlsx"
            )),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "/slides/Sample Recap.pptx",
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../botsampledocs/cases/PPTX-BOARD-01.pptx"
            )),
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        (
            "/papers/Sample Meeting Note.md",
            b"# Sample Meeting Note\n\nNotes from the sample workspace meeting.\n",
            "text/markdown",
        ),
        (
            "/docs/GB-COLLAB-DOCS-001.md",
            b"# GB-COLLAB-DOCS-001\n\nSample collaboration document.\n",
            "text/markdown",
        ),
        (
            "/sheets/GB-COLLAB-SHEET-001.xlsx",
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../botsampledocs/cases/XLSX-CLOSE-01.xlsx"
            )),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "/slides/GB-COLLAB-SLIDES-001.pptx",
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../botsampledocs/cases/PPTX-BOARD-01.pptx"
            )),
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        (
            "/drive/GB-COLLAB-DRIVE-001.txt",
            b"GB-COLLAB-DRIVE-001\nSample shared Drive file.\n",
            "text/plain",
        ),
        (
            "/drive/GB-COLLAB-DRIVE-EDIT-001.txt",
            b"GB-COLLAB-DRIVE-EDIT-001\nSample editable Drive file.\n",
            "text/plain",
        ),
    ]
}

fn fixture_size(path: &str) -> Option<i64> {
    office_objects().into_iter().find_map(|(name, bytes, _)| {
        (name == path).then_some(bytes.len() as i64)
    })
}

/// Seed the object-store side of the Office branch fixtures into the dedicated
/// sample user's personal Drive. Database rows are created by `seed`.
pub(in crate::branch) async fn seed_objects(
    scope: &PackScope,
    drive: &dyn DriveRepository,
) -> Result<(), String> {
    if scope.branch_id != super::super::SAMPLE_BRANCH_ID || scope.user_id != SAMPLE_USER_ID {
        return Err("Office fixture bytes require the dedicated sample branch user".to_string());
    }
    let bucket = user_bucket(scope.user_id);
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|error| format!("create Office fixture bucket {bucket}: {error}"))?;
    for (path, bytes, mime) in office_objects() {
        let key = object_key(scope.user_id, path);
        match drive.object_exists(&bucket, &key).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => return Err(format!("probe Office fixture {bucket}/{key}: {error}")),
        }
        drive
            .put_object(&bucket, &key, bytes.to_vec(), Some(mime))
            .await
            .map_err(|error| format!("write Office fixture {bucket}/{key}: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "office_object_tests.rs"]
mod fixture_object_tests;

pub(super) fn insert_drive_file(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    spec: &DriveFileSpec<'_>,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, spec.module, spec.key);
    let file_path = object_key(scope.user_id, spec.path);
    sql_query(
        "INSERT INTO drive_files \
         (id, file_path, file_type, etag, last_modified, file_size, indexed, fail_count, \
          created_at, updated_at, user_id, scope, branch_id, path, name, mime_type) \
         VALUES ($1, $2, $3, $4, NOW(), $10, true, 0, NOW(), NOW(), $5, 'user', $6, $7, $8, $9) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(&file_path)
    .bind::<Text, _>(spec.ftype)
    .bind::<Text, _>(format!("{MARKER}-{}-{}", spec.suffix, spec.key))
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(spec.path)
    .bind::<Text, _>(spec.name)
    .bind::<Text, _>(spec.mime)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::BigInt>, _>(fixture_size(spec.path))
    .execute(conn)
    .map_err(|error| format!("drive file {}: {error}", spec.key))?;
    record(conn, run, scope.branch_id, spec.module, "drive_files", id)?;
    Ok(1)
}

pub(super) fn insert_drive_share(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    spec: &DriveShareSpec<'_>,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, spec.module, spec.key);
    let bucket = user_bucket(scope.user_id);
    let path = object_key(scope.user_id, spec.path);
    sql_query(
        "INSERT INTO drive_shares \
         (id, owner_id, recipient_id, bucket, path, permissions, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(&scope.user_str)
    .bind::<Text, _>(spec.recipient)
    .bind::<Text, _>(&bucket)
    .bind::<Text, _>(&path)
    .bind::<Text, _>(spec.permissions)
    .execute(conn)
    .map_err(|error| format!("drive share {}: {error}", spec.key))?;
    record(conn, run, scope.branch_id, spec.module, "drive_shares", id)?;
    Ok(1)
}

fn insert_drive_star(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    spec: &DriveStarSpec<'_>,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, spec.module, spec.key);
    let bucket = user_bucket(scope.user_id);
    let path = object_key(scope.user_id, spec.path);
    sql_query(
        "INSERT INTO drive_starred (id, user_id, bucket, path, created_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(&bucket)
    .bind::<Text, _>(&path)
    .execute(conn)
    .map_err(|error| format!("drive star {}: {error}", spec.key))?;
    record(conn, run, scope.branch_id, spec.module, "drive_starred", id)?;
    Ok(1)
}

pub(crate) fn seed_documents_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    let suffix = branch_suffix(scope.branch_id);
    insert_drive_file(
        conn,
        scope,
        run,
        &DriveFileSpec {
            module,
            key,
            path: "/docs/Overlay Case Brief.md",
            ftype: "md",
            name: "Overlay Case Brief.md",
            mime: "text/markdown",
            suffix: &suffix,
        },
    )
}

pub(crate) fn seed_spreadsheets_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    insert_drive_share(
        conn,
        scope,
        run,
        &DriveShareSpec {
            module,
            key,
            path: "/sheets/Overlay Tracker.xlsx",
            recipient: "sample-reviewer@example.com",
            permissions: "edit",
        },
    )
}

pub(crate) fn seed_presentations_delta(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
    key: &str,
) -> Result<usize, String> {
    insert_drive_star(
        conn,
        scope,
        run,
        &DriveStarSpec {
            module,
            key,
            path: "/slides/Overlay Deck.pptx",
        },
    )
}
