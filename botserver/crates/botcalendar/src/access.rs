//! Calendar event visibility, ownership and ACL rules (#3037).
//!
//! Private events belong to their creator and stay invisible and immutable for
//! every other user, including callers with a calendar share. Default events
//! keep the workspace-readable behaviour, while writes require ownership or an
//! explicit calendar share with write permission. All rules are pure predicates
//! on the stored record and caller identity so they can be tested offline.

use super::*;

pub(crate) const EVENT_VISIBILITY_DEFAULT: &str = "default";
pub(crate) const EVENT_VISIBILITY_PRIVATE: &str = "private";
const METADATA_OWNER_EMAIL: &str = "owner_email";
const METADATA_OWNER_USER_ID: &str = "owner_user_id";

/// Validates the visibility supplied by the API. Absent/empty means the
/// historical `default` value (`public`/`organization` are accepted aliases);
/// only `private` narrows access to the owner.
pub(crate) fn normalize_event_visibility(raw: Option<&str>) -> Result<String, StatusCode> {
    let value = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(EVENT_VISIBILITY_DEFAULT);
    if value.eq_ignore_ascii_case(EVENT_VISIBILITY_PRIVATE) {
        return Ok(EVENT_VISIBILITY_PRIVATE.to_string());
    }
    if value.eq_ignore_ascii_case(EVENT_VISIBILITY_DEFAULT)
        || value.eq_ignore_ascii_case("public")
        || value.eq_ignore_ascii_case("organization")
        || value.eq_ignore_ascii_case("shared")
    {
        return Ok(EVENT_VISIBILITY_DEFAULT.to_string());
    }
    Err(StatusCode::BAD_REQUEST)
}

pub(crate) fn is_private_event(record: &CalendarEventRecord) -> bool {
    record
        .visibility
        .eq_ignore_ascii_case(EVENT_VISIBILITY_PRIVATE)
}

/// Signed-in caller identity resolved from the verified JWT/session headers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CallerIdentity {
    pub user_id: Option<Uuid>,
    pub email: Option<String>,
}

impl CallerIdentity {
    pub(crate) fn from_headers(headers: &axum::http::HeaderMap) -> Self {
        let user_id = botsecurity_core::tenant::user_id_from_request(headers)
            .and_then(|value| Uuid::parse_str(value.trim()).ok());
        let email = botsecurity_core::tenant::email_from_request(headers)
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty());
        Self { user_id, email }
    }
}

/// Resolves the canonical `users.id` for the caller, preferring the verified
/// email binding so directory-backed accounts map to the same row the rest of
/// the suite uses. Falls back to the claim subject or nil for anonymous calls.
pub(crate) async fn resolve_caller_user_id(
    state: &Arc<DbPool>,
    caller: &CallerIdentity,
) -> Uuid {
    if let Some(email) = caller.email.clone() {
        let pool = state.clone();
        let resolved = tokio::task::spawn_blocking(move || -> Option<Uuid> {
            #[derive(QueryableByName)]
            struct UserIdRow {
                #[diesel(sql_type = diesel::sql_types::Uuid)]
                id: Uuid,
            }
            let mut conn = pool.get().ok()?;
            diesel::sql_query("SELECT id FROM users WHERE lower(email) = lower($1) LIMIT 1")
                .bind::<diesel::sql_types::Text, _>(email)
                .get_result::<UserIdRow>(&mut conn)
                .optional()
                .ok()
                .flatten()
                .map(|row| row.id)
        })
        .await
        .ok()
        .flatten();
        if resolved.is_some() {
            return resolved.unwrap_or_else(Uuid::nil);
        }
    }
    caller.user_id.unwrap_or_else(Uuid::nil)
}

fn metadata_owner_email(metadata: &serde_json::Value) -> Option<String> {
    metadata
        .get(METADATA_OWNER_EMAIL)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
}

