use super::*;

pub(crate) const API_CALENDAR_EVENTS: &str = "/api/calendar/events";
// The router runs on axum 0.7, whose path parameters are written `:name`.
// `{name}` is axum 0.8 syntax and is treated as a literal segment here, so a
// route declared that way never matches a real identifier — the request fell
// through to the desktop-shell fallback and answered `200 text/html`, which is
// how an unreachable endpoint stayed invisible. RBAC accepts both spellings, so
// only the router strings had to change.
pub(crate) const API_CALENDAR_EVENT_BY_ID: &str = "/api/calendar/events/:id";
pub(crate) const API_CALENDAR_UPCOMING_JSON: &str = "/api/calendar/events/upcoming";

pub fn default_event_visibility() -> String {
    "default".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = calendars)]
pub struct CalendarRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub timezone: Option<String>,
    pub is_primary: bool,
    pub is_visible: bool,
    pub is_shared: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = calendar_events)]
pub struct CalendarEventRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub calendar_id: Uuid,
    pub owner_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub all_day: bool,
    pub recurrence_rule: Option<String>,
    pub recurrence_id: Option<Uuid>,
    pub color: Option<String>,
    pub status: String,
    pub visibility: String,
    pub busy_status: String,
    pub reminders: serde_json::Value,
    pub attendees: serde_json::Value,
    pub conference_data: Option<serde_json::Value>,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// IANA timezone the event times were recorded in (#3680). Nullable for
    /// rows created before the column existed.
    #[serde(default)]
    pub timezone: Option<String>,
    /// For a per-instance override: the series occurrence this child replaces.
    #[serde(default)]
    pub recurrence_original_start: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable)]
#[diesel(table_name = calendar_event_attendees)]
pub struct EventAttendeeRecord {
    pub id: Uuid,
    pub event_id: Uuid,
    pub email: String,
    pub name: Option<String>,
    pub status: String,
    pub role: String,
    pub rsvp_time: Option<DateTime<Utc>>,
    pub comment: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable)]
#[diesel(table_name = calendar_shares)]
pub struct CalendarShareRecord {
    pub id: Uuid,
    pub calendar_id: Uuid,
    pub shared_with_user_id: Option<Uuid>,
    pub shared_with_email: Option<String>,
    pub permission: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub id: Uuid,
    pub calendar_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub location: Option<String>,
    pub attendees: Vec<String>,
    pub organizer: String,
    /// iMIP `SEQUENCE`: 0 on creation, +1 on every material change (#3117).
    #[serde(default)]
    pub sequence: u32,
    pub reminder_minutes: Option<i32>,
    pub recurrence: Option<String>,
    pub all_day: bool,
    pub status: String,
    pub color: Option<String>,
    /// `private` events are visible and writable only by their owner (#3037).
    #[serde(default = "default_event_visibility")]
    pub visibility: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Series this row overrides, when it is a per-instance exception.
    #[serde(default)]
    pub recurrence_id: Option<Uuid>,
    /// Original occurrence start replaced by this override.
    #[serde(default)]
    pub recurrence_original_start: Option<DateTime<Utc>>,
    /// Timezone the times were recorded in (#3680).
    #[serde(default)]
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEventInput {
    pub calendar_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub location: Option<String>,
    #[serde(default)]
    pub attendees: Vec<String>,
    /// Kept for API compatibility. The server resolves the organizer from the
    /// authenticated caller and the mailbox, and ignores values that are not
    /// addresses — the form used to post the literal `"user"` (#3117).
    #[serde(default)]
    pub organizer: String,
    pub reminder_minutes: Option<i32>,
    pub recurrence: Option<String>,
    #[serde(default)]
    pub all_day: bool,
    /// iMIP delivery before/after a change (#3463). `"always"` sends after the
    /// write; any other value (including absent) performs the change with zero
    /// e-mail. The UI asks the organizer first and is the authority.
    #[serde(default)]
    pub notify: Option<String>,
    /// Resource calendar to book together with the event (room/equipment).
    #[serde(default)]
    pub resource_id: Option<Uuid>,
    /// `series` (default) or `instance` for a recurring event edit. Aliases
    /// keep the API forgiving while the UI sends the canonical field.
    #[serde(default, alias = "scope", alias = "edit_scope")]
    pub recurrence_scope: Option<String>,
    /// Start of the series occurrence being overridden (also accepted as
    /// `original_start`) when `recurrence_scope` is `instance`.
    #[serde(default, alias = "original_start")]
    pub recurrence_original_start: Option<DateTime<Utc>>,
    /// Timezone the submitted local times are expressed in; stored on the
    /// event as the timezone record used by the review inspector (#3680).
    #[serde(default)]
    pub timezone: Option<String>,
    /// `private` restricts the event to its owner; absent keeps `default`
    /// workspace visibility (#3037). On update, absent preserves the current
    /// visibility unless explicitly supplied.
    #[serde(default)]
    pub visibility: Option<String>,
}

/// Result of `POST /api/calendar/events/:id/notify` — what the Calendar app
/// shows as `Invitations sent: N, failed: M`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyResult {
    pub event_id: Uuid,
    pub method: String,
    pub sequence: u32,
    pub sent: usize,
    pub failed: usize,
    pub guests: usize,
    pub reason: Option<String>,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCalendarRequest {
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub timezone: Option<String>,
    #[serde(default)]
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCalendarRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub color: Option<String>,
    pub timezone: Option<String>,
    pub is_visible: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EventQuery {
    pub calendar_id: Option<Uuid>,
    pub start: Option<DateTime<Utc>>,
    pub end: Option<DateTime<Utc>>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// `DELETE /api/calendar/events/:id?notify=always` — the console's answer to
/// "send cancellation to N guests?". Absent means no e-mail (#3463).
#[derive(Debug, Clone, Deserialize, Default)]
pub struct DeleteQuery {
    pub notify: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareCalendarRequest {
    pub user_id: Option<Uuid>,
    pub email: Option<String>,
    pub permission: String,
}
