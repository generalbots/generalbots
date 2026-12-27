//! Meeting-room / equipment resource support for the Calendar app.
//!
//! The `calendar_resources` and `calendar_resource_bookings` tables are
//! created by the calendar migration but are not Diesel tables in `botschema`,
//! so this module reads and writes them with scoped SQL. A resource id is a
//! first-class busy source in the free-slot search and is booked together
//! with the event that claims it; deleting the event releases the booking.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarResourceView {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub is_resource: bool,
    pub resource_type: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub capacity: Option<i32>,
    pub timezone: Option<String>,
    pub min_duration_minutes: Option<i64>,
    pub turnaround_minutes: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BookingRules {
    pub(crate) timezone: Option<String>,
    pub(crate) capacity: Option<i32>,
    pub(crate) min_duration_minutes: Option<i64>,
    pub(crate) turnaround_minutes: Option<i64>,
}

fn json_integer(value: &serde_json::Value, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|key| {
        let raw = value.get(*key)?;
        raw.as_i64()
            .or_else(|| raw.as_f64().map(|number| number.round() as i64))
    })
}

pub(crate) fn parse_booking_rules(raw: Option<&str>) -> BookingRules {
    let Some(text) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return BookingRules::default();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return BookingRules::default();
    };
    let timezone = value
        .get("timezone")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string);
    let capacity = json_integer(&value, &["capacity"]).and_then(|n| i32::try_from(n).ok());
    BookingRules {
        timezone,
        capacity,
        min_duration_minutes: json_integer(
            &value,
            &["min_duration_minutes", "minDurationMinutes"],
        )
        .filter(|minutes| *minutes > 0),
        turnaround_minutes: json_integer(&value, &["turnaround_minutes", "turnaroundMinutes"])
            .filter(|minutes| *minutes >= 0),
    }
}

/// Resource ids that participate in a free-slot request: the explicit
/// `resource_id` when it names a known resource, plus any requested id that
/// matches one so callers that only send `calendar_ids` keep working.
pub(crate) fn requested_resource_ids(
    known: &[CalendarResourceView],
    requested: &[Uuid],
    explicit: Option<Uuid>,
) -> Vec<Uuid> {
    let is_resource = |id: Uuid| known.iter().any(|resource| resource.id == id);
    let mut ids: Vec<Uuid> = Vec::new();
    if let Some(id) = explicit.filter(|id| is_resource(*id)) {
        ids.push(id);
    }
    for id in requested {
        if is_resource(*id) && !ids.contains(id) {
            ids.push(*id);
        }
    }
    ids
}

#[derive(Debug, diesel::QueryableByName)]
struct ResourceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    resource_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    description: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    location: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    capacity: Option<i32>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    booking_rules_json: Option<String>,
}

pub(crate) fn load_resources(
    conn: &mut diesel::PgConnection,
    bot_id: Uuid,
) -> Result<Vec<CalendarResourceView>, diesel::result::Error> {
    let rows = diesel::sql_query(
        "SELECT id, resource_type, name, description, location, capacity, booking_rules_json \
         FROM calendar_resources \
         WHERE bot_id = $1 AND COALESCE(is_active, true) = true \
         ORDER BY name ASC, id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .load::<ResourceRow>(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let rules = parse_booking_rules(row.booking_rules_json.as_deref());
            CalendarResourceView {
                id: row.id,
                name: row.name,
                kind: "resource".to_string(),
                is_resource: true,
                resource_type: row.resource_type,
                description: row.description,
                location: row.location,
                capacity: row.capacity.or(rules.capacity),
                timezone: rules.timezone,
                min_duration_minutes: rules.min_duration_minutes,
                turnaround_minutes: rules.turnaround_minutes,
            }
        })
        .collect())
}

#[derive(Debug, diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

