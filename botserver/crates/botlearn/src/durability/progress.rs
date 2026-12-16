use std::collections::HashSet;

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

use super::{build_progress, catalog, progress_percent, LearnError};
use crate::content_store::CourseProgress;
use crate::models::Enrollment;
use crate::schema::{learn_certificates, learn_user_progress};
use crate::types::{LessonOutline, UserProgress};

fn partial_certificate_id(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<Option<Uuid>, LearnError> {
    let certificate: Option<Uuid> = learn_certificates::table
        .filter(learn_certificates::user_id.eq(user_id))
        .filter(learn_certificates::course_id.eq(course_id))
        .order(learn_certificates::issued_at.desc())
        .select(learn_certificates::id)
        .first(conn)
        .optional()?;
    Ok(certificate)
}

fn completed_lesson_ids(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<HashSet<Uuid>, LearnError> {
    let rows: Vec<UserProgress> = learn_user_progress::table
        .filter(learn_user_progress::user_id.eq(user_id))
        .filter(learn_user_progress::course_id.eq(course_id))
        .filter(learn_user_progress::lesson_id.is_not_null())
        .filter(learn_user_progress::status.eq("completed"))
        .load(conn)?;
    Ok(rows.into_iter().filter_map(|row| row.lesson_id).collect())
}

fn enrollment_from_row(
    conn: &mut diesel::PgConnection,
    row: &UserProgress,
    lessons: &[LessonOutline],
) -> Result<Enrollment, LearnError> {
    let completed = completed_lesson_ids(conn, row.user_id, row.course_id)?;
    let completed_count = lessons
        .iter()
        .filter(|lesson| completed.contains(&lesson.id))
        .count();
    Ok(Enrollment {
        id: row.id,
        user_id: row.user_id,
        course_id: row.course_id,
        progress_percent: progress_percent(completed_count, lessons.len()),
        started_at: row.started_at,
        completed_at: row.completed_at,
        certificate_id: partial_certificate_id(conn, row.user_id, row.course_id)?,
    })
}

pub fn enrollment_for(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    lessons: &[LessonOutline],
) -> Result<Option<Enrollment>, LearnError> {
    let row: Option<UserProgress> = learn_user_progress::table
        .filter(learn_user_progress::user_id.eq(user_id))
        .filter(learn_user_progress::course_id.eq(course_id))
        .filter(learn_user_progress::lesson_id.is_null())
        .first(conn)
        .optional()?;
    match row {
        Some(row) => Ok(Some(enrollment_from_row(conn, &row, lessons)?)),
        None => Ok(None),
    }
}

pub fn compute_progress(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    lessons: &[LessonOutline],
) -> Result<CourseProgress, LearnError> {
    let rows: Vec<UserProgress> = learn_user_progress::table
        .filter(learn_user_progress::user_id.eq(user_id))
        .filter(learn_user_progress::course_id.eq(course_id))
        .filter(learn_user_progress::lesson_id.is_not_null())
        .load(conn)?;
    let completed: HashSet<Uuid> = rows
        .iter()
        .filter(|row| row.status == "completed")
        .filter_map(|row| row.lesson_id)
        .collect();
    let completed_count = lessons
        .iter()
        .filter(|lesson| completed.contains(&lesson.id))
        .count();
    let current = if !lessons.is_empty() && completed_count == lessons.len() {
        None
    } else {
        let mut in_progress: Option<(DateTime<Utc>, Uuid)> = None;
        let mut latest: Option<(DateTime<Utc>, Uuid)> = None;
        for row in &rows {
            let Some(lesson_id) = row.lesson_id else {
                continue;
            };
            if !lessons.iter().any(|lesson| lesson.id == lesson_id) {
                continue;
            }
            if latest.map_or(true, |(at, _)| row.last_accessed_at > at) {
                latest = Some((row.last_accessed_at, lesson_id));
            }
            if row.status == "in_progress"
                && in_progress.map_or(true, |(at, _)| row.last_accessed_at > at)
            {
                in_progress = Some((row.last_accessed_at, lesson_id));
            }
        }
        in_progress
            .map(|(_, id)| id)
            .or_else(|| latest.map(|(_, id)| id))
            .or_else(|| {
                lessons
                    .iter()
                    .find(|lesson| !completed.contains(&lesson.id))
                    .map(|lesson| lesson.id)
            })
    };
    Ok(build_progress(lessons, &completed, current))
}

pub fn enrollments_for(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
) -> Result<Vec<Enrollment>, LearnError> {
    let rows: Vec<UserProgress> = learn_user_progress::table
        .filter(learn_user_progress::user_id.eq(user_id))
        .filter(learn_user_progress::lesson_id.is_null())
        .load(conn)?;
    let mut enrollments = Vec::with_capacity(rows.len());
    for row in rows {
        let lessons = catalog::lessons_for_course(conn, row.course_id)?;
        enrollments.push(enrollment_from_row(conn, &row, &lessons)?);
    }
    Ok(enrollments)
}

pub fn enroll(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<Enrollment, LearnError> {
    conn.transaction::<Enrollment, LearnError, _>(|tx| {
        let course = catalog::load_accessible_course(tx, course_id, user_id, workspace)?;
        if course.is_none() {
            return Err(LearnError::NotFound(format!(
                "Course {course_id} not found"
            )));
        }
        let lessons = catalog::lessons_for_course(tx, course_id)?;
        let existing: Option<UserProgress> = learn_user_progress::table
            .filter(learn_user_progress::user_id.eq(user_id))
            .filter(learn_user_progress::course_id.eq(course_id))
            .filter(learn_user_progress::lesson_id.is_null())
            .first(tx)
            .optional()?;
        if existing.is_none() {
            let now = Utc::now();
            let row = UserProgress {
                id: Uuid::new_v4(),
                user_id,
                course_id,
                lesson_id: None,
                status: "in_progress".to_string(),
                quiz_score: None,
                quiz_attempts: 0,
                time_spent_minutes: 0,
                started_at: now,
                completed_at: None,
                last_accessed_at: now,
            };
            diesel::insert_into(learn_user_progress::table)
                .values(&row)
                .on_conflict_do_nothing()
                .execute(tx)?;
        }
        let row: UserProgress = learn_user_progress::table
            .filter(learn_user_progress::user_id.eq(user_id))
            .filter(learn_user_progress::course_id.eq(course_id))
            .filter(learn_user_progress::lesson_id.is_null())
            .first(tx)?;
        enrollment_from_row(tx, &row, &lessons)
    })
}

pub fn unenroll(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<(), LearnError> {
    conn.transaction::<(), LearnError, _>(|tx| {
        diesel::delete(
            learn_user_progress::table
                .filter(learn_user_progress::user_id.eq(user_id))
                .filter(learn_user_progress::course_id.eq(course_id))
                .filter(learn_user_progress::lesson_id.is_not_null()),
        )
        .execute(tx)?;
        diesel::delete(
            learn_user_progress::table
                .filter(learn_user_progress::user_id.eq(user_id))
                .filter(learn_user_progress::course_id.eq(course_id))
                .filter(learn_user_progress::lesson_id.is_null()),
        )
        .execute(tx)?;
        Ok(())
    })
}

fn upsert_target_lesson(
    tx: &mut diesel::PgConnection,
    user_id: Uuid,
    course_id: Uuid,
    lesson_id: Uuid,
    completed: bool,
    now: DateTime<Utc>,
) -> Result<(), LearnError> {
    let existing: Option<UserProgress> = learn_user_progress::table
        .filter(learn_user_progress::user_id.eq(user_id))
        .filter(learn_user_progress::lesson_id.eq(Some(lesson_id)))
        .first(tx)
        .optional()?;
    match existing {
        Some(row) => {
            if completed {
                let completed_at = row.completed_at.or(Some(now));
                diesel::update(learn_user_progress::table.filter(learn_user_progress::id.eq(row.id)))
                    .set((
                        learn_user_progress::status.eq("completed"),
                        learn_user_progress::completed_at.eq(completed_at),
                        learn_user_progress::last_accessed_at.eq(now),
                    ))
                    .execute(tx)?;
            } else if row.status == "completed" {
                diesel::update(learn_user_progress::table.filter(learn_user_progress::id.eq(row.id)))
                    .set(learn_user_progress::last_accessed_at.eq(now))
                    .execute(tx)?;
            } else {
                diesel::update(learn_user_progress::table.filter(learn_user_progress::id.eq(row.id)))
                    .set((
                        learn_user_progress::status.eq("in_progress"),
                        learn_user_progress::completed_at.eq(None::<DateTime<Utc>>),
                        learn_user_progress::last_accessed_at.eq(now),
                    ))
                    .execute(tx)?;
            }
        }
        None => {
            let row = UserProgress {
                id: Uuid::new_v4(),
                user_id,
                course_id,
                lesson_id: Some(lesson_id),
                status: if completed { "completed" } else { "in_progress" }.to_string(),
                quiz_score: None,
                quiz_attempts: 0,
                time_spent_minutes: 0,
                started_at: now,
                completed_at: if completed { Some(now) } else { None },
                last_accessed_at: now,
            };
            diesel::insert_into(learn_user_progress::table)
                .values(&row)
                .execute(tx)?;
        }
    }
    Ok(())
}

pub fn record_lesson(
    conn: &mut diesel::PgConnection,
    enrollment_id: Uuid,
    lesson_id: Uuid,
    completed: bool,
    user_id: Uuid,
) -> Result<(Enrollment, CourseProgress), LearnError> {
    conn.transaction::<(Enrollment, CourseProgress), LearnError, _>(|tx| {
        let enrollment_row: UserProgress = learn_user_progress::table
            .filter(learn_user_progress::id.eq(enrollment_id))
            .filter(learn_user_progress::lesson_id.is_null())
            .for_update()
            .first(tx)
            .optional()?
            .ok_or_else(|| {
                LearnError::NotFound(format!("Enrollment {enrollment_id} not found"))
            })?;
        if enrollment_row.user_id != user_id {
            return Err(LearnError::NotFound(format!(
                "Enrollment {enrollment_id} not found"
            )));
        }
        let lessons = catalog::lessons_for_course(tx, enrollment_row.course_id)?;
        let Some(lesson) = lessons.iter().find(|lesson| lesson.id == lesson_id) else {
            return Err(LearnError::BadRequest(
                "That lesson does not belong to this course".to_string(),
            ));
        };
        let now = Utc::now();
        upsert_target_lesson(
            tx,
            user_id,
            enrollment_row.course_id,
            lesson_id,
            completed,
            now,
        )?;

        let progress_rows: Vec<UserProgress> = learn_user_progress::table
            .filter(learn_user_progress::user_id.eq(user_id))
            .filter(learn_user_progress::course_id.eq(enrollment_row.course_id))
            .filter(learn_user_progress::lesson_id.is_not_null())
            .load(tx)?;
        let completed_set: HashSet<Uuid> = progress_rows
            .iter()
            .filter(|row| row.status == "completed")
            .filter_map(|row| row.lesson_id)
            .collect();
        let target_current = if completed {
            lessons
                .iter()
                .find(|item| {
                    item.lesson_order > lesson.lesson_order
                        && !completed_set.contains(&item.id)
                })
                .map(|item| item.id)
                .or_else(|| {
                    lessons
                        .iter()
                        .find(|item| !completed_set.contains(&item.id))
                        .map(|item| item.id)
                })
        } else {
            Some(lesson_id)
        };
        if let Some(target) = target_current {
            if target != lesson_id || !completed {
                upsert_target_lesson(
                    tx,
                    user_id,
                    enrollment_row.course_id,
                    target,
                    false,
                    now,
                )?;
            }
            diesel::update(
                learn_user_progress::table
                    .filter(learn_user_progress::user_id.eq(user_id))
                    .filter(learn_user_progress::course_id.eq(enrollment_row.course_id))
                    .filter(learn_user_progress::lesson_id.is_not_null())
                    .filter(learn_user_progress::lesson_id.ne(Some(target)))
                    .filter(learn_user_progress::status.eq("in_progress")),
            )
            .set(learn_user_progress::status.eq("not_started"))
            .execute(tx)?;
        } else {
            diesel::update(
                learn_user_progress::table
                    .filter(learn_user_progress::user_id.eq(user_id))
                    .filter(learn_user_progress::course_id.eq(enrollment_row.course_id))
                    .filter(learn_user_progress::lesson_id.is_not_null())
                    .filter(learn_user_progress::status.eq("in_progress")),
            )
            .set(learn_user_progress::status.eq("not_started"))
            .execute(tx)?;
        }

        let completed_count = lessons
            .iter()
            .filter(|item| completed_set.contains(&item.id))
            .count();
        let percent = progress_percent(completed_count, lessons.len());
        let course_completed_at = if percent >= 100.0 {
            enrollment_row.completed_at.or(Some(now))
        } else {
            enrollment_row.completed_at
        };
        diesel::update(
            learn_user_progress::table.filter(learn_user_progress::id.eq(enrollment_id)),
        )
        .set((
            learn_user_progress::status
                .eq(if percent >= 100.0 { "completed" } else { "in_progress" }),
            learn_user_progress::completed_at.eq(course_completed_at),
            learn_user_progress::last_accessed_at.eq(now),
        ))
        .execute(tx)?;

        let updated_row: UserProgress = learn_user_progress::table
            .filter(learn_user_progress::id.eq(enrollment_id))
            .first(tx)?;
        let enrollment = enrollment_from_row(tx, &updated_row, &lessons)?;
        let progress = compute_progress(tx, user_id, enrollment_row.course_id, &lessons)?;
        Ok((enrollment, progress))
    })
}

pub fn progress_counts(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<(usize, usize, usize), LearnError> {
    let courses = catalog::list_courses(conn, user_id, workspace)?;
    let total = courses.len();
    let mut completed = 0usize;
    let mut in_progress = 0usize;
    for course in &courses {
        let lessons = catalog::lessons_for_course(conn, course.id)?;
        if let Some(enrollment) = enrollment_for(conn, user_id, course.id, &lessons)? {
            if enrollment.progress_percent >= 100.0 {
                completed += 1;
            } else {
                in_progress += 1;
            }
        }
    }
    Ok((completed, in_progress, total))
}

pub fn hours_learned(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<f32, LearnError> {
    #[derive(diesel::QueryableByName)]
    struct MinutesRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        minutes: i64,
    }
    let row: MinutesRow = diesel::sql_query(
        "SELECT COALESCE(SUM(l.duration_minutes), 0)::bigint AS minutes \
         FROM learn_user_progress p \
         JOIN learn_lessons l ON l.id = p.lesson_id AND l.course_id = p.course_id \
         JOIN learn_courses c ON c.id = p.course_id \
         WHERE p.user_id = $1 \
           AND p.status = 'completed' \
           AND (c.is_published = true OR c.created_by = $1) \
           AND (c.organization_id IS NULL OR c.organization_id = $2)",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(workspace)
    .get_result(conn)?;
    Ok(row.minutes.max(0) as f32 / 60.0)
}
