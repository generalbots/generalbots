//! Course-level rows are distinct from per-lesson activity.
use crate::models::Enrollment;
use crate::schema::{learn_courses as courses, learn_user_progress as progress};
use crate::{Course, UserProgress};
use axum::http::StatusCode;
use botlib::db_pool::DbPool;
use diesel::prelude::*;
use uuid::Uuid;

type ApiError = (StatusCode, String);

fn unavailable() -> ApiError {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Learning records unavailable".into(),
    )
}

pub async fn run<T: Send + 'static>(
    pool: DbPool,
    query: impl FnOnce(&mut PgConnection) -> QueryResult<T> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| unavailable())?;
        query(&mut conn).map_err(|err| match err {
            diesel::result::Error::NotFound => (StatusCode::NOT_FOUND, "Course not found".into()),
            _ => unavailable(),
        })
    })
    .await
    .map_err(|_| unavailable())?
}

pub fn catalog(conn: &mut PgConnection, org: Option<Uuid>) -> QueryResult<Vec<Course>> {
    courses::table
        .filter(courses::is_published.eq(true))
        .filter(
            courses::organization_id
                .is_null()
                .or(courses::organization_id.eq(org)),
        )
        .order(courses::title.asc())
        .load(conn)
}

pub fn records(
    conn: &mut PgConnection,
    user: Uuid,
    ids: &[Uuid],
) -> QueryResult<Vec<UserProgress>> {
    progress::table
        .filter(progress::user_id.eq(user))
        .filter(progress::lesson_id.is_null())
        .filter(progress::course_id.eq_any(ids))
        .order((progress::course_id, progress::last_accessed_at.desc()))
        .distinct_on(progress::course_id)
        .load(conn)
}

pub fn enroll(
    conn: &mut PgConnection,
    user: Uuid,
    org: Option<Uuid>,
    course: Uuid,
) -> QueryResult<Enrollment> {
    conn.transaction(|conn| {
        courses::table
            .find(course)
            .filter(courses::is_published.eq(true))
            .filter(
                courses::organization_id
                    .is_null()
                    .or(courses::organization_id.eq(org)),
            )
            .select(courses::id)
            .for_share()
            .first::<Uuid>(conn)?;
        // Preserve existing progress. A deterministic primary key also handles
        // two simultaneous first clicks without needing a schema migration.
        let row = if let Some(existing) = records(conn, user, &[course])?.pop() {
            existing
        } else {
            diesel::insert_into(progress::table)
                .values((
                    progress::id.eq(Uuid::new_v5(&course, user.as_bytes())),
                    progress::user_id.eq(user),
                    progress::course_id.eq(course),
                    progress::status.eq("in_progress"),
                ))
                .on_conflict_do_nothing()
                .execute(conn)?;
            records(conn, user, &[course])?
                .pop()
                .ok_or(diesel::result::Error::NotFound)?
        };
        Ok(Enrollment {
            id: row.id,
            user_id: user,
            course_id: course,
            progress_percent: if row.status == "completed" {
                100.0
            } else {
                0.0
            },
            started_at: row.started_at,
            completed_at: row.completed_at,
            certificate_id: None,
        })
    })
}
