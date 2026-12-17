use super::*;

/// #4427 — bounded retry key sent by the reply editor. Empty means no key;
/// anything outside the safe ASCII set is rejected instead of stored.
pub(crate) fn normalize_client_request_id(
    raw: Option<&str>,
) -> Result<Option<String>, (StatusCode, String)> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value)
            if value.len() <= 128
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')) =>
        {
            Ok(Some(value.to_string()))
        }
        Some(_) => Err((
            StatusCode::BAD_REQUEST,
            "Invalid client_request_id".to_string(),
        )),
    }
}

/// Existing comment for one logical send, scoped to both the ticket and the
/// caller-supplied retry key. The ticket row lock serializes same-ticket
/// retries before this lookup runs.
pub(crate) type RequestScopedComment = diesel::dsl::Filter<
    diesel::dsl::Filter<
        ticket_comments::table,
        diesel::dsl::Eq<ticket_comments::ticket_id, Uuid>,
    >,
    diesel::dsl::Eq<ticket_comments::client_request_id, Option<String>>,
>;

pub(crate) fn scoped_ticket_comment_request(
    ticket_id: Uuid,
    client_request_id: &str,
) -> RequestScopedComment {
    ticket_comments::table
        .filter(ticket_comments::ticket_id.eq(ticket_id))
        .filter(ticket_comments::client_request_id.eq(Some(client_request_id.to_string())))
}

/// #4427 — the first eligible public reply starts the response clock once;
/// every comment (including private notes) only advances `updated_at`. The
/// ticket row is read under `FOR UPDATE`, so the timestamp is stable when two
/// replies overlap.
pub(crate) fn ticket_timestamps_for_comment(
    ticket: &SupportTicket,
    comment_created_at: DateTime<Utc>,
    counts_as_response: bool,
    is_internal: bool,
) -> (Option<DateTime<Utc>>, DateTime<Utc>) {
    let first_response = ticket.first_response_at.or_else(|| {
        (counts_as_response && !is_internal).then_some(comment_created_at)
    });
    (
        first_response,
        ticket.updated_at.max(comment_created_at),
    )
}

/// #4427 — only an explicit `comment` activity is a public reply that can
/// start the response clock. Private notes and any other activity type stay
/// internal and never advance the SLA clock.
pub(crate) fn activity_comment_flags(activity_type: &str) -> (bool, bool) {
    if activity_type == "comment" {
        (false, true)
    } else {
        (true, false)
    }
}

#[cfg(test)]
#[path = "reply_policy_tests.rs"]
mod reply_policy_tests;
