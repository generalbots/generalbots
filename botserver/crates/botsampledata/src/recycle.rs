//! First-run Recycle Bin journey for the dedicated sample branch (#4771).
//! Publish both rows together, after all bytes exist. A completion marker
//! prevents the next startup from resurrecting restored or purged items.
use crate::sample::SampleScope;
use botcore::shared::utils::DbPool;
use botlib::traits::DriveRepository;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Text, Uuid as SqlUuid};
use uuid::Uuid;

#[derive(QueryableByName)]
struct State {
    #[diesel(sql_type = Bool)]
    ready: bool,
}

struct File {
    id: Uuid,
    path: String,
    original: String,
    bytes: &'static [u8],
    occupied: Option<&'static [u8]>,
}

fn fixture(scope: &SampleScope) -> [File; 2] {
    let file = |name: &str, bytes: &'static [u8], occupied: Option<&'static [u8]>| {
        let id = Uuid::new_v5(&scope.branch_id, format!("recycle:v1:{name}").as_bytes());
        File {
            id,
            path: format!(".trash/{}/{id}/{name}", scope.user_id),
            original: format!("users/{}/{name}", scope.user_id),
            bytes,
            occupied,
        }
    };
    [
        file("2026-01.txt", b"2026-01\n", None),
        file("2026-02.txt", b"2026-02 v1\n", Some(b"2026-02 v2\n")),
    ]
}

async fn put_missing(
    drive: &dyn DriveRepository,
    bucket: &str,
    key: &str,
    bytes: &[u8],
) -> Result<(), String> {
    if !drive
        .object_exists(bucket, key)
        .await
        .map_err(|e| e.to_string())?
    {
        drive
            .put_object(bucket, key, bytes.to_vec(), Some("text/plain"))
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) async fn seed(pool: &DbPool, drive: &dyn DriveRepository) -> Result<(), String> {
    let scope = SampleScope::build();
    let marker = format!("sample.recycle.v1.{}", scope.branch_id);
    let marker_id = Uuid::new_v5(&scope.user_id, marker.as_bytes());
    {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        let state = diesel::sql_query(
            "SELECT EXISTS (
                SELECT 1 FROM branches b
                JOIN user_organizations u ON u.org_id = b.org_id
                WHERE b.id = $1 AND b.org_id = $2 AND b.tenant_id = $3
                  AND b.is_active AND u.user_id = $4
             ) AND NOT EXISTS (
                SELECT 1 FROM user_preferences WHERE user_id = $4 AND preference_key = $5
             ) AS ready",
        )
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.tenant_id)
        .bind::<SqlUuid, _>(scope.user_id)
        .bind::<Text, _>(&marker)
        .get_result::<State>(&mut conn)
        .map_err(|e| e.to_string())?;
        if !state.ready {
            return Ok(());
        }
    }

    // Drive's personal bucket and users/<uuid>/ prefix use the verified UUID.
    let bucket = format!("user-{}", scope.user_id);
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|e| e.to_string())?;
    let files = fixture(&scope);
    for file in &files {
        put_missing(drive, &bucket, &file.path, file.bytes).await?;
        if let Some(current) = file.occupied {
            put_missing(drive, &bucket, &file.original, current).await?;
        }
    }
    let mut conn = pool.get().map_err(|e| e.to_string())?;
    conn.transaction::<_, diesel::result::Error, _>(|conn| {
        let claimed = diesel::sql_query(
            "INSERT INTO user_preferences (id, user_id, preference_key, preference_value)
             VALUES ($1, $2, $3, 'true'::jsonb) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(marker_id)
        .bind::<SqlUuid, _>(scope.user_id)
        .bind::<Text, _>(&marker)
        .execute(conn)?;
        if claimed == 0 {
            return Ok(());
        }
        for file in &files {
            diesel::sql_query(
                "INSERT INTO drive_trash (id, user_id, bucket, path, original_path, is_dir, size)
                 VALUES ($1, $2, $3, $4, $5, false, $6) ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(file.id)
            .bind::<Text, _>(&scope.user_str)
            .bind::<Text, _>(&bucket)
            .bind::<Text, _>(&file.path)
            .bind::<Text, _>(&file.original)
            .bind::<BigInt, _>(file.bytes.len() as i64)
            .execute(conn)?;
        }
        Ok(())
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeatable_owner_paths_and_one_occupied_destination() {
        let scope = SampleScope::build();
        let files = fixture(&scope);
        assert_ne!(files[0].id, files[1].id);
        assert_eq!(files.iter().filter(|f| f.occupied.is_some()).count(), 1);
        for (a, b) in files.iter().zip(fixture(&scope)) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.path, b.path);
            assert!(a.path.starts_with(&format!(".trash/{}/", scope.user_id)));
            assert!(a.original.starts_with(&format!("users/{}/", scope.user_id)));
            assert!(!a.bytes.is_empty());
            assert_ne!(a.occupied, Some(a.bytes));
        }
    }
}
