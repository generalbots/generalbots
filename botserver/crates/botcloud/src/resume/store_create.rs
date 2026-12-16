//! Transactional creation/reservation of signup attempts (#4230).

use chrono::{DateTime, Duration, Utc};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text as SqlText, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

use super::model::{
    SetupStage, SignupStatus, StageStatus, VerificationState, SIGNUP_ATTEMPT_TTL_SECONDS,
    STAGE_BOT_FILES, STAGE_DIRECTORY, STAGE_ROUTE, STAGE_WORKSPACE,
};
use super::store::{
    load_attempt_by_email_for_update, load_attempt_by_id, load_attempt_by_idempotency_for_update,
    AttemptRow,
};

pub(crate) struct CreateAttemptInput {
    pub idempotency_key: String,
    pub resume_token_hash: String,
    pub request_fingerprint: String,
    pub email: String,
    pub display_name: String,
    pub bot_name: String,
    pub bot_slug: String,
    pub bot_host: String,
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub provider_slug: Option<String>,
    pub plan: String,
    pub template: Option<String>,
    pub locale: Option<String>,
    pub request_summary: serde_json::Value,
    pub support_reference: String,
    pub is_free_plan: bool,
    pub is_custom_plan: bool,
    pub trial_days: i32,
}

pub(crate) enum CreateAttemptOutcome {
    Created(AttemptRow),
    Existing(AttemptRow),
    ReviewRequired(AttemptRow),
    AddressUnavailable,
}

enum TxError {
    Db(String),
    AddressUnavailable,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

fn routing_namespace_in_use(
    conn: &mut PgConnection,
    bot_slug: &str,
    bot_host: &str,
) -> Result<bool, TxError> {
    let bots: CountRow = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM bots \
         WHERE is_active = true AND (LOWER(name) = LOWER($1) OR LOWER(slug) = LOWER($1))",
    )
    .bind::<SqlText, _>(bot_slug)
    .get_result(conn)
    .map_err(|e| TxError::Db(format!("signup address bots check: {e}")))?;
    if bots.n > 0 {
        return Ok(true);
    }
    let domains: CountRow = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM bot_domains WHERE LOWER(domain) = LOWER($1)",
    )
    .bind::<SqlText, _>(bot_host)
    .get_result(conn)
    .map_err(|e| TxError::Db(format!("signup address domains check: {e}")))?;
    Ok(domains.n > 0)
}

fn reserve_address(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    host: &str,
    bot_slug: &str,
    now: DateTime<Utc>,
    expires_at: DateTime<Utc>,
) -> Result<usize, TxError> {
    diesel::sql_query(
        r#"INSERT INTO signup_address_reservations
               (host, attempt_id, bot_slug, status, expires_at, created_at, updated_at)
           VALUES ($1, $2, $3, 'reserved', $4, $5, $5)
           ON CONFLICT (host) DO UPDATE SET
               attempt_id = EXCLUDED.attempt_id,
               bot_slug = EXCLUDED.bot_slug,
               status = 'reserved',
               expires_at = EXCLUDED.expires_at,
               updated_at = EXCLUDED.updated_at
           WHERE signup_address_reservations.attempt_id = EXCLUDED.attempt_id
              OR signup_address_reservations.expires_at <= $5
              OR signup_address_reservations.status <> 'reserved'
              OR EXISTS (
                  SELECT 1 FROM signup_attempts old
                  WHERE old.id = signup_address_reservations.attempt_id
                    AND (old.status IN ('expired', 'cancelled') OR old.expires_at <= $5)
              )"#,
    )
    .bind::<SqlText, _>(host)
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(bot_slug)
    .bind::<Timestamptz, _>(expires_at)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| TxError::Db(format!("signup address reservation: {e}")))
}

