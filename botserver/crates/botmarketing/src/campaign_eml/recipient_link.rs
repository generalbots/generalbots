//! Resolve a send-path recipient reference to the campaign recipient row (#4659).
//!
//! Publish, bulk and direct send paths may pass a `marketing_contacts` id,
//! while the worker passes a `marketing_recipients` id. `email_tracking` and
//! snapshot storage require the `marketing_recipients` row id, so every
//! campaign send resolves the reference first and creates the row when needed.

use chrono::Utc;
use diesel::prelude::*;
use diesel::{OptionalExtension, PgConnection};
use uuid::Uuid;

use crate::schema::{marketing_contacts, marketing_recipients};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipientLink {
    pub recipient_id: Uuid,
    pub contact_id: Option<Uuid>,
}

type RecipientRow = (Uuid, Option<Uuid>, Option<String>);

/// Pure selection rule used before creating a new recipient row.
pub(crate) fn choose_recipient_row(
    rows: &[RecipientRow],
    recipient_ref: Option<Uuid>,
    email: &str,
) -> Option<(Uuid, Option<Uuid>)> {
    if let Some(reference) = recipient_ref {
        if let Some(row) = rows.iter().find(|row| row.0 == reference) {
            return Some((row.0, row.1));
        }
        if let Some(row) = rows.iter().find(|row| row.1 == Some(reference)) {
            return Some((row.0, row.1));
        }
    }
    let normalized = email.trim();
    if !normalized.is_empty() {
        if let Some(row) = rows.iter().find(|row| {
            row.2
                .as_deref()
                .map(str::trim)
                .is_some_and(|value| value.eq_ignore_ascii_case(normalized))
        }) {
            return Some((row.0, row.1));
        }
    }
    None
}

/// Resolves `recipient_ref` (recipient row id or contact id) and `email` to a
/// campaign `marketing_recipients` row, creating one when the send path has a
/// campaign recipient that was queued outside `marketing_recipients`.
pub fn resolve_campaign_recipient(
    conn: &mut PgConnection,
    campaign_id: Uuid,
    branch_id: Uuid,
    recipient_ref: Option<Uuid>,
    email: &str,
) -> Result<Option<RecipientLink>, String> {
    let rows: Vec<RecipientRow> = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(campaign_id))
        .select((
            marketing_recipients::id,
            marketing_recipients::contact_id,
            marketing_recipients::email,
        ))
        .load(conn)
        .map_err(|error| format!("campaign recipient lookup failed: {error}"))?;
    if let Some((recipient_id, contact_id)) =
        choose_recipient_row(&rows, recipient_ref, email)
    {
        return Ok(Some(RecipientLink {
            recipient_id,
            contact_id,
        }));
    }
    let normalized = email.trim();
    if normalized.is_empty() {
        return Ok(None);
    }
    let contact_id = match recipient_ref {
        Some(reference) => marketing_contacts::table
            .filter(marketing_contacts::id.eq(reference))
            .filter(marketing_contacts::branch_id.eq(branch_id))
            .select(marketing_contacts::id)
            .first::<Uuid>(conn)
            .optional()
            .map_err(|error| format!("campaign contact lookup failed: {error}"))?,
        None => None,
    };
    let recipient_id = Uuid::new_v4();
    let now = Utc::now();
    diesel::insert_into(marketing_recipients::table)
        .values((
            marketing_recipients::id.eq(recipient_id),
            marketing_recipients::branch_id.eq(branch_id),
            marketing_recipients::campaign_id.eq(Some(campaign_id)),
            marketing_recipients::contact_id.eq(contact_id),
            marketing_recipients::email.eq(Some(normalized.to_string())),
            marketing_recipients::channel.eq(Some("email".to_string())),
            marketing_recipients::status.eq(Some("pending".to_string())),
            marketing_recipients::created_at.eq(Some(now)),
        ))
        .execute(conn)
        .map_err(|error| format!("campaign recipient insert failed: {error}"))?;
    Ok(Some(RecipientLink {
        recipient_id,
        contact_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::choose_recipient_row;
    use uuid::Uuid;

    #[test]
    fn contact_reference_resolves_to_the_recipient_row_id() {
        let recipient_id = Uuid::from_u128(0x4659_0101);
        let contact_id = Uuid::from_u128(0x4659_0102);
        let other_contact = Uuid::from_u128(0x4659_0103);
        let rows = vec![
            (recipient_id, Some(other_contact), Some("other@example.test".to_string())),
        ];
        let row = choose_recipient_row(&rows, Some(contact_id), "ada@example.test");
        assert!(row.is_none());

        let rows = vec![(
            recipient_id,
            Some(contact_id),
            Some("ada@example.test".to_string()),
        )];
        let resolved = choose_recipient_row(&rows, Some(contact_id), "ada@example.test");
        assert_eq!(resolved, Some((recipient_id, Some(contact_id))));
    }

    #[test]
    fn recipient_row_reference_and_email_match_the_existing_row() {
        let recipient_id = Uuid::from_u128(0x4659_0201);
        let contact_id = Uuid::from_u128(0x4659_0202);
        let rows = vec![(
            recipient_id,
            Some(contact_id),
            Some("ada@example.test".to_string()),
        )];
        assert_eq!(
            choose_recipient_row(&rows, Some(recipient_id), ""),
            Some((recipient_id, Some(contact_id)))
        );
        assert_eq!(
            choose_recipient_row(&rows, None, "ADA@example.test"),
            Some((recipient_id, Some(contact_id)))
        );
    }
}
