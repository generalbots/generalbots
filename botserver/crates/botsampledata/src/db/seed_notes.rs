//! Language-neutral notes for the dedicated sample branch only.
use super::*;
use diesel::sql_types::Jsonb;
use serde_json::json;

pub(super) fn seed_notes(conn: &mut PgConnection, scope: &Scopes) -> Result<(), String> {
    let first = Uuid::new_v5(&scope.branch_id, b"notes:1");
    let second = Uuid::new_v5(&scope.branch_id, b"notes:2");
    let key = format!("notes.board.{}", scope.org_id);
    let name = format!("{key}:{}", scope.user_id);
    let id = Uuid::new_v5(&Uuid::NAMESPACE_OID, name.as_bytes());
    let data = json!({
        "revision": 1,
        "board": {
            "pins": [first],
            "groups": {
                "groups": [{"id": "g1", "name": "📅 2035"}],
                "selected": "all",
                "members": {(first.to_string()): "g1"}
            },
            "reminders": {
                (first.to_string()): {"status":"scheduled", "dueAtMs":2051222400000_i64, "tzName":"UTC"}
            }
        }
    });
    conn.transaction::<_, diesel::result::Error, _>(|conn| {
        sql_query(
            "INSERT INTO app_notes (id, owner_id, body, color, pos_x, pos_y, created_at, updated_at)
             VALUES ($1, $3, '📅 2035-01-01', '#fef3c7', 12, 12, '2026-01-01 UTC', '2026-01-01 UTC'),
                    ($2, $3, '☐ 🍎  ☐ 🍐', '#a7f3d0', 300, 12, '2026-01-02 UTC', '2026-01-02 UTC')
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(first)
        .bind::<SqlUuid, _>(second)
        .bind::<Text, _>(&scope.user_str)
        .execute(conn)?;
        sql_query(
            "INSERT INTO user_preferences (id, user_id, preference_key, preference_value)
             VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.user_id)
        .bind::<Text, _>(key)
        .bind::<Jsonb, _>(data)
        .execute(conn)?;
        Ok(())
    })
    .map_err(|e| e.to_string())
}