fn create_free_invoice_inner(
    conn: &mut PgConnection,
    branch_id: Uuid,
    bot_id: Uuid,
    customer_name: &str,
    customer_email: &str,
) -> Result<Uuid, String> {
    let now = Utc::now();
    let inv_id = Uuid::new_v4();
    let inv_number = botbilling::api_models::generate_invoice_number(conn, branch_id);
    diesel::sql_query(
        r#"INSERT INTO billing_invoices
           (id, org_id, bot_id, branch_id, invoice_number, customer_name, customer_email,
            status, issue_date, due_date, subtotal, total, amount_due, amount_paid,
            currency, notes, paid_at, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, 'paid', $8, $9, 0, 0, 0, 0,
                   'usd', 'Free Plan activation', $10, $11, $11)"#,
    )
    .bind::<SqlUuid, _>(inv_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlText, _>(&inv_number)
    .bind::<SqlText, _>(customer_name)
    .bind::<Nullable<SqlText>, _>(Some(customer_email.to_string()))
    .bind::<diesel::sql_types::Date, _>(now.date_naive())
    .bind::<diesel::sql_types::Date, _>(now.date_naive())
    .bind::<Nullable<Timestamptz>, _>(Some(now))
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("Insert free plan invoice: {e}"))?;
    Ok(inv_id)
}

fn insert_stage(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    stage: &str,
    status: StageStatus,
    now: DateTime<Utc>,
) -> Result<(), TxError> {
    diesel::sql_query(
        "INSERT INTO signup_attempt_stages (attempt_id, stage, status, attempts, updated_at) \
         VALUES ($1, $2, $3, 0, $4)",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(stage)
    .bind::<SqlText, _>(status.as_str())
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| TxError::Db(format!("signup stage insert: {e}")))?;
    Ok(())
}

fn update_attempt_owner_ids(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    ids: &OwnerIds,
    now: DateTime<Utc>,
) -> Result<(), TxError> {
    diesel::sql_query(
        "UPDATE signup_attempts SET \
         tenant_id = $2, org_id = $3, branch_id = $4, bot_id = $5, contact_id = $6, \
         subscription_id = $7, invoice_id = $8, workspace_id = $9, org_slug = $10, bucket = $11, \
         provider_id = $12, provider_slug = $13, customer_account_id = $14, \
         setup_stage = $15, updated_at = $16 WHERE id = $1",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<Nullable<SqlUuid>, _>(ids.tenant_id)
    .bind::<Nullable<SqlUuid>, _>(ids.org_id)
    .bind::<Nullable<SqlUuid>, _>(ids.branch_id)
    .bind::<Nullable<SqlUuid>, _>(ids.bot_id)
    .bind::<Nullable<SqlUuid>, _>(ids.contact_id)
    .bind::<Nullable<SqlUuid>, _>(ids.subscription_id)
    .bind::<Nullable<SqlUuid>, _>(ids.invoice_id)
    .bind::<Nullable<SqlUuid>, _>(ids.workspace_id)
    .bind::<Nullable<SqlText>, _>(ids.org_slug.as_deref())
    .bind::<Nullable<SqlText>, _>(ids.bucket.as_deref())
    .bind::<Nullable<SqlUuid>, _>(ids.provider_id)
    .bind::<Nullable<SqlText>, _>(ids.provider_slug.as_deref())
    .bind::<Nullable<SqlUuid>, _>(ids.customer_account_id)
    .bind::<SqlText, _>(SetupStage::Directory.as_str())
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| TxError::Db(format!("signup attempt owner ids: {e}")))?;
    Ok(())
}

struct OwnerIds {
    tenant_id: Option<Uuid>,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    bot_id: Option<Uuid>,
    contact_id: Option<Uuid>,
    subscription_id: Option<Uuid>,
    invoice_id: Option<Uuid>,
    workspace_id: Option<Uuid>,
    org_slug: Option<String>,
    bucket: Option<String>,
    provider_id: Option<Uuid>,
    provider_slug: Option<String>,
    customer_account_id: Option<Uuid>,
}

