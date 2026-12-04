//! Offline tests for OKR comments (#3221): target resolution, thread
//! inheritance, author-only delete and branch scoping. No database — the rules
//! are pure functions and the read query is inspected via `debug_query`.

use super::*;
use axum::response::IntoResponse;
use chrono::Utc;
use diesel::pg::Pg;

fn comment(
    objective_id: Option<Uuid>,
    key_result_id: Option<Uuid>,
    user_id: Uuid,
) -> CommentRecord {
    let now = Utc::now();
    CommentRecord {
        id: Uuid::new_v4(),
        org_id: Uuid::from_u128(1),
        bot_id: Uuid::from_u128(2),
        objective_id,
        key_result_id,
        user_id,
        content: "hello".to_string(),
        parent_comment_id: None,
        created_at: now,
        updated_at: now,
        branch_id: Uuid::from_u128(3),
    }
}

#[test]
fn a_comment_targets_exactly_one_entity() {
    let objective_id = Uuid::from_u128(10);
    let key_result_id = Uuid::from_u128(11);

    assert_eq!(
        resolve_target(Some(objective_id), None).ok(),
        Some(CommentTarget::Objective(objective_id))
    );
    assert_eq!(
        resolve_target(None, Some(key_result_id)).ok(),
        Some(CommentTarget::KeyResult(key_result_id))
    );
    assert!(matches!(
        resolve_target(None, None),
        Err(GoalsError::Validation(_))
    ));
    assert!(matches!(
        resolve_target(Some(objective_id), Some(key_result_id)),
        Err(GoalsError::Validation(_))
    ));
}

#[test]
fn a_reply_inherits_its_parents_target() {
    let objective_id = Uuid::from_u128(20);
    let key_result_id = Uuid::from_u128(21);
    let by_objective = comment(Some(objective_id), None, Uuid::nil());
    let by_key_result = comment(None, Some(key_result_id), Uuid::nil());

    assert_eq!(
        reply_target(&by_objective),
        Some(CommentTarget::Objective(objective_id))
    );
    assert_eq!(
        reply_target(&by_key_result),
        Some(CommentTarget::KeyResult(key_result_id))
    );
    assert_eq!(reply_target(&comment(None, None, Uuid::nil())), None);
}

#[test]
fn only_the_author_may_delete_a_comment() {
    let author = Uuid::from_u128(30);
    let colleague = Uuid::from_u128(31);

    assert!(authorize_delete(author, author).is_ok());

    let denied = authorize_delete(author, colleague);
    let status = match denied {
        Ok(()) => 200,
        Err(error) => error.into_response().status().as_u16(),
    };
    assert_eq!(status, 403, "a non-author delete is forbidden");
}

#[test]
fn comment_content_is_trimmed_and_bounded() {
    assert_eq!(validate_content("  hi  ").ok(), Some("hi".to_string()));
    assert!(matches!(
        validate_content("   "),
        Err(GoalsError::Validation(_))
    ));
    let too_long = "x".repeat(MAX_COMMENT_LENGTH + 1);
    assert!(matches!(
        validate_content(&too_long),
        Err(GoalsError::Validation(_))
    ));
    let at_limit = "x".repeat(MAX_COMMENT_LENGTH);
    assert_eq!(
        validate_content(&at_limit).map(|value| value.len()).ok(),
        Some(MAX_COMMENT_LENGTH)
    );
}

#[test]
fn comment_reads_are_branch_scoped_and_newest_first() {
    let branch_id = Uuid::from_u128(0xcafe);
    let sql = diesel::debug_query::<Pg, _>(&scoped_comment_query(Uuid::from_u128(1), branch_id))
        .to_string();

    assert!(sql.contains("\"okr_comments\".\"branch_id\" = "), "{sql}");
    assert!(sql.contains(branch_id.to_string().as_str()), "{sql}");
    assert!(sql.contains("ORDER BY"), "{sql}");
    assert!(sql.contains("\"created_at\" DESC"), "{sql}");
    assert!(sql.contains("\"okr_comments\".\"id\" DESC"), "{sql}");
}
