use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

use super::LearnError;
use crate::course::CourseService;
use crate::schema::{learn_courses, learn_lessons, learn_user_progress};
use crate::types::{Course, CreateCourseRequest, Lesson, LessonOutline};

pub fn list_courses(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<Vec<Course>, LearnError> {
    let rows = match workspace {
        Some(ws) => {
            let in_scope = learn_courses::organization_id
                .is_null()
                .or(learn_courses::organization_id.eq(Some(ws)));
            learn_courses::table
                .filter(in_scope)
                .filter(
                    learn_courses::is_published
                        .eq(true)
                        .or(learn_courses::created_by.eq(Some(user_id))),
                )
                .order(learn_courses::created_at.desc())
                .load::<Course>(conn)?
        }
        None => learn_courses::table
            .filter(learn_courses::organization_id.is_null())
            .filter(
                learn_courses::is_published
                    .eq(true)
                    .or(learn_courses::created_by.eq(Some(user_id))),
            )
            .order(learn_courses::created_at.desc())
            .load::<Course>(conn)?,
    };
    Ok(rows)
}

pub fn load_accessible_course(
    conn: &mut diesel::PgConnection,
    course_id: Uuid,
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<Option<Course>, LearnError> {
    let mut query = learn_courses::table
        .filter(learn_courses::id.eq(course_id))
        .filter(
            learn_courses::is_published
                .eq(true)
                .or(learn_courses::created_by.eq(Some(user_id))),
        )
        .into_boxed();
    query = match workspace {
        Some(ws) => query.filter(
            learn_courses::organization_id
                .is_null()
                .or(learn_courses::organization_id.eq(Some(ws))),
        ),
        None => query.filter(learn_courses::organization_id.is_null()),
    };
    Ok(query.first::<Course>(conn).optional()?)
}

pub fn create_course(
    conn: &mut diesel::PgConnection,
    request: CreateCourseRequest,
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<Course, LearnError> {
    let mut course = CourseService::create_course(request)
        .map_err(LearnError::BadRequest)?;
    course.organization_id = workspace;
    course.created_by = Some(user_id);
    diesel::insert_into(learn_courses::table)
        .values(&course)
        .execute(conn)?;
    Ok(course)
}

pub fn publish_course(
    conn: &mut diesel::PgConnection,
    course_id: Uuid,
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<Course, LearnError> {
    let mut query = learn_courses::table
        .filter(learn_courses::id.eq(course_id))
        .filter(
            learn_courses::created_by
                .eq(Some(user_id))
                .or(learn_courses::created_by.is_null()),
        )
        .into_boxed();
    query = match workspace {
        Some(ws) => query.filter(
            learn_courses::organization_id
                .is_null()
                .or(learn_courses::organization_id.eq(Some(ws))),
        ),
        None => query.filter(learn_courses::organization_id.is_null()),
    };
    let mut course = query
        .first::<Course>(conn)
        .optional()?
        .ok_or_else(|| LearnError::NotFound(format!("Course {course_id} not found")))?;
    CourseService::publish_course(&mut course).map_err(LearnError::BadRequest)?;
    diesel::update(learn_courses::table.filter(learn_courses::id.eq(course_id)))
        .set((
            learn_courses::is_published.eq(true),
            learn_courses::updated_at.eq(course.updated_at),
        ))
        .execute(conn)?;
    Ok(course)
}

pub fn lessons_for_course(
    conn: &mut diesel::PgConnection,
    course_id: Uuid,
) -> Result<Vec<LessonOutline>, LearnError> {
    let rows: Vec<Lesson> = learn_lessons::table
        .filter(learn_lessons::course_id.eq(course_id))
        .order((
            learn_lessons::lesson_order.asc(),
            learn_lessons::created_at.asc(),
        ))
        .load(conn)?;
    Ok(rows
        .into_iter()
        .map(|lesson| LessonOutline {
            id: lesson.id,
            course_id: lesson.course_id,
            title: lesson.title,
            content: lesson.content.unwrap_or_default(),
            lesson_order: lesson.lesson_order,
            duration_minutes: lesson.duration_minutes,
        })
        .collect())
}

pub fn enrolled_count(
    conn: &mut diesel::PgConnection,
    course_id: Uuid,
) -> Result<i64, LearnError> {
    let count = learn_user_progress::table
        .filter(learn_user_progress::course_id.eq(course_id))
        .filter(learn_user_progress::lesson_id.is_null())
        .count()
        .get_result(conn)?;
    Ok(count)
}