pub(crate) fn create_or_resume_attempt(
    conn: &mut PgConnection,
    input: CreateAttemptInput,
    now: DateTime<Utc>,
) -> Result<CreateAttemptOutcome, String> {
    let idempotency_key = input.idempotency_key.clone();
    let email = input.email.clone();
    let fingerprint = input.request_fingerprint.clone();
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map_err(|e| format!("BEGIN: {e}"))?;
    let tx_result = create_or_resume_inner(conn, input, now);
    match tx_result {
        Ok((outcome, commit)) => {
            let end = if commit { "COMMIT" } else { "ROLLBACK" };
            if let Err(e) = diesel::sql_query(end).execute(conn) {
                if commit {
                    let _ = diesel::sql_query("ROLLBACK").execute(conn);
                }
                return Err(format!("{end}: {e}"));
            }
            Ok(outcome)
        }
        Err(TxError::AddressUnavailable) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            Ok(CreateAttemptOutcome::AddressUnavailable)
        }
        Err(TxError::Db(message)) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            if message.contains("duplicate key") || message.contains("unique constraint") {
                if let Some(existing) =
                    load_attempt_by_idempotency_for_update(conn, &idempotency_key)?
                {
                    let outcome = if existing.request_fingerprint == fingerprint {
                        CreateAttemptOutcome::Existing(existing)
                    } else {
                        CreateAttemptOutcome::ReviewRequired(existing)
                    };
                    return Ok(outcome);
                }
                if let Some(existing) = load_attempt_by_email_for_update(conn, &email)? {
                    let outcome = if existing.request_fingerprint == fingerprint {
                        CreateAttemptOutcome::Existing(existing)
                    } else {
                        CreateAttemptOutcome::ReviewRequired(existing)
                    };
                    return Ok(outcome);
                }
            }
            Err(message)
        }
    }
}

