//! Rust port of #3212 Mail iMIP invitation parser fixtures and source checks.

use regex::Regex;

use super::support::compiled_regex;
use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub struct Invite {
    pub event_id: String,
    pub title: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Shape {
    pub kind: String,
    pub ics: String,
}

fn b64url_alphabet(index: u8) -> Option<u8> {
    match index {
        b'A'..=b'Z' => Some(index - b'A'),
        b'a'..=b'z' => Some(index - b'a' + 26),
        b'0'..=b'9' => Some(index - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

fn b64url_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let remaining = bytes.len() - index;
        let b0 = bytes[index] as u32;
        let b1 = if remaining > 1 { bytes[index + 1] as u32 } else { 0 };
        let b2 = if remaining > 2 { bytes[index + 2] as u32 } else { 0 };
        let combined = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((combined >> 18) & 63) as usize] as char);
        out.push(TABLE[((combined >> 12) & 63) as usize] as char);
        if remaining > 1 {
            out.push(TABLE[((combined >> 6) & 63) as usize] as char);
        }
        if remaining > 2 {
            out.push(TABLE[(combined & 63) as usize] as char);
        }
        index += 3;
    }
    out
}

fn b64url_decode(value: &str) -> Option<Vec<u8>> {
    let mut accum = 0u32;
    let mut bits = 0u32;
    let mut out = Vec::new();
    for byte in value.bytes() {
        if byte == b'=' {
            continue;
        }
        let sextet = b64url_alphabet(byte)? as u32;
        accum = (accum << 6) | sextet;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((accum >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

pub fn invitation_shape(subject: &str, attachment_names: &[&str]) -> Option<Shape> {
    let title = subject.trim();
    let ics_re = compiled_regex(r"(?i)\.ics$", "ics regex");
    let ics = attachment_names
        .iter()
        .find(|name| ics_re.is_match(name))
        .map(|name| (*name).to_string())
        .unwrap_or_default();
    let matches = |pattern: &str| -> bool {
        Regex::new(pattern)
            .map(|regex| regex.is_match(title))
            .unwrap_or(false)
    };
    if matches(r"(?i)^invitation:") {
        return if ics.is_empty() {
            None
        } else {
            Some(Shape { kind: "imip".to_string(), ics })
        };
    }
    if matches(r"(?i)^cancelled:") {
        return if ics.is_empty() {
            None
        } else {
            Some(Shape { kind: "cancelled".to_string(), ics })
        };
    }
    if matches(r"(?i)^meeting:") {
        return Some(Shape { kind: "meeting".to_string(), ics: String::new() });
    }
    None
}

pub fn parse_invite_ics(raw: &str) -> Option<Invite> {
    let unfold = compiled_regex(r"\r?\n[ \t]", "unfold regex");
    let text = unfold.replace_all(raw, "").into_owned();
    let property = |name: &str| -> String {
        let pattern = format!(r"(?im)^{}[^:\r\n]*:(.+)$", regex::escape(name));
        Regex::new(&pattern)
            .ok()
            .and_then(|regex| regex.captures(&text))
            .map(|capture| capture[1].trim().to_string())
            .unwrap_or_default()
    };
    if property("METHOD").to_uppercase() != "REQUEST" {
        return None;
    }
    let uid = property("UID");
    let uuid_re = compiled_regex(
        r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$", "uuid regex");
    if !uuid_re.is_match(&uid) {
        return None;
    }
    Some(Invite {
        event_id: uid.to_lowercase(),
        title: property("SUMMARY"),
    })
}

pub fn signed_in_address(token: &str, accounts: &[(&str, bool)]) -> String {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() > 1 {
        if let Some(bytes) = b64url_decode(parts[1]) {
            let text = String::from_utf8_lossy(&bytes);
            if let Ok(claims) = serde_json::from_str::<Value>(&text) {
                let claim = claims
                    .get("email")
                    .and_then(Value::as_str)
                    .or_else(|| claims.get("preferred_username").and_then(Value::as_str))
                    .unwrap_or("");
                if !claim.is_empty() {
                    return claim.trim().to_lowercase();
                }
            }
        }
    }
    let chosen = accounts
        .iter()
        .find(|(_, primary)| *primary)
        .or_else(|| accounts.first());
    chosen.map(|(email, _)| email.trim().to_lowercase()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::support::load;
    use super::*;

    fn request_ics() -> String {
        [
            "BEGIN:VCALENDAR",
            "VERSION:2.0",
            "PRODID:-//GeneralBots//Calendar//EN",
            "METHOD:REQUEST",
            "BEGIN:VEVENT",
            "UID:6e4cd713-bc85-49ca-bf0e-45d03c0aa87b",
            "SUMMARY:Quarterly review",
            "DTSTART:20261205T150000Z",
            "ATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:eric@example.com",
            "END:VEVENT",
            "END:VCALENDAR",
        ]
        .join("\r\n")
    }

    #[test]
    fn imip_invitation_parser_offline_regression() {
        let source = load("botui/ui/suite/mail/modules/05_init_extras.js");
        assert!(source.contains("window.GBMailInvites"), "module must expose window.GBMailInvites");
        assert!(source.contains("invitationShape:"), "exposes invitationShape");
        assert!(source.contains("parseInviteIcs:"), "exposes parseInviteIcs");

        let request = request_ics();
        let imip = invitation_shape("Invitation: Quarterly review", &["invite.ics"]);
        assert_eq!(imip, Some(Shape { kind: "imip".into(), ics: "invite.ics".into() }),
            "REQUESTS: iMIP shape detected");

        let Some(parsed) = parse_invite_ics(&request) else {
            assert!(false, "METHOD:REQUEST must parse");
            return;
        };
        assert_eq!(parsed.event_id, "6e4cd713-bc85-49ca-bf0e-45d03c0aa87b", "UID is the event id");
        assert_eq!(parsed.title, "Quarterly review", "SUMMARY becomes the title");

        let folded = request.replace(
            "UID:6e4cd713-bc85-49ca-bf0e-45d03c0aa87b",
            "UID:6e4cd713-bc85-49ca-bf0e-\r\n 45d03c0aa87b",
        );
        assert_eq!(
            parse_invite_ics(&folded).map(|invite| invite.event_id),
            Some(parsed.event_id.clone()),
            "folded UID unfolds"
        );

        assert_eq!(invitation_shape("Invitation: Quarterly review", &[]), None,
            "an Invitation: subject with no .ics part is not actionable");
        assert_eq!(invitation_shape("Lunch?", &["invite.ics"]), None,
            "a random message carrying an .ics attachment is not an invitation");
        assert_eq!(
            invitation_shape("Cancelled: Quarterly review", &["invite.ics"]),
            Some(Shape { kind: "cancelled".into(), ics: "invite.ics".into() }),
            "cancellations are recognised and get no RSVP"
        );

        let reply = request
            .replace("METHOD:REQUEST", "METHOD:REPLY")
            .replace("PARTSTAT=NEEDS-ACTION", "PARTSTAT=ACCEPTED");
        assert_eq!(parse_invite_ics(&reply), None, "METHOD:REPLY is refused");
        assert_eq!(
            parse_invite_ics(&request.replace("METHOD:REQUEST", "METHOD:CANCEL")),
            None,
            "METHOD:CANCEL is refused"
        );
        assert_eq!(
            parse_invite_ics(&request.replace(&parsed.event_id, "not-a-uuid")),
            None,
            "a UID that is not one of our event ids is refused"
        );

        assert_eq!(
            invitation_shape("Meeting: Planning sync", &[]),
            Some(Shape { kind: "meeting".into(), ics: String::new() }),
            "legacy Meeting: shape still recognised"
        );

        let header = b64url_encode(br#"{"alg":"HS256"}"#);
        let payload = b64url_encode(br#"{"email":"Eric@Example.com","sub":"u2"}"#);
        let token = format!("{header}.{payload}.sig");
        assert_eq!(
            signed_in_address(&token, &[]),
            "eric@example.com",
            "RSVP identity comes from the JWT email claim, lower-cased"
        );
        assert_eq!(
            signed_in_address("", &[("Fallback@Example.com", true)]),
            "fallback@example.com",
            "RSVP identity falls back to the primary account"
        );
    }
}
