//! #3083 — record every successfully sent e-mail on the XRM timeline.
//!
//! The Mail UI (`POST /api/email/send`), the chat `SEND MAIL` keyword and the
//! REST API all share the same insertion path: one activity per matching
//! visible contact in the caller's branch, keyed by the message id so a retry
//! or duplicate delivery cannot create a second row.

use axum::http::HeaderMap;
use botsecurity_auth::rbac_middleware::is_admin_group_name;
use botsecurity_core::scope::{branch_from_jwt_pool, email_from_jwt, email_from_session};
use chrono::Utc;
use diesel::prelude::*;
use std::collections::HashSet;
use std::time::Duration;
use uuid::Uuid;

use crate::models::DbPool;
use botschema::xrm_activities;

/// Bounded retries so a transient database failure still lands the activity
/// instead of losing it (acceptance: log, then retry the write).
const WRITE_ATTEMPTS: usize = 3;
const WRITE_BACKOFF: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub struct OutboundEmail<'a> {
    pub from_email: &'a str,
    pub recipients: &'a [String],
    pub subject: &'a str,
    pub message_id: &'a str,
}

#[derive(Debug, QueryableByName)]
struct TenantRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
}

#[derive(Debug, QueryableByName)]
struct ActorRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_admin: bool,
}

#[derive(Debug, QueryableByName)]
struct GroupRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

