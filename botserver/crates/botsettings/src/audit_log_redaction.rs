//! #3577 — audit details are traceable without carrying protected content.
//!
//! The `audit_log.details` column records *what an administrator did* (the
//! action, the target type, a human-readable note). It must never become a
//! second copy of the data the action touched: webhook URLs embed delivery
//! secrets, OAuth callbacks carry codes, and a caller can paste any string into
//! a note.
//!
//! Every value written through [`crate::audit_log::record_audit_event`] (and
//! every legacy row read back) goes through [`redact_details`]. The redaction
//! is deliberately conservative and lossy in exactly three places:
//!
//! * a URL keeps only its scheme and host — the path, query and fragment are
//!   where webhook and reset tokens live;
//! * the value of a credential-shaped assignment (`token=…`, `password: …`,
//!   `api_key=…`, `signature=…`, …) is removed;
//! * a long opaque run (a JWT or an API key) is removed even without a label.
//!
//! Ordinary audit prose is preserved, so the trail still answers "who changed
//! what, when and with which result". The result is capped at
//! [`MAX_DETAILS_LEN`] characters; a note is evidence, not a payload store.

/// Hard cap for one `details` value. Keeps a pasted document out of the trail.
pub const MAX_DETAILS_LEN: usize = 512;

const CREDENTIAL_KEYS: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "pwd",
    "apikey",
    "api_key",
    "access_key",
    "accesskey",
    "access_token",
    "refresh_token",
    "private_key",
    "client_secret",
    "signature",
    "sig",
    "authorization",
    "auth",
    "cookie",
    "bearer",
    "session",
];

const REDACTED: &str = "[redacted]";
const URL_TAIL: &str = "/[redacted]";

/// Returns an audit-safe rendering of caller-supplied detail text.
#[must_use]
pub fn redact_details(details: &str) -> String {
    // The audit surface keeps the credential *key* (`token=[redacted]`) so the
    // action stays traceable; the shared diagnostics redactor (#3575) replaces
    // the whole assignment, so it is not reused here.
    let urls_removed = redact_urls(details);
    let assignments_removed = redact_credential_assignments(&urls_removed);
    let tokens_removed = redact_opaque_tokens(&assignments_removed);
    truncate(&normalise(&tokens_removed), MAX_DETAILS_LEN)
}

/// Keeps `scheme://host[:port]` and drops everything after the authority.
fn redact_urls(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = find_url_start(rest) {
        out.push_str(&rest[..start]);
        let candidate = &rest[start..];
        let end = candidate
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
            .unwrap_or(candidate.len());
        let url = &candidate[..end];
        let origin = origin(url);
        let tail = &url[origin.len()..];
        out.push_str(&origin);
        // Any path/query/fragment is replaced by one marker, including an
        // already-redacted tail, so a second pass is a no-op.
        if !tail.is_empty() {
            out.push_str(URL_TAIL);
        }
        rest = &candidate[end..];
    }
    out.push_str(rest);
    out
}

fn find_url_start(input: &str) -> Option<usize> {
    let lower = input.to_ascii_lowercase();
    match (lower.find("https://"), lower.find("http://")) {
        (Some(https), Some(http)) => Some(https.min(http)),
        (Some(https), None) => Some(https),
        (None, Some(http)) => Some(http),
        (None, None) => None,
    }
}

/// `scheme://authority`, or the unchanged value when it has no authority.
fn origin(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_string();
    };
    let after_scheme = &url[scheme_end + 3..];
    let authority_end = after_scheme
        .find(|c: char| matches!(c, '/' | '?' | '#'))
        .unwrap_or(after_scheme.len());
    format!(
        "{}{}",
        &url[..scheme_end + 3],
        &after_scheme[..authority_end]
    )
}