pub(crate) fn resource_exists(
    conn: &mut diesel::PgConnection,
    bot_id: Uuid,
    resource_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT id FROM calendar_resources \
         WHERE id = $1 AND bot_id = $2 AND COALESCE(is_active, true) = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(resource_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .get_result::<IdRow>(conn)
    .optional()?;
    Ok(row.is_some())
}

#[derive(Debug, diesel::QueryableByName)]
struct UserRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn user_id_exists(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    let row = diesel::sql_query("SELECT id FROM users WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<UserRow>(conn)
        .optional()?;
    Ok(row.is_some())
}

/// Resolves the authenticated caller to a `users.id` row so the booking's
/// `booked_by` foreign key is satisfied. A subject that is not a stored user
/// falls back to the verified e-mail claim or suite session address.
pub(crate) fn resolve_user_id(
    conn: &mut diesel::PgConnection,
    subject: Option<&str>,
    email: Option<&str>,
) -> Option<Uuid> {
    if let Some(raw) = subject.and_then(|value| Uuid::parse_str(value.trim()).ok()) {
        if user_id_exists(conn, raw).ok() == Some(true) {
            return Some(raw);
        }
    }
    let email = email.map(str::trim).filter(|value| !value.is_empty())?;
    let row = diesel::sql_query("SELECT id FROM users WHERE lower(email) = lower($1) LIMIT 1")
        .bind::<diesel::sql_types::Text, _>(email)
        .get_result::<UserRow>(conn)
        .optional()
        .ok()
        .flatten()?;
    Some(row.id)
}

#[derive(Debug, diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    n: i64,
}

pub(crate) fn resource_has_conflict(
    conn: &mut diesel::PgConnection,
    resource_id: Uuid,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
    exclude_event_id: Option<Uuid>,
) -> Result<bool, diesel::result::Error> {
    let exclude = exclude_event_id.unwrap_or_else(Uuid::nil);
    let row = diesel::sql_query(
        "SELECT count(*)::bigint AS n FROM calendar_resource_bookings \
         WHERE resource_id = $1 AND COALESCE(status, 'confirmed') <> 'cancelled' \
           AND start_time < $2 AND end_time > $3 \
           AND ($4 = '00000000-0000-0000-0000-000000000000'::uuid \
                OR event_id IS DISTINCT FROM $4)",
    )
    .bind::<diesel::sql_types::Uuid, _>(resource_id)
    .bind::<diesel::sql_types::Timestamptz, _>(end_time)
    .bind::<diesel::sql_types::Timestamptz, _>(start_time)
    .bind::<diesel::sql_types::Uuid, _>(exclude)
    .get_result::<CountRow>(conn)?;
    Ok(row.n > 0)
}

/// Inserts a confirmed booking only when no other active booking of the same
/// resource overlaps the interval. Returns `false` when the room was taken.
pub(crate) fn book_resource(
    conn: &mut diesel::PgConnection,
    resource_id: Uuid,
    event_id: Uuid,
    booked_by: Uuid,
    title: &str,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
) -> Result<bool, diesel::result::Error> {
    let inserted = diesel::sql_query(
        "INSERT INTO calendar_resource_bookings \
         (id, resource_id, event_id, booked_by, title, start_time, end_time, notes, status, created_at) \
         SELECT $1::uuid, $2::uuid, $3::uuid, $4::uuid, $5::text, $6::timestamptz, \
                $7::timestamptz, NULL, 'confirmed', NOW() \
         WHERE NOT EXISTS ( \
           SELECT 1 FROM calendar_resource_bookings \
           WHERE resource_id = $2 AND COALESCE(status, 'confirmed') <> 'cancelled' \
             AND start_time < $7 AND end_time > $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(resource_id)
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .bind::<diesel::sql_types::Uuid, _>(booked_by)
    .bind::<diesel::sql_types::Text, _>(title)
    .bind::<diesel::sql_types::Timestamptz, _>(start_time)
    .bind::<diesel::sql_types::Timestamptz, _>(end_time)
    .execute(conn)?;
    Ok(inserted > 0)
}

#[derive(Debug, diesel::QueryableByName)]
struct BookingResourceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    resource_id: Uuid,
}

pub(crate) fn find_booking_resource(
    conn: &mut diesel::PgConnection,
    event_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT resource_id FROM calendar_resource_bookings \
         WHERE event_id = $1 AND COALESCE(status, 'confirmed') <> 'cancelled' \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .get_result::<BookingResourceRow>(conn)
    .optional()?;
    Ok(row.map(|item| item.resource_id))
}

pub(crate) fn update_booking(
    conn: &mut diesel::PgConnection,
    event_id: Uuid,
    resource_id: Uuid,
    title: &str,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
) -> Result<usize, diesel::result::Error> {
    diesel::sql_query(
        "UPDATE calendar_resource_bookings \
         SET resource_id = $2, title = $3, start_time = $4, end_time = $5, status = 'confirmed' \
         WHERE event_id = $1 AND COALESCE(status, 'confirmed') <> 'cancelled'",
    )
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .bind::<diesel::sql_types::Uuid, _>(resource_id)
    .bind::<diesel::sql_types::Text, _>(title)
    .bind::<diesel::sql_types::Timestamptz, _>(start_time)
    .bind::<diesel::sql_types::Timestamptz, _>(end_time)
    .execute(conn)
}

pub(crate) fn release_event_booking(
    conn: &mut diesel::PgConnection,
    event_id: Uuid,
) -> Result<usize, diesel::result::Error> {
    diesel::sql_query(
        "UPDATE calendar_resource_bookings SET status = 'cancelled' \
         WHERE event_id = $1 AND COALESCE(status, 'confirmed') <> 'cancelled'",
    )
    .bind::<diesel::sql_types::Uuid, _>(event_id)
    .execute(conn)
}

#[derive(Debug, diesel::QueryableByName)]
struct BookingRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    event_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    resource_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    start_time: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    end_time: DateTime<Utc>,
}

