//! The Mail navigation rail (#3466 / #3482): system folders, local folders
//! and their unread counts, rendered server-side so the rail is usable
//! without JavaScript.
//!
//! Each row carries `data-folder`, the count chips, the current-view state
//! (`aria-current="page"`) and — for a local folder — the `data-custom` marker
//! that enables Rename / Remove. Labels carry their colour and text so a
//! category is never a colour dot alone.

use axum::response::Html;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState};

/// A folder the protocol owns. The rail always shows these, in this order.
struct SystemFolder {
    id: &'static str,
    label_key: &'static str,
    label: &'static str,
    icon: &'static str,
    href: &'static str,
}

const SYSTEM: [SystemFolder; 8] = [
    SystemFolder {
        id: "inbox",
        label_key: "email-inbox",
        label: "Inbox",
        icon: r#"<polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/><path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>"#,
        href: "/api/ui/email/list?folder=inbox",
    },
    SystemFolder {
        id: "starred",
        label_key: "email-starred",
        label: "Starred",
        icon: r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#,
        href: "/api/ui/email/list?folder=starred",
    },
    SystemFolder {
        id: "drafts",
        label_key: "email-drafts",
        label: "Drafts",
        icon: r#"<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/>"#,
        href: "/api/ui/email/list?folder=drafts",
    },
    SystemFolder {
        id: "sent",
        label_key: "email-sent",
        label: "Sent",
        icon: r#"<line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/>"#,
        href: "/api/ui/email/list?folder=sent",
    },
    SystemFolder {
        id: "tracking",
        label_key: "email-tracking",
        label: "Tracking",
        icon: r#"<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/>"#,
        href: "/api/ui/email/tracking",
    },
    SystemFolder {
        id: "archive",
        label_key: "email-archive",
        label: "Archive",
        icon: r#"<polyline points="21 8 21 21 3 21 3 8"/><rect x="1" y="3" width="22" height="5"/><line x1="10" y1="12" x2="14" y2="12"/>"#,
        href: "/api/ui/email/list?folder=archive",
    },
    SystemFolder {
        id: "spam",
        label_key: "email-spam",
        label: "Spam",
        icon: r#"<path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/><line x1="12" y1="9" x2="12" y2="13"/><line x1="12" y1="17" x2="12.01" y2="17"/>"#,
        href: "/api/ui/email/list?folder=spam",
    },
    SystemFolder {
        id: "trash",
        label_key: "email-trash",
        label: "Trash",
        icon: r#"<polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#,
        href: "/api/ui/email/list?folder=trash",
    },
];

struct FolderCount {
    /// The spelling the mailbox itself uses, so a custom folder keeps its case.
    name: String,
    total: i64,
    unread: i64,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    folder: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    total: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    unread: i64,
}

#[derive(diesel::QueryableByName)]
struct CatalogueRow {
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    folder_name: String,
}

