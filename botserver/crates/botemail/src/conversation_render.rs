//! Server-side HTML for the conversation list and the conversation pane
//! (#3232). No message content is ever assembled in the browser: the fragment
//! arrives grouped, sanitised and with quoted text already collapsed.
//!
//! Every label carries a `data-i18n` attribute plus its English fallback, so the
//! pane is usable without JavaScript and translated when the catalogues load.

use std::collections::HashMap;
use std::fmt::Write;
use uuid::Uuid;

use crate::conversation::{sender_label, split_quoted_html, split_quoted_text, Conversation};
use crate::conversation_labels::LabelChip;
use crate::conversation_store::{AccountRow, StoredMessage};

const ACCOUNT_COLORS: [&str; 8] = [
    "#3b82f6", "#ef4444", "#22c55e", "#f59e0b", "#8b5cf6", "#ec4899", "#06b6d4", "#84cc16",
];

pub(crate) fn color_for_index(index: usize) -> &'static str {
    match ACCOUNT_COLORS.get(index % ACCOUNT_COLORS.len()) {
        Some(color) => color,
        None => "#6b7280",
    }
}

/// Presentation of one mailbox: its label, bare address and stable colour.
#[derive(Debug, Clone)]
pub(crate) struct AccountStyle {
    pub label: String,
    pub email: String,
    pub color: String,
}

pub(crate) type AccountStyles = HashMap<Uuid, AccountStyle>;

/// Builds the styles from the account rows in query order, so a mailbox keeps
/// its colour across reloads.
pub(crate) fn styles_from(rows: &[AccountRow]) -> AccountStyles {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let style = AccountStyle {
                label: row.display_name.clone().unwrap_or_else(|| row.email.clone()),
                email: row.email.clone(),
                color: color_for_index(index).to_string(),
            };
            (row.id, style)
        })
        .collect()
}

fn escape(raw: &str) -> String {
    botsecurity_core::validation::sanitize_html(raw)
}

fn join_senders(conversation: &Conversation, self_email: &str) -> String {
    // In Sent (and in a thread where the reader replied) the caller's own
    // address repeats on every row. "Me" is shorter and matches what people
    // expect from a mail client.
    let visible: Vec<String> = conversation
        .senders
        .iter()
        .take(3)
        .map(|sender| {
            if !self_email.is_empty() && sender.eq_ignore_ascii_case(self_email) {
                "Me".to_string()
            } else {
                escape(sender)
            }
        })
        .collect();
    let mut html = visible.join(", ");
    if conversation.senders.len() > 3 {
        let extra = conversation.senders.len() - 3;
        if let Err(e) = write!(
            html,
            r#" <span class="mail-thread-more" data-i18n="mail-thread-senders-more" data-i18n-params='{{"count":{extra}}}'>+{extra} more</span>"#
        ) {
            log::warn!("Failed to render the sender overflow: {e}");
        }
    }
    html
}

fn count_span(class: &str, key: &str, fallback: &str, count: usize) -> String {
    format!(
        r#"<span class="{class}" data-i18n="{key}" data-i18n-params='{{"count":{count}}}'>{fallback}</span>"#
    )
}

fn action_buttons(conversation: &Conversation, folder: &str) -> String {
    let id = conversation.id;
    let folder = botsecurity_core::validation::sanitize_html(folder);
    let read = !conversation.is_unread();
    let read_key = if read { "mail-thread-mark-unread" } else { "mail-thread-mark-read" };
    let read_fallback = if read { "Mark unread" } else { "Mark read" };
    let read_value = if read { "false" } else { "true" };
    let flag_key = if conversation.is_flagged { "mail-thread-unstar" } else { "mail-thread-star" };
    let flag_fallback = if conversation.is_flagged { "Unstar" } else { "Star" };
    let flag_value = if conversation.is_flagged { "false" } else { "true" };

    format!(
        r##"<span class="mail-thread-actions" role="group" data-i18n-aria-label="mail-thread-actions" aria-label="Conversation actions"><button type="button" class="mail-thread-action" onclick="event.stopPropagation()" hx-post="/api/ui/email/thread/{id}/read?read={read_value}&folder={folder}" hx-target="#mail-list" hx-swap="innerHTML" data-i18n-title="{read_key}" data-i18n-aria-label="{read_key}" title="{read_fallback}" aria-label="{read_fallback}">&#9993;</button><button type="button" class="mail-thread-action" onclick="event.stopPropagation()" hx-post="/api/ui/email/thread/{id}/flag?flagged={flag_value}&folder={folder}" hx-target="#mail-list" hx-swap="innerHTML" data-i18n-title="{flag_key}" data-i18n-aria-label="{flag_key}" title="{flag_fallback}" aria-label="{flag_fallback}">&#9733;</button><button type="button" class="mail-thread-action" onclick="event.stopPropagation()" hx-post="/api/ui/email/thread/{id}/archive?folder={folder}" hx-target="#mail-list" hx-swap="innerHTML" data-i18n-title="mail-archive-thread" data-i18n-aria-label="mail-archive-thread" title="Archive conversation" aria-label="Archive conversation">&#128451;</button></span>"##
    )
}

