//! #3083 — the chat `SEND MAIL` keyword records outbound e-mail on the CRM
//! contact timeline, the same way the Mail UI and the REST API do.
//!
//! The chat session already carries the trusted scope (`user.branch_id`,
//! `user.user_id`), so no header parsing is needed here. Matching stays inside
//! the caller's branch and applies the record-visibility rule: an admin sees
//! the branch, a plain user sees owned, assigned (`crm_deals.am_id`) and
//! unowned contacts. A failed write never fails the send.

use botcore::shared::UserSession;
use botcore::shared::state::AppState;
use chrono::Utc;
use diesel::prelude::*;
use uuid::Uuid;

use botschema::crm_activities;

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
struct DealRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(Debug, QueryableByName)]
struct ActorRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_admin: bool,
}

fn split_recipients(to: &str) -> Vec<String> {
    to.split([',', ';'])
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            let address = part
                .rsplit_once('<')
                .and_then(|(_, tail)| tail.rsplit_once('>'))
                .map(|(addr, _)| addr.trim())
                .unwrap_or(part);
            (!address.is_empty()).then(|| address.to_string())
        })
        .collect()
}

fn actor_admin(conn: &mut PgConnection, user_id: &str) -> bool {
    let Ok(id) = Uuid::parse_str(user_id) else {
        return false;
    };
    diesel::sql_query("SELECT is_admin FROM users WHERE id = $1 AND is_active = true")
        .bind::<diesel::sql_types::Uuid, _>(id)
        .get_result::<ActorRow>(conn)
        .map(|row| row.is_admin)
        .unwrap_or(false)
}

pub(super) fn record_outbound(
    state: &AppState,
    user: &UserSession,
    message_id: &str,
    to: &str,
    subject: &str,
) {
    let Ok(mut conn) = state.conn.get() else {
        log::warn!("CRM activity skipped for chat e-mail {message_id}: no database connection");
        return;
    };

    // The session is bound to a bot; that bot's branch is the trusted scope
    // for the activity, never a client-supplied value.
    let tenant = match diesel::sql_query(
        "SELECT branch_id, org_id, id FROM bots WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user.bot_id)
    .get_result::<TenantRow>(&mut conn)
    {
        Ok(row) => row,
        Err(error) => {
            log::warn!("CRM activity skipped for chat e-mail {message_id}: {error}");
            return;
        }
    };
    if tenant.branch_id == Uuid::nil() {
        log::warn!("CRM activity skipped for chat e-mail {message_id}: bot has no branch");
        return;
    }

    let viewer_admin = actor_admin(&mut conn, &user.user_id);
    let viewer_id = Uuid::parse_str(&user.user_id).ok();
    let subject = subject.chars().take(500).collect::<String>();

    for recipient in split_recipients(to) {
        let contacts: Vec<ContactRow> = diesel::sql_query(
            "SELECT c.id FROM crm_contacts c \
             WHERE c.branch_id = $1 AND c.email IS NOT NULL \
               AND lower(c.email) = lower($2) \
               AND ($3 = true OR c.owner_id IS NULL OR c.owner_id = $4 \
                    OR EXISTS (SELECT 1 FROM crm_deals d \
                               WHERE d.contact_id = c.id \
                                 AND d.branch_id = c.branch_id \
                                 AND d.am_id = $4))",
        )
        .bind::<diesel::sql_types::Uuid, _>(tenant.branch_id)
        .bind::<diesel::sql_types::Text, _>(&recipient)
        .bind::<diesel::sql_types::Bool, _>(viewer_admin)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(viewer_id)
        .load(&mut conn)
        .unwrap_or_else(|error| {
            log::warn!("CRM contact match failed for chat e-mail {message_id}: {error}");
            Vec::new()
        });

        for contact in contacts {
            let description = format!(
                "Outbound e-mail from chat to {recipient} (subject: {subject}) [message {message_id}]"
            );
            let already: i64 = diesel::sql_query(
                "SELECT COUNT(*) AS cnt FROM crm_activities \
                 WHERE branch_id = $1 AND contact_id = $2 \
                   AND activity_type = 'email' AND description = $3",
            )
            .bind::<diesel::sql_types::Uuid, _>(tenant.branch_id)
            .bind::<diesel::sql_types::Uuid, _>(contact.id)
            .bind::<diesel::sql_types::Text, _>(&description)
            .get_result::<CountRow>(&mut conn)
            .map(|row| row.cnt)
            .unwrap_or(1);
            if already > 0 {
                continue;
            }

            let deal_id = diesel::sql_query(
                "SELECT d.id FROM crm_deals d \
                 WHERE d.contact_id = $1 AND d.branch_id = $2 \
                 ORDER BY d.created_at DESC NULLS LAST LIMIT 1",
            )
            .bind::<diesel::sql_types::Uuid, _>(contact.id)
            .bind::<diesel::sql_types::Uuid, _>(tenant.branch_id)
            .get_result::<DealRow>(&mut conn)
            .ok()
            .map(|row| row.id);

            let insert = diesel::insert_into(crm_activities::table)
                .values((
                    crm_activities::id.eq(Uuid::new_v4()),
                    crm_activities::org_id.eq(tenant.org_id),
                    crm_activities::bot_id.eq(tenant.bot_id),
                    crm_activities::branch_id.eq(tenant.branch_id),
                    crm_activities::contact_id.eq(Some(contact.id)),
                    crm_activities::activity_type.eq("email"),
                    crm_activities::subject.eq(Some(subject.clone())),
                    crm_activities::description.eq(Some(description)),
                    crm_activities::opportunity_id.eq(deal_id),
                    crm_activities::created_at.eq(Utc::now()),
                ))
                .execute(&mut conn);
            if let Err(error) = insert {
                log::warn!("CRM activity insert failed for chat e-mail {message_id}: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split_recipients;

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
}
