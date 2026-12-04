//! Reply headers for the Mail composer (#3206).
//!
//! A reply used to leave with `in_reply_to = ""` and the original subject, so
//! the recipient's client started a new conversation and the two users never
//! shared a thread. The rules are pure and unit-tested here:
//!
//! * `In-Reply-To` is the original `Message-ID`.
//! * `References` is the chain the original belongs to (its own `In-Reply-To`
//!   followed by the original `Message-ID`), so a reply to a reply stays in the
//!   same thread.
//! * The subject keeps its `Re:` prefix and gains one when it is missing.

use diesel::prelude::*;
use uuid::Uuid;

use crate::models::DbPool;

/// Headers to apply to one outbound reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplyHeaders {
    pub(crate) subject: String,
    pub(crate) in_reply_to: Option<String>,
    pub(crate) references: Option<String>,
}

/// The original message a reply answers, resolved server-side.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ThreadLookup {
    pub(crate) in_reply_to: Option<String>,
    /// `In-Reply-To` of the original, i.e. the earlier part of the chain.
    pub(crate) parent_in_reply_to: Option<String>,
}

/// Resolves the message a send answers.
///
/// The composer normally sends `in_reply_to`; when it does not (an older client
/// or a hand-typed `Re:` subject) the latest message with the same normalised
/// subject is used, scoped to the sending account. A failure here is logged and
/// treated as "no thread": threading must never block a send.
pub(crate) async fn resolve_thread(
    pool: &DbPool,
    account_id: Uuid,
    in_reply_to: Option<String>,
    subject: &str,
) -> ThreadLookup {
    let requested = in_reply_to
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let needs_lookup = requested.is_none() && has_reply_prefix(subject);
    if requested.is_none() && !needs_lookup {
        return ThreadLookup::default();
    }

    let pool = pool.clone();
    let subject = subject.to_string();
    let lookup = tokio::task::spawn_blocking(move || -> Result<ThreadLookup, String> {
        #[derive(diesel::QueryableByName)]
        struct ParentRow {
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            in_reply_to: Option<String>,
        }
        #[derive(diesel::QueryableByName)]
        struct MessageRow {
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            message_id_header: Option<String>,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            in_reply_to: Option<String>,
        }

        let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;

        if let Some(requested) = requested {
            let parent = diesel::sql_query(
                "SELECT in_reply_to FROM email_messages \
                 WHERE account_id = $1 AND message_id_header = $2 \
                 ORDER BY received_at DESC LIMIT 1",
            )
            .bind::<diesel::sql_types::Uuid, _>(account_id)
            .bind::<diesel::sql_types::Text, _>(&requested)
            .get_result::<ParentRow>(&mut conn)
            .optional()
            .map_err(|error| format!("Reply parent query failed: {error}"))?;
            return Ok(ThreadLookup {
                in_reply_to: Some(requested),
                parent_in_reply_to: parent.and_then(|row| row.in_reply_to),
            });
        }

        let normalized = crate::unified_inbox::normalize_subject(&subject);
        let original = diesel::sql_query(
            "SELECT message_id_header, in_reply_to FROM email_messages \
             WHERE account_id = $1 AND normalized_subject = $2 \
               AND message_id_header IS NOT NULL AND folder <> 'Sent' \
             ORDER BY received_at DESC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .bind::<diesel::sql_types::Text, _>(&normalized)
        .get_result::<MessageRow>(&mut conn)
        .optional()
        .map_err(|error| format!("Reply thread query failed: {error}"))?;

        Ok(match original {
            Some(row) => ThreadLookup {
                in_reply_to: row.message_id_header,
                parent_in_reply_to: row.in_reply_to,
            },
            None => ThreadLookup::default(),
        })
    })
    .await;

    match lookup {
        Ok(Ok(thread)) => thread,
        Ok(Err(error)) => {
            log::warn!("Reply thread lookup skipped: {error}");
            ThreadLookup::default()
        }
        Err(error) => {
            log::warn!("Reply thread lookup task failed: {error}");
            ThreadLookup::default()
        }
    }
}

/// Trims one `Message-ID` and brackets it when the client sent it bare. A value
/// carrying CR/LF is dropped: it is caller-supplied and would inject headers.
fn message_id(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.contains(['\r', '\n']) {
        return None;
    }
    if value.starts_with('<') {
        return Some(value.to_string());
    }
    // Only wrap a single id; a References chain already carries its brackets.
    if value.contains('<') || value.split_whitespace().count() > 1 {
        return Some(value.to_string());
    }
    Some(format!("<{value}>"))
}

/// Whether the subject already answers a message.
fn has_reply_prefix(subject: &str) -> bool {
    let subject = subject.trim_start();
    ["re:", "aw:", "sv:"]
        .iter()
        .any(|prefix| subject.to_ascii_lowercase().starts_with(prefix))
}

/// Builds the reply headers.
///
/// `parent_in_reply_to` is the `In-Reply-To` stored on the original message (its
/// place in the chain), if any; `references` is whatever the client already
/// supplied and wins when present.
pub(crate) fn reply_headers(
    subject: &str,
    in_reply_to: Option<&str>,
    references: Option<&str>,
    parent_in_reply_to: Option<&str>,
) -> ReplyHeaders {
    // A subject is one header line; a stored or caller value must not be able
    // to append a header.
    let subject = subject.replace(['\r', '\n'], " ");
    let subject = subject.trim();
    let in_reply_to = in_reply_to.and_then(message_id);
    let Some(original) = in_reply_to.clone() else {
        // Not a reply: keep the composer value untouched.
        return ReplyHeaders {
            subject: subject.to_string(),
            in_reply_to: None,
            references: references.and_then(message_id),
        };
    };

    let subject = if has_reply_prefix(subject) {
        subject.to_string()
    } else {
        format!("Re: {subject}")
    };

    let references = match references.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => Some(value.to_string()),
        None => match parent_in_reply_to.and_then(message_id) {
            Some(chain) => Some(format!("{chain} {original}")),
            None => Some(original.clone()),
        },
    };

    ReplyHeaders {
        subject,
        in_reply_to: Some(original),
        references,
    }
}

