//! Conversation grouping for the Mail app (#3232).
//!
//! A mailbox lists messages; a conversation lists *people talking*. The rules
//! here are pure so they can be tested without a database:
//!
//! * A message joins the conversation of the `In-Reply-To` parent (or, when a
//!   client omits it, the last id of `References`). Following the chain up to a
//!   message that has no parent yields one root, so a reply of a reply stays in
//!   the same conversation.
//! * A message with no header link is a root when another message answers it,
//!   otherwise it falls back to its normalised subject (`Re:`/`Fwd:` stripped).
//!   Two unrelated mails that merely share a subject therefore never merge with
//!   a header-linked conversation.
//! * Everything is scoped to one account: the same Message-ID read through two
//!   mailboxes is two conversations, never one.
//! * The conversation id is `UUIDv5(account, root-key)`: derived, not stored,
//!   so re-syncing the same messages always produces the same id.
//!
//! Folders are a view filter, not the scope: the reply a user sent lives in
//! `Sent` while the answer lives in `INBOX`, and both belong to the same
//! conversation. That is what makes a three-message exchange one thread on
//! both sides.

use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// One message as the grouping needs it. Bodies are borrowed from the caller's
/// row buffer so grouping never copies message text.
#[derive(Debug, Clone)]
pub struct MessageFacts<'a> {
    pub id: Uuid,
    pub account_id: Uuid,
    pub folder: &'a str,
    pub message_id: Option<&'a str>,
    pub in_reply_to: Option<&'a str>,
    pub references: Option<&'a str>,
    pub subject: &'a str,
    pub normalized_subject: &'a str,
    pub from_address: &'a str,
    pub body_text: Option<&'a str>,
    pub received_at: DateTime<Utc>,
    pub is_read: bool,
    pub is_flagged: bool,
    pub has_attachments: bool,
}

/// A group of messages that belong to one conversation.
#[derive(Debug, Clone)]
pub struct Conversation {
    /// `UUIDv5` of the account and the root key; stable across syncs.
    pub id: Uuid,
    pub account_id: Uuid,
    pub subject: String,
    /// Distinct senders, in the order they spoke.
    pub senders: Vec<String>,
    pub preview: String,
    /// Message ids oldest → newest.
    pub message_ids: Vec<Uuid>,
    pub message_count: usize,
    pub unread_count: usize,
    pub oldest_at: DateTime<Utc>,
    pub newest_at: DateTime<Utc>,
    /// Every folder the conversation has a message in (`INBOX`, `Sent`, …).
    pub folders: Vec<String>,
    pub is_flagged: bool,
    pub has_attachments: bool,
}

impl Conversation {
    pub fn is_unread(&self) -> bool {
        self.unread_count > 0
    }

    /// Whether this conversation has a message in `folder`. Comparison is
    /// case-insensitive because stored folders mix `INBOX` and `archive`.
    pub fn has_folder(&self, folder: &str) -> bool {
        self.folders
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(folder))
    }
}

/// Thread ids are `UUIDv5` by construction while message rows are `UUIDv4`
/// (`Uuid::new_v4` in the poller and the Sent store). Bulk endpoints accept a
/// mixed id list on that basis: a version-5 id names a whole conversation, any
/// other id names one message.
pub fn is_conversation_id(id: Uuid) -> bool {
    id.get_version_num() == 5
}

/// Scopes the grouping to one account plus the root of the header chain.
pub fn conversation_id(account_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!("mail-conversation:{account_id}:{key}").as_bytes(),
    )
}

/// Strips every reply/forward prefix so a reply of a reply still groups with
/// the original: "Re: Re: UAT" and "AW: Re: UAT" both normalise to "UAT".
pub fn normalize_subject(subject: &str) -> String {
    let mut current = subject.trim();
    loop {
        let lower = current.to_ascii_lowercase();
        let mut stripped: Option<&str> = None;
        for prefix in ["re:", "fwd:", "fw:", "aw:", "sv:"] {
            if lower.starts_with(prefix) {
                let rest = current.get(prefix.len()..).unwrap_or_default().trim_start();
                if !rest.is_empty() {
                    stripped = Some(rest);
                }
                break;
            }
        }
        match stripped {
            Some(rest) => current = rest,
            None => return current.to_string(),
        }
    }
}

/// Canonical form of a Message-ID: no angle brackets, no surrounding space and
/// lower-cased. Clients are inconsistent about case; the same id must compare
/// equal in every pass.
fn canonical_id(raw: &str) -> Option<String> {
    let id = raw
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim();
    if id.is_empty() || id.contains(char::is_whitespace) {
        return None;
    }
    Some(id.to_ascii_lowercase())
}

/// Every Message-ID in an `In-Reply-To`/`References` value. `References` is a
/// chain; the immediate parent is the last entry, which is the only one the
/// conversation root walk needs.
fn message_ids(raw: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = raw;
    while let Some(start) = rest.find('<') {
        let Some(relative_end) = rest.get(start + 1..).and_then(|value| value.find('>')) else {
            break;
        };
        if let Some(id) = rest.get(start + 1..start + 1 + relative_end).and_then(canonical_id) {
            ids.push(id);
        }
        rest = rest.get(start + 1 + relative_end + 1..).unwrap_or_default();
    }
    if ids.is_empty() {
        if let Some(id) = canonical_id(raw) {
            ids.push(id);
        }
    }
    ids
}

