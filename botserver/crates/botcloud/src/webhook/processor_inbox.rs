//! Receipts for signed financial events. Persist no provider payload or customer details.
use super::reconciliation::{InboxState, ProcessorIdentity};
use botbilling::stripe_integration::StripeWebhookEvent;
use diesel::{
    prelude::*,
    sql_types::{Text, Uuid as SqlUuid},
};
use uuid::Uuid;

#[derive(QueryableByName)]
struct Receipt {
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Text)]
    event_kind: String,
    #[diesel(sql_type = Text)]
    object_id: String,
}

pub(super) enum Claim {
    Process(Attempt),
    Applied,
    Busy,
    Conflict,
}

pub(super) struct Attempt {
    processor: ProcessorIdentity,
    event_id: String,
    id: Uuid,
}

/// A retry gets a fresh fencing token. If the worker died before completing,
/// reclaim its receipt after the lease. Business operations still deduplicate
/// by provider reference in case of a crash between commit and acknowledgement.
pub(super) fn claim(
    conn: &mut PgConnection,
    processor: ProcessorIdentity,
    event: &StripeWebhookEvent,
) -> QueryResult<Claim> {
    let object_id = event
        .data
        .object
        .get("id")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if !processor.is_complete()
        || [&event.id[..], &event.event_type[..], object_id]
            .iter()
            .any(|v| {
                v.is_empty()
                    || v.len() > 255
                    || !v
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
            })
    {
        return Ok(Claim::Conflict);
    }
    let id = Uuid::new_v4();
    let claimed = diesel::sql_query(
        "INSERT INTO billing_processor_inbox AS b
         (processor, environment, settlement_account, event_id, event_kind, object_id, state, attempt_id)
         VALUES ($1,$2,$3,$4,$5,$6,'received',$7)
         ON CONFLICT (processor, environment, settlement_account, event_id)
         DO UPDATE SET state='received', updated_at=now(), attempts=b.attempts+1,
                       attempt_id=EXCLUDED.attempt_id
         WHERE b.event_kind=EXCLUDED.event_kind AND b.object_id=EXCLUDED.object_id
           AND (b.state IN ('retryable','needs_review')
                OR (b.state='received' AND b.updated_at < now()-interval '10 minutes'))"
    )
    .bind::<Text,_>(&processor.processor)
    .bind::<Text,_>(&processor.environment)
    .bind::<Text,_>(&processor.settlement_account)
    .bind::<Text,_>(&event.id)
    .bind::<Text,_>(&event.event_type)
    .bind::<Text,_>(object_id)
    .bind::<SqlUuid,_>(id)
    .execute(conn)?;
    if claimed == 1 {
        return Ok(Claim::Process(Attempt {
            processor,
            event_id: event.id.clone(),
            id,
        }));
    }
    let receipt = diesel::sql_query(
        "SELECT state, event_kind, object_id FROM billing_processor_inbox
         WHERE processor=$1 AND environment=$2 AND settlement_account=$3 AND event_id=$4",
    )
    .bind::<Text, _>(&processor.processor)
    .bind::<Text, _>(&processor.environment)
    .bind::<Text, _>(&processor.settlement_account)
    .bind::<Text, _>(&event.id)
    .get_result::<Receipt>(conn)?;
    if receipt.event_kind != event.event_type || receipt.object_id != object_id {
        return Ok(Claim::Conflict);
    }
    Ok(if receipt.state == "applied" {
        Claim::Applied
    } else {
        Claim::Busy
    })
}

impl Attempt {
    pub(super) fn finish(&self, conn: &mut PgConnection, outcome: InboxState) -> QueryResult<()> {
        let state = match outcome {
            InboxState::Applied => "applied",
            InboxState::Retryable => "retryable",
            InboxState::NeedsReview => "needs_review",
            InboxState::Received => return Err(diesel::result::Error::RollbackTransaction),
        };
        let updated = diesel::sql_query(
            "UPDATE billing_processor_inbox SET state=$6, updated_at=now()
             WHERE processor=$1 AND environment=$2 AND settlement_account=$3 AND event_id=$4
               AND attempt_id=$5 AND state='received'",
        )
        .bind::<Text, _>(&self.processor.processor)
        .bind::<Text, _>(&self.processor.environment)
        .bind::<Text, _>(&self.processor.settlement_account)
        .bind::<Text, _>(&self.event_id)
        .bind::<SqlUuid, _>(self.id)
        .bind::<Text, _>(state)
        .execute(conn)?;
        if updated == 1 {
            Ok(())
        } else {
            Err(diesel::result::Error::NotFound)
        }
    }
}

#[cfg(test)]
#[path = "inbox_test.rs"]
mod inbox_test;