/// Counts per folder for the caller, keyed case-insensitively.
fn folder_counts(
    pool: &crate::models::DbPool,
    user_id: Uuid,
) -> Result<(HashMap<String, FolderCount>, Vec<String>), String> {
    let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
    let rows: Vec<CountRow> = diesel::sql_query(
        "SELECT m.folder AS folder, COUNT(*) AS total, \
                COUNT(*) FILTER (WHERE COALESCE(m.is_read, false) = false) AS unread \
         FROM email_messages m \
         JOIN user_email_accounts a ON a.id = m.account_id \
         WHERE a.user_id = $1 \
         GROUP BY m.folder",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load(&mut conn)
    .map_err(|e| format!("Folder counts query failed: {e}"))?;
    let mut counts: HashMap<String, FolderCount> = HashMap::new();
    for row in rows {
        counts.insert(
            row.folder.to_ascii_lowercase(),
            FolderCount {
                name: row.folder,
                total: row.total,
                unread: row.unread,
            },
        );
    }
    // Locally composed drafts live in `email_drafts`; count them with the
    // synced Drafts mail so the badge matches the Drafts view.
    #[derive(diesel::QueryableByName)]
    struct DraftCount {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let local_drafts: DraftCount = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM email_drafts WHERE user_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result(&mut conn)
    .map_err(|e| format!("Draft count query failed: {e}"))?;
    if local_drafts.count > 0 {
        match counts.get_mut("drafts") {
            Some(existing) => existing.total += local_drafts.count,
            None => {
                counts.insert(
                    "drafts".to_string(),
                    FolderCount {
                        name: "Drafts".to_string(),
                        total: local_drafts.count,
                        unread: 0,
                    },
                );
            }
        }
    }
    let catalogue: Vec<CatalogueRow> = diesel::sql_query(
        "SELECT f.folder_name FROM email_folders f \
         JOIN user_email_accounts a ON a.id = f.account_id \
         WHERE a.user_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load(&mut conn)
    .map_err(|e| format!("Folder catalogue query failed: {e}"))?;
    let system: Vec<String> = SYSTEM.iter().map(|f| f.id.to_string()).collect();
    let mut custom: Vec<String> = Vec::new();
    for row in catalogue {
        let key = row.folder_name.to_ascii_lowercase();
        if system.contains(&key) {
            continue;
        }
        if !custom.iter().any(|known| known.eq_ignore_ascii_case(&row.folder_name)) {
            custom.push(row.folder_name);
        }
    }
    for (key, count) in &counts {
        if system.contains(key) {
            continue;
        }
        if custom.iter().any(|known| known.eq_ignore_ascii_case(key)) {
            continue;
        }
        custom.push(count.name.clone());
    }
    custom.sort_by_key(|name| name.to_ascii_lowercase());
    Ok((counts, custom))
}

/// Query-string safe folder value: the name is a single visible path
/// segment, so only reserved characters need escaping.
fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                use std::fmt::Write;
                if let Err(e) = write!(out, "%{byte:02X}") {
                    log::warn!("Failed to encode a folder name: {e}");
                }
            }
        }
    }
    out
}

fn escape(raw: &str) -> String {
    botsecurity_core::validation::sanitize_html(raw)
}

