//! iMIP (RFC 5546) invitations and the VCALENDAR (RFC 5545) they carry (#3117).
//!
//! Before this module a calendar invitation was a plain-text email with a
//! `Meeting: <title>` subject — a convention only the General Bots Mail app
//! understood. Gmail, Outlook and Apple Calendar saw text with no calendar
//! action, so a guest could neither accept nor decline and the organizer's
//! attendee rows stayed `pending` forever.
//!
//! Everything here is pure: it turns an event into the exact bytes that go into
//! the `invite.ics` part. Delivery lives in [`super::imip_send`], reply parsing
//! in [`super::imip_reply`].
//!
//! Two properties are load-bearing for external clients:
//!
//! * `UID` is the event UUID and never changes — it is what lets a client
//!   reconcile a REQUEST with a later CANCEL and what an inbound REPLY is
//!   matched against.
//! * `SEQUENCE` increases on every material change, so a client replaces its
//!   copy instead of treating the update as a second meeting.

use super::*;
use icalendar::{Alarm, Attendee, EventStatus, PartStat, Role};

/// File name of the calendar part, as required by the iMIP shape used by the
/// Mail app and expected by Gmail/Outlook when they offer Accept/Decline.
pub const ICS_FILENAME: &str = "invite.ics";

/// Stable product id — strict clients reject a VCALENDAR without one.
pub const PRODID: &str = "-//GeneralBots//Calendar//EN";

/// The UI validates and caps guests at 20 (`calendar/modules/04_invites.js`).
/// The server repeats the cap so a hand-written API call cannot turn one event
/// into an unbounded SMTP run.
pub const MAX_GUESTS: usize = 20;

/// `calendar_events.metadata` key holding the current `SEQUENCE`.
pub const METADATA_SEQUENCE: &str = "sequence";

/// `calendar_events.metadata` key holding the organizer's real address.
pub const METADATA_ORGANIZER: &str = "organizer_email";

/// Which scheduling message a VCALENDAR carries (RFC 5546 §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImipMethod {
    Request,
    Cancel,
}

impl ImipMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Request => "REQUEST",
            Self::Cancel => "CANCEL",
        }
    }

    /// `Content-Type` of the calendar part. `method` is what tells Outlook the
    /// part is a scheduling message rather than an attachment to import.
    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Request => "text/calendar; method=REQUEST; charset=utf-8",
            Self::Cancel => "text/calendar; method=CANCEL; charset=utf-8",
        }
    }

    pub fn is_cancel(self) -> bool {
        matches!(self, Self::Cancel)
    }
}

/// The real sender of the invitation — never a UUID and never the literal
/// `"user"` the event form used to post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organizer {
    pub email: String,
    pub name: Option<String>,
}

impl Organizer {
    /// Builds an organizer from an address, refusing anything that is not one.
    pub fn new(email: &str) -> Option<Self> {
        let email = email.trim();
        if !valid_email(email) {
            return None;
        }
        // RFC 5546 wants a CN on ORGANIZER/ATTENDEE; when the caller has no
        // display name, the local part keeps the property readable instead of
        // emitting a bare address (the live UAT found no CN at all).
        let email = email.to_ascii_lowercase();
        let local = email
            .split('@')
            .next()
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        Some(Self { email, name: local })
    }

    pub fn with_name(mut self, name: Option<&str>) -> Self {
        // `None` means "no better name was found", so keep the local-part
        // fallback set by `new` instead of clearing it.
        if let Some(name) = name.map(str::trim).filter(|value| !value.is_empty()) {
            self.name = Some(name.to_string());
        }
        self
    }

    /// Parses `"Name <a@b>"`, `"<a@b>"` or `"a@b"` — the three shapes an SMTP
    /// `from` or a JWT claim can take.
    pub fn from_header(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let (name, email) = match (raw.find('<'), raw.find('>')) {
            (Some(start), Some(end)) if end > start => (
                Some(raw[..start].trim().trim_matches('"')),
                raw.get(start + 1..end).unwrap_or("").trim(),
            ),
            _ => (None, raw),
        };
        Organizer::new(email).map(|organizer| organizer.with_name(name))
    }