/// A category marker: the name is always readable, the colour is decorative.
/// Only a `#rgb`/`#rrggbb` value from the catalogue is used as a colour; any
/// other stored value falls back to the identity accent (#3482).
fn label_chips_html(chips: &[LabelChip]) -> String {
    if chips.is_empty() {
        return String::new();
    }
    let mut html = String::from(r#"<span class="mail-labels">"#);
    for chip in chips {
        let candidate = chip.color.trim();
        let valid = candidate.len() == 4 || candidate.len() == 7;
        let is_hex = candidate.starts_with('#')
            && candidate[1..].chars().all(|c| c.is_ascii_hexdigit());
        let color = if valid && is_hex {
            candidate
        } else {
            "var(--id-accent)"
        };
        if let Err(e) = write!(
            html,
            r##"<span class="mail-label" style="--label-color:{color}">{}</span>"##,
            escape(&chip.name)
        ) {
            log::warn!("Failed to render a category chip: {e}");
        }
    }
    html.push_str("</span>");
    html
}

/// One row per conversation. `folder` is only a view filter: a row appears when
/// the conversation has a message in it, while the counts cover every message
/// of the conversation so the list never disagrees with the pane.
pub(crate) fn list_rows(
    conversations: &[Conversation],
    styles: &AccountStyles,
    folder: &str,
    labels: &HashMap<Uuid, Vec<LabelChip>>,
) -> String {
    let mut html = String::new();
    for conversation in conversations {
        let style = styles.get(&conversation.account_id);
        let color = style.map(|value| value.color.as_str()).unwrap_or("#6b7280");
        let account_label = escape(style.map(|value| value.label.as_str()).unwrap_or_default());
        let self_email = style.map(|value| value.email.as_str()).unwrap_or_default();
        let unread_class = if conversation.is_unread() { " unread" } else { "" };
        let attachment = if conversation.has_attachments {
            r#"<span class="mail-item-attachment" data-i18n-title="mail-has-attachment" title="Has attachments" aria-hidden="true">&#128206;</span>"#
        } else {
            ""
        };
        let flagged = if conversation.is_flagged {
            r#"<span class="mail-flag" data-i18n-title="mail-thread-starred" title="Starred" aria-hidden="true">&#9733;</span>"#
        } else {
            ""
        };
        // The row is a scan line: only meaningful counts appear, as compact
        // chips. A single-message thread needs no count at all.
        let unread_count = if conversation.unread_count > 0 {
            format!(
                r#"<span class="mail-thread-unread-count" title="{} unread">{}</span>"#,
                conversation.unread_count, conversation.unread_count
            )
        } else {
            String::new()
        };
        let count = if conversation.message_count > 1 {
            format!(
                r#"<span class="mail-thread-count" title="{} messages">{}</span>"#,
                conversation.message_count, conversation.message_count
            )
        } else {
            String::new()
        };
        let thread_id = conversation.id;
        let href = format!(
            "/api/ui/email/thread/{thread_id}?folder={}",
            escape(folder)
        );
        let date = conversation.newest_at.format("%b %d, %H:%M").to_string();
        let chips = labels
            .get(&conversation.id)
            .map(|chips| label_chips_html(chips))
            .unwrap_or_default();

        if let Err(e) = write!(
            html,
            r##"<div class="mail-item mail-item-thread{unread_class}" data-account-id="{account}" data-thread-id="{thread_id}" tabindex="0" hx-get="{href}" hx-target="#mail-content" hx-swap="innerHTML"><input type="checkbox" class="mail-item-checkbox" data-id="{thread_id}" data-kind="thread" onclick="event.stopPropagation()" data-i18n-aria-label="mail-thread-select" data-i18n-params='{{"subject":"{subject}"}}' aria-label="{subject}" /><div class="mail-header"><span class="account-dot" style="background:{color};" title="{account_label}"></span><span class="mail-from">{senders}</span><span class="mail-thread-count">{count}</span>{unread_count}<span class="mail-time">{date}</span></div><div class="mail-subject">{subject}{flagged}{attachment}</div><div class="mail-preview">{preview}</div>{chips}{actions}</div>"##,
            account = conversation.account_id,
            senders = join_senders(conversation, self_email),
            count = count,
            date = escape(&date),
            subject = escape(&conversation.subject),
            preview = escape(&conversation.preview),
            chips = chips,
            actions = action_buttons(conversation, folder),
            color = color,
            account_label = account_label,
        ) {
            log::warn!("Failed to render a conversation row: {e}");
        }
    }
    html
}

/// Renders one message: the visible body plus the quoted tail in a closed
/// `<details>`, so an answer is readable without scrolling through the question.
fn message_body(message: &StoredMessage) -> String {
    if let Some(markup) = message
        .body_html
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return render_html_body(markup);
    }
    // A message sent through the compose form keeps its HTML in `body_text`
    // (`body_html` is not filled for every provider). Escaping it showed the
    // literal tags to the reader, so markup is sanitized instead.
    let text = message.body_text.as_deref().unwrap_or_default();
    if looks_like_markup(text) {
        return render_html_body(text);
    }
    let (visible, quoted) = split_quoted_text(text);
    let mut html = format!(
        r#"<div class="mail-body-plain">{}</div>"#,
        escape(&visible)
    );
    if let Some(quoted) = quoted {
        if let Err(e) = write!(
            html,
            r#"<details class="thread-quoted"><summary data-i18n="mail-thread-show-quoted">Show quoted text</summary><div class="mail-body-plain">{}</div></details>"#,
            escape(&quoted)
        ) {
            log::warn!("Failed to render quoted text: {e}");
        }
    }
    html
}

