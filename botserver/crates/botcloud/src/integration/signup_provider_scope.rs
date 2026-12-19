//! Signup seller binding (#4225): an explicit provider slug or the explicit
//! installation default decides the seller; never e-mail, DNS or row order.
//! The customer account, service binding and typed record links are created in
//! the same transaction as the customer organization/branch.

use super::*;
use diesel::OptionalExtension;

use botbilling::commercial::{local_installation_id, ProviderStatus};

#[derive(Debug, Clone)]
pub struct SignupSeller {
    pub provider_id: Uuid,
    pub operating_org_id: Uuid,
    pub installation_id: Uuid,
    pub slug: String,
}

#[derive(Debug, Clone)]
pub struct SignupSellerBinding {
    pub provider_id: Uuid,
    pub customer_account_id: Uuid,
    pub service_binding_id: Uuid,
    pub slug: String,
}

#[derive(QueryableByName)]
struct ProviderSignupRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    installation_id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    operating_org_id: Uuid,
    #[diesel(sql_type = Text)]
    slug: String,
    #[diesel(sql_type = Text)]
    status: String,
}

fn provider_from_row(row: ProviderSignupRow) -> Result<SignupSeller, String> {
    let status = ProviderStatus::parse(&row.status)
        .ok_or_else(|| format!("signup_seller: unknown provider status '{}'", row.status))?;
    if !status.accepts_new_sales() {
        return Err(format!(
            "signup_seller: provider '{}' is not accepting new signups",
            row.slug
        ));
    }
    Ok(SignupSeller {
        provider_id: row.id,
        operating_org_id: row.operating_org_id,
        installation_id: row.installation_id,
        slug: row.slug,
    })
}

/// Resolves the seller for a new signup from an explicit public slug or the
/// installation's explicit default provider.
pub fn resolve_signup_seller_inner(
    conn: &mut PgConnection,
    requested_slug: Option<&str>,
) -> Result<Option<SignupSeller>, String> {
    let installation_id = local_installation_id();
    if let Some(raw_slug) = requested_slug.map(str::trim).filter(|s| !s.is_empty()) {
        let slug = raw_slug.to_ascii_lowercase();
        let row: Option<ProviderSignupRow> = diesel::sql_query(
            "SELECT id, installation_id, operating_org_id, slug, status \
               FROM saas_providers \
              WHERE installation_id = $1 AND slug = $2 LIMIT 1",
        )
        .bind::<DieselUuid, _>(installation_id)
        .bind::<Text, _>(slug)
        .get_result::<ProviderSignupRow>(conn)
        .optional()
        .map_err(|e| format!("signup seller lookup: {e}"))?;
        return match row {
            Some(row) => provider_from_row(row).map(Some),
            None => Err("signup_seller: unknown provider slug".to_string()),
        };
    }

    #[derive(QueryableByName)]
    struct DefaultRow {
        #[diesel(sql_type = Nullable<DieselUuid>)]
        default_provider_id: Option<Uuid>,
    }
    let default: Option<DefaultRow> = diesel::sql_query(
        "SELECT default_provider_id FROM saas_installations WHERE id = $1 LIMIT 1",
    )
    .bind::<DieselUuid, _>(installation_id)
    .get_result::<DefaultRow>(conn)
    .optional()
    .map_err(|e| format!("signup installation lookup: {e}"))?;
    let Some(provider_id) = default.and_then(|row| row.default_provider_id) else {
        return Ok(None);
    };
    let row: Option<ProviderSignupRow> = diesel::sql_query(
        "SELECT id, installation_id, operating_org_id, slug, status \
           FROM saas_providers \
          WHERE installation_id = $1 AND id = $2 LIMIT 1",
    )
    .bind::<DieselUuid, _>(installation_id)
    .bind::<DieselUuid, _>(provider_id)
    .get_result::<ProviderSignupRow>(conn)
    .optional()
    .map_err(|e| format!("signup default seller lookup: {e}"))?;
    match row {
        Some(row) => provider_from_row(row).map(Some),
        None => Ok(None),
    }
}

