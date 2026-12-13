//! Server-rendered conversation list and mailbox health banner (#3206, #3232).
//!
//! The list is served from the local `email_messages` cache, one row per
//! conversation (see `crate::conversation`). When the last sync of one of the
//! caller's mailboxes failed, the cache is still the best content available —
//! but it must be labelled as stale, with the account, the last successful sync
//! and the reason, instead of looking like a fresh inbox. The banner also offers
//! a retry that runs one sync pass for that account.

use axum::response::Html;
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::conversation::{build_conversations, Conversation, MessageFacts};
use crate::conversation_labels::{by_conversation, matches_filter};
use crate::conversation_render::{list_rows, styles_from};
use crate::conversation_store::{
    account_rows, label_assignments, load_user_messages, StoredMessage, CONVERSATION_SCAN_LIMIT,
};
use crate::models::AppState;

/// Sync health of one of the caller's mailboxes.
pub(crate) struct MailboxState {
    pub(crate) id: Uuid,
    pub(crate) email: String,
    pub(crate) last_sync_at: Option<String>,
    pub(crate) last_error: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct HealthRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_sync_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_error: Option<String>,
}

/// Which conversations a folder view shows. The conversation itself always
/// covers every folder of the account; the view only decides which rows appear.
fn matches_view(conversation: &Conversation, folder: &str) -> bool {
    match folder.to_ascii_lowercase().as_str() {
        "sent" => conversation.has_folder("Sent"),
        "drafts" => conversation.has_folder("Drafts"),
        "trash" => conversation.has_folder("Trash"),
        "archive" => conversation.has_folder("archive"),
        "starred" => conversation.is_flagged,
        "inbox" => conversation.has_folder("INBOX"),
        _ => true,
    }
}

/// Renders the conversation list for `folder`, prefixed by a stale/error banner
/// when any of the user's mailboxes failed its last sync.
pub(crate) async fn render_mail_list(
    state: &Arc<AppState>,
    user_id: Uuid,
    folder: &str,
) -> Html<String> {
    render_mail_list_filtered(state, user_id, folder, None).await
}

/// The same list narrowed to one category (#3482). The category names the
/// view; the conversation itself still spans every folder of the account.
pub(crate) async fn render_mail_list_filtered(
    state: &Arc<AppState>,
    user_id: Uuid,
    folder: &str,
    label: Option<&str>,
) -> Html<String> {
    let folder = folder.to_string();
    let label = label.map(str::to_string);
    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || {
        let messages = load_user_messages(&pool, user_id, CONVERSATION_SCAN_LIMIT)?;
        let accounts = account_rows(&pool, user_id)?;
        let labels = label_assignments(&pool, user_id)?;
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        let health = diesel::sql_query(
            "SELECT id, email, last_sync_at, last_error FROM user_email_accounts \
             WHERE user_id = $1 AND is_active = true \
             ORDER BY is_primary DESC, created_at ASC",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load::<HealthRow>(&mut conn)
        .map_err(|error| format!("Mailbox health query failed: {error}"))?;
        Ok::<_, String>((messages, accounts, health, labels))
    })
    .await;

    let (messages, accounts, health, labels) = match loaded {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            log::error!("Email list query error: {error}");
            return Html(empty_state(
                "mail-list-error-title",
                "Unable to load emails",
                "mail-list-error-desc",
                "There was an error. Please try again later.",
            ));
        }
        Err(error) => {
            log::error!("Email list task error: {error}");
            return Html(empty_state(
                "mail-list-error-title",
                "Unable to load emails",
                "mail-list-error-desc",
                "There was an error. Please try again later.",
            ));
        }
    };

    let health: Vec<MailboxState> = health
        .into_iter()
        .map(|row| MailboxState {
            id: row.id,
            email: row.email,
            last_sync_at: row.last_sync_at.map(|at| at.to_rfc3339()),
            last_error: row.last_error,
        })
        .collect();

    let facts: Vec<MessageFacts<'_>> = messages
        .iter()
        .map(StoredMessage::facts)
        .collect();
    let conversations = build_conversations(&facts);
    let styles = styles_from(&accounts);
    let category = label.clone().unwrap_or_default();
    let visible: Vec<Conversation> = conversations
        .into_iter()
        .filter(|conversation| matches_view(conversation, &folder))
        .filter(|conversation| matches_filter(conversation, &labels, &category))
        .collect();
    let chips = by_conversation(&labels, &visible);

    let mut html = state_marker(&health);
    html.push_str(&banner_html(&health, &folder));
    html.push_str(&list_rows(&visible, &styles, &folder, &chips));

    if visible.is_empty() {
        if category.trim().is_empty() {
            html.push_str(&empty_state(
                "mail-state-empty-title",
                "This folder is empty",
                "mail-state-empty-desc",
                "New messages arrive here. Write one yourself if you need to start the conversation.",
            ));
        } else {
            html.push_str(&empty_state(
                "mail-category-empty-title",
                "No messages carry this category",
                "mail-category-empty-desc",
                "Apply the category to a message, or choose another category in the navigation.",
            ));
        }
    }

    Html(html)
}