/// True when the stored body carries markup rather than plain text.
fn looks_like_markup(raw: &str) -> bool {
    raw.contains('<') && raw.contains('>')
}

/// Safe HTML body: sanitized, with the quoted tail collapsed.
fn render_html_body(markup: &str) -> String {
    let sanitized = crate::html_body::sanitize(markup);
    let (visible, quoted) = split_quoted_html(&sanitized);
    let mut html = format!(r#"<div class="mail-body">{visible}</div>"#);
    if let Some(quoted) = quoted {
        if let Err(e) = write!(
            html,
            r#"<details class="thread-quoted"><summary data-i18n="mail-thread-show-quoted">Show quoted text</summary><div class="thread-quoted-body">{}</div></details>"#,
            crate::html_body::sanitize(&quoted)
        ) {
            log::warn!("Failed to render the quoted HTML body: {e}");
        }
    }
    html
}

/// Reply targets for the newest message of the conversation: the sender first,
/// everyone else (recipients minus this mailbox) in Cc.
fn reply_targets(message: &StoredMessage, account_email: &str) -> (String, String) {
    let mut participants: Vec<String> = Vec::new();
    for header in [
        Some(message.from_address.as_str()),
        message.to_addresses.as_deref(),
    ] {
        let Some(value) = header else { continue };
        for address in crate::address_list::bare_addresses(value) {
            if address.eq_ignore_ascii_case(account_email) {
                continue;
            }
            if !participants
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&address))
            {
                participants.push(address);
            }
        }
    }
    let primary = participants.first().cloned().unwrap_or_default();
    let cc = participants.iter().skip(1).cloned().collect::<Vec<_>>().join(", ");
    (primary, cc)
}

