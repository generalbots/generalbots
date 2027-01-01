//! Post-verification allocation for resumable signup (#4649).
//!
//! Public signup writes only a `signup_attempts` row and an address
//! reservation. Organizations, branches, bots, contacts, subscriptions,
//! invoices, workspaces and seller bindings are allocated in one transaction
//! only after the email address is verified. The transaction is idempotent so
//! retries and legacy in-flight attempts converge on the same rows without
//! creating duplicate owners.

use chrono::{DateTime, Utc};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Nullable, Text as SqlText, Timestamptz, Uuid as SqlUuid};
use diesel::Connection;
use diesel::RunQueryDsl;
use uuid::Uuid;

use super::model::{SetupStage, SignupStatus, StageStatus, VerificationState, STAGE_BOT_FILES, STAGE_DIRECTORY, STAGE_ROUTE, STAGE_WORKSPACE};
use super::store::{load_attempt_by_id, load_attempt_by_id_for_update, AttemptRow};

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

pub(crate) fn insert_stage(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    stage: &str,
    status: StageStatus,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO signup_attempt_stages (attempt_id, stage, status, attempts, updated_at) \
         VALUES ($1, $2, $3, 0, $4) \
         ON CONFLICT (attempt_id, stage) DO NOTHING",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(stage)
    .bind::<SqlText, _>(status.as_str())
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup stage insert: {e}"))?;
    Ok(())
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

fn update_attempt_owner_ids(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    ids: &OwnerIds,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE signup_attempts SET \
         tenant_id = $2, org_id = $3, branch_id = $4, bot_id = $5, contact_id = $6, \
         subscription_id = $7, invoice_id = $8, workspace_id = $9, org_slug = $10, bucket = $11, \
         provider_id = $12, provider_slug = $13, customer_account_id = $14, \
         setup_stage = $15, allocation_started_at = COALESCE(allocation_started_at, $16), \
         cleanup_state = 'none', cleanup_error = NULL, updated_at = $16 WHERE id = $1",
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
    .map_err(|e| format!("signup attempt owner ids: {e}"))?;
    Ok(())
}

/// Inserts the post-allocation stages without resetting stages that already
/// completed (legacy attempts are replayed, not restarted).
fn ensure_stages_for_attempt(
    conn: &mut PgConnection,
    attempt: &AttemptRow,
    now: DateTime<Utc>,
) -> Result<(), String> {
    insert_stage(conn, attempt.id, STAGE_DIRECTORY, StageStatus::Pending, now)?;
    insert_stage(conn, attempt.id, STAGE_WORKSPACE, StageStatus::Done, now)?;
    let deferred = if attempt.plan.as_str() == "private-cloud" {
        StageStatus::Skipped
    } else {
        StageStatus::Pending
    };
    insert_stage(conn, attempt.id, STAGE_BOT_FILES, deferred, now)?;
    insert_stage(conn, attempt.id, STAGE_ROUTE, deferred, now)?;
    Ok(())
}

fn allocate_inner(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    now: DateTime<Utc>,
) -> Result<AttemptRow, String> {
    let mut attempt = load_attempt_by_id_for_update(conn, attempt_id)?
        .ok_or_else(|| "signup attempt disappeared before allocation".to_string())?;
    if attempt.parsed_verification() != VerificationState::Verified {
        return Err("signup allocation requires a verified email".to_string());
    }
    if attempt.org_id.is_some() && attempt.branch_id.is_some() && attempt.bot_id.is_some() {
        ensure_stages_for_attempt(conn, &attempt, now)?;
        return Ok(attempt);
    }
    if matches!(
        attempt.parsed_status(),
        SignupStatus::Expired | SignupStatus::Cancelled | SignupStatus::Ready | SignupStatus::QuoteRequested
    ) {
        return Err("signup attempt is not allocating".to_string());
    }
    let storefront_selection_id = attempt
        .request_summary
        .get("storefront_selection_id")
        .and_then(|value| value.as_str())
        .and_then(|value| Uuid::parse_str(value).ok());
    if let Some(selection_id) = storefront_selection_id {
        let expected_provider = attempt
            .request_summary
            .get("provider")
            .and_then(|value| value.as_str());
        let expected_offer = attempt
            .request_summary
            .get("offer")
            .and_then(|value| value.as_str());
        crate::domains::storefront_context::revalidate_stored_selection(
            conn,
            selection_id,
            expected_provider,
            expected_offer,
            now,
        )
        .map_err(|error| format!("storefront_selection: {}", error.code.as_str()))?;
    }

    let tenant_id = match attempt.tenant_id {
        Some(id) => id,
        None => crate::integration::get_or_create_default_tenant_inner(conn)?,
    };
    let org_id = match attempt.org_id {
        Some(id) => {
            crate::integration::link_org_to_tenant_inner(conn, id, tenant_id)?;
            id
        }
        None => {
            let id = crate::integration::create_organization_inner(
                conn,
                &attempt.bot_name,
                Some(&attempt.bot_host),
            )?;
            crate::integration::link_org_to_tenant_inner(conn, id, tenant_id)?;
            id
        }
    };
    let branch_id = match attempt.branch_id {
        Some(id) => id,
        None => crate::integration::create_branch_inner(conn, org_id, tenant_id, &attempt.bot_name)?,
    };
    let (bot_id, org_slug) = match attempt.bot_id {
        Some(id) => (
            id,
            attempt
                .org_slug
                .clone()
                .unwrap_or_else(|| crate::integration::slugify(&attempt.bot_name)),
        ),
        None => crate::integration::create_bot_inner(conn, org_id, branch_id, &attempt.bot_name)?,
    };
    let contact_id = match attempt.contact_id {
        Some(id) => id,
        None => crate::integration::create_xrm_contact_inner(
            conn,
            branch_id,
            bot_id,
            &attempt.display_name,
            &attempt.email,
            None::<&str>,
        )?,
    };
    let (subscription_id, invoice_id) = if attempt.plan == "free" {
        let subscription = match attempt.subscription_id {
            Some(id) => id,
            None => crate::integration::create_free_subscription_inner(
                conn,
                branch_id,
                bot_id,
                &attempt.display_name,
                &attempt.email,
            )?,
        };
        let invoice = match attempt.invoice_id {
            Some(id) => id,
            None => create_free_invoice_inner(
                conn,
                branch_id,
                bot_id,
                &attempt.display_name,
                &attempt.email,
            )?,
        };
        (Some(subscription), Some(invoice))
    } else if attempt.plan == "shared" {
        // #4650 — public signup must not create a $0 trialing Standard
        // contract. Voucher and paid checkout flows provision trials through
        // their own verified paths.
        return Err("trial subscription requires a verified voucher or paid checkout".to_string());
    } else {
        (attempt.subscription_id, attempt.invoice_id)
    };
    let workspace_id = match attempt.workspace_id {
        Some(id) => id,
        None => crate::integration::create_cloud_workspace_inner(conn, branch_id, &attempt.bot_name)?,
    };
    let mut provider_id = attempt.provider_id;
    let mut provider_slug = attempt.provider_slug.clone();
    let mut customer_account_id = attempt.customer_account_id;
    if customer_account_id.is_none() {
        if let Some(seller) = crate::integration::resolve_signup_seller_inner(
            conn,
            attempt.provider_slug.as_deref(),
        )? {
            let binding = crate::integration::bind_signup_customer_inner(
                conn,
                &seller,
                org_id,
                branch_id,
                contact_id,
                subscription_id,
                invoice_id,
            )?;
            provider_id = Some(binding.provider_id);
            provider_slug = Some(binding.slug);
            customer_account_id = Some(binding.customer_account_id);
        }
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
    ensure_stages_for_attempt(conn, &attempt, now)?;
    if let Some(selection_id) = storefront_selection_id {
        crate::domains::storefront_context::consume_selection(conn, selection_id, now)
            .map_err(|error| format!("storefront_selection_consume: {}", error.code.as_str()))?;
    }
    load_attempt_by_id(conn, attempt_id)?
        .ok_or_else(|| "signup attempt disappeared after allocation".to_string())
}

#[derive(QueryableByName)]
struct OwnerMembershipStateRow {
    #[diesel(sql_type = Bool)]
    member: bool,
    #[diesel(sql_type = Bool)]
    user_present: bool,
}

/// Ensure the verified signup owner has an explicit organization membership.
///
/// Cloud plan user counts and admin checks resolve `user_organizations`; the
/// xrm_contacts attribution alone is not a seat. This is idempotent so retries
/// and verified-login reconciliation converge on one owner row. The check and
/// insert run in one Users entitlement transaction: concurrent last-seat
/// signups serialize on the advisory lock and only the winner owns a seat.
pub(crate) fn ensure_owner_membership(
    conn: &mut PgConnection,
    attempt: &AttemptRow,
) -> Result<(), String> {
    let (Some(directory_user_id), Some(org_id)) =
        (attempt.directory_user_id.as_deref(), attempt.org_id)
    else {
        return Ok(());
    };
    let Some(user_id) =
        botsecurity::botsecurity_core::canonical_identity::canonical_user_id(directory_user_id)
    else {
        return Ok(());
    };
    ensure_owner_membership_for(conn, user_id, org_id, attempt.branch_id)
}

pub(crate) fn ensure_owner_membership_for(
    conn: &mut PgConnection,
    user_id: Uuid,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<(), String> {
    use botbilling::entitlements::{
        assert_org_entitlement_tx, lock_org_entitlement_tx, EntitlementError,
        EntitlementResource,
    };
    conn.transaction::<(), EntitlementError, _>(|tx| {
        lock_org_entitlement_tx(tx, org_id, EntitlementResource::Users)?;
        let state = diesel::sql_query(
            "SELECT EXISTS(SELECT 1 FROM user_organizations WHERE user_id = $1 AND org_id = $2) AS member, \
                    EXISTS(SELECT 1 FROM users WHERE id = $1) AS user_present",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<SqlUuid, _>(org_id)
        .get_result::<OwnerMembershipStateRow>(tx)?;
        if state.member || !state.user_present {
            return Ok(());
        }
        assert_org_entitlement_tx(tx, org_id, branch_id, EntitlementResource::Users)?;
        diesel::sql_query(
            "INSERT INTO user_organizations (user_id, org_id, role, is_default, joined_at) \
             SELECT $1, $2, 'owner', \
                    NOT EXISTS (SELECT 1 FROM user_organizations WHERE user_id = $1), $3 \
             WHERE EXISTS (SELECT 1 FROM users WHERE id = $1) \
               AND NOT EXISTS ( \
                   SELECT 1 FROM user_organizations WHERE user_id = $1 AND org_id = $2)",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<SqlUuid, _>(org_id)
        .bind::<Timestamptz, _>(Utc::now())
        .execute(tx)?;
        Ok(())
    })
    .map_err(|error| format!("signup owner membership: {error}"))?;
    Ok(())
}

/// Idempotently allocates the durable owner rows for a verified attempt.
/// Returns `Ok` without changes when the attempt already owns its resources.
pub(crate) fn ensure_allocation(
    conn: &mut PgConnection,
    attempt: &mut AttemptRow,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if attempt.org_id.is_some() && attempt.branch_id.is_some() && attempt.bot_id.is_some() {
        ensure_stages_for_attempt(conn, attempt, now)?;
        if let Some(refreshed) = load_attempt_by_id(conn, attempt.id)? {
            *attempt = refreshed;
        }
        return Ok(());
    }
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map_err(|e| format!("signup allocation BEGIN: {e}"))?;
    match allocate_inner(conn, attempt.id, now) {
        Ok(allocated) => {
            if let Err(e) = diesel::sql_query("COMMIT").execute(conn) {
                let _ = diesel::sql_query("ROLLBACK").execute(conn);
                return Err(format!("signup allocation COMMIT: {e}"));
            }
            *attempt = allocated;
            Ok(())
        }
        Err(error) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            Err(format!("signup allocation rolled back: {error}"))
        }
    }
}

#[derive(QueryableByName)]
struct PlanCountsRow {
    #[diesel(sql_type = BigInt)]
    free_accounts: i64,
    #[diesel(sql_type = BigInt)]
    shared_accounts: i64,
}

/// Counts organizations that currently consume a Free or Standard capacity
/// slot (#4649/#4653). Every real organization counts as Free unless it holds
/// an active/trialing paid contract, so legacy organizations with no recurring
/// contract (the fallback-Free population) are included instead of being
/// invisible to the signup gate.
pub(crate) fn active_plan_accounts(conn: &mut PgConnection) -> Result<(u32, u32), String> {
    let row: PlanCountsRow = diesel::sql_query(
        "SELECT \
           (SELECT COUNT(*) FROM organizations o \
             WHERE o.org_id <> '00000000-0000-0000-0000-000000000000'::uuid \
               AND NOT EXISTS ( \
                 SELECT 1 FROM billing_recurring br \
                  WHERE (br.org_id = o.org_id \
                         OR (br.org_id IS NULL AND br.branch_id IN (SELECT b.id FROM branches b WHERE b.org_id = o.org_id))) \
                    AND br.status IN ('active', 'trialing') \
                    AND LOWER(TRIM(COALESCE(br.plan_key, ''))) IN ( \
                      'shared', 'shared-trial', 'standard', 'standard-plan', 'standard-trial', \
                      'private-cloud', 'private_cloud', 'private', 'private-server')))::bigint \
             AS free_accounts, \
           (SELECT COUNT(DISTINCT o.org_id) FROM billing_recurring br \
             LEFT JOIN branches b ON b.id = br.branch_id AND br.org_id IS NULL \
             JOIN organizations o ON o.org_id = COALESCE(br.org_id, b.org_id) \
             WHERE o.org_id <> '00000000-0000-0000-0000-000000000000'::uuid \
               AND br.status IN ('active', 'trialing') \
               AND LOWER(TRIM(COALESCE(br.plan_key, ''))) IN ( \
                 'shared', 'shared-trial', 'standard', 'standard-plan', 'standard-trial'))::bigint \
             AS shared_accounts",
    )
    .get_result(conn)
    .map_err(|e| format!("signup active plan counts: {e}"))?;
    Ok((
        row.free_accounts.max(0) as u32,
        row.shared_accounts.max(0) as u32,
    ))
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

pub(crate) fn signup_identity_attempt_count(
    conn: &mut PgConnection,
    email: &str,
    since: DateTime<Utc>,
) -> Result<i64, String> {
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM signup_attempts \
         WHERE LOWER(email) = LOWER($1) AND created_at > $2",
    )
    .bind::<SqlText, _>(email)
    .bind::<Timestamptz, _>(since)
    .get_result(conn)
    .map_err(|e| format!("signup identity attempt count: {e}"))?;
    Ok(row.n)
}

pub(crate) fn signup_domain_attempt_count(
    conn: &mut PgConnection,
    domain: &str,
    since: DateTime<Utc>,
) -> Result<i64, String> {
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM signup_attempts \
         WHERE LOWER(SPLIT_PART(email, '@', 2)) = LOWER($1) AND created_at > $2",
    )
    .bind::<SqlText, _>(domain)
    .bind::<Timestamptz, _>(since)
    .get_result(conn)
    .map_err(|e| format!("signup domain attempt count: {e}"))?;
    Ok(row.n)
}