    /// `Name <a@b>` when a display name is known, `a@b` otherwise.
    pub fn display(&self) -> String {
        match self.name.as_deref() {
            Some(name) => format!("{name} <{}>", self.email),
            None => self.email.clone(),
        }
    }
}

/// A complete, ready-to-send invitation for one event in one state.
#[derive(Debug, Clone)]
pub struct Invite {
    pub event: CalendarEvent,
    pub organizer: Organizer,
    pub method: ImipMethod,
    pub sequence: u32,
    pub guests: Vec<String>,
    pub stamp: DateTime<Utc>,
}

impl Invite {
    pub fn new(
        event: CalendarEvent,
        organizer: Organizer,
        method: ImipMethod,
        sequence: u32,
        guests: Vec<String>,
        stamp: DateTime<Utc>,
    ) -> Self {
        let guests = normalize_guests(&guests, &organizer.email);
        Self {
            event,
            organizer,
            method,
            sequence,
            guests,
            stamp,
        }
    }

    pub fn ical(&self) -> String {
        build_ical(
            &self.event,
            &self.organizer,
            self.method,
            self.sequence,
            &self.guests,
            self.stamp,
        )
    }

    pub fn subject(&self) -> String {
        match self.method {
            ImipMethod::Request => format!("Invitation: {}", self.event.title),
            ImipMethod::Cancel => format!("Cancelled: {}", self.event.title),
        }
    }

    /// `Content-Type` of the calendar part (`text/calendar; method=…`).
    pub fn mime_type(&self) -> &'static str {
        self.method.mime_type()
    }

    pub fn filename(&self) -> &'static str {
        ICS_FILENAME
    }

    /// Short plain-text body. The calendar part is the actionable content; the
    /// body only has to be readable in a client that shows text first.
    pub fn body(&self) -> String {
        let when = format!(
            "{} - {} (UTC)",
            self.event.start_time.format("%Y-%m-%d %H:%M"),
            self.event.end_time.format("%Y-%m-%d %H:%M")
        );
        let location = self
            .event
            .location
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("-");
        match self.method {
            ImipMethod::Request => format!(
                "You are invited to {}.\n\nWhen: {when}\nLocation: {location}\nOrganizer: {}\nGuests: {}\n\nOpen {ICS_FILENAME} to accept or decline in your calendar.",
                self.event.title,
                self.organizer.email,
                self.guests.join(", ")
            ),
            ImipMethod::Cancel => format!(
                "{} has been cancelled.\n\nWhen: {when}\nOrganizer: {}\n\nOpening {ICS_FILENAME} removes the event from your calendar.",
                self.event.title, self.organizer.email
            ),
        }
    }
}

/// An invitation whose organizer may still be unknown: the address is resolved
/// from the mailbox settings at delivery time when the caller had none.
#[derive(Debug, Clone)]
pub struct InviteDraft {
    pub event: CalendarEvent,
    pub organizer: Option<Organizer>,
    pub method: ImipMethod,
    pub sequence: u32,
    pub guests: Vec<String>,
    pub stamp: DateTime<Utc>,
}

impl InviteDraft {
    pub fn new(
        event: CalendarEvent,
        organizer: Option<Organizer>,
        method: ImipMethod,
        sequence: u32,
        guests: &[String],
        stamp: DateTime<Utc>,
    ) -> Self {
        let known = organizer
            .as_ref()
            .map(|value| value.email.clone())
            .unwrap_or_default();
        Self {
            event,
            organizer,
            method,
            sequence,
            guests: normalize_guests(guests, &known),
            stamp,
        }
    }

    pub fn ready(&self, organizer: Organizer) -> Invite {
        Invite::new(
            self.event.clone(),
            organizer,
            self.method,
            self.sequence,
            self.guests.clone(),
            self.stamp,
        )
    }
}

/// De-duplicates, validates and caps the guest list, dropping the organizer's
/// own address so nobody invites themselves. Mirrors `parseAttendees` in the
/// Calendar app.
pub fn normalize_guests(raw: &[String], organizer_email: &str) -> Vec<String> {
    let mut guests: Vec<String> = Vec::new();
    for candidate in raw {
        let email = candidate.trim().to_ascii_lowercase();
        if !valid_email(&email) || email == organizer_email {
            continue;
        }
        if guests.iter().any(|known| known == &email) {
            continue;
        }
        guests.push(email);
        if guests.len() >= MAX_GUESTS {
            break;
        }
    }
    guests
}

