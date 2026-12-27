//! Private board metadata. A note grant never grants access to another user's board.
use super::{db_error, unauthorized, AppState, AuthenticatedUser, NoteError};
use axum::{extract::State, http::StatusCode, Extension, Json};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Jsonb, Text, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type = Jsonb)]
    preference_value: Value,
}

fn scope(user: &AuthenticatedUser) -> Result<(Uuid, String), NoteError> {
    if user.user_id.is_nil() {
        return Err(unauthorized());
    }
    let key = format!("notes.board.{}", user.organization_id.unwrap_or_default());
    let name = format!("{key}:{}", user.user_id);
    Ok((Uuid::new_v5(&Uuid::NAMESPACE_OID, name.as_bytes()), key))
}

pub(super) async fn read(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, NoteError> {
    let (id, key) = scope(&user)?;
    let mut conn = state.conn.get().map_err(db_error)?;
    let row = diesel::sql_query(
        "SELECT preference_value FROM user_preferences
         WHERE id = $1 AND user_id = $2 AND preference_key = $3",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user.user_id)
    .bind::<Text, _>(key)
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(db_error)?;
    let mut response = row.map_or_else(
        || json!({"revision": 0, "board": {}}),
        |r| r.preference_value,
    );
    response["scope"] = json!(id);
    Ok(Json(response))
}

#[derive(Deserialize)]
pub(super) struct Change {
    scope: Uuid,
    revision: i64,
    board: Value,
}

fn valid_board(board: &Value) -> bool {
    let Some(fields) = board.as_object() else {
        return false;
    };
    board.to_string().len() <= 262_144
        && fields.iter().all(|(key, value)| match key.as_str() {
            "list" | "hidden" => value.is_boolean(),
            "pins" => value
                .as_array()
                .is_some_and(|pins| pins.iter().all(Value::is_string)),
            "groups" => {
                value["groups"].as_array().is_some_and(|groups| {
                    groups.iter().all(|g| {
                        g["id"].is_string()
                            && g["name"].as_str().is_some_and(|name| {
                                !name.trim().is_empty() && name.chars().count() <= 40
                            })
                    })
                }) && value["members"]
                    .as_object()
                    .is_some_and(|m| m.values().all(Value::is_string))
                    && value["selected"].is_string()
            }
            "reminders" => value.as_object().is_some_and(|entries| {
                entries.values().all(|r| {
                    r["status"] == "scheduled"
                        && r["dueAtMs"]
                            .as_i64()
                            .is_some_and(|ms| (1..=8_640_000_000_000_000).contains(&ms))
                })
            }),
            _ => false,
        })
}

pub(super) async fn write(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(change): Json<Change>,
) -> Result<Json<Value>, NoteError> {
    let (id, key) = scope(&user)?;
    if change.scope != id {
        return Err(super::forbidden());
    }
    if !(0..i64::MAX).contains(&change.revision) || !valid_board(&change.board) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"code": "notes_invalid_board"})),
        ));
    }
    let revision = change.revision + 1;
    let payload = json!({"revision": revision, "board": change.board});
    let mut conn = state.conn.get().map_err(db_error)?;
    let affected = if change.revision == 0 {
        diesel::sql_query(
            "INSERT INTO user_preferences (id, user_id, preference_key, preference_value)
             VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(user.user_id)
        .bind::<Text, _>(key)
        .bind::<Jsonb, _>(payload)
        .execute(&mut conn)
    } else {
        diesel::sql_query(
            "UPDATE user_preferences SET preference_value = $4, updated_at = NOW()
             WHERE id = $1 AND user_id = $2 AND preference_key = $3
             AND (preference_value->>'revision')::bigint = $5",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(user.user_id)
        .bind::<Text, _>(key)
        .bind::<Jsonb, _>(payload)
        .bind::<BigInt, _>(change.revision)
        .execute(&mut conn)
    }
    .map_err(db_error)?;
    if affected == 0 {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({"code": "notes_board_changed"})),
        ));
    }
    Ok(Json(json!({"revision": revision})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_reminders_colors_and_unrelated_settings() {
        assert!(valid_board(&json!({"list": false, "pins": ["a"]})));
        assert!(!valid_board(
            &json!({"reminders":{"a":{"status":"scheduled","dueAtMs":0}}})
        ));
        assert!(!valid_board(&json!({"owner": "other"})));
        assert!(super::super::validate_color("#fde68a").is_ok());
        assert!(super::super::validate_color("#123;display:none").is_err());
    }
}
