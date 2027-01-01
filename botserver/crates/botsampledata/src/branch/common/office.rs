use super::*;
use botlib::traits::DriveRepository;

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
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "slides-recap",
            "/slides/Sample Recap.pptx",
            "pptx",
            "Sample Recap.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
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

/// Seed the object-store side of the Office branch fixtures. Database rows
/// are created by `seed`; these objects use their exact `file_path` keys.
pub(in crate::branch) async fn seed_objects(
    scope: &PackScope,
    drive: &dyn DriveRepository,
) -> Result<(), String> {
    if scope.branch_id != super::super::SAMPLE_BRANCH_ID {
        return Err("Office fixture bytes require the dedicated sample branch".to_string());
    }
    let suffix = branch_suffix(scope.branch_id);
    let bucket = format!("sample-{suffix}.gborg");
    let objects: [(&str, &[u8], &str); 9] = [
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
    ];
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|error| format!("create Office fixture bucket {bucket}: {error}"))?;
    for (path, bytes, mime) in objects {
        let key = format!("/{suffix}{path}");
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
mod fixture_object_tests {
    use super::*;
    use botlib::traits::{
        BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
        BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveRepository,
    };
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    #[derive(Debug, Default)]
    struct FixtureDrive {
        objects: Mutex<BTreeMap<(String, String), Vec<u8>>>,
        fail_once: Mutex<Option<(String, String)>>,
    }

    impl DriveRepository for FixtureDrive {
        fn create_bucket_if_not_exists(&self, _: &str) -> BoxFutureUnit {
            Box::pin(async { Ok(()) })
        }

        fn object_exists(&self, bucket: &str, key: &str) -> BoxFutureBool {
            let exists = self
                .objects
                .lock()
                .map(|objects| objects.contains_key(&(bucket.to_owned(), key.to_owned())))
                .map_err(|error| error.to_string());
            Box::pin(async move { exists })
        }

        fn put_object(
            &self,
            bucket: &str,
            key: &str,
            data: Vec<u8>,
            _: Option<&str>,
        ) -> BoxFutureUnit {
            let target = (bucket.to_owned(), key.to_owned());
            let fail = self
                .fail_once
                .lock()
                .map(|mut fail| {
                    if fail.as_ref() == Some(&target) {
                        *fail = None;
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
            if fail {
                return Box::pin(async { Err("fixture write failed".to_string()) });
            }
            let saved = self
                .objects
                .lock()
                .map(|mut objects| {
                    objects.insert(target, data);
                })
                .map_err(|error| error.to_string());
            Box::pin(async move { saved })
        }

        fn get_object(&self, _: &str, _: &str) -> BoxFutureVecU8 {
            unreachable!()
        }
        fn delete_object(&self, _: &str, _: &str) -> BoxFutureUnit {
            unreachable!()
        }
        fn copy_object(&self, _: &str, _: &str, _: &str) -> BoxFutureUnit {
            unreachable!()
        }
        fn list_objects(&self, _: &str, _: Option<&str>) -> BoxFutureVecString {
            unreachable!()
        }
        fn list_objects_with_metadata(&self, _: &str, _: Option<&str>) -> BoxFutureVecDriveObject {
            unreachable!()
        }
        fn list_common_prefixes(&self, _: &str, _: &str) -> BoxFutureVecString {
            unreachable!()
        }
        fn list_all_buckets(&self) -> BoxFutureVecString {
            unreachable!()
        }
        fn get_object_metadata(&self, _: &str, _: &str) -> BoxFutureOptionDriveMeta {
            unreachable!()
        }
        fn delete_objects(&self, _: &str, _: Vec<String>) -> BoxFutureUnit {
            unreachable!()
        }
        fn head_bucket(&self, _: &str) -> BoxFutureBool {
            unreachable!()
        }
        fn list_objects_v2(&self, _: &str, _: &str, _: Option<&str>) -> BoxFutureDriveList {
            unreachable!()
        }
        fn upload_file(&self, _: &str, _: &str, _: &str, _: Option<&str>) -> BoxFutureUnit {
            unreachable!()
        }
        fn download_file(&self, _: &str, _: &str, _: &str) -> BoxFutureUnit {
            unreachable!()
        }
    }

    fn scope(branch_id: Uuid) -> PackScope {
        PackScope {
            branch_id,
            org_id: Uuid::from_u128(2),
            bot_id: Uuid::from_u128(3),
            user_id: Uuid::from_u128(4),
            org_str: "test-org".into(),
            bot_str: "test-bot".into(),
            user_str: "test-user".into(),
        }
    }

    #[tokio::test]
    async fn partial_object_failure_is_completed_by_retry() {
        let scope = scope(crate::sample::SAMPLE_BRANCH_ID);
        let drive = FixtureDrive::default();
        let suffix = branch_suffix(scope.branch_id);
        *drive.fail_once.lock().expect("lock failure") = Some((
            format!("sample-{suffix}.gborg"),
            format!("/{suffix}/sheets/Sample Tracker.xlsx"),
        ));

        assert!(seed_objects(&scope, &drive).await.is_err());
        seed_objects(&scope, &drive)
            .await
            .expect("retry fills missing objects");
        let objects = drive.objects.lock().expect("lock objects");
        assert_eq!(objects.len(), 9);
        assert!(objects.contains_key(&(
            format!("sample-{suffix}.gborg"),
            format!("/{suffix}/sheets/Sample Tracker.xlsx"),
        )));
    }

    #[tokio::test]
    async fn existing_objects_are_not_overwritten() {
        let scope = scope(crate::sample::SAMPLE_BRANCH_ID);
        let drive = FixtureDrive::default();
        let suffix = branch_suffix(scope.branch_id);
        let key = format!("/{suffix}/docs/Sample Project Brief.md");
        drive.objects.lock().expect("lock objects").insert(
            (format!("sample-{suffix}.gborg"), key.clone()),
            b"edited by a user".to_vec(),
        );

        seed_objects(&scope, &drive)
            .await
            .expect("seed Office objects");
        assert_eq!(
            drive.objects.lock().expect("lock objects")[&(format!("sample-{suffix}.gborg"), key,)],
            b"edited by a user",
        );
    }

    #[tokio::test]
    async fn only_the_dedicated_sample_branch_can_receive_office_objects() {
        let sample = scope(crate::sample::SAMPLE_BRANCH_ID);
        let other = scope(Uuid::from_u128(14));
        let drive = FixtureDrive::default();
        assert!(seed_objects(&other, &drive).await.is_err());
        assert!(drive.objects.lock().expect("lock objects").is_empty());
        seed_objects(&sample, &drive)
            .await
            .expect("seed sample branch");
        let sample_suffix = branch_suffix(sample.branch_id);
        let objects = drive.objects.lock().expect("lock objects");
        assert_eq!(objects.len(), 9);
        assert!(objects.keys().any(|(bucket, key)| {
            bucket == &format!("sample-{sample_suffix}.gborg")
                && key.starts_with(&format!("/{sample_suffix}/"))
        }));
    }

    #[tokio::test]
    async fn office_manifest_covers_every_file_row_with_real_office_bytes() {
        let sample = scope(crate::sample::SAMPLE_BRANCH_ID);
        let drive = FixtureDrive::default();
        seed_objects(&sample, &drive)
            .await
            .expect("seed sample branch");
        let suffix = branch_suffix(sample.branch_id);
        let objects = drive.objects.lock().expect("lock objects");
        for path in [
            "docs/GB-COLLAB-DOCS-001.md",
            "sheets/GB-COLLAB-SHEET-001.xlsx",
            "slides/GB-COLLAB-SLIDES-001.pptx",
            "drive/GB-COLLAB-DRIVE-001.txt",
            "drive/GB-COLLAB-DRIVE-EDIT-001.txt",
            "docs/Sample Project Brief.md",
            "sheets/Sample Tracker.xlsx",
            "slides/Sample Recap.pptx",
            "papers/Sample Meeting Note.md",
        ] {
            let key = (
                format!("sample-{suffix}.gborg"),
                format!("/{suffix}/{path}"),
            );
            let bytes = objects.get(&key).expect("missing sample file");
            if path.ends_with(".xlsx") || path.ends_with(".pptx") {
                assert!(bytes.starts_with(b"PK"), "{path}");
            } else {
                assert!(!std::str::from_utf8(bytes)
                    .expect("fixture text")
                    .trim()
                    .is_empty());
            }
        }
    }
}

pub(super) fn insert_drive_file(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    spec: &DriveFileSpec<'_>,
) -> Result<usize, String> {
    let id = row_id(scope.branch_id, spec.module, spec.key);
    let file_path = format!("/{}{}", spec.suffix, spec.path);
    sql_query(
        "INSERT INTO drive_files \
         (id, file_path, file_type, etag, last_modified, file_size, indexed, fail_count, \
          created_at, updated_at, user_id, scope, branch_id, path, name, mime_type) \
         VALUES ($1, $2, $3, $4, NOW(), 2048, true, 0, NOW(), NOW(), $5, 'user', $6, $7, $8, $9) \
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
    let bucket = format!("sample-{}.gborg", branch_suffix(scope.branch_id));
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
    .bind::<Text, _>(spec.path)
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
    let bucket = format!("sample-{}.gborg", branch_suffix(scope.branch_id));
    sql_query(
        "INSERT INTO drive_starred (id, user_id, bucket, path, created_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(&bucket)
    .bind::<Text, _>(spec.path)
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
