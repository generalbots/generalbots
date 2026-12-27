use chrono::{DateTime, SecondsFormat, Utc};
use uuid::Uuid;

/// Page size used when the request does not name one. The Mail app asks for
/// this same value and keeps the returned `cursor` for the next page.
pub const DEFAULT_LIMIT: i64 = 50;
pub const MAX_LIMIT: i64 = 100;

/// Builds a case-folded SQL LIKE pattern that searches for literal user text.
/// Escape LIKE metacharacters before adding the two surrounding wildcards so
/// searches for `%`, `_` or `\\` do not unexpectedly match unrelated mail.
pub fn contains_pattern(value: &str) -> String {
    let escaped = value
        .to_lowercase()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// Stable continuation point for search results: received time plus the
/// message id, so two messages with the same timestamp keep their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchCursor {
    pub received_at: DateTime<Utc>,
    pub id: Uuid,
}

impl SearchCursor {
    pub fn encode(self) -> String {
        format!(
            "{}:{}",
            self.received_at.to_rfc3339_opts(SecondsFormat::Micros, true),
            self.id
        )
    }
}

/// Well-known mail folders accepted by the search filter. User-defined
/// IMAP/Gmail folders are also accepted when they pass `is_safe_custom_folder`.
const KNOWN_FOLDERS: &[&str] = &[
    "inbox", "sent", "sent items", "sent mail", "drafts", "draft", "archive", "archived",
    "trash", "deleted", "deleted items", "spam", "junk", "junk email", "all mail", "important",
    "starred", "flagged", "outbox", "notes", "templates",
];

/// Validates the `folder` query parameter. `None` means "no folder filter",
/// which is also the result for absent/empty/`all` input and for any value that
/// fails the allowlist. The accepted value is always bound as a SQL parameter;
/// it is never interpolated into the query text.
pub fn validate_folder(raw: Option<&str>) -> Option<String> {
    let value = match raw {
        Some(v) => v.trim(),
        None => return None,
    };
    if value.is_empty() || value.eq_ignore_ascii_case("all") {
        return None;
    }
    if KNOWN_FOLDERS.contains(&value.to_ascii_lowercase().as_str()) {
        return Some(value.to_string());
    }
    if is_safe_custom_folder(value) {
        return Some(value.to_string());
    }
    None
}

/// Conservative character allowlist for user-defined folder names. Rejects
/// quotes, statement separators, comment markers and comparison operators so
/// that a value can never alter SQL structure, even if a bind were bypassed.
fn is_safe_custom_folder(value: &str) -> bool {
    if value.len() > 128 || value.contains("--") || value.contains("/*") || value.contains("*/") {
        return false;
    }
    value.chars().all(|c| {
        c.is_alphanumeric()
            || matches!(
                c,
                ' ' | '.' | '_' | '-' | '/' | '&' | '+' | '[' | ']' | '#' | '@' | ','
            )
    })
}

/// Parses a `date_from`/`date_to` query parameter with chrono. RFC3339
/// timestamps and date-only values (UTC midnight, for backward compatibility)
/// are accepted. `None` means "no date filter", including for malformed or
/// hostile input. Parsed values are bound as `Timestamptz` SQL parameters.
pub fn parse_date_filter(raw: Option<&str>) -> Option<DateTime<Utc>> {
    let value = match raw {
        Some(v) => v.trim(),
        None => return None,
    };
    if value.is_empty() {
        return None;
    }
    match chrono::DateTime::parse_from_rfc3339(value) {
        Ok(parsed) => Some(parsed.with_timezone(&Utc)),
        Err(_) => {
            let as_midnight = format!("{value}T00:00:00Z");
            match chrono::DateTime::parse_from_rfc3339(&as_midnight) {
                Ok(parsed) => Some(parsed.with_timezone(&Utc)),
                Err(_) => None,
            }
        }
    }
}

/// Bool filters accept the agreed `true`/`false` spelling and the legacy
/// numeric `1`/`0` so an older client does not silently lose a chip.
pub fn parse_bool_filter(raw: Option<&str>) -> Option<bool> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("true") | Some("1") | Some("yes") | Some("on") => Some(true),
        Some("false") | Some("0") | Some("no") | Some("off") => Some(false),
        _ => None,
    }
}

