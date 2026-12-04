//! Inbound scheduling replies (RFC 5546 `METHOD:REPLY`) so a guest who accepts
//! or declines in Gmail/Outlook is reflected in `calendar_event_attendees`.
//!
//! The mail crate only has to hand the raw message bytes over:
//! [`extract_calendar_parts`] finds every `text/calendar` part (recursively,
//! decoded) and [`ingest_raw_message`] parses and applies them. Scope always
//! comes from the mailbox account the caller already resolved — never from the
//! `.ics` content — so a forged `UID` cannot reach another tenant's event.

use super::*;
use botschema::calendar_event_attendees;
use icalendar::PartStat;

/// Tenant scope of the mailbox the reply arrived in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplyScope {
    pub org_id: Uuid,
    pub bot_id: Uuid,
}

/// One scheduling reply extracted from a calendar part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarReply {
    pub method: String,
    pub uid: String,
    pub attendee_email: String,
    pub attendee_name: Option<String>,
    /// Raw `PARTSTAT` value, uppercase (`ACCEPTED`, `DECLINED`, …).
    pub partstat: Option<String>,
    pub comment: Option<String>,
    pub stamp: Option<DateTime<Utc>>,
    pub sequence: Option<u32>,
}

/// Why a calendar part was not applied. Logged, never surfaced as an error page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyError {
    NotACalendar,
    NoEvent,
    UnsupportedMethod(String),
    MissingField(&'static str),
}

impl ReplyError {
    pub fn reason(&self) -> String {
        match self {
            Self::NotACalendar => "part is not a parseable VCALENDAR".to_string(),
            Self::NoEvent => "calendar carries no VEVENT".to_string(),
            Self::UnsupportedMethod(method) => format!("unsupported METHOD {method}"),
            Self::MissingField(field) => format!("missing {field}"),
        }
    }
}

/// Result of applying one reply to the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyOutcome {
    Applied {
        event_id: Uuid,
        email: String,
        status: String,
        created: bool,
    },
    /// A syntactically fine reply for an event this tenant does not own.
    UnknownUid {
        uid: String,
    },
    Ignored {
        reason: String,
    },
}

impl ReplyOutcome {
    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied { .. })
    }
}

/// Collects every `text/calendar` / `application/ics` part of a raw RFC 5322
/// message, decoded to text. An unparseable message yields an empty list.
pub fn extract_calendar_parts(raw: &[u8]) -> Vec<String> {
    let Ok(parsed) = mailparse::parse_mail(raw) else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    collect_calendar_parts(&parsed, &mut parts);
    parts
}

fn collect_calendar_parts(mail: &mailparse::ParsedMail<'_>, out: &mut Vec<String>) {
    let mimetype = mail.ctype.mimetype.to_ascii_lowercase();
    if mimetype == "text/calendar" || mimetype == "application/ics" {
        if let Ok(body) = mail.get_body() {
            if !body.trim().is_empty() {
                out.push(body);
            }
        }
        return;
    }
    for subpart in &mail.subparts {
        collect_calendar_parts(subpart, out);
    }
}