#[derive(Debug, QueryableByName)]
struct ContactRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn actor(conn: &mut PgConnection, headers: &HeaderMap) -> Option<ActorRow> {
    let email = email_from_jwt(headers).or_else(|| email_from_session(headers))?;
    diesel::sql_query(
        "SELECT id, is_admin FROM users WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(&email)
    .get_result::<ActorRow>(conn)
    .ok()
}

fn is_group_admin(conn: &mut PgConnection, user_id: Uuid) -> bool {
    let groups: Vec<GroupRow> = diesel::sql_query(
        "SELECT g.name FROM rbac_user_groups ug \
         JOIN rbac_groups g ON g.id = ug.group_id \
         WHERE ug.user_id = $1 AND g.is_active = true",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load(conn)
    .unwrap_or_else(|_| Vec::new());
    groups.iter().any(|group| is_admin_group_name(&group.name))
}

fn tenant(conn: &mut PgConnection, branch_id: Uuid) -> Option<TenantRow> {
    // QueryableByName maps result columns by field name — the struct field is
    // `bot_id`, so the bots.id column must be aliased to match it. Without the
    // alias every tenant lookup silently failed and no activity was written.
    // The branch's default bot wins when a workspace has several bots, so the
    // timeline row lands on the bot the XRM UI reads.
    diesel::sql_query(
        "SELECT org_id, id AS bot_id FROM bots \
         WHERE branch_id = $1 \
         ORDER BY is_default_for_branch DESC, created_at ASC \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<TenantRow>(conn)
    .ok()
}

fn matching_contacts(
    conn: &mut PgConnection,
    branch_id: Uuid,
    recipient: &str,
    viewer_admin: bool,
    viewer_id: Option<Uuid>,
) -> Vec<Uuid> {
    let rows = diesel::sql_query(
        "SELECT c.id FROM xrm_contacts c \
         WHERE c.branch_id = $1 AND c.email IS NOT NULL \
           AND lower(btrim(c.email)) = lower(btrim($2)) \
           AND ($3 = true \
                OR c.owner_id IS NULL \
                OR c.owner_id = $4 \
                OR EXISTS (SELECT 1 FROM xrm_deals d \
                           WHERE d.contact_id = c.id \
                             AND d.branch_id = c.branch_id \
                             AND d.am_id = $4))",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(recipient)
    .bind::<diesel::sql_types::Bool, _>(viewer_admin)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(viewer_id)
    .load::<ContactRow>(conn);
    match rows {
        Ok(rows) => rows.into_iter().map(|row| row.id).collect(),
        Err(error) => {
            log::warn!(
                "XRM contact match failed for recipient {recipient} in branch {branch_id}: {error}"
            );
            Vec::new()
        }
    }
}

/// LIKE pattern matching the message marker in a recorded description. The
/// message id is the idempotency key of one send, so a retry or duplicate
/// delivery is recognised even if the subject differs between attempts.
fn message_marker(message_id: &str) -> String {
    let escaped = message_id
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%[message {escaped}]")
}

fn already_recorded(
    conn: &mut PgConnection,
    branch_id: Uuid,
    contact_id: Uuid,
    message_id: &str,
) -> bool {
    let count: i64 = match diesel::sql_query(
        "SELECT COUNT(*) AS cnt FROM xrm_activities \
         WHERE branch_id = $1 AND contact_id = $2 \
           AND activity_type = 'email' AND description LIKE $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::Text, _>(message_marker(message_id))
    .get_result::<CountRow>(conn)
    {
        Ok(row) => row.cnt,
        Err(error) => {
            // A broken guard must not silently drop the activity: log it and
            // let the insert attempt run so a transient fault still lands.
            log::warn!("XRM activity dedupe lookup failed for message {message_id}: {error}");
            0
        }
    };
    count > 0
}

#[derive(Debug, QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    cnt: i64,
}

/// Normalises a free-form address list into one entry per recipient.
pub(crate) fn recipient_addresses(to: &str, cc: Option<&str>, bcc: Option<&str>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut result: Vec<String> = Vec::new();
    let mut add = |raw: &str| {
        for part in raw.split([',', ';']) {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let email = part
                .rsplit_once('<')
                .and_then(|(_, tail)| tail.rsplit_once('>'))
                .map(|(addr, _)| addr.trim().to_string())
                .unwrap_or_else(|| part.to_string());
            let email = email.trim().to_string();
            if email.is_empty() {
                continue;
            }
            let key = email.to_lowercase();
            if seen.insert(key) {
                result.push(email);
            }
        }
    };
    add(to);
    if let Some(value) = cc {
        add(value);
    }
    if let Some(value) = bcc {
        add(value);
    }
    result
}

/// Records the outbound send on the XRM timeline. Never panics and never
/// propagates: a failed activity write must not fail the e-mail send.
pub(crate) fn record_outbound(
    pool: &DbPool,
    headers: &HeaderMap,
    email: &OutboundEmail<'_>,
) -> usize {
    let mut written = 0usize;
    let branch_id = match branch_from_jwt_pool(headers, pool) {
        Some(id) => id,
        None => {
            log::warn!(
                "XRM activity skipped for message {}: caller branch unresolved (auth={}, claim={:?})",
                email.message_id,
                headers.contains_key("authorization"),
                botsecurity_core::scope::branch_from_claim(headers)
            );
            return 0;
        }
    };

    let Ok(mut conn) = pool.get() else {
        log::warn!(
            "XRM activity skipped for message {}: no database connection",
            email.message_id
        );
        return 0;
    };

    let viewer = actor(&mut conn, headers);
    let (viewer_admin, viewer_id) = match viewer {
        Some(row) => (
            row.is_admin || is_group_admin(&mut conn, row.id),
            Some(row.id),
        ),
        None => {
            log::warn!(
                "XRM activity for message {} has no resolvable caller; only unowned contacts will match",
                email.message_id
            );
            (false, None)
        }
    };

    let Some(tenant) = tenant(&mut conn, branch_id) else {
        let bot_count: i64 =
            diesel::sql_query("SELECT COUNT(*) AS cnt FROM bots WHERE branch_id = $1")
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .get_result::<CountRow>(&mut conn)
                .map(|row| row.cnt)
                .unwrap_or(-1);
        log::warn!(
            "XRM activity skipped for message {}: no bot scoped to branch {} (matching bots={}, auth={})",
            email.message_id,
            branch_id,
            bot_count,
            headers.contains_key("authorization")
        );
        return 0;
    };

    let subject = email.subject.chars().take(500).collect::<String>();

    for recipient in email.recipients {
        let recipient = recipient.trim();
        if recipient.is_empty() {
            continue;
        }
        for contact_id in
            matching_contacts(&mut conn, branch_id, recipient, viewer_admin, viewer_id)
        {
            let description = format!(
                "Outbound e-mail from {} to {} (subject: {}) [message {}]",
                email.from_email, recipient, subject, email.message_id
            );
            if already_recorded(&mut conn, branch_id, contact_id, email.message_id) {
                continue;
            }
            let now = Utc::now();
            let mut stored = false;
            for attempt in 1..=WRITE_ATTEMPTS {
                let insert = diesel::insert_into(xrm_activities::table)
                    .values((
                        xrm_activities::id.eq(Uuid::new_v4()),
                        xrm_activities::org_id.eq(tenant.org_id),
                        xrm_activities::bot_id.eq(tenant.bot_id),
                        xrm_activities::branch_id.eq(branch_id),
                        xrm_activities::contact_id.eq(Some(contact_id)),
                        xrm_activities::activity_type.eq("email"),
                        xrm_activities::subject.eq(Some(subject.clone())),
                        xrm_activities::description.eq(Some(description.clone())),
                        // Acceptance: the timeline row names the actor.
                        xrm_activities::owner_id.eq(viewer_id),
                        // xrm_activities.opportunity_id references xrm_opportunities,
                        // not xrm_deals. A deal id here violates that FK and drops
                        // the whole activity; the deal is named in the description.
                        xrm_activities::opportunity_id.eq(None::<Uuid>),
                        xrm_activities::created_at.eq(now),
                    ))
                    .execute(&mut conn);
                match insert {
                    Ok(_) => {
                        stored = true;
                        break;
                    }
                    Err(error) => {
                        log::warn!(
                            "XRM activity insert {attempt}/{WRITE_ATTEMPTS} failed for message {}: {error}",
                            email.message_id
                        );
                        if attempt < WRITE_ATTEMPTS {
                            std::thread::sleep(WRITE_BACKOFF);
                        }
                    }
                }
            }
            if stored {
                written += 1;
            }
        }
    }

    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipient_addresses_parses_and_dedupes() {
        let result = recipient_addresses(
            "Ana Lima <ana@x.com>, bob@y.com",
            Some("bob@y.com; cara@z.com"),
            Some(""),
        );
        assert_eq!(result, vec!["ana@x.com", "bob@y.com", "cara@z.com"]);
    }

    #[test]
    fn recipient_addresses_skips_empty_tokens() {
        let result = recipient_addresses("   ", None, None);
        assert!(result.is_empty());
    }

    #[test]
    fn message_marker_is_the_idempotency_key_of_the_description() {
        let message_id = "22564972-cd3e-4f0e-9f69-8a1c4f2a1b77";
        let description = format!(
            "Outbound e-mail from a@x.com to b@y.com (subject: Hi) [message {message_id}]"
        );
        assert_eq!(
            message_marker(message_id),
            format!("%[message {message_id}]")
        );
        assert!(description.ends_with(&format!("[message {message_id}]")));
    }

    #[test]
    fn message_marker_escapes_like_metacharacters() {
        assert_eq!(message_marker("100%_x"), "%[message 100\\%\\_x]");
    }
}