#[cfg(test)]
mod tests {
    use super::reply_headers;

    #[test]
    fn a_reply_carries_the_original_message_id() {
        let headers = reply_headers("UAT email", Some("<abc@x.com>"), None, None);
        assert_eq!(headers.in_reply_to.as_deref(), Some("<abc@x.com>"));
        assert_eq!(headers.references.as_deref(), Some("<abc@x.com>"));
    }

    #[test]
    fn a_reply_gains_the_re_prefix_once() {
        let first = reply_headers("UAT email", Some("<abc@x.com>"), None, None);
        assert_eq!(first.subject, "Re: UAT email");

        let second = reply_headers("Re: UAT email", Some("<abc@x.com>"), None, None);
        assert_eq!(second.subject, "Re: UAT email");

        let uppercase = reply_headers("RE: UAT email", Some("<abc@x.com>"), None, None);
        assert_eq!(uppercase.subject, "RE: UAT email");
    }

    #[test]
    fn a_bare_message_id_is_bracketed() {
        let headers = reply_headers("Hi", Some("abc@x.com"), None, None);
        assert_eq!(headers.in_reply_to.as_deref(), Some("<abc@x.com>"));
    }

    #[test]
    fn references_keep_the_chain_of_the_original() {
        let headers = reply_headers(
            "Re: Hi",
            Some("<second@x.com>"),
            None,
            Some("<first@x.com>"),
        );
        assert_eq!(
            headers.references.as_deref(),
            Some("<first@x.com> <second@x.com>")
        );
    }

    #[test]
    fn client_references_win_over_the_derived_chain() {
        let headers = reply_headers(
            "Re: Hi",
            Some("<second@x.com>"),
            Some("<first@x.com> <second@x.com> <third@x.com>"),
            Some("<first@x.com>"),
        );
        assert_eq!(
            headers.references.as_deref(),
            Some("<first@x.com> <second@x.com> <third@x.com>")
        );
    }

    #[test]
    fn a_caller_value_cannot_inject_a_header() {
        let headers = reply_headers(
            "Re: Hi\r\nBcc: victim@x.com",
            Some("<second@x.com>"),
            None,
            None,
        );
        assert!(!headers.subject.contains('\r'));
        assert!(!headers.subject.contains('\n'));

        let injected = reply_headers("Re: Hi", Some("<a@x.com>\r\nBcc: victim@x.com"), None, None);
        assert!(injected.in_reply_to.is_none());
    }

    #[test]
    fn an_original_message_is_not_turned_into_a_reply() {
        let headers = reply_headers("UAT email", None, None, None);
        assert_eq!(headers.subject, "UAT email");
        assert!(headers.in_reply_to.is_none());
        assert!(headers.references.is_none());
    }
}