fn link_signup_record_inner(
    conn: &mut PgConnection,
    installation_id: Uuid,
    provider_id: Uuid,
    customer_account_id: Uuid,
    record_type: &str,
    record_id: Uuid,
    legal_issuer_org_id: Uuid,
    historic_owner_org_id: Uuid,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO saas_commercial_record_links \
         (id, installation_id, provider_id, customer_account_id, record_type, record_id, \
          legal_issuer_org_id, historic_owner_org_id, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'active', NOW(), NOW()) \
         ON CONFLICT (record_type, record_id) DO NOTHING",
    )
    .bind::<DieselUuid, _>(Uuid::new_v4())
    .bind::<DieselUuid, _>(installation_id)
    .bind::<DieselUuid, _>(provider_id)
    .bind::<DieselUuid, _>(customer_account_id)
    .bind::<Text, _>(record_type)
    .bind::<DieselUuid, _>(record_id)
    .bind::<DieselUuid, _>(legal_issuer_org_id)
    .bind::<DieselUuid, _>(historic_owner_org_id)
    .execute(conn)
    .map_err(|e| format!("link signup record {record_type}: {e}"))?;
    Ok(())
}

/// Creates the explicit customer account, active service binding and typed
/// record links for a signup transaction.
pub fn bind_signup_customer_inner(
    conn: &mut PgConnection,
    seller: &SignupSeller,
    customer_org_id: Uuid,
    customer_branch_id: Uuid,
    contact_id: Uuid,
    subscription_id: Option<Uuid>,
    invoice_id: Option<Uuid>,
) -> Result<SignupSellerBinding, String> {
    let account_id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO saas_customer_accounts \
         (id, installation_id, provider_id, customer_org_id, status, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'active', 1, NOW(), NOW())",
    )
    .bind::<DieselUuid, _>(account_id)
    .bind::<DieselUuid, _>(seller.installation_id)
    .bind::<DieselUuid, _>(seller.provider_id)
    .bind::<DieselUuid, _>(customer_org_id)
    .execute(conn)
    .map_err(|e| format!("signup customer account: {e}"))?;

    let service_binding_id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO saas_customer_service_bindings \
         (id, installation_id, provider_id, customer_account_id, customer_org_id, \
          customer_branch_id, service_scope, status, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'workspace', 'active', 1, NOW(), NOW())",
    )
    .bind::<DieselUuid, _>(service_binding_id)
    .bind::<DieselUuid, _>(seller.installation_id)
    .bind::<DieselUuid, _>(seller.provider_id)
    .bind::<DieselUuid, _>(account_id)
    .bind::<DieselUuid, _>(customer_org_id)
    .bind::<DieselUuid, _>(customer_branch_id)
    .execute(conn)
    .map_err(|e| format!("signup customer service binding: {e}"))?;

    link_signup_record_inner(
        conn,
        seller.installation_id,
        seller.provider_id,
        account_id,
        "xrm_link",
        contact_id,
        seller.operating_org_id,
        customer_org_id,
    )?;
    if let Some(subscription_id) = subscription_id {
        link_signup_record_inner(
            conn,
            seller.installation_id,
            seller.provider_id,
            account_id,
            "subscription",
            subscription_id,
            seller.operating_org_id,
            customer_org_id,
        )?;
    }
    if let Some(invoice_id) = invoice_id {
        link_signup_record_inner(
            conn,
            seller.installation_id,
            seller.provider_id,
            account_id,
            "invoice",
            invoice_id,
            seller.operating_org_id,
            customer_org_id,
        )?;
    }
    Ok(SignupSellerBinding {
        provider_id: seller.provider_id,
        customer_account_id: account_id,
        service_binding_id,
        slug: seller.slug.clone(),
    })
}