/// Turns one calendar part into a reply. Only `METHOD:REPLY` is accepted:
/// a `REQUEST` that arrives in an inbox is another organizer's invitation and
/// must not be applied as an answer.
pub fn parse_calendar_reply(raw: &str) -> Result<CalendarReply, ReplyError> {
    let calendar = raw
        .trim()
        .parse::<Calendar>()
        .map_err(|_| ReplyError::NotACalendar)?;

    let method = calendar
        .property_value("METHOD")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ReplyError::MissingField("METHOD"))?
        .to_ascii_uppercase();
    if method != "REPLY" {
        return Err(ReplyError::UnsupportedMethod(method));
    }

    let event = calendar.events().next().ok_or(ReplyError::NoEvent)?;
    let uid = event
        .get_uid()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ReplyError::MissingField("UID"))?
        .to_string();

    let attendees = event.get_attendees();
    // The replying calendar user is the ATTENDEE the client filled in; prefer
    // the one that carries PARTSTAT when a reply lists the whole guest list.
    let attendee = attendees
        .iter()
        .find(|candidate| candidate.part_stat.is_some())
        .or_else(|| attendees.first())
        .ok_or(ReplyError::MissingField("ATTENDEE"))?;

    let email = strip_mailto(&attendee.cal_address);
    if !valid_email(email) {
        return Err(ReplyError::MissingField("ATTENDEE address"));
    }

    Ok(CalendarReply {
        method,
        uid,
        attendee_email: email.to_ascii_lowercase(),
        attendee_name: attendee
            .cn
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        partstat: attendee.part_stat.map(partstat_name).map(str::to_string),
        // RFC 5545 allows several COMMENT properties, so the parser keeps
        // them in multi_properties and property_value() misses them.
        comment: event
            .property_value("COMMENT")
            .or_else(|| {
                event
                    .multi_properties()
                    .get("COMMENT")
                    .and_then(|values| values.first())
                    .map(|property| property.value())
            })
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        stamp: event.get_timestamp(),
        sequence: event
            .property_value("SEQUENCE")
            .and_then(|value| value.trim().parse::<u32>().ok()),
    })
}

fn strip_mailto(value: &str) -> &str {
    let trimmed = value.trim();
    match trimmed.get(..7) {
        Some(prefix) if prefix.eq_ignore_ascii_case("mailto:") => {
            trimmed.get(7..).unwrap_or("").trim()
        }
        _ => trimmed,
    }
}

fn partstat_name(partstat: PartStat) -> &'static str {
    match partstat {
        PartStat::NeedsAction => "NEEDS-ACTION",
        PartStat::Accepted => "ACCEPTED",
        PartStat::Declined => "DECLINED",
        PartStat::Tentative => "TENTATIVE",
        PartStat::Delegated => "DELEGATED",
        PartStat::Completed => "COMPLETED",
        PartStat::InProcess => "IN-PROCESS",
    }
}

/// Maps an RFC 5545 `PARTSTAT` onto the row status the Calendar app reads.
/// `NEEDS-ACTION` (and an absent value) means "no answer yet" — `pending`.
pub fn partstat_to_status(partstat: Option<&str>) -> Option<&'static str> {
    match partstat
        .map(|value| value.trim().to_ascii_uppercase())
        .as_deref()
    {
        Some("ACCEPTED") => Some("accepted"),
        Some("DECLINED") => Some("declined"),
        Some("TENTATIVE") => Some("tentative"),
        Some("NEEDS-ACTION") | None => Some("pending"),
        Some("DELEGATED") => Some("pending"),
        _ => None,
    }
}

/// Aggregate answer derived only from attendee rows. Never trusts email text.
pub fn aggregate_status(statuses: &[&str]) -> Option<&'static str> {
    if statuses.is_empty() {
        return None;
    }
    let count = |wanted: &str| {
        statuses
            .iter()
            .filter(|status| status.eq_ignore_ascii_case(wanted))
            .count()
    };
    if count("accepted") > 0 {
        Some("confirmed")
    } else if count("tentative") > 0 {
        Some("tentative")
    } else if count("declined") == statuses.len() {
        Some("cancelled")
    } else {
        Some("confirmed")
    }
}