fn create_or_resume_inner(
    conn: &mut PgConnection,
    input: CreateAttemptInput,
    now: DateTime<Utc>,
) -> Result<(CreateAttemptOutcome, bool), TxError> {
    if let Some(existing) = load_attempt_by_idempotency_for_update(conn, &input.idempotency_key)
        .map_err(TxError::Db)?
    {
        let outcome = if existing.request_fingerprint == input.request_fingerprint {
            CreateAttemptOutcome::Existing(existing)
        } else {
            CreateAttemptOutcome::ReviewRequired(existing)
        };
        return Ok((outcome, true));
    }
    if let Some(existing) = load_attempt_by_email_for_update(conn, &input.email).map_err(TxError::Db)? {
        let outcome = if existing.request_fingerprint == input.request_fingerprint {
            CreateAttemptOutcome::Existing(existing)
        } else {
            CreateAttemptOutcome::ReviewRequired(existing)
        };
        return Ok((outcome, true));
    }
    if routing_namespace_in_use(conn, &input.bot_slug, &input.bot_host)? {
        return Ok((CreateAttemptOutcome::AddressUnavailable, false));
    }

    let attempt_id = Uuid::new_v4();
    let expires_at = now + Duration::seconds(SIGNUP_ATTEMPT_TTL_SECONDS);
    diesel::sql_query(
        "INSERT INTO signup_attempts \
         (id, idempotency_key, resume_token_hash, request_fingerprint, email, display_name, \
          bot_name, bot_slug, bot_host, provider, offer, plan, template, locale, request_summary, \
          status, verification_state, setup_stage, support_reference, created_at, updated_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                 $16, $17, $18, $19, $20, $20, $21)",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(&input.idempotency_key)
    .bind::<SqlText, _>(&input.resume_token_hash)
    .bind::<SqlText, _>(&input.request_fingerprint)
    .bind::<SqlText, _>(&input.email)
    .bind::<SqlText, _>(&input.display_name)
    .bind::<SqlText, _>(&input.bot_name)
    .bind::<SqlText, _>(&input.bot_slug)
    .bind::<SqlText, _>(&input.bot_host)
    .bind::<Nullable<SqlText>, _>(input.provider.as_deref())
    .bind::<Nullable<SqlText>, _>(input.offer.as_deref())
    .bind::<SqlText, _>(&input.plan)
    .bind::<Nullable<SqlText>, _>(input.template.as_deref())
    .bind::<Nullable<SqlText>, _>(input.locale.as_deref())
    .bind::<diesel::sql_types::Jsonb, _>(&input.request_summary)
    .bind::<SqlText, _>(SignupStatus::AwaitingVerification.as_str())
    .bind::<SqlText, _>(VerificationState::Unverified.as_str())
    .bind::<SqlText, _>(SetupStage::Account.as_str())
    .bind::<SqlText, _>(&input.support_reference)
    .bind::<Timestamptz, _>(now)
    .bind::<Timestamptz, _>(expires_at)
    .execute(conn)
    .map_err(|e| TxError::Db(format!("signup attempt insert: {e}")))?;

    let reserved = reserve_address(conn, attempt_id, &input.bot_host, &input.bot_slug, now, expires_at)?;
    if reserved == 0 {
        return Err(TxError::AddressUnavailable);
    }

    let tenant_id = crate::integration::get_or_create_default_tenant_inner(conn).map_err(TxError::Db)?;
    let org_id = crate::integration::create_organization_inner(conn, &input.bot_name, Some(&input.bot_host))
        .map_err(TxError::Db)?;
    crate::integration::link_org_to_tenant_inner(conn, org_id, tenant_id).map_err(TxError::Db)?;
    let branch_id = crate::integration::create_branch_inner(conn, org_id, tenant_id, &input.bot_name)
        .map_err(TxError::Db)?;
    let (bot_id, org_slug) = crate::integration::create_bot_inner(conn, org_id, branch_id, &input.bot_name)
        .map_err(TxError::Db)?;
    let contact_id = crate::integration::create_xrm_contact_inner(
        conn,
        branch_id,
        bot_id,
        &input.display_name,
        &input.email,
        None::<&str>,
    )
    .map_err(TxError::Db)?;
    let (subscription_id, invoice_id) = if input.is_custom_plan {
        (None, None)
    } else if input.is_free_plan {
        let subscription = crate::integration::create_free_subscription_inner(
            conn,
            branch_id,
            bot_id,
            &input.display_name,
            &input.email,
        )
        .map_err(TxError::Db)?;
        let invoice = create_free_invoice_inner(
            conn,
            branch_id,
            bot_id,
            &input.display_name,
            &input.email,
        )
        .map_err(TxError::Db)?;
        (Some(subscription), Some(invoice))
    } else {
        let subscription = crate::integration::create_trial_subscription_inner(
            conn,
            branch_id,
            bot_id,
            &input.display_name,
            &input.email,
            &input.plan,
            input.trial_days,
        )
        .map_err(TxError::Db)?;
        (Some(subscription), None)
    };
    let workspace_id = crate::integration::create_cloud_workspace_inner(conn, branch_id, &input.bot_name)
        .map_err(TxError::Db)?;
    let mut provider_id = None;
    let mut provider_slug = None;
    let mut customer_account_id = None;
    if let Some(seller) = crate::integration::resolve_signup_seller_inner(
        conn,
        input.provider_slug.as_deref(),
    )
    .map_err(TxError::Db)?
    {
        let binding = crate::integration::bind_signup_customer_inner(
            conn,
            &seller,
            org_id,
            branch_id,
            contact_id,
            subscription_id,
            invoice_id,
        )
        .map_err(TxError::Db)?;
        provider_id = Some(binding.provider_id);
        provider_slug = Some(binding.slug);
        customer_account_id = Some(binding.customer_account_id);
    }
    let ids = OwnerIds {
        tenant_id: Some(tenant_id),
        org_id: Some(org_id),
        branch_id: Some(branch_id),
        bot_id: Some(bot_id),
        contact_id: Some(contact_id),
        subscription_id,
        invoice_id,
        workspace_id: Some(workspace_id),
        bucket: Some(format!("{org_slug}.gborg")),
        org_slug: Some(org_slug),
        provider_id,
        provider_slug,
        customer_account_id,
    };
    update_attempt_owner_ids(conn, attempt_id, &ids, now)?;
    insert_stage(conn, attempt_id, STAGE_DIRECTORY, StageStatus::Pending, now)?;
    insert_stage(conn, attempt_id, STAGE_WORKSPACE, StageStatus::Done, now)?;
    let deferred = if input.plan.as_str() == "private-cloud" {
        StageStatus::Skipped
    } else {
        StageStatus::Pending
    };
    insert_stage(conn, attempt_id, STAGE_BOT_FILES, deferred, now)?;
    insert_stage(conn, attempt_id, STAGE_ROUTE, deferred, now)?;
    let row = load_attempt_by_id(conn, attempt_id)
        .map_err(TxError::Db)?
        .ok_or_else(|| TxError::Db("signup attempt disappeared after insert".to_string()))?;
    Ok((CreateAttemptOutcome::Created(row), true))
}