/// Current `SEQUENCE` of an event, stored in `calendar_events.metadata`.
pub fn sequence_from_metadata(metadata: &serde_json::Value) -> u32 {
    metadata
        .get(METADATA_SEQUENCE)
        .and_then(serde_json::Value::as_u64)
        .map(|value| u32::try_from(value).unwrap_or(u32::MAX))
        .unwrap_or(0)
}

/// Organizer address recorded when the event was saved, if it is a real one.
pub fn organizer_from_metadata(metadata: &serde_json::Value) -> Option<String> {
    metadata
        .get(METADATA_ORGANIZER)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| valid_email(value))
        .map(str::to_ascii_lowercase)
}

/// Writes `sequence` and (when known) the organizer address back into the
/// event's metadata object. A non-object value is replaced instead of dropped.
pub fn stamp_metadata(
    metadata: &mut serde_json::Value,
    sequence: u32,
    organizer_email: Option<&str>,
) {
    if !metadata.is_object() {
        *metadata = serde_json::json!({});
    }
    if let Some(map) = metadata.as_object_mut() {
        map.insert(METADATA_SEQUENCE.to_string(), serde_json::json!(sequence));
        if let Some(email) = organizer_email
            .map(str::trim)
            .filter(|value| valid_email(value))
        {
            map.insert(
                METADATA_ORGANIZER.to_string(),
                serde_json::json!(email.to_ascii_lowercase()),
            );
        }
    }
}

/// Serializes one complete scheduling message.
///
/// `icalendar` owns the wire format: CRLF line endings, 75-octet folding and
/// RFC 5545 text escaping. Hand-rolling those strings is what produced the
/// invalid top-level `VALARM` this replaces.
pub fn build_ical(
    event: &CalendarEvent,
    organizer: &Organizer,
    method: ImipMethod,
    sequence: u32,
    guests: &[String],
    stamp: DateTime<Utc>,
) -> String {
    let mut vevent = IcalEvent::new();
    vevent.uid(&event.id.to_string());
    vevent.timestamp(stamp);
    vevent.sequence(sequence);
    vevent.starts(event.start_time);
    vevent.ends(event.end_time);
    vevent.summary(&event.title);

    if let Some(description) = event
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        vevent.description(description);
    }
    if let Some(location) = event
        .location
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        vevent.location(location);
    }

    let mut organizer_property = Property::new("ORGANIZER", format!("mailto:{}", organizer.email));
    if let Some(name) = organizer.name.as_deref() {
        organizer_property.add_parameter("CN", name);
    }
    vevent.append_property(organizer_property.done());

    let rsvp = !method.is_cancel();
    for guest in guests {
        vevent.attendee(
            Attendee::new(format!("mailto:{guest}"))
                .role(Role::ReqParticipant)
                .partstat(PartStat::NeedsAction)
                .rsvp(rsvp),
        );
    }

    vevent.add_property("TRANSP", "OPAQUE");
    if let Some(rule) = event
        .recurrence
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        vevent.add_property("RRULE", rule);
    }

    match method {
        ImipMethod::Request => {
            vevent.status(EventStatus::Confirmed);
            if let Some(minutes) = event.reminder_minutes.filter(|value| *value > 0) {
                // RFC 5545 §3.6.6: VALARM is a nested component with ACTION and
                // TRIGGER. The old `VALARM` property made the file invalid.
                vevent.alarm(Alarm::display(
                    &event.title,
                    Duration::minutes(-i64::from(minutes)),
                ));
            }
        }
        ImipMethod::Cancel => {
            vevent.status(EventStatus::Cancelled);
        }
    }

    let mut calendar = Calendar::empty();
    calendar.append_property(Property::new("VERSION", "2.0"));
    calendar.append_property(Property::new("PRODID", PRODID));
    calendar.append_property(Property::new("CALSCALE", "GREGORIAN"));
    calendar.append_property(Property::new("METHOD", method.as_str()));
    calendar.push(vevent.done());
    calendar.done().to_string()
}

#[cfg(test)]
#[path = "imip_tests.rs"]
mod imip_tests;