/// Applies one parsed reply inside the caller's tenant scope.
///
/// An unknown `UID` is [`ReplyOutcome::UnknownUid`] — logged by the wrapper,
/// never an error, and never a cross-tenant lookup.
pub fn apply_reply(
    conn: &mut diesel::PgConnection,
    scope: ReplyScope,
    reply: &CalendarReply,
) -> ReplyOutcome {
    let Some(status) = partstat_to_status(reply.partstat.as_deref()) else {
        return ReplyOutcome::Ignored {
            reason: format!(
                "unsupported PARTSTAT {:?}",
                reply.partstat.as_deref().unwrap_or("")
            ),
        };
    };
    let Ok(event_id) = Uuid::parse_str(reply.uid.trim()) else {
        return ReplyOutcome::UnknownUid {
            uid: reply.uid.clone(),
        };
    };

    let owned = match calendar_events::table
        .filter(calendar_events::org_id.eq(scope.org_id))
        .filter(calendar_events::bot_id.eq(scope.bot_id))
        .find(event_id)
        .select(calendar_events::id)
        .first::<Uuid>(conn)
        .optional()
    {
        Ok(Some(_)) => true,
        Ok(None) => false,
        Err(error) => {
            log::warn!("Calendar reply: event lookup failed for {event_id}: {error}");
            return ReplyOutcome::Ignored {
                reason: "event lookup failed".to_string(),
            };
        }
    };
    if !owned {
        return ReplyOutcome::UnknownUid {
            uid: reply.uid.clone(),
        };
    }

    let answered_at = reply.stamp.unwrap_or_else(Utc::now);
    let updated = diesel::update(
        calendar_event_attendees::table
            .filter(calendar_event_attendees::event_id.eq(event_id))
            .filter(calendar_event_attendees::email.eq(&reply.attendee_email)),
    )
    .set((
        calendar_event_attendees::status.eq(status),
        calendar_event_attendees::rsvp_time.eq(answered_at),
        calendar_event_attendees::comment.eq(reply.comment.as_deref()),
    ))
    .execute(conn);

    let mut created = false;
    match updated {
        Ok(0) => {
            let row = EventAttendeeRecord {
                id: Uuid::new_v4(),
                event_id,
                email: reply.attendee_email.clone(),
                name: reply.attendee_name.clone(),
                status: status.to_string(),
                role: "required".to_string(),
                rsvp_time: Some(answered_at),
                comment: reply.comment.clone(),
                created_at: Utc::now(),
            };
            if let Err(error) = diesel::insert_into(calendar_event_attendees::table)
                .values(&row)
                .execute(conn)
            {
                log::warn!(
                    "Calendar reply: attendee insert failed for {} on {event_id}: {error}",
                    reply.attendee_email
                );
                return ReplyOutcome::Ignored {
                    reason: "attendee write failed".to_string(),
                };
            }
            created = true;
        }
        Ok(_) => {}
        Err(error) => {
            log::warn!(
                "Calendar reply: attendee update failed for {} on {event_id}: {error}",
                reply.attendee_email
            );
            return ReplyOutcome::Ignored {
                reason: "attendee write failed".to_string(),
            };
        }
    }

    ReplyOutcome::Applied {
        event_id,
        email: reply.attendee_email.clone(),
        status: status.to_string(),
        created,
    }
}

/// Async wrapper: applies one calendar part for a mailbox scope.
pub async fn ingest_ics(pool: &DbPool, scope: ReplyScope, ics: &str) -> ReplyOutcome {
    let reply = match parse_calendar_reply(ics) {
        Ok(reply) => reply,
        Err(error) => {
            return ReplyOutcome::Ignored {
                reason: error.reason(),
            }
        }
    };
    let pool = pool.clone();
    match tokio::task::spawn_blocking(move || {
        let mut conn = match pool.get() {
            Ok(conn) => conn,
            Err(error) => {
                return ReplyOutcome::Ignored {
                    reason: format!("database pool unavailable: {error}"),
                }
            }
        };
        apply_reply(&mut conn, scope, &reply)
    })
    .await
    {
        Ok(outcome) => outcome,
        Err(error) => ReplyOutcome::Ignored {
            reason: format!("reply task failed: {error}"),
        },
    }
}

/// The hook the mail fetch/triage path calls with the raw message bytes.
pub async fn ingest_raw_message(pool: &DbPool, scope: ReplyScope, raw: &[u8]) -> Vec<ReplyOutcome> {
    let parts = extract_calendar_parts(raw);
    let mut outcomes = Vec::with_capacity(parts.len());
    for part in parts {
        outcomes.push(ingest_ics(pool, scope, &part).await);
    }
    outcomes
}

#[cfg(test)]
#[path = "imip_reply_tests.rs"]
mod imip_reply_tests;