/// The whole conversation, oldest → newest, newest message open and every
/// quoted body collapsed.
pub(crate) fn detail_html(
    conversation: &Conversation,
    messages: &[StoredMessage],
    styles: &AccountStyles,
    folder: &str,
    labels: &[LabelChip],
    attachments: &HashMap<Uuid, Vec<crate::attachments::MailAttachment>>,
) -> String {
    if messages.is_empty() {
        return empty_state("mail-thread-empty", "No messages in this conversation");
    }
    let style = styles.get(&conversation.account_id);
    let color = style.map(|value| value.color.as_str()).unwrap_or("#6b7280");
    let account_email = style.map(|value| value.email.as_str()).unwrap_or_default();
    // Re-reading the pane is how a reply that arrived by sync joins the open
    // conversation without leaving it.
    let refresh = format!(
        r##"<button type="button" class="mail-thread-action" hx-get="/api/ui/email/thread/{id}?folder={folder}" hx-target="#mail-content" hx-swap="innerHTML" data-i18n-title="mail-thread-refresh" data-i18n-aria-label="mail-thread-refresh" title="Refresh conversation" aria-label="Refresh conversation">&#8635;</button>"##,
        id = conversation.id,
        folder = botsecurity_core::validation::sanitize_html(folder),
    );
    // Singular strings are rendered literally: the i18n catalogue carries a
    // single plural form ("{count} messages"), which would turn "1 message"
    // back into "1 messages" at runtime.
    let count = if conversation.message_count == 1 {
        r#"<span class="mail-thread-count-label">1 message</span>"#.to_string()
    } else {
        count_span(
            "mail-thread-count-label",
            "mail-thread-message-count",
            &format!("{} messages", conversation.message_count),
            conversation.message_count,
        )
    };
    // "0 unread" is noise: the separating middot is part of the unread span.
    let unread = match conversation.unread_count {
        0 => String::new(),
        1 => r#" &middot; <span class="mail-thread-unread-label">1 unread</span>"#.to_string(),
        n => format!(
            " &middot; {}",
            count_span(
                "mail-thread-unread-label",
                "mail-thread-unread-count",
                &format!("{n} unread"),
                n,
            )
        ),
    };
    let mut html = format!(
        r##"<div class="thread-view" data-thread-id="{id}" data-account-id="{account}"><div class="thread-header"><div class="thread-heading"><h2>{subject}</h2><p class="thread-meta">{count}{unread}</p>{chips}</div><div class="thread-header-actions">{refresh}{actions}</div></div>"##,
        id = conversation.id,
        account = conversation.account_id,
        subject = escape(&conversation.subject),
        count = count,
        unread = unread,
        chips = label_chips_html(labels),
        actions = action_buttons(conversation, folder),
    );

    let newest_index = messages.len().saturating_sub(1);
    for (index, message) in messages.iter().enumerate() {
        let date = message.received_at.format("%b %d, %Y %H:%M").to_string();
        let open = if index == newest_index { " open" } else { "" };
        let unread = if message.is_read { "" } else { " unread" };
        // #3502 — the answer controls sit next to the message they answer, so
        // replying to an earlier turn never needs a second look at the bottom
        // of the conversation. The capture handler in the mail app opens the
        // JSON compose modal from these data attributes.
        let (reply_to, reply_cc) = reply_targets(message, account_email);
        let in_reply_to = message
            .message_id_header
            .as_deref()
            .map(escape)
            .unwrap_or_default();
        let subject = escape(&conversation.subject);
        // #3827/#4752 — forward names and downloadable attachment buttons.
        let message_attachments: &[crate::attachments::MailAttachment] =
            attachments.get(&message.id).map_or(&[], Vec::as_slice);
        let attachment_data = crate::attachment_local::forward_attributes(
            message.has_attachments,
            message_attachments,
        );
        let attachment_block =
            crate::attachment_local::render_buttons_html(message.id, message_attachments);
        if let Err(e) = write!(
            html,
            r##"<details class="thread-message{unread}"{open} data-id="{id}"{attachment_data}><summary class="thread-msg-header"><span class="account-dot" style="background:{color};"></span><span class="thread-sender">{sender}</span><span class="thread-from text-sm text-gray">&lt;{from}&gt;</span><span class="thread-date text-sm text-gray">{date}</span></summary><div class="thread-msg-actions"><button type="button" class="thread-msg-action" data-reply-from="{reply_from}" data-reply-subject="{subject}" data-in-reply-to="{in_reply_to}" data-i18n="email-reply">Reply</button><details class="thread-more"><summary class="thread-more-toggle" data-i18n-title="mail-thread-more" data-i18n-aria-label="mail-thread-more" title="More" aria-label="More">&#8943;</summary><div class="thread-more-menu"><button type="button" data-reply-from="{reply_from}" data-reply-to="{reply_to}" data-reply-cc="{reply_cc}" data-reply-subject="{subject}" data-in-reply-to="{in_reply_to}" data-i18n="email-reply-all">Reply all</button><button type="button" data-forward-from="{reply_from}" data-forward-subject="{subject}" data-i18n="mail-thread-forward">Forward</button><button type="button" hx-post="/api/ui/email/thread/{thread}/archive?folder={folder}" hx-target="#mail-list" hx-swap="innerHTML" data-i18n="mail-thread-archive">Archive</button><button type="button" onclick="mailMoveTo('{id}')" data-i18n="mail-move-to">Move to…</button><button type="button" onclick="mailCategorize('{id}')" data-i18n="mail-categorize">Categorize…</button><button type="button" hx-delete="/api/ui/email/{id}/delete" hx-target="#mail-list" hx-swap="innerHTML" data-i18n="action-delete">Delete</button></div></details></div>{body}{attachment_block}</details>"##,
            id = message.id,
            color = color,
            sender = escape(&sender_label(&message.from_address)),
            from = escape(&message.from_address),
            date = escape(&date),
            reply_from = escape(&reply_to),
            reply_to = escape(&reply_to),
            reply_cc = escape(&reply_cc),
            subject = subject,
            in_reply_to = in_reply_to,
            thread = conversation.id,
            folder = botsecurity_core::validation::sanitize_html(folder),
            attachment_data = attachment_data,
            attachment_block = attachment_block,
            body = message_body(message),
        ) {
            log::warn!("Failed to render a conversation message: {e}");
        }
    }

    if let Some(newest) = messages.last() {
        let (to, cc) = reply_targets(newest, account_email);
        let in_reply_to = newest
            .message_id_header
            .as_deref()
            .map(escape)
            .unwrap_or_default();
        let subject = escape(&conversation.subject);
        if let Err(e) = write!(
            html,
            r##"<div class="thread-reply"><button type="button" class="btn-primary thread-reply-primary" data-reply-from="{from}" data-reply-subject="{subject}" data-in-reply-to="{in_reply_to}" data-i18n="email-reply">Reply</button><details class="thread-more thread-reply-more"><summary class="thread-more-toggle" data-i18n-title="mail-thread-more" data-i18n-aria-label="mail-thread-more" title="More actions" aria-label="More actions">&#8943;</summary><div class="thread-more-menu"><button type="button" data-reply-from="{from}" data-reply-to="{to}" data-reply-cc="{cc}" data-reply-subject="{subject}" data-in-reply-to="{in_reply_to}" data-i18n="email-reply-all">Reply all</button><button type="button" data-forward-from="{from}" data-forward-subject="{subject}" data-i18n="mail-thread-forward">Forward</button></div></details></div>"##,
            from = escape(&to),
            to = escape(&to),
            cc = escape(&cc),
        ) {
            log::warn!("Failed to render the conversation reply actions: {e}");
        }
    }

    // #3486 — the context panel resolves access again when it loads: the
    // conversation was already checked for this caller, and the panel repeats
    // the check for the related records and the assistant.
    if let Err(e) = write!(
        html,
        r##"<div class="mail-thread-context-slot" hx-get="/api/ui/email/thread/{id}/context?folder={folder}" hx-trigger="load" hx-swap="innerHTML"><div class="loading-state" role="status" aria-live="polite"><div class="spinner" aria-hidden="true"></div><span data-i18n="gb-state-loading">Loading…</span></div></div>"##,
        id = conversation.id,
        folder = botsecurity_core::validation::sanitize_html(folder),
    ) {
        log::warn!("Failed to render the conversation context slot: {e}");
    }

    html.push_str("</div>");
    html
}

pub(crate) fn empty_state(key: &str, fallback: &str) -> String {
    format!(
        r#"<div class="empty-state" role="status"><p data-i18n="{key}">{}</p></div>"#,
        escape(fallback)
    )
}

#[cfg(test)]
#[path = "conversation_render_tests.rs"]
mod tests;
