use super::*;
use botschema::calendars;

/// Resolves (or provisions) the calendar an event belongs to.
///
/// The web client posts `calendar_id: null` when its form uses the friendly
/// "personal/work/family" values, which is not a UUID. Inserting `Uuid::nil()`
/// then violated the calendars foreign key and event creation answered 500
/// (UAT #2262 — "save broken"). Fall back to the workspace's primary calendar,
/// creating a Default one when the workspace has never listed calendars.
pub(super) async fn default_calendar_id(
    pool: &DbPool,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
) -> Result<Uuid, StatusCode> {
    let pool = pool.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        if let Some(id) = calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .select(calendars::id)
            .order(calendars::is_primary.desc())
            .first::<Uuid>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        {
            return Ok(id);
        }
        let now = Utc::now();
        let id = Uuid::new_v4();
        let record = CalendarRecord {
            id,
            org_id,
            bot_id,
            branch_id,
            owner_id: Uuid::nil(),
            name: "Default".to_string(),
            description: Some("Your default calendar".to_string()),
            color: Some("#3b82f6".to_string()),
            timezone: Some("UTC".to_string()),
            is_primary: true,
            is_visible: true,
            is_shared: false,
            created_at: now,
            updated_at: now,
        };
        diesel::insert_into(calendars::table)
            .values(&record)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(id)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}
