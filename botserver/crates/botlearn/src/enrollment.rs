//! Course-level rows are distinct from per-lesson activity.
use crate::content_store;
use crate::course::CourseService;
use crate::models::Enrollment;
use crate::schema::{learn_courses as courses, learn_user_progress as progress};
use crate::{Course, UserProgress};
use axum::http::StatusCode;
use botlib::db_pool::DbPool;
use chrono::Utc;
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

pub fn create(conn: &mut PgConnection, course: &Course) -> QueryResult<Course> {
    diesel::insert_into(courses::table)
        .values(course)
        .get_result(conn)
}

pub fn publish(
    conn: &mut PgConnection,
    user: Uuid,
    org: Option<Uuid>,
    course: Uuid,
) -> QueryResult<Result<Course, String>> {
    conn.transaction(|conn| {
        let mut draft = courses::table
            .find(course)
            .filter(courses::created_by.eq(user))
            .filter(courses::organization_id.is_not_distinct_from(org))
            .for_update()
            .first::<Course>(conn)?;
        if let Err(error) = CourseService::publish_course(&mut draft) {
            return Ok(Err(error));
        }
        diesel::update(courses::table.find(course))
            .set((
                courses::is_published.eq(true),
                courses::updated_at.eq(draft.updated_at),
            ))
            .get_result(conn)
            .map(Ok)
    })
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
                    progress::quiz_attempts.eq(0),
                    progress::time_spent_minutes.eq(0),
                    progress::started_at.eq(Utc::now()),
                    progress::last_accessed_at.eq(Utc::now()),
                ))
                .on_conflict_do_nothing()
                .execute(conn)?;
            records(conn, user, &[course])?
                .pop()
                .ok_or(diesel::result::Error::NotFound)?
        };
        Ok(as_enrollment(&row))
    })
}

fn as_enrollment(row: &UserProgress) -> Enrollment {
    Enrollment {
        id: row.id,
        user_id: row.user_id,
        course_id: row.course_id,
        progress_percent: if row.status == "completed" {
            100.0
        } else {
            content_store::course_progress(row.user_id, row.course_id).percent
        },
        started_at: row.started_at,
        completed_at: row.completed_at,
        certificate_id: None,
    }
}

pub fn update(
    conn: &mut PgConnection,
    user: Uuid,
    org: Option<Uuid>,
    enrollment: Uuid,
    percent: f32,
) -> QueryResult<Enrollment> {
    let percent = percent.clamp(0.0, 100.0);
    let row = conn.transaction::<UserProgress, diesel::result::Error, _>(|conn| {
        let visible = courses::table
            .filter(courses::is_published.eq(true))
            .filter(
                courses::organization_id
                    .is_null()
                    .or(courses::organization_id.eq(org)),
            )
            .select(courses::id);
        let current = progress::table
            .find(enrollment)
            .filter(progress::user_id.eq(user))
            .filter(progress::lesson_id.is_null())
            .filter(progress::course_id.eq_any(visible))
            .for_update()
            .first::<UserProgress>(conn)?;
        if current.status == "completed" {
            return Ok(current);
        }
        let now = Utc::now();
        let completed = percent >= 100.0;
        let status = if completed { "completed" } else { "in_progress" };
        diesel::update(progress::table.find(enrollment))
            .set((
                progress::status.eq(status),
                progress::completed_at.eq(completed.then_some(now)),
                progress::last_accessed_at.eq(now),
            ))
            .get_result(conn)
    })?;
    Ok(as_enrollment(&row))
}