/// Machine-readable state of the list: always present, whether or not a mailbox
/// is failing, so a client never has to guess whether the rows are fresh. The
/// raw `last_error` stays in the row and the log; only the short reason code
/// reaches the DOM (#3230).
pub(crate) fn state_marker(accounts: &[MailboxState]) -> String {
    let stale = accounts.iter().any(|account| account.last_error.is_some());
    let last_sync = accounts
        .iter()
        .filter_map(|account| account.last_sync_at.as_deref())
        .max()
        .unwrap_or("")
        .to_string();
    let reason_code = accounts
        .iter()
        .find_map(|account| account.last_error.as_deref())
        .map(crate::mail_reason::classify)
        .map(|reason| reason.code())
        .unwrap_or("");
    format!(
        r#"<div class="mail-list-state" data-stale="{stale}" data-last-sync-at="{}" data-reason-code="{}" hidden></div>"#,
        botsecurity_core::validation::sanitize_html(&last_sync),
        botsecurity_core::validation::sanitize_html(reason_code),
    )
}

/// Banner shown above a cached list whose mailbox is currently unreachable. It
/// names the account, the last successful sync and one plain reason — never the
/// stored transport text (#3230).
pub(crate) fn banner_html(accounts: &[MailboxState], folder: &str) -> String {
    let mut html = String::new();
    for account in accounts
        .iter()
        .filter(|account| account.last_error.is_some())
    {
        let email = botsecurity_core::validation::sanitize_html(&account.email);
        let reason = account
            .last_error
            .as_deref()
            .map(crate::mail_reason::classify)
            .unwrap_or(crate::mail_reason::MailFailureReason::Unknown);
        let last_sync = match account.last_sync_at.as_deref() {
            Some(at) => botsecurity_core::validation::sanitize_html(at),
            // No successful sync yet: the catalogue already has the word.
            None => r#"<span data-i18n="mail-sync-banner-never">never</span>"#.to_string(),
        };
        use std::fmt::Write;
        if let Err(e) = write!(
            html,
            r##"<div class="mail-sync-error" role="status" aria-live="polite" data-stale="true" data-account="{}" data-account-id="{}" data-last-sync-at="{}" data-reason-code="{}"><div class="mail-sync-error-head"><strong data-i18n="mail-sync-banner-title">Mailbox could not be synced</strong><span class="mail-sync-account">{}</span></div><div class="mail-sync-error-meta"><span data-i18n="mail-sync-banner-stale">Showing the last downloaded messages.</span><span data-i18n="mail-sync-banner-last-sync">Last successful sync:</span><span class="mail-sync-last-sync">{}</span></div><p class="mail-sync-error-detail" data-i18n="{}">{}</p><button type="button" class="mail-sync-retry" hx-post="/api/email/accounts/{}/sync?folder={}" hx-target="#mail-list" hx-swap="innerHTML" data-i18n="mail-sync-banner-retry">Retry</button></div>"##,
            email,
            account.id,
            account.last_sync_at.as_deref().unwrap_or(""),
            reason.code(),
            email,
            last_sync,
            reason.message_id(),
            reason.english(),
            account.id,
            botsecurity_core::validation::sanitize_html(folder),
        ) {
            log::warn!("Failed to render the mailbox sync banner: {e}");
        }
    }
    html
}

fn empty_state(title_key: &str, title: &str, description_key: &str, description: &str) -> String {
    format!(
        r#"<div class="empty-state"><h3 data-i18n="{title_key}">{}</h3><p data-i18n="{description_key}">{}</p></div>"#,
        botsecurity_core::validation::sanitize_html(title),
        botsecurity_core::validation::sanitize_html(description),
    )
}

#[cfg(test)]
mod tests {
    use super::{banner_html, matches_view, state_marker, MailboxState};
    use crate::conversation::{build_conversations, MessageFacts};
    use uuid::Uuid;

    /// The exact row content the production run stored for the rejected mailbox.
    const RAW_ERROR: &str = "IMAP login failed: No(No { information: \"[AUTHENTICATIONFAILED] Authentication failed\", code: None })";

