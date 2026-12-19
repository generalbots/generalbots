use axum::http::{HeaderMap, StatusCode};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::durability::{self, catalog, completion, progress, LearnError};
use crate::types::{Course, CreateCourseRequest};

fn http(error: LearnError) -> (StatusCode, String) {
    error.into_http()
}

pub async fn list_courses(
    headers: &HeaderMap,
    user_id: Uuid,
) -> Result<Option<Vec<Value>>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let workspace = durability::workspace_from_headers(headers);
    Ok(Some(
        durability::catalog_json(user_id, workspace).map_err(http)?,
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
    let workspace = durability::workspace_from_headers(headers);
    let mut conn = durability::connection().map_err(http)?;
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
    let workspace = durability::workspace_from_headers(headers);
    let mut conn = durability::connection().map_err(http)?;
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
    let workspace = durability::workspace_from_headers(headers);
    let mut conn = durability::connection().map_err(http)?;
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
    progress::unenroll(&mut conn, user_id, course_id).map_err(http)?;
    Ok(true)
}

pub async fn update_progress(
    user_id: Uuid,
    enrollment_id: Uuid,
    lesson_id: Uuid,
    completed: bool,
) -> Result<Option<Value>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let (enrollment, progress) =
        progress::record_lesson(&mut conn, enrollment_id, lesson_id, completed, user_id)
            .map_err(http)?;
    Ok(Some(json!({
        "enrollment": enrollment,
        "progress": progress,
    })))
}

pub async fn complete_course(
    user_id: Uuid,
    enrollment_id: Uuid,
) -> Result<Option<Value>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let mut conn = durability::connection().map_err(http)?;
    let (enrollment, certificate) =
        completion::complete(&mut conn, enrollment_id, user_id).map_err(http)?;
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
    let workspace = durability::workspace_from_headers(headers);
    let mut conn = durability::connection().map_err(http)?;
    let (completed, in_progress, total) =
        progress::progress_counts(&mut conn, user_id, workspace).map_err(http)?;
    let hours = progress::hours_learned(&mut conn, user_id, workspace).map_err(http)?;
    Ok(Some(durability::progress_summary_value(
        user_id,
        hours,
        completed,
        in_progress,
        total,
    )))
}

pub async fn certifications(
    headers: &HeaderMap,
    user_id: Uuid,
) -> Result<Option<Vec<Value>>, (StatusCode, String)> {
    if !durability::configured().map_err(http)? {
        return Ok(None);
    }
    let workspace = durability::workspace_from_headers(headers);
    let mut conn = durability::connection().map_err(http)?;
    let items = completion::list_certifications(&mut conn, user_id, workspace).map_err(http)?;
    Ok(Some(items))
}