/// Clamps the continuation page size. `None`/malformed fall back to the
/// default so a hostile `limit` cannot turn one request into a full scan.
pub fn parse_limit(raw: Option<&str>) -> i64 {
    raw.and_then(|value| value.trim().parse::<i64>().ok())
        .map(|value| value.clamp(1, MAX_LIMIT))
        .unwrap_or(DEFAULT_LIMIT)
}

/// Parses the opaque cursor emitted by `SearchCursor::encode`. A malformed
/// cursor is treated as "first page"; no caller text reaches SQL.
pub fn parse_cursor(raw: Option<&str>) -> Option<SearchCursor> {
    let value = raw?.trim();
    let (timestamp, id) = value.rsplit_once(':')?;
    let received_at = DateTime::parse_from_rfc3339(timestamp)
        .ok()?
        .with_timezone(&Utc);
    let id = Uuid::parse_str(id).ok()?;
    Some(SearchCursor { received_at, id })
}

/// Builds the search query from fixed fragments only. Every user-supplied
/// filter is a bind placeholder, so no caller input can ever change the SQL
/// structure.
///
/// Binds: $1 accounts, $2 free-text pattern, $3 folder, $4 date_from,
/// $5 date_to, $6 cursor received_at, $7 cursor id, $8 limit,
/// $9 sender pattern.
pub fn build_search_sql(has_attachment: bool, unread_only: bool) -> String {
    let mut sql = String::from(
        "SELECT id, account_id, message_id_header, in_reply_to, subject, normalized_subject, \
         from_address, to_addresses, body_text, body_html, has_attachments, folder, uid, \
         flags, is_read, is_flagged, received_at, synced_at \
         FROM email_messages \
         WHERE account_id = ANY($1) \
         AND (LOWER(subject) LIKE $2 OR LOWER(from_address) LIKE $2 \
              OR LOWER(to_addresses) LIKE $2 OR LOWER(body_text) LIKE $2) \
         AND ($3 IS NULL OR LOWER(folder) = LOWER($3)) \
         AND ($4 IS NULL OR received_at >= $4) \
         AND ($5 IS NULL OR received_at <= $5) \
         AND ($6 IS NULL OR received_at < $6 OR (received_at = $6 AND id < $7)) \
         AND ($9 IS NULL OR LOWER(from_address) LIKE $9)",
    );
    if has_attachment {
        sql.push_str(" AND has_attachments = true");
    }
    if unread_only {
        sql.push_str(" AND is_read = false");
    }
    sql.push_str(" ORDER BY received_at DESC, id DESC LIMIT $8");
    sql
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_pattern_generation() {
        let q = "hello world";
        let pat = contains_pattern(q);
        assert_eq!(pat, "%hello world%");
        assert_eq!(contains_pattern("100%_done\\"), "%100\\%\\_done\\\\%");
    }

    #[test]
    fn test_validate_folder_accepts_safe_values() {
        assert_eq!(validate_folder(Some("INBOX")), Some("INBOX".to_string()));
        assert_eq!(
            validate_folder(Some(" sent items ")),
            Some("sent items".to_string())
        );
        assert_eq!(
            validate_folder(Some("[Gmail]/Sent Mail")),
            Some("[Gmail]/Sent Mail".to_string())
        );
        assert_eq!(
            validate_folder(Some("My-Folder_2024")),
            Some("My-Folder_2024".to_string())
        );
        assert_eq!(validate_folder(Some("all")), None);
        assert_eq!(validate_folder(Some("  ")), None);
        assert_eq!(validate_folder(None), None);
    }

    #[test]
    fn test_validate_folder_rejects_injection_payloads() {
        let long = "A".repeat(200);
        for payload in [
            "' OR 1=1 --",
            "INBOX' UNION SELECT id, email FROM user_email_accounts --",
            "'; DROP TABLE email_messages; --",
            "INBOX' OR '1'='1",
            "INBOX--",
            "INBOX/*",
            "INBOX;SELECT 1",
            "INBOX\\'; --",
            "INBOX\nOR 1=1",
            long.as_str(),
        ] {
            assert_eq!(validate_folder(Some(payload)), None, "payload: {payload}");
        }
    }

    #[test]
    fn test_parse_date_filter_accepts_valid_values() {
        let from = parse_date_filter(Some("2024-01-15T10:30:00Z")).expect("rfc3339");
        assert_eq!(from.to_rfc3339(), "2024-01-15T10:30:00+00:00");
        let offset = parse_date_filter(Some("2024-01-15T10:30:00-03:00")).expect("offset");
        assert_eq!(offset.to_rfc3339(), "2024-01-15T13:30:00+00:00");
        let day = parse_date_filter(Some("2024-01-15")).expect("date only");
        assert_eq!(day.to_rfc3339(), "2024-01-15T00:00:00+00:00");
        assert!(parse_date_filter(None).is_none());
        assert!(parse_date_filter(Some("  ")).is_none());
    }

    #[test]
    fn test_parse_date_filter_rejects_injection_payloads() {
        for payload in [
            "' OR 1=1 --",
            "2024-01-01' OR '1'='1",
            "2024-01-01; DROP TABLE email_messages; --",
            "2024-01-01T00:00:00Z' UNION SELECT 1 --",
            "2024-01-01'/*",
            "not-a-date",
        ] {
            assert!(
                parse_date_filter(Some(payload)).is_none(),
                "payload: {payload}"
            );
        }
    }

    #[test]
    fn test_parse_bool_filter_accepts_agreed_and_legacy_encodings() {
        for value in ["true", "TRUE", "1", "yes", "on"] {
            assert_eq!(parse_bool_filter(Some(value)), Some(true), "{value}");
        }
        for value in ["false", "FALSE", "0", "no", "off"] {
            assert_eq!(parse_bool_filter(Some(value)), Some(false), "{value}");
        }
        assert_eq!(parse_bool_filter(Some("maybe")), None);
        assert_eq!(parse_bool_filter(None), None);
    }

    #[test]
    fn test_parse_limit_defaults_and_clamps() {
        assert_eq!(parse_limit(None), DEFAULT_LIMIT);
        assert_eq!(parse_limit(Some("25")), 25);
        assert_eq!(parse_limit(Some("0")), 1);
        assert_eq!(parse_limit(Some("1000")), MAX_LIMIT);
        assert_eq!(parse_limit(Some("wrong")), DEFAULT_LIMIT);
    }

    #[test]
    fn test_cursor_round_trip_keeps_timestamp_and_id() {
        let received_at = DateTime::parse_from_rfc3339("2024-01-15T10:30:00.123456Z")
            .expect("timestamp")
            .with_timezone(&Utc);
        let id = Uuid::parse_str("8e9d3f37-6d9f-4f2f-9d0d-9e7b46c1a5aa").expect("uuid");
        let encoded = SearchCursor { received_at, id }.encode();
        let decoded = parse_cursor(Some(&encoded)).expect("cursor");
        assert_eq!(decoded.received_at, received_at);
        assert_eq!(decoded.id, id);
        assert!(parse_cursor(Some("not-a-cursor")).is_none());
        assert!(parse_cursor(Some("2024-01-15T10:30:00Z:not-a-uuid")).is_none());
    }

    #[test]
    fn test_search_sql_has_no_embedded_filter_values() {
        // The query is assembled from fixed fragments; filter values are only
        // ever bound as placeholders, so no caller input can appear in the SQL.
        let sql = build_search_sql(false, false);
        assert!(sql.contains("account_id = ANY($1)"));
        assert!(sql.contains("LIKE $2"));
        assert!(sql.contains("LOWER(folder) = LOWER($3)"));
        assert!(sql.contains("received_at >= $4"));
        assert!(sql.contains("received_at <= $5"));
        assert!(sql.contains("received_at < $6"));
        assert!(sql.contains("id < $7"));
        assert!(sql.contains("LIMIT $8"));
        assert!(sql.contains("LOWER(from_address) LIKE $9"));
        assert!(sql.contains("ORDER BY received_at DESC, id DESC"));
        assert!(
            !sql.contains('\''),
            "SQL must not embed literal values: {sql}"
        );

        let flagged = build_search_sql(true, true);
        assert!(flagged.contains("has_attachments = true"));
        assert!(flagged.contains("is_read = false"));
    }
}