fn count_chips(count: Option<&FolderCount>) -> String {
    match count {
        Some(count) if count.unread > 0 => format!(
            r##"<span class="folder-badge unread" data-i18n-aria-label="mail-folder-unread-count" data-i18n-params='{{"count":{}}}' aria-label="{} unread">{}</span>"##,
            count.unread, count.unread, count.unread
        ),
        Some(count) if count.total > 0 => {
            format!(r#"<span class="folder-badge">{}</span>"#, count.total)
        }
        _ => String::new(),
    }
}

fn folder_row(
    folder: &str,
    label_key: Option<&str>,
    label: &str,
    icon: &str,
    href: &str,
    count: Option<&FolderCount>,
    current: &str,
    custom: bool,
) -> String {
    let is_current = folder.eq_ignore_ascii_case(current);
    let active = if is_current { " active" } else { "" };
    let current_attr = if is_current { r#" aria-current="page""# } else { "" };
    let i18n = match label_key {
        Some(key) => format!(r#" data-i18n="{key}""#),
        None => String::new(),
    };
    let custom_attr = if custom { r#" data-custom="1""# } else { "" };
    format!(
        r##"<button type="button" class="nav-item{active}" data-folder="{folder}"{custom_attr}{current_attr} hx-get="{href}" hx-target="#mail-list" hx-swap="innerHTML"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">{icon}</svg><span class="nav-label"{i18n}>{label}</span>{chips}</button>"##,
        folder = escape(folder),
        href = escape(href),
        label = escape(label),
        chips = count_chips(count),
    )
}

/// Renders the rail rows. `current` is the folder the list is showing, so the
/// reader always sees which mailbox is open.
pub fn folder_nav_html(
    counts: &HashMap<String, FolderCount>,
    custom: &[String],
    current: &str,
) -> String {
    use std::fmt::Write;
    let mut html = String::from(
        r#"<button type="button" class="mail-folder-new" data-mail-folder-create data-i18n="mail-folder-new">New folder</button><div class="mail-folder-group" role="group" aria-label="Mailboxes" data-i18n-aria-label="mail-folders-aria">"#,
    );
    for folder in &SYSTEM {
        html.push_str(&folder_row(
            folder.id,
            Some(folder.label_key),
            folder.label,
            folder.icon,
            folder.href,
            counts.get(folder.id),
            current,
            false,
        ));
    }
    html.push_str("</div>");
    if custom.is_empty() {
        return html;
    }
    html.push_str(
        r#"<div class="mail-folder-group" role="group" data-i18n-aria-label="mail-folders-title" aria-label="Your folders">"#,
    );
    html.push_str(
        r#"<p class="mail-folder-title" data-i18n="mail-folders-title">Your folders</p>"#,
    );
    for name in custom {
        let href = format!("/api/ui/email/list?folder={}", encode_query(name));
        let is_current = name.eq_ignore_ascii_case(current);
        let active = if is_current { " active" } else { "" };
        let current_attr = if is_current {
            r#" aria-current="page""#
        } else {
            ""
        };
        let chips = count_chips(counts.get(&name.to_ascii_lowercase()));
        if let Err(e) = write!(
            html,
            r##"<div class="nav-row" data-folder="{}"><button type="button" class="nav-item{active}" data-folder="{}" data-custom="1"{current_attr} hx-get="{}" hx-target="#mail-list" hx-swap="innerHTML"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg><span class="nav-label">{}</span>{chips}</button><button type="button" class="folder-menu-btn" data-folder-menu="{}" data-i18n-title="mail-folder-actions" data-i18n-aria-label="mail-folder-actions" title="Folder actions" aria-label="Folder actions">&#8943;</button></div>"##,
            escape(name),
            escape(name),
            escape(&href),
            escape(name),
            escape(name),
        ) {
            log::warn!("Failed to render a custom folder row: {e}");
        }
    }
    html.push_str("</div>");
    html
}

pub async fn list_folders_htmx(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> impl axum::response::IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return Html(
                r#"<div class="nav-item nav-hint" role="status"><span data-i18n="mail-thread-signin-required">Sign in to change this conversation</span></div>"#
                    .to_string(),
            )
        }
    };
    let current = params
        .get("folder")
        .cloned()
        .unwrap_or_else(|| "inbox".to_string());
    let pool = state.pool.clone();
    let rendered = tokio::task::spawn_blocking(move || {
        let (counts, custom) = folder_counts(&pool, user_id)?;
        Ok::<_, String>(folder_nav_html(&counts, &custom, &current))
    })
    .await;
    match rendered {
        Ok(Ok(html)) => Html(html),
        Ok(Err(error)) => {
            log::warn!("Folder navigation query failed: {error}");
            Html(
                r#"<div class="nav-item nav-hint" role="status"><span data-i18n="mail-list-error-title">Unable to load emails</span></div>"#
                    .to_string(),
            )
        }
        Err(error) => {
            log::warn!("Folder navigation task failed: {error}");
            Html(
                r#"<div class="nav-item nav-hint" role="status"><span data-i18n="mail-list-error-title">Unable to load emails</span></div>"#
                    .to_string(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{count_chips, folder_nav_html, FolderCount};
    use std::collections::HashMap;

    #[test]
    fn the_rail_marks_the_current_folder_and_its_unread_count() {
        let mut counts = HashMap::new();
        counts.insert(
            "inbox".to_string(),
            FolderCount {
                name: "INBOX".to_string(),
                total: 4,
                unread: 2,
            },
        );
        let html = folder_nav_html(&counts, &[], "inbox");
        assert!(html.contains(r#"aria-current="page""#), "{html}");
        assert!(html.contains(r#"data-folder="inbox""#), "{html}");
        assert!(html.contains("2 unread"), "{html}");
        assert!(html.contains(r#"data-folder="archive""#), "{html}");
    }

    #[test]
    fn a_custom_folder_is_marked_and_escaped() {
        let html = folder_nav_html(&HashMap::new(), &["Team <ops>".to_string()], "inbox");
        assert!(html.contains(r#"data-custom="1""#), "{html}");
        assert!(html.contains("Team &lt;ops&gt;"), "{html}");
        assert!(!html.contains("<ops>"), "{html}");
    }

    #[test]
    fn a_folder_without_mail_has_no_chip() {
        assert!(count_chips(None).is_empty());
    }
}