/// Removes the value of `key=value`, `key: value` and `"key": "value"` for
/// credential-shaped keys, keeping the key itself so the audit stays readable.
fn redact_credential_assignments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < bytes.len() {
        let key_start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'_' | b'-'))
        {
            index += 1;
        }
        if index == key_start {
            let step = input[key_start..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
            out.push_str(&input[key_start..key_start + step]);
            index += step;
            continue;
        }
        let key = &input[key_start..index];
        out.push_str(key);

        let mut separator = index;
        while separator < bytes.len() && bytes[separator].is_ascii_whitespace() {
            separator += 1;
        }
        let separator_byte = bytes.get(separator).copied();
        if !matches!(separator_byte, Some(b'=') | Some(b':')) {
            out.push_str(&input[index..separator]);
            index = separator;
            continue;
        }
        let is_credential = CREDENTIAL_KEYS
            .iter()
            .any(|candidate| key.eq_ignore_ascii_case(candidate));
        if !is_credential {
            out.push_str(&input[index..separator + 1]);
            index = separator + 1;
            continue;
        }

        let mut cursor = separator + 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let quote = bytes
            .get(cursor)
            .copied()
            .filter(|byte| matches!(byte, b'"' | b'\''));
        let value_start = if quote.is_some() { cursor + 1 } else { cursor };
        let value_end = if let Some(quote) = quote {
            input[value_start..]
                .find(quote as char)
                .map(|offset| value_start + offset)
                .unwrap_or(bytes.len())
        } else {
            input[value_start..]
                .find(|character: char| {
                    character.is_whitespace() || matches!(character, ',' | ';' | '&')
                })
                .map(|offset| value_start + offset)
                .unwrap_or(bytes.len())
        };

        out.push_str(&input[index..separator]);
        let separator_byte = bytes[separator];
        out.push(separator_byte as char);
        if let Some(quote) = quote {
            out.push(quote as char);
        } else if separator_byte == b':' {
            out.push(' ');
        }
        out.push_str(REDACTED);
        if let Some(quote) = quote {
            out.push(quote as char);
        }
        index = value_end;
        if quote.is_some() && value_end < bytes.len() {
            index = value_end + 1;
        }
    }
    out
}

/// Removes JWTs and long opaque runs (API keys, signing secrets) that appear
/// without a credential-shaped label.
fn redact_opaque_tokens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut run = String::new();
    for character in input.chars() {
        if is_token_character(character) {
            run.push(character);
            continue;
        }
        flush_run(&run, &mut out);
        run.clear();
        out.push(character);
    }
    flush_run(&run, &mut out);
    out
}

fn flush_run(run: &str, out: &mut String) {
    if run.is_empty() {
        return;
    }
    let jwt_like = run.matches('.').count() == 2
        && run.split('.').all(|part| part.len() >= 8)
        && run.len() >= 32;
    // A UUID names the actor or target; it is an identifier, not a secret.
    // Keep it so the trail stays traceable.
    let uuid_like = is_uuid_like(run);
    let opaque = !uuid_like
        && (is_known_token_prefix(run)
            || (run.len() >= 32
                && run.chars().any(|c| c.is_ascii_digit())
                && run.chars().any(|c| c.is_ascii_alphabetic())));
    if jwt_like || opaque {
        out.push_str(REDACTED);
    } else {
        out.push_str(run);
    }
}

/// Well-known credential prefixes are masked even when short (an AWS access
/// key id is 20 characters, a Slack token can be under 32).
fn is_known_token_prefix(run: &str) -> bool {
    let lower = run.to_ascii_lowercase();
    lower.starts_with("akia")
        || lower.starts_with("sk-")
        || lower.starts_with("ghp_")
        || lower.starts_with("gho_")
        || lower.starts_with("ghu_")
        || lower.starts_with("ghs_")
        || lower.starts_with("github_pat_")
        || lower.starts_with("xox")
        || lower.starts_with("gb_")
}

fn is_uuid_like(run: &str) -> bool {
    let groups: Vec<&str> = run.split('-').collect();
    groups.len() == 5
        && groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|group| group.chars().all(|character| character.is_ascii_hexdigit()))
}

fn is_token_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '+' | '/' | '=')
}

fn normalise(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_was_space = false;
    for character in input.chars() {
        let character = if character.is_control() {
            ' '
        } else {
            character
        };
        if character == ' ' {
            if last_was_space {
                continue;
            }
            last_was_space = true;
        } else {
            last_was_space = false;
        }
        out.push(character);
    }
    out.trim().to_string()
}

fn truncate(input: &str, max: usize) -> String {
    if input.chars().count() <= max {
        return input.to_string();
    }
    let kept: String = input.chars().take(max.saturating_sub(3)).collect();
    format!("{kept}...")
}

#[cfg(test)]
#[path = "audit_log_redaction_tests.rs"]
mod tests;