fn metadata_owner_user_id(metadata: &serde_json::Value) -> Option<Uuid> {
    metadata
        .get(METADATA_OWNER_USER_ID)
        .and_then(serde_json::Value::as_str)
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

/// Writes the server-side owner identity into the event metadata. This is the
/// source of truth for invitations/legacy rows whose `owner_id` column is nil.
pub(crate) fn stamp_owner_metadata(metadata: &mut serde_json::Value, caller: &CallerIdentity) {
    if !metadata.is_object() {
        *metadata = serde_json::json!({});
    }
    if let Some(map) = metadata.as_object_mut() {
        if let Some(email) = caller.email.as_deref() {
            map.insert(
                METADATA_OWNER_EMAIL.to_string(),
                serde_json::json!(email),
            );
        }
        if let Some(user_id) = caller.user_id {
            map.insert(
                METADATA_OWNER_USER_ID.to_string(),
                serde_json::json!(user_id.to_string()),
            );
        }
    }
}

/// Copies owner metadata when a recurrence override row is created from its
/// parent series, so the child stays owned by the same user.
pub(crate) fn inherit_owner_metadata(
    target: &mut serde_json::Value,
    source: &serde_json::Value,
) {
    if !target.is_object() {
        *target = serde_json::json!({});
    }
    if let Some(map) = target.as_object_mut() {
        for key in [METADATA_OWNER_EMAIL, METADATA_OWNER_USER_ID] {
            if let Some(value) = source.get(key) {
                map.insert(key.to_string(), value.clone());
            }
        }
    }
}

/// Ownership predicate over the fields stored on the row, shared by the full
/// record helper and the lightweight UI projections.
pub(crate) fn event_parts_owned_by(
    owner_id: Uuid,
    metadata: &serde_json::Value,
    caller: &CallerIdentity,
) -> bool {
    if owner_id != Uuid::nil() && caller.user_id == Some(owner_id) {
        return true;
    }
    if let Some(owner_id) = metadata_owner_user_id(metadata) {
        if caller.user_id == Some(owner_id) {
            return true;
        }
    }
    let explicit_owner = metadata_owner_email(metadata)
        .or_else(|| metadata_owner_user_id(metadata).map(|_| String::new()));
    match explicit_owner {
        Some(owner_email) if !owner_email.is_empty() => {
            caller.email.as_deref() == Some(owner_email.as_str())
        }
        Some(_) => false,
        None => {
            let organizer = organizer_from_metadata(metadata);
            match (organizer.as_deref(), caller.email.as_deref()) {
                (Some(organizer), Some(caller_email)) => organizer == caller_email,
                _ => false,
            }
        }
    }
}

/// Whether the caller is the recorded owner of the event. New rows carry the
/// canonical `owner_id` plus metadata; legacy rows fall back to the stored
/// organizer address (which was always the authenticated creator).
pub(crate) fn event_owned_by(record: &CalendarEventRecord, caller: &CallerIdentity) -> bool {
    event_parts_owned_by(record.owner_id, &record.metadata, caller)
}

/// Visibility predicate over the stored parts, for filtered list projections.
pub(crate) fn event_parts_visible_to(
    visibility: &str,
    owner_id: Uuid,
    metadata: &serde_json::Value,
    caller: &CallerIdentity,
) -> bool {
    if visibility.eq_ignore_ascii_case(EVENT_VISIBILITY_PRIVATE) {
        return event_parts_owned_by(owner_id, metadata, caller);
    }
    true
}

/// Private events are visible only to their owner; default events remain
/// workspace-readable (tenant scope is enforced by every query).
pub(crate) fn event_visible_to(record: &CalendarEventRecord, caller: &CallerIdentity) -> bool {
    event_parts_visible_to(
        &record.visibility,
        record.owner_id,
        &record.metadata,
        caller,
    )
}

/// Write ACL: private events are owner-only even when the calendar itself is
/// shared with write permission. Default events accept the owner or an explicit
/// calendar share with write/owner permission.
pub(crate) fn event_writable(
    record: &CalendarEventRecord,
    caller: &CallerIdentity,
    calendar_permission: Option<&str>,
) -> bool {
    if is_private_event(record) {
        return event_owned_by(record, caller);
    }
    if event_owned_by(record, caller) {
        return true;
    }
    matches!(calendar_permission, Some("write") | Some("owner"))
}

/// RSVP ACL: private events stay owner-only; for default events the responder
/// must be the authenticated owner of the submitted attendee address (or the
/// event owner), so one user cannot answer on behalf of another guest.
pub(crate) fn event_rsvp_allowed(
    record: &CalendarEventRecord,
    caller: &CallerIdentity,
    attendee_email: &str,
) -> bool {
    if is_private_event(record) {
        return event_owned_by(record, caller);
    }
    if event_owned_by(record, caller) {
        return true;
    }
    let requested = attendee_email.trim().to_ascii_lowercase();
    caller.email.as_deref() == Some(requested.as_str())
}

#[cfg(test)]
mod access_tests {
    use super::*;

    fn event(visibility: &str, owner: Uuid, organizer: Option<&str>) -> CalendarEventRecord {
        let now = Utc::now();
        let metadata = match organizer {
            Some(email) => serde_json::json!({ "organizer": email }),
            None => serde_json::json!({}),
        };
        CalendarEventRecord {
            id: Uuid::from_u128(1),
            org_id: Uuid::from_u128(10),
            bot_id: Uuid::from_u128(20),
            branch_id: Uuid::from_u128(30),
            calendar_id: Uuid::from_u128(40),
            owner_id: owner,
            title: "Private plan".to_string(),
            description: None,
            location: None,
            start_time: now,
            end_time: now + Duration::hours(1),
            all_day: false,
            recurrence_rule: None,
            recurrence_id: None,
            color: None,
            status: "confirmed".to_string(),
            visibility: visibility.to_string(),
            busy_status: "busy".to_string(),
            reminders: serde_json::json!([]),
            attendees: serde_json::json!(["alice@example.com", "bob@example.com"]),
            conference_data: None,
            metadata,
            created_at: now,
            updated_at: now,
            timezone: None,
            recurrence_original_start: None,
        }
    }

    fn caller(id: u128, email: &str) -> CallerIdentity {
        CallerIdentity {
            user_id: Some(Uuid::from_u128(id)),
            email: Some(email.to_string()),
        }
    }

    #[test]
    fn visibility_input_accepts_private_default_and_aliases() {
        assert_eq!(
            normalize_event_visibility(Some("private")),
            Ok("private".to_string())
        );
        assert_eq!(
            normalize_event_visibility(Some(" PRIVATE ")),
            Ok("private".to_string())
        );
        assert_eq!(
            normalize_event_visibility(None),
            Ok("default".to_string())
        );
        assert_eq!(
            normalize_event_visibility(Some("public")),
            Ok("default".to_string())
        );
        assert_eq!(
            normalize_event_visibility(Some("organization")),
            Ok("default".to_string())
        );
        assert_eq!(
            normalize_event_visibility(Some("secret")),
            Err(StatusCode::BAD_REQUEST)
        );
    }

    #[test]
    fn private_event_is_owner_only_for_read_write_and_rsvp() {
        let record = event("private", Uuid::from_u128(1), Some("alice@example.com"));
        let alice = caller(1, "alice@example.com");
        let bob = caller(2, "bob@example.com");

        assert!(event_visible_to(&record, &alice));
        assert!(event_writable(&record, &alice, None));
        assert!(event_rsvp_allowed(&record, &alice, "alice@example.com"));

        assert!(!event_visible_to(&record, &bob));
        assert!(!event_writable(&record, &bob, None));
        assert!(
            !event_writable(&record, &bob, Some("write")),
            "a calendar write share must not open a private event"
        );
        assert!(!event_rsvp_allowed(&record, &bob, "bob@example.com"));
        assert!(!event_rsvp_allowed(&record, &bob, "alice@example.com"));
    }

    #[test]
    fn legacy_private_event_owner_is_resolved_from_organizer_metadata() {
        let record = event("private", Uuid::nil(), Some("alice@example.com"));
        let alice = caller(1, "alice@example.com");
        let bob = caller(2, "bob@example.com");
        assert!(event_visible_to(&record, &alice));
        assert!(!event_visible_to(&record, &bob));
    }

    #[test]
    fn owner_metadata_stamps_and_survives_series_inheritance() {
        let alice = caller(1, "alice@example.com");
        let mut metadata = serde_json::json!({});
        stamp_owner_metadata(&mut metadata, &alice);
        assert_eq!(metadata["owner_email"], "alice@example.com");
        assert_eq!(
            metadata["owner_user_id"],
            Uuid::from_u128(1).to_string()
        );
        let record = event("private", Uuid::nil(), None);
        let mut record = record;
        record.metadata = metadata;
        assert!(event_owned_by(&record, &alice));
        assert!(!event_owned_by(&record, &caller(2, "bob@example.com")));

        let mut child = serde_json::json!({});
        inherit_owner_metadata(&mut child, &record.metadata);
        let mut child_record = record.clone();
        child_record.metadata = child;
        child_record.owner_id = Uuid::nil();
        assert!(event_owned_by(&child_record, &alice));
    }

    #[test]
    fn default_event_writes_require_owner_or_explicit_write_share() {
        let record = event("default", Uuid::from_u128(1), Some("alice@example.com"));
        let alice = caller(1, "alice@example.com");
        let bob = caller(2, "bob@example.com");
        assert!(event_visible_to(&record, &bob));
        assert!(event_writable(&record, &alice, None));
        assert!(!event_writable(&record, &bob, None));
        assert!(!event_writable(&record, &bob, Some("read")));
        assert!(event_writable(&record, &bob, Some("write")));
        assert!(event_rsvp_allowed(&record, &bob, "bob@example.com"));
        assert!(!event_rsvp_allowed(&record, &bob, "alice@example.com"));
    }
}