    fn failing() -> MailboxState {
        MailboxState {
            id: Uuid::nil(),
            email: "rodriguez@example.com".to_string(),
            last_sync_at: Some("2026-12-02T18:20:11+00:00".to_string()),
            last_error: Some(RAW_ERROR.to_string()),
        }
    }

    fn healthy() -> MailboxState {
        MailboxState {
            id: Uuid::nil(),
            email: "eric@example.com".to_string(),
            last_sync_at: Some("2026-12-04T10:00:00+00:00".to_string()),
            last_error: None,
        }
    }

    fn conversation(folder: &'static str, flagged: bool) -> crate::conversation::Conversation {
        let facts = [MessageFacts {
            id: Uuid::new_v4(),
            account_id: Uuid::nil(),
            folder,
            message_id: Some("<a@x.com>"),
            in_reply_to: None,
            references: None,
            subject: "Subject",
            normalized_subject: "Subject",
            from_address: "ana@example.com",
            body_text: Some("body"),
            received_at: chrono::Utc::now(),
            is_read: true,
            is_flagged: flagged,
            has_attachments: false,
        }];
        let mut built = build_conversations(&facts);
        assert_eq!(built.len(), 1, "one message is one conversation");
        built.remove(0)
    }

    #[test]
    fn a_folder_view_matches_the_conversation_folders() {
        let sent = conversation("Sent", false);
        assert!(matches_view(&sent, "sent"));
        assert!(!matches_view(&sent, "inbox"));
        assert!(matches_view(&sent, "unified"));
        assert!(!matches_view(&sent, "starred"));

        let starred = conversation("INBOX", true);
        assert!(matches_view(&starred, "starred"));
        assert!(matches_view(&starred, "inbox"));
        assert!(!matches_view(&starred, "archive"));
    }

    #[test]
    fn the_banner_names_the_account_the_last_sync_and_the_plain_reason() {
        let html = banner_html(&[failing()], "inbox");
        assert!(html.contains("rodriguez@example.com"), "{html}");
        assert!(
            html.contains("The mail server rejected the username or password."),
            "{html}"
        );
        assert!(html.contains("2026-12-02T18:20:11+00:00"), "{html}");
        assert!(html.contains(r#"data-stale="true""#), "{html}");
        assert!(html.contains(r#"data-reason-code="auth_failed""#), "{html}");
        assert!(
            html.contains(r#"data-account-id="00000000-0000-0000-0000-000000000000""#),
            "{html}"
        );
        assert!(html.contains("/sync?folder=inbox"), "{html}");
        assert!(html.contains(r#"role="status" aria-live="polite""#), "{html}");
    }

    /// #3230 — the debug string of the IMAP client never becomes markup.
    #[test]
    fn the_banner_never_renders_the_raw_transport_text() {
        let html = banner_html(&[failing()], "inbox");
        for leaked in ["No(No {", "information:", "AUTHENTICATIONFAILED", "code: None"] {
            assert!(!html.contains(leaked), "{leaked} leaked into {html}");
        }
    }

    #[test]
    fn a_rejected_credential_is_not_rendered_as_markup() {
        let mut account = failing();
        account.last_error = Some("<script>alert(1)</script>".to_string());
        let html = banner_html(&[account], "inbox");
        assert!(!html.contains("<script>"), "{html}");
        assert!(!html.contains("alert(1)"), "{html}");
        assert!(
            html.contains("The mailbox could not be synced."),
            "{html}"
        );
    }

    #[test]
    fn a_mailbox_that_never_synced_uses_the_catalogue_word() {
        let mut account = failing();
        account.last_sync_at = None;
        let html = banner_html(&[account], "inbox");
        assert!(
            html.contains(r#"data-i18n="mail-sync-banner-never">never"#),
            "{html}"
        );
    }

    #[test]
    fn a_healthy_account_has_no_banner() {
        assert!(banner_html(&[healthy()], "inbox").is_empty());
    }

    #[test]
    fn the_list_state_always_names_staleness_and_last_sync() {
        let stale = state_marker(&[healthy(), failing()]);
        assert!(stale.contains(r#"data-stale="true""#), "{stale}");
        assert!(
            stale.contains(r#"data-last-sync-at="2026-12-04T10:00:00+00:00""#),
            "{stale}"
        );
        assert!(stale.contains(r#"data-reason-code="auth_failed""#), "{stale}");
        assert!(!stale.contains("No(No {"), "{stale}");

        let fresh = state_marker(&[healthy()]);
        assert!(fresh.contains(r#"data-stale="false""#), "{fresh}");
        assert!(fresh.contains(r#"data-reason-code="""#), "{fresh}");
    }
}