pub(crate) fn resource_busy_blocks(
    conn: &mut diesel::PgConnection,
    resource_ids: &[Uuid],
    window_start: DateTime<Utc>,
    window_end: DateTime<Utc>,
) -> Result<Vec<BusyBlock>, diesel::result::Error> {
    if resource_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = diesel::sql_query(
        "SELECT id, event_id, resource_id, title, start_time, end_time \
         FROM calendar_resource_bookings \
         WHERE resource_id = ANY($1) AND COALESCE(status, 'confirmed') <> 'cancelled' \
           AND start_time < $2 AND end_time > $3 \
         ORDER BY start_time ASC",
    )
    .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(resource_ids)
    .bind::<diesel::sql_types::Timestamptz, _>(window_end)
    .bind::<diesel::sql_types::Timestamptz, _>(window_start)
    .load::<BookingRow>(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| BusyBlock {
            event_id: row.event_id.unwrap_or(row.id),
            calendar_id: row.resource_id,
            title: row.title,
            start: row.start_time,
            end: row.end_time,
            shared: false,
        })
        .collect())
}

pub async fn list_resources_api(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
) -> Json<serde_json::Value> {
    let scope = write_scope_from_headers(&state, &headers);
    let pool = state.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        load_resources(&mut conn, scope.bot_id).ok()
    })
    .await;
    match result {
        Ok(Some(resources)) => {
            Json(serde_json::json!({ "supported": true, "resources": resources }))
        }
        _ => Json(serde_json::json!({ "supported": false, "resources": [] })),
    }
}

#[cfg(test)]
mod resource_rule_tests {
    use super::*;

    fn resource(id: Uuid) -> CalendarResourceView {
        CalendarResourceView {
            id,
            name: "Room".to_string(),
            kind: "resource".to_string(),
            is_resource: true,
            resource_type: "room".to_string(),
            description: None,
            location: None,
            capacity: Some(4),
            timezone: None,
            min_duration_minutes: None,
            turnaround_minutes: None,
        }
    }

    #[test]
    fn booking_rules_parse_numbers_aliases_and_ignore_garbage() {
        assert_eq!(parse_booking_rules(None), BookingRules::default());
        assert_eq!(
            parse_booking_rules(Some("not-json")),
            BookingRules::default()
        );
        let parsed = parse_booking_rules(Some(
            r#"{"timezone":"America/New_York","capacity":6,"min_duration_minutes":30,"turnaroundMinutes":10}"#,
        ));
        assert_eq!(parsed.timezone.as_deref(), Some("America/New_York"));
        assert_eq!(parsed.capacity, Some(6));
        assert_eq!(parsed.min_duration_minutes, Some(30));
        assert_eq!(parsed.turnaround_minutes, Some(10));
        let negative = parse_booking_rules(Some(
            r#"{"min_duration_minutes":-1,"turnaround_minutes":-2}"#,
        ));
        assert_eq!(negative.min_duration_minutes, None);
        assert_eq!(negative.turnaround_minutes, None);
    }

    #[test]
    fn only_known_resource_ids_participate() {
        let room = resource(Uuid::new_v4());
        let calendar = Uuid::new_v4();
        let other_room = Uuid::new_v4();
        let ids = requested_resource_ids(
            std::slice::from_ref(&room),
            &[calendar, room.id, other_room],
            Some(other_room),
        );
        assert_eq!(ids, vec![room.id]);
        let explicit = requested_resource_ids(
            std::slice::from_ref(&room),
            &[],
            Some(room.id),
        );
        assert_eq!(explicit, vec![room.id]);
    }
}
