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
use crate::conversation_render::{list_rows, styles_from, AccountStyles};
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

fn escape(raw: &str) -> String {
    botsecurity_core::validation::sanitize_html(raw)
}

/// One locally composed draft (#3483). Drafts live in `email_drafts`, not in
/// the synced message cache, so the Drafts view reads them directly.
#[derive(diesel::QueryableByName)]
struct DraftRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    account_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    to_address: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    subject: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    updated_at: chrono::DateTime<chrono::Utc>,
}

fn load_local_drafts(
    pool: &crate::models::DbPool,
    user_id: Uuid,
) -> Result<Vec<DraftRow>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
    diesel::sql_query(
        "SELECT id, account_id, to_address, subject, updated_at \
         FROM email_drafts WHERE user_id = $1 \
         ORDER BY updated_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load::<DraftRow>(&mut conn)
    .map_err(|error| format!("Draft query failed: {error}"))
}

/// Rows for the Drafts view. A draft has no conversation yet, so clicking one
/// reopens the composer instead of the reading pane.
fn draft_rows_html(drafts: &[DraftRow], styles: &AccountStyles) -> String {
    use std::fmt::Write;
    let mut html = String::new();
    for draft in drafts {
        let style = styles.get(&draft.account_id);
        let color = style.map(|value| value.color.as_str()).unwrap_or("#6b7280");
        let account_label = escape(style.map(|value| value.label.as_str()).unwrap_or_default());
        let to = escape(&draft.to_address);
        let subject = match draft
            .subject
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(value) => escape(value),
            None => r#"<span data-i18n="mail-no-subject">(No subject)</span>"#.to_string(),
        };
        let date = draft.updated_at.format("%b %d, %H:%M").to_string();
        if let Err(e) = write!(
            html,
            r##"<div class="mail-item mail-item-draft" data-draft-id="{id}" data-account-id="{account}" role="button" tabindex="0" onclick="openMailDraft('{id}')" onkeydown="if(event.key==='Enter'||event.key===' '){{event.preventDefault();openMailDraft('{id}');}}"><div class="mail-header"><span class="account-dot" style="background:{color};" title="{account_label}"></span><span class="mail-from" data-i18n="mail-drafts">Drafts</span><span class="mail-time">{date}</span></div><div class="mail-subject">{subject}</div><div class="mail-preview">{to}</div></div>"##,
            id = draft.id,
            account = draft.account_id,
            color = color,
            account_label = account_label,
            date = escape(&date),
            subject = subject,
            to = to,
        ) {
            log::warn!("Failed to render a draft row: {e}");
        }
    }
    html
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
        // Spam is a real mailbox on most providers; its name varies.
        "spam" | "junk" => {
            conversation.has_folder("Spam")
                || conversation.has_folder("Junk")
                || conversation.has_folder("Junk Email")
        }
        "scheduled" => conversation.has_folder("Scheduled"),
        // The unified view is the only view that intentionally shows every
        // folder. Any other name is a local custom folder: the list must show
        // the messages filed there instead of treating the folder as empty.
        "unified" | "" => true,
        _ => conversation.has_folder(folder),
    }
}

/// Renders the conversation list for `folder`, prefixed by a stale/error banner
/// when any of the user's mailboxes failed its last sync.
pub(crate) async fn render_mail_list(
    state: &Arc<AppState>,
    user_id: Uuid,
    folder: &str,
) -> Html<String> {
    render_mail_list_filtered(state, user_id, folder, None, None).await
}

/// The same list narrowed to one category (#3482). The category names the
/// view; the conversation itself still spans every folder of the account.
pub(crate) async fn render_mail_list_filtered(
    state: &Arc<AppState>,
    user_id: Uuid,
    folder: &str,
    label: Option<&str>,
    account: Option<Uuid>,
) -> Html<String> {
    let folder = folder.to_string();
    let categories: Vec<String> = label
        .map(|value| {
            value
                .split(',')
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || {
        let messages = load_user_messages(&pool, user_id, CONVERSATION_SCAN_LIMIT)?;
        let accounts = account_rows(&pool, user_id)?;
        let labels = label_assignments(&pool, user_id)?;
        let drafts = load_local_drafts(&pool, user_id)?;
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        let health = diesel::sql_query(
            "SELECT id, email, last_sync_at, last_error FROM user_email_accounts \
             WHERE user_id = $1 AND is_active = true \
             ORDER BY is_primary DESC, created_at ASC",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load::<HealthRow>(&mut conn)
        .map_err(|error| format!("Mailbox health query failed: {error}"))?;
        Ok::<_, String>((messages, accounts, health, labels, drafts))
    })
    .await;

    let (messages, accounts, health, labels, drafts) = match loaded {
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

    // #3466 — a first mailbox needs a plain-language way in, before any
    // folder can be called empty. The action opens the account dialog.
    if accounts.is_empty() {
        return Html(
            r#"<div class="empty-state mail-setup-state" role="status"><h3 data-i18n="mail-empty-setup-title">Connect your first mailbox</h3><p data-i18n="mail-empty-setup-desc">Mail needs a mailbox to read from. Add your address and the provider's server names; the connection is tested before it is saved.</p><button type="button" class="btn-primary" onclick="openAddAccount()" data-i18n="mail-empty-setup-action">Add a mailbox</button></div>"#
                .to_string(),
        );
    }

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
    // Drafts are local rows, not synced conversations: the Drafts view must
    // show what the composer actually saved, or Save Draft looks lost.
    if folder.eq_ignore_ascii_case("drafts") {
        let mut html = state_marker(&health);
        html.push_str(&banner_html(&health, &folder));
        html.push_str(&draft_rows_html(&drafts, &styles));
        if drafts.is_empty() {
            html.push_str(&empty_state(
                "mail-state-empty-title",
                "This folder is empty",
                "mail-state-empty-desc",
                "New messages arrive here. Write one yourself if you need to start the conversation.",
            ));
        }
        return Html(html);
    }
    let category = !categories.is_empty();
    let visible: Vec<Conversation> = conversations
        .into_iter()
        .filter(|conversation| matches_view(conversation, &folder))
        // #3466 — the rail's account switch narrows the same list to one
        // mailbox instead of mixing every connected account.
        .filter(|conversation| account.map_or(true, |id| conversation.account_id == id))
        .filter(|conversation| matches_filter(conversation, &labels, &categories))
        .collect();
    let chips = by_conversation(&labels, &visible);

    let mut html = state_marker(&health);
    html.push_str(&banner_html(&health, &folder));
    // #3468 — Sent shows the estimated opens, separated from unattributed
    // activity. The rows themselves never claim a read.
    if folder.eq_ignore_ascii_case("sent") {
        let pool = state.pool.clone();
        let records = tokio::task::spawn_blocking(move || {
            crate::handlers::tracking::list_tracking_records(
                pool,
                user_id,
                crate::types::ListTrackingQuery {
                    account_id: None,
                    limit: Some(25),
                    offset: Some(0),
                    filter: None,
                },
            )
        })
        .await;
        match records {
            Ok(Ok(records)) => {
                html.push_str(&crate::handlers::tracking_views::sent_summary_html(&records))
            }
            Ok(Err(error)) => log::warn!("Sent activity summary unavailable: {error}"),
            Err(error) => log::warn!("Sent activity summary task failed: {error}"),
        }
    }
    html.push_str(&list_rows(&visible, &styles, &folder, &chips));

    if visible.is_empty() {
        if !category {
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

        let work = conversation("Work", false);
        assert!(matches_view(&work, "Work"));
        assert!(matches_view(&work, "work"));
        assert!(!matches_view(&work, "inbox"));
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
