use axum::http::{HeaderMap, StatusCode};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::durability::{self, catalog, completion, journey, progress, LearnError};
use crate::types::{Course, CreateCourseRequest};

fn http(error: LearnError) -> (StatusCode, String) {
    error.into_http()
}

fn author_workspace(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Result<Uuid, (StatusCode, String)> {
    durability::workspace_from_headers(headers, conn)
        .ok_or_else(|| (StatusCode::FORBIDDEN, "Workspace required".into()))
}

pub fn content_workspace(headers: &HeaderMap) -> Result<Option<Uuid>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(botsecurity_core::tenant::branch_from_claims(headers).filter(|id| !id.is_nil()));
    }
    let mut conn = durability::connection().map_err(http)?;
    author_workspace(headers, &mut conn).map(Some)
}

pub async fn list_courses(
    headers: &HeaderMap,
    user_id: Uuid,
) -> Result<Option<Vec<Value>>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = durability::workspace_from_headers(headers, &mut conn);
    Ok(Some(
        durability::catalog_json(&mut conn, user_id, workspace).map_err(http)?,
    ))
}

pub async fn create_course(
    headers: &HeaderMap,
    user_id: Uuid,
    payload: CreateCourseRequest,
) -> Result<Option<Course>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = author_workspace(headers, &mut conn)?;
    let course = catalog::create_course(&mut conn, payload, user_id, workspace).map_err(http)?;
    Ok(Some(course))
}

pub async fn publish_course(
    headers: &HeaderMap,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<Option<Course>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = author_workspace(headers, &mut conn)?;
    let course =
        catalog::publish_course(&mut conn, course_id, user_id, workspace).map_err(http)?;
    Ok(Some(course))
}

pub async fn enroll(
    headers: &HeaderMap,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<Option<crate::models::Enrollment>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = durability::workspace_from_headers(headers, &mut conn);
    let enrollment =
        progress::enroll(&mut conn, user_id, course_id, workspace).map_err(http)?;
    Ok(Some(enrollment))
}

pub async fn unenroll(
    headers: &HeaderMap,
    user_id: Uuid,
    course_id: Uuid,
) -> Result<bool, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(false);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = durability::workspace_from_headers(headers, &mut conn);
    durability::assessments::accessible(&mut conn, user_id, workspace, course_id).map_err(http)?;
    progress::unenroll(&mut conn, user_id, course_id).map_err(http)?;
    Ok(true)
}

#[derive(Clone, Copy)]
pub struct ScopedEnrollment<'a> {
    pub id: Uuid,
    pub headers: &'a HeaderMap,
}

pub async fn update_progress(
    user_id: Uuid,
    enrollment_id: ScopedEnrollment<'_>,
    lesson_id: Uuid,
    completed: bool,
) -> Result<Option<Value>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = durability::workspace_from_headers(enrollment_id.headers, &mut conn);
    let (enrollment, progress) = progress::record_lesson(
        &mut conn, enrollment_id.id, lesson_id, completed, user_id, workspace,
    ).map_err(http)?;
    Ok(Some(json!({
        "enrollment": enrollment,
        "progress": progress,
    })))
}

pub async fn complete_course(
    user_id: Uuid,
    enrollment_id: ScopedEnrollment<'_>,
) -> Result<Option<Value>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = durability::workspace_from_headers(enrollment_id.headers, &mut conn);
    let (enrollment, certificate) = completion::complete(
        &mut conn, enrollment_id.id, user_id, workspace,
    ).map_err(http)?;
    Ok(Some(json!({
        "enrollment": enrollment,
        "certificate": certificate,
    })))
}

pub async fn progress_summary(
    headers: &HeaderMap,
    user_id: Uuid,
) -> Result<Option<Value>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = durability::workspace_from_headers(headers, &mut conn);
    let (completed, in_progress, total) =
        progress::progress_counts(&mut conn, user_id, workspace).map_err(http)?;
    let hours = progress::hours_learned(&mut conn, user_id, workspace).map_err(http)?;
    let awards = journey::achievements(&mut conn, user_id, workspace).map_err(http)?;
    let summary = durability::progress_summary_value(
        user_id,
        hours,
        completed,
        in_progress,
        total,
    );
    Ok(Some(journey::with_badges(summary, &awards)))
}

pub async fn certifications(
    headers: &HeaderMap,
    user_id: Uuid,
) -> Result<Option<Vec<Value>>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let workspace = durability::workspace_from_headers(headers, &mut conn);
    let items = completion::list_certifications(&mut conn, user_id, workspace).map_err(http)?;
    Ok(Some(items))
}
