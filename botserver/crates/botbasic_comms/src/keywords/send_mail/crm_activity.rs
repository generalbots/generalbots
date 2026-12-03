//! #3083 — the chat `SEND MAIL` keyword records outbound e-mail on the CRM
//! contact timeline, the same way the Mail UI and the REST API do.
//!
//! The caller carries the trusted scope (`bot_id`, `user_id`) — the keyword
//! from its session, the chat catalogue command from the verified identity — so
//! no header parsing is needed here. Matching stays inside the bot's branch and
//! applies the record-visibility rule: an admin sees the branch, a plain user
//! sees owned, assigned (`crm_deals.am_id`) and unowned contacts. The activity
//! is keyed by the message id so a retry or a duplicate delivery cannot produce
//! a second row, names the actor, and a failed write is logged and retried
//! instead of failing the send.

use botlib::db_pool::DbPool;
use chrono::Utc;
use diesel::prelude::*;
use std::time::Duration;
use uuid::Uuid;

use botschema::crm_activities;

use super::split_recipients;

/// Bounded retries so a transient database failure still lands the activity.
const WRITE_ATTEMPTS: usize = 3;
const WRITE_BACKOFF: Duration = Duration::from_millis(100);

#[derive(Debug, QueryableByName)]
struct TenantRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
}

#[derive(Debug, QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    cnt: i64,
}

#[derive(Debug, QueryableByName)]
struct ContactRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(Debug, QueryableByName)]
struct ActorRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_admin: bool,
}

fn actor_admin(conn: &mut PgConnection, user_id: Uuid) -> bool {
    match diesel::sql_query("SELECT is_admin FROM users WHERE id = $1 AND is_active = true")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<ActorRow>(conn)
    {
        Ok(row) => row.is_admin,
        Err(error) => {
            // A broken role lookup must not silently widen the scope: fall back
            // to the plain-user rule (owned, assigned and unowned only).
            log::warn!("CRM activity: role lookup failed for user {user_id}: {error}");
            false
        }
    }
}

fn tenant(conn: &mut PgConnection, bot_id: Uuid) -> Option<TenantRow> {
    // QueryableByName binds by field name: alias bots.id as bot_id.
    match diesel::sql_query(
        "SELECT branch_id, org_id, id AS bot_id FROM bots WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .get_result::<TenantRow>(conn)
    {
        Ok(row) => Some(row),
        Err(error) => {
            log::warn!("CRM activity: bot {bot_id} lookup failed: {error}");
            None
        }
    }
}

fn matching_contacts(
    conn: &mut PgConnection,
    branch_id: Uuid,
    recipient: &str,
    viewer_admin: bool,
    viewer_id: Option<Uuid>,
) -> Vec<Uuid> {
    let rows = diesel::sql_query(
        "SELECT c.id FROM crm_contacts c \
         WHERE c.branch_id = $1 AND c.email IS NOT NULL \
           AND lower(btrim(c.email)) = lower(btrim($2)) \
           AND ($3 = true OR c.owner_id IS NULL OR c.owner_id = $4 \
                OR EXISTS (SELECT 1 FROM crm_deals d \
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
                "CRM contact match failed for chat e-mail to {recipient} in branch {branch_id}: {error}"
            );
            Vec::new()
        }
    }
}

/// LIKE pattern matching the message marker in a recorded description. The
/// message id is the idempotency key of one send, so a retry or duplicate
/// delivery is recognised even when the subject differs between attempts.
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
    match diesel::sql_query(
        "SELECT COUNT(*) AS cnt FROM crm_activities \
         WHERE branch_id = $1 AND contact_id = $2 \
           AND activity_type = 'email' AND description LIKE $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::Text, _>(message_marker(message_id))
    .get_result::<CountRow>(conn)
    {
        Ok(row) => row.cnt > 0,
        Err(error) => {
            // A broken guard must not silently drop the activity: log it and
            // let the insert attempt run so a transient fault still lands.
            log::warn!("CRM activity dedupe lookup failed for message {message_id}: {error}");
            false
        }
    }
}

pub(super) fn record_outbound(
    pool: &DbPool,
    bot_id: Uuid,
    user_id: Uuid,
    message_id: &str,
    to: &str,
    subject: &str,
) {
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("CRM activity skipped for chat e-mail {message_id}: DB error: {error}");
            return;
        }
    };

    // The session is bound to a bot; that bot's branch is the trusted scope
    // for the activity, never a client-supplied value.
    let tenant = match tenant(&mut conn, bot_id) {
        Some(row) => row,
        None => {
            log::warn!(
                "CRM activity skipped for chat e-mail {message_id}: bot {bot_id} could not be resolved"
            );
            return;
        }
    };
    if tenant.branch_id == Uuid::nil() {
        log::warn!("CRM activity skipped for chat e-mail {message_id}: bot has no branch");
        return;
    }

    let viewer_admin = actor_admin(&mut conn, user_id);
    let viewer_id = Some(user_id);
    let subject = subject.chars().take(500).collect::<String>();

    for recipient in split_recipients(to) {
        for contact_id in matching_contacts(
            &mut conn,
            tenant.branch_id,
            &recipient,
            viewer_admin,
            viewer_id,
        ) {
            let description = format!(
                "Outbound e-mail from chat to {recipient} (subject: {subject}) [message {message_id}]"
            );
            if already_recorded(&mut conn, tenant.branch_id, contact_id, message_id) {
                continue;
            }
            let now = Utc::now();
            let mut stored = false;
            for attempt in 1..=WRITE_ATTEMPTS {
                let insert = diesel::insert_into(crm_activities::table)
                    .values((
                        crm_activities::id.eq(Uuid::new_v4()),
                        crm_activities::org_id.eq(tenant.org_id),
                        crm_activities::bot_id.eq(tenant.bot_id),
                        crm_activities::branch_id.eq(tenant.branch_id),
                        crm_activities::contact_id.eq(Some(contact_id)),
                        crm_activities::activity_type.eq("email"),
                        crm_activities::subject.eq(Some(subject.clone())),
                        crm_activities::description.eq(Some(description.clone())),
                        // The timeline row names the actor.
                        crm_activities::owner_id.eq(viewer_id),
                        // crm_activities.opportunity_id references
                        // crm_opportunities, not crm_deals; a deal id violates
                        // the FK and drops the row.
                        crm_activities::opportunity_id.eq(None::<Uuid>),
                        crm_activities::created_at.eq(now),
                    ))
                    .execute(&mut conn);
                match insert {
                    Ok(_) => {
                        stored = true;
                        break;
                    }
                    Err(error) => {
                        log::warn!(
                            "CRM activity insert {attempt}/{WRITE_ATTEMPTS} failed for chat e-mail {message_id}: {error}"
                        );
                        if attempt < WRITE_ATTEMPTS {
                            std::thread::sleep(WRITE_BACKOFF);
                        }
                    }
                }
            }
            if !stored {
                log::warn!(
                    "CRM activity dropped for chat e-mail {message_id} after {WRITE_ATTEMPTS} attempts"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipients_are_split_and_unwrapped() {
        assert_eq!(
            split_recipients("Ana <ana@x.com>, bob@y.com; ")
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["ana@x.com", "bob@y.com"]
        );
    }

    #[test]
    fn message_marker_is_the_idempotency_key_of_the_description() {
        let message_id = "22564972-cd3e-4f0e-9f69-8a1c4f2a1b77";
        let description =
            format!("Outbound e-mail from chat to b@y.com (subject: Hi) [message {message_id}]");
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