/// The message a reply answers: `In-Reply-To` first, then the last entry of
/// `References` (a chain whose last id is the immediate parent). The result is
/// canonical — no angle brackets, lower-cased — which is what grouping compares.
pub fn reply_parent(reply_to: Option<&str>, references: Option<&str>) -> Option<String> {
    let from_reply = reply_to.and_then(|value| message_ids(value).pop());
    from_reply.or_else(|| references.and_then(|value| message_ids(value).pop()))
}

/// The parent reference of a message: `In-Reply-To` first, then the last entry
/// of `References`. A message that quotes text without answering anything has
/// neither and becomes a root.
fn parent_id(message: &MessageFacts<'_>) -> Option<String> {
    reply_parent(message.in_reply_to, message.references)
}

/// Resolves `start` up the `In-Reply-To` chain inside one account. The returned
/// value is the root key: the id of the oldest parent that is still present, or
/// the id of a parent that has not been synced yet. Both are stable, so the
/// conversation id does not depend on sync order.
fn root_key(
    start: &str,
    messages: &[MessageFacts<'_>],
    present: &HashMap<String, usize>,
) -> String {
    let mut current = start.to_string();
    let mut visited = HashSet::new();
    for _ in 0..64 {
        if !visited.insert(current.clone()) {
            break;
        }
        let Some(index) = present.get(&current).copied() else {
            break;
        };
        let Some(message) = messages.get(index) else {
            break;
        };
        match parent_id(message) {
            Some(parent) if parent != current => current = parent,
            _ => break,
        }
    }
    format!("h:{current}")
}

/// The grouping key of one message inside its account.
fn conversation_key(
    message: &MessageFacts<'_>,
    messages: &[MessageFacts<'_>],
    present: &HashMap<String, usize>,
    referenced: &HashSet<String>,
) -> String {
    if let Some(parent) = parent_id(message) {
        return root_key(&parent, messages, present);
    }
    if let Some(own_id) = message
        .message_id
        .and_then(canonical_id)
        .filter(|id| referenced.contains(id))
    {
        // No parent of its own, but someone answers it: this message is the
        // root of a header-linked conversation.
        return format!("h:{own_id}");
    }
    // Fallback: no header link at all. Normalised subject keeps the message out
    // of every header-linked conversation, so a similar subject stays separate.
    format!("s:{}", message.normalized_subject.trim().to_ascii_lowercase())
}

/// Display label of a sender header: the display name when there is one, the
/// address otherwise. Never fails; a stored header is not correctable input.
pub fn sender_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find('<') {
        let name = trimmed
            .get(..start)
            .unwrap_or_default()
            .trim()
            .trim_matches('"')
            .trim();
        if !name.is_empty() {
            return name.to_string();
        }
    }
    trimmed.trim_matches(|c| c == '<' || c == '>').to_string()
}

fn first_line_preview(body: Option<&str>) -> String {
    let text = body.unwrap_or_default();
    // HTML-only messages store their markup in `body_text`; showing it raw
    // filled the list with `<html><head><style>…` instead of the message. The
    // preview is the visible text of the body.
    let text = if text.contains('<') {
        strip_markup(text)
    } else {
        text.to_string()
    };
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(160).collect()
}

/// Reduces an HTML body to its visible text: tags never reach the preview and
/// `head`/`style`/`script`/`title` blocks (the usual reason an HTML email
/// preview starts with CSS) are dropped whole. Entities are decoded for the
/// common cases so `&amp;` does not appear literally.
fn strip_markup(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while cursor < input.len() {
        let Some(open_offset) = input[cursor..].find('<') else {
            out.push_str(&input[cursor..]);
            break;
        };
        let open = cursor + open_offset;
        out.push_str(&input[cursor..open]);
        let Some(close_offset) = input[open..].find('>') else {
            break;
        };
        let close = open + close_offset;
        let raw_tag = &input[open + 1..close];
        let is_closing = raw_tag.starts_with('/');
        let name = raw_tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if !is_closing && matches!(name.as_str(), "head" | "style" | "script" | "title") {
            let closing = format!("</{name}");
            let lower_tail = input[close..].to_ascii_lowercase();
            if let Some(offset) = lower_tail.find(&closing) {
                let after = close + offset;
                if let Some(gt) = input[after..].find('>') {
                    cursor = after + gt + 1;
                } else {
                    cursor = input.len();
                }
                out.push(' ');
                continue;
            }
        }
        if matches!(
            name.as_str(),
            "p" | "div" | "br" | "li" | "tr" | "td" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        ) {
            out.push(' ');
        }
        cursor = close + 1;
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Groups messages into conversations, oldest message first inside each one and
/// newest conversation first. The input order does not matter.
pub fn build_conversations(messages: &[MessageFacts<'_>]) -> Vec<Conversation> {
    let mut by_account: HashMap<Uuid, Vec<usize>> = HashMap::new();
    for (index, message) in messages.iter().enumerate() {
        by_account.entry(message.account_id).or_default().push(index);
    }

    let mut conversations: Vec<Conversation> = Vec::new();

    for (account_id, mut indexes) in by_account {
        // Stable order makes the aggregation independent of the SQL order.
        indexes.sort_by(|left, right| match (messages.get(*left), messages.get(*right)) {
            (Some(a), Some(b)) => (a.received_at, a.id).cmp(&(b.received_at, b.id)),
            _ => std::cmp::Ordering::Equal,
        });

        let account_messages: Vec<MessageFacts<'_>> = indexes
            .iter()
            .filter_map(|index| messages.get(*index).cloned())
            .collect();

        let mut present: HashMap<String, usize> = HashMap::new();
        for (position, message) in account_messages.iter().enumerate() {
            if let Some(id) = message.message_id.and_then(canonical_id) {
                present.entry(id).or_insert(position);
            }
        }
        let mut referenced: HashSet<String> = HashSet::new();
        for message in &account_messages {
            if let Some(parent) = parent_id(message) {
                referenced.insert(parent);
            }
        }

        let mut groups: Vec<(String, Vec<MessageFacts<'_>>)> = Vec::new();
        let mut positions: HashMap<String, usize> = HashMap::new();
        for message in &account_messages {
            let key = conversation_key(message, &account_messages, &present, &referenced);
            match positions.get(&key).copied() {
                Some(position) => {
                    if let Some(group) = groups.get_mut(position) {
                        group.1.push(message.clone());
                    }
                }
                None => {
                    positions.insert(key.clone(), groups.len());
                    groups.push((key, vec![message.clone()]));
                }
            }
        }

        for (key, mut group) in groups {
            group.sort_by(|left, right| (left.received_at, left.id).cmp(&(right.received_at, right.id)));
            let Some(oldest) = group.first() else { continue };
            let Some(newest) = group.last() else { continue };

            let mut senders: Vec<String> = Vec::new();
            let mut folders: Vec<String> = Vec::new();
            let mut unread_count = 0usize;
            let mut is_flagged = false;
            let mut has_attachments = false;
            for message in &group {
                let sender = sender_label(message.from_address);
                if !sender.is_empty()
                    && !senders
                        .iter()
                        .any(|known| known.eq_ignore_ascii_case(&sender))
                {
                    senders.push(sender);
                }
                if !folders
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(message.folder))
                {
                    folders.push(message.folder.to_string());
                }
                if !message.is_read {
                    unread_count += 1;
                }
                is_flagged |= message.is_flagged;
                has_attachments |= message.has_attachments;
            }

            let subject = normalize_subject(oldest.subject);
            let subject = if subject.is_empty() {
                oldest.subject.to_string()
            } else {
                subject
            };

            conversations.push(Conversation {
                id: conversation_id(account_id, &key),
                account_id,
                subject,
                senders,
                preview: first_line_preview(newest.body_text),
                message_ids: group.iter().map(|message| message.id).collect(),
                message_count: group.len(),
                unread_count,
                oldest_at: oldest.received_at,
                newest_at: newest.received_at,
                folders,
                is_flagged,
                has_attachments,
            });
        }
    }

    conversations.sort_by(|left, right| {
        right
            .newest_at
            .cmp(&left.newest_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    conversations
}

/// Cuts a plain-text body at the quote marker so a mail client can hide it.
/// Recognised markers: a `>`-quoted line, Outlook's underscore separator and
/// the "On <date>, <sender> wrote:" preamble mail clients prepend.
pub fn split_quoted_text(body: &str) -> (String, Option<String>) {
    let lines: Vec<&str> = body.lines().collect();
    let mut cut: Option<usize> = None;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let quoted = trimmed.starts_with('>')
            || lower.starts_with("-----original message-----")
            || lower.starts_with("________________________________")
            || (lower.starts_with("on ") && lower.ends_with("wrote:"))
            || (lower.starts_with("em ") && lower.ends_with("escreveu:"));
        if quoted {
            cut = Some(index);
            break;
        }
    }
    match cut {
        Some(index) => {
            let visible = lines.get(..index).unwrap_or_default().join("\n");
            let quoted = lines.get(index..).unwrap_or_default().join("\n");
            (visible.trim_end().to_string(), Some(quoted))
        }
        None => (body.to_string(), None),
    }
}

/// Cuts a sanitised HTML body at the first `<blockquote` (Gmail/Outlook quote
/// the answered message that way).
pub fn split_quoted_html(body: &str) -> (String, Option<String>) {
    let lower = body.to_ascii_lowercase();
    match lower.find("<blockquote") {
        Some(index) => {
            let visible = body.get(..index).unwrap_or_default();
            let quoted = body.get(index..).unwrap_or_default();
            (visible.trim_end().to_string(), Some(quoted.to_string()))
        }
        None => (body.to_string(), None),
    }
}

#[cfg(test)]
#[path = "conversation_tests.rs"]
mod tests;
