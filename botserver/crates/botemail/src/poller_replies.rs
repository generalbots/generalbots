//! Inbound iMIP replies (#3117) for the IMAP sync worker.
//!
//! A guest who answers an invitation in Gmail/Outlook sends a separate
//! `METHOD:REPLY` message; the calendar part never reaches the attendee row on
//! its own. The poller hands every stored message that carries a calendar part
//! to this module, which applies the `PARTSTAT` with the calendar crate's
//! parser (`botcalendar::parse_calendar_reply` / `apply_reply`).
//!
//! Rules enforced here:
//!
//! * **Scope comes from the mailbox owner**, never from the `.ics` — a forged
//!   `UID` cannot reach another tenant's event, and an owner without a
//!   resolvable workspace is skipped instead of being given invented ids.
//! * **Only `METHOD:REPLY` is applied.** A `REQUEST` in an inbox is another
//!   organizer's invitation; `CANCEL` is handled by the calendar app itself.
//! * **Fail soft.** A malformed part, an unknown `UID` or a calendar write
//!   error is a log line; the mail sync never aborts because of it.
//! * **Idempotent.** `apply_reply` updates the attendee row in place (and only
//!   inserts when the guest is not on the list yet), so a repeated or re-synced
//!   message cannot duplicate the answer. The sync pass itself already skips a
//!   message whose UID/Message-ID is stored.
//!
//! Everything here is synchronous: the poller calls it from inside the blocking
//! IMAP task with the connection it already holds.

use botcalendar::{
    apply_reply, extract_calendar_parts, parse_calendar_reply, CalendarReply, ReplyOutcome,
    ReplyScope,
};
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use mailparse::ParsedMail;
use uuid::Uuid;

/// What one `text/calendar` part of a stored message turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CalendarPart {
    /// A `METHOD:REPLY` answer, ready to be applied.
    Reply(CalendarReply),
    /// A different method or an unparseable part; only logged.
    Ignored { reason: String },
}

/// Whether the MIME tree holds a calendar part at all. A message without one
/// never has its raw bytes inspected again.
pub(crate) fn has_calendar_part(mail: &ParsedMail<'_>) -> bool {
    let mimetype = mail.ctype.mimetype.to_ascii_lowercase();
    if mimetype == "text/calendar" || mimetype == "application/ics" {
        return true;
    }
    mail.subparts.iter().any(|part| has_calendar_part(part))
}

/// Splits the calendar parts of one raw message into replies to apply and parts
/// to skip. A message that is not parseable yields no parts at all.
pub(crate) fn classify_calendar_parts(raw: &[u8]) -> Vec<CalendarPart> {
    extract_calendar_parts(raw)
        .into_iter()
        .map(|part| match parse_calendar_reply(&part) {
            Ok(reply) => CalendarPart::Reply(reply),
            Err(error) => CalendarPart::Ignored {
                reason: error.reason(),
            },
        })
        .collect()
}

/// Applies every scheduling reply carried by one already-stored message.
///
/// `scope` is resolved once per sync pass from the mailbox owner; `None` means
/// the owner has no workspace yet, which is logged and treated as "nothing to
/// apply" rather than guessing a tenant. Never returns an error: the mail sync
/// must not fail because of a calendar part.
pub(crate) fn apply_message(
    conn: &mut PgConnection,
    scope: Option<ReplyScope>,
    message_id: Option<&str>,
    raw: &[u8],
) {
    let parts = classify_calendar_parts(raw);
    if parts.is_empty() {
        return;
    }
    let message_id = message_id.unwrap_or("(no Message-ID)");
    let Some(scope) = scope else {
        log::warn!(
            "Calendar reply from {message_id} not applied: the mailbox owner has \
             no resolvable workspace scope"
        );
        return;
    };

    for part in parts {
        match part {
            CalendarPart::Reply(reply) => report(message_id, &apply_reply(conn, scope, &reply)),
            CalendarPart::Ignored { reason } => {
                log::debug!("Calendar part of {message_id} not applied: {reason}");
            }
        }
    }
}

fn report(message_id: &str, outcome: &ReplyOutcome) {
    match outcome {
        ReplyOutcome::Applied {
            event_id,
            email,
            status,
            created,
        } => log::info!(
            "Calendar reply applied from {message_id}: event {event_id}, \
             {email} -> {status} (new attendee: {created})"
        ),
        ReplyOutcome::UnknownUid { uid } => {
            log::debug!("Calendar reply from {message_id} names an unknown event UID {uid}");
        }
        ReplyOutcome::Ignored { reason } => {
            log::warn!("Calendar reply from {message_id} ignored: {reason}");
        }
    }
}

/// Resolves the tenant scope of a mailbox owner: their default organization
/// binding, its first active branch and that branch's default bot — the same
/// resolution the calendar handlers use for a request's tenant. `None` when the
/// owner has no binding (guest/desktop-only account): callers skip, never
/// invent an id.
pub(crate) fn resolve_reply_scope(conn: &mut PgConnection, user_id: Uuid) -> Option<ReplyScope> {
    #[derive(diesel::QueryableByName)]
    struct ScopeRow {
        #[diesel(sql_type = SqlUuid)]
        org_id: Uuid,
        #[diesel(sql_type = SqlUuid)]
        bot_id: Uuid,
    }

    // The bot subquery mirrors `resolve_calendar_scope` (botcalendar/src/scope.rs)
    // so a reply lands in the same scope the event was written with.
    let row = diesel::sql_query(
        "SELECT b.org_id, bot.id AS bot_id \
         FROM user_organizations uo \
         JOIN branches b ON b.org_id = uo.org_id AND b.is_active = true \
         JOIN LATERAL (SELECT id FROM bots WHERE branch_id = b.id \
                       ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1) bot ON true \
         WHERE uo.user_id = $1 \
         ORDER BY uo.is_default DESC, uo.joined_at ASC, b.created_at ASC \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<ScopeRow>(conn)
    .optional()
    .ok()
    .flatten()?;

    Some(ReplyScope {
        org_id: row.org_id,
        bot_id: row.bot_id,
    })
}

#[cfg(test)]
#[path = "poller_replies_tests.rs"]
mod poller_replies_tests;
