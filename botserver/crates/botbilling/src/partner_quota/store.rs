//! PostgreSQL access for partner offer-revision snapshots and contract pins
//! (#4655). Uses existing `provider_offers.requirements`,
//! `provider_commercial_links.metadata` and `billing_recurring` rows so no
//! schema migration is required.

use diesel::prelude::*;
use diesel::sql_types::{Bool, Int4, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::OptionalExtension;
use uuid::Uuid;

use super::ceilings::enforce_partner_policy;
use super::registry::PartnerPlanRegistry;
use super::resolver::{
    ContractQuotaInput, ContractQuotaScope, PinOutcome, QuotaResolutionRequest,
    ResolvedQuotaPolicy,
};
use super::snapshot::{policy_sha256, snapshot_from_requirements};
use super::types::{
    is_partner_plan_key, decode_partner_plan_key, OfferRevisionQuotaSnapshot,
    PartnerQuotaError, PARTNER_QUOTA_SCHEMA_VERSION,
};

const CONTRACT_PIN_LINK_KIND: &str = "contract_quota_snapshot";

#[derive(diesel::QueryableByName)]
struct PinRow {
    #[diesel(sql_type = SqlUuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    provider_branch_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    customer_org_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    customer_branch_id: Option<Uuid>,
    #[diesel(sql_type = Jsonb)]
    metadata: serde_json::Value,
}

#[derive(diesel::QueryableByName)]
struct OfferRevisionRow {
    #[diesel(sql_type = SqlUuid)]
    provider_org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    provider_branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    plan: String,
    #[diesel(sql_type = Int4)]
    revision: i32,
    #[diesel(sql_type = Jsonb)]
    requirements: serde_json::Value,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone)]
pub struct ContractResolutionInput {
    pub contract_id: Uuid,
    pub plan_key: Option<String>,
    pub org_id: Uuid,
    pub branch_id: Option<Uuid>,
}

fn validate_snapshot(snapshot: &OfferRevisionQuotaSnapshot) -> Result<(), PartnerQuotaError> {
    snapshot.validate_shape()?;
    let computed = policy_sha256(&snapshot.policy)?;
    if computed != snapshot.policy_sha256 {
        return Err(PartnerQuotaError::SnapshotHashMismatch);
    }
    enforce_partner_policy(&snapshot.policy, snapshot.operator_override.as_ref())?;
    Ok(())
}

fn pin_rows(
    conn: &mut PgConnection,
    contract_id: Uuid,
) -> Result<Vec<PinRow>, PartnerQuotaError> {
    diesel::sql_query(
        "SELECT provider_org_id, provider_branch_id, customer_org_id, customer_branch_id, \
                metadata \
           FROM provider_commercial_links \
          WHERE entity_id = $1 AND link_kind = $2 \
          ORDER BY created_at ASC LIMIT 2",
    )
    .bind::<SqlUuid, _>(contract_id)
    .bind::<Text, _>(CONTRACT_PIN_LINK_KIND)
    .load::<PinRow>(conn)
    .map_err(|error| PartnerQuotaError::Database(error.to_string()))
}

fn check_pin_owner(row: &PinRow, contract: &ContractQuotaScope) -> Result<(), PartnerQuotaError> {
    if row.customer_org_id != Some(contract.customer_org_id)
        || row.customer_branch_id != contract.customer_branch_id
    {
        return Err(PartnerQuotaError::ContractScopeMismatch);
    }
    Ok(())
}

fn parse_pin_row(row: &PinRow) -> Result<OfferRevisionQuotaSnapshot, PartnerQuotaError> {
    let snapshot: OfferRevisionQuotaSnapshot =
        serde_json::from_value(row.metadata.clone())?;
    validate_snapshot(&snapshot)?;
    if row.provider_org_id != snapshot.provider_org_id {
        return Err(PartnerQuotaError::CrossProviderPolicy {
            expected: row.provider_org_id,
            actual: snapshot.provider_org_id,
        });
    }
    if row.provider_branch_id != snapshot.provider_branch_id {
        return Err(PartnerQuotaError::CrossBranchPolicy {
            expected: row.provider_branch_id,
            actual: snapshot.provider_branch_id,
        });
    }
    Ok(snapshot)
}

/// Load the single pinned quota snapshot for a contract, if any.
pub fn load_contract_snapshot(
    conn: &mut PgConnection,
    contract_id: Uuid,
) -> Result<Option<OfferRevisionQuotaSnapshot>, PartnerQuotaError> {
    let rows = pin_rows(conn, contract_id)?;
    if rows.len() > 1 {
        return Err(PartnerQuotaError::AmbiguousPolicy(format!(
            "contract {contract_id} has multiple pinned quota snapshots"
        )));
    }
    match rows.first() {
        Some(row) => Ok(Some(parse_pin_row(row)?)),
        None => Ok(None),
    }
}

/// Load and verify an immutable provider offer-revision policy snapshot.
pub fn load_offer_revision_snapshot(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    offer_id: Uuid,
    revision: u64,
) -> Result<Option<OfferRevisionQuotaSnapshot>, PartnerQuotaError> {
    let revision_i32 = i32::try_from(revision).map_err(|_| {
        PartnerQuotaError::InvalidOfferRevision(format!(
            "revision {revision} is outside the provider_offers integer range"
        ))
    })?;
    let rows = diesel::sql_query(
        "SELECT provider_org_id, provider_branch_id, id, plan, revision, requirements, \
                created_at \
           FROM provider_offers \
          WHERE provider_org_id = $1 AND id = $2 AND revision = $3 \
          LIMIT 2",
    )
    .bind::<SqlUuid, _>(provider_org_id)
    .bind::<SqlUuid, _>(offer_id)
    .bind::<Int4, _>(revision_i32)
    .load::<OfferRevisionRow>(conn)
    .map_err(|error| PartnerQuotaError::Database(error.to_string()))?;
    if rows.len() > 1 {
        return Err(PartnerQuotaError::AmbiguousPolicy(format!(
            "offer {offer_id} revision {revision} matched multiple rows"
        )));
    }
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    snapshot_from_requirements(
        row.provider_org_id,
        row.provider_branch_id,
        row.id,
        &row.plan,
        revision,
        Some(row.created_at),
        &row.requirements,
    )
}

/// Pin an accepted offer revision snapshot to a customer contract.
///
/// Verifies the contract/provider/branch scope and that the immutable offer
/// revision row contains the exact same policy hash. Repeating the same pin
/// is idempotent; pinning a different snapshot to the same contract conflicts.
pub fn pin_contract_snapshot(
    conn: &mut PgConnection,
    contract: &ContractQuotaScope,
    snapshot: &OfferRevisionQuotaSnapshot,
) -> Result<PinOutcome, PartnerQuotaError> {
    validate_snapshot(snapshot)?;
    if contract.provider_org_id.is_nil() {
        return Err(PartnerQuotaError::ContractProviderMissing);
    }
    if contract.provider_org_id != snapshot.provider_org_id {
        return Err(PartnerQuotaError::CrossProviderPolicy {
            expected: contract.provider_org_id,
            actual: snapshot.provider_org_id,
        });
    }
    if contract.provider_branch_id != snapshot.provider_branch_id {
        return Err(PartnerQuotaError::CrossBranchPolicy {
            expected: contract.provider_branch_id,
            actual: snapshot.provider_branch_id,
        });
    }
    let stored = load_offer_revision_snapshot(
        conn,
        snapshot.provider_org_id,
        snapshot.offer_id,
        snapshot.offer_revision,
    )?
    .ok_or(PartnerQuotaError::OfferRevisionNotFound {
        provider_org_id: snapshot.provider_org_id,
        offer_id: snapshot.offer_id,
        revision: snapshot.offer_revision,
    })?;
    if stored.policy_sha256 != snapshot.policy_sha256 || stored.plan != snapshot.plan {
        return Err(PartnerQuotaError::SnapshotHashMismatch);
    }
    let existing_rows = pin_rows(conn, contract.contract_id)?;
    if existing_rows.len() > 1 {
        return Err(PartnerQuotaError::AmbiguousPolicy(format!(
            "contract {} has multiple pinned quota snapshots",
            contract.contract_id
        )));
    }
    if let Some(row) = existing_rows.first() {
        check_pin_owner(row, contract)?;
        let existing = parse_pin_row(row)?;
        if existing == *snapshot {
            return Ok(PinOutcome::AlreadyPinned);
        }
        return Err(PartnerQuotaError::PinnedSnapshotConflict(
            contract.contract_id,
        ));
    }
    let metadata = serde_json::to_value(snapshot)?;
    let relationship_key = format!("contract:{}", contract.contract_id);
    let external_ref = format!("{}:{}", snapshot.offer_id, snapshot.offer_revision);
    let inserted = diesel::sql_query(
        "INSERT INTO provider_commercial_links \
         (id, provider_org_id, provider_branch_id, customer_org_id, customer_branch_id, \
          relationship_key, link_kind, entity_id, external_ref, metadata, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), NOW()) \
         ON CONFLICT (provider_org_id, relationship_key, link_kind) DO NOTHING",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(contract.provider_org_id)
    .bind::<SqlUuid, _>(contract.provider_branch_id)
    .bind::<SqlUuid, _>(contract.customer_org_id)
    .bind::<Nullable<SqlUuid>, _>(contract.customer_branch_id)
    .bind::<Text, _>(&relationship_key)
    .bind::<Text, _>(CONTRACT_PIN_LINK_KIND)
    .bind::<Nullable<SqlUuid>, _>(Some(contract.contract_id))
    .bind::<Nullable<Text>, _>(Some(external_ref.as_str()))
    .bind::<Jsonb, _>(&metadata)
    .execute(conn)
    .map_err(|error| PartnerQuotaError::Database(error.to_string()))?;
    if inserted > 0 {
        return Ok(PinOutcome::Pinned);
    }
    let rows = pin_rows(conn, contract.contract_id)?;
    let existing = rows
        .first()
        .ok_or_else(|| PartnerQuotaError::Database("contract pin vanished".to_string()))?;
    check_pin_owner(existing, contract)?;
    let existing = parse_pin_row(existing)?;
    if existing == *snapshot {
        Ok(PinOutcome::AlreadyPinned)
    } else {
        Err(PartnerQuotaError::PinnedSnapshotConflict(
            contract.contract_id,
        ))
    }
}

/// Resolve a contract through the partner quota resolver.
///
/// Returns `Ok(None)` for platform-only contracts so existing catalog plan
/// resolution continues through the same number path.
pub fn resolve_partner_contract_with_conn(
    conn: &mut PgConnection,
    input: &ContractResolutionInput,
) -> Result<Option<ResolvedQuotaPolicy>, PartnerQuotaError> {
    let rows = pin_rows(conn, input.contract_id)?;
    if rows.len() > 1 {
        return Err(PartnerQuotaError::AmbiguousPolicy(format!(
            "contract {} has multiple pinned quota snapshots",
            input.contract_id
        )));
    }
    if let Some(row) = rows.first() {
        let snapshot = parse_pin_row(row)?;
        let reference = decode_partner_plan_key(input.plan_key.as_deref().unwrap_or("")).map(
            |(offer_id, revision)| super::resolver::OfferRevisionReference {
                provider_org_id: row.provider_org_id,
                provider_branch_id: Some(row.provider_branch_id),
                offer_id,
                plan: snapshot.plan.clone(),
                revision,
            },
        );
        let contract = ContractQuotaInput {
            contract_id: input.contract_id,
            provider_org_id: Some(row.provider_org_id),
            provider_branch_id: Some(row.provider_branch_id),
            customer_org_id: row.customer_org_id.ok_or(PartnerQuotaError::ContractScopeMismatch)?,
            customer_branch_id: row.customer_branch_id,
            plan_key: input.plan_key.clone(),
            pinned_snapshot: Some(snapshot),
            offer_reference: reference,
        };
        let request = QuotaResolutionRequest {
            customer_org_id: input.org_id,
            customer_branch_id: input.branch_id,
            provider_org_id: Some(row.provider_org_id),
            platform_plan_id: None,
            contract: Some(contract),
        };
        let registry = PartnerPlanRegistry::new();
        return registry.resolve(&request).map(Some);
    }
    if is_partner_plan_key(input.plan_key.as_deref()) {
        return Err(PartnerQuotaError::PinnedSnapshotMissing(input.contract_id));
    }
    Ok(None)
}

/// Store a provider offer revision's canonical requirements with a sealed
/// quota snapshot. Kept here so the schema version and hash stay centralized.
pub fn sealed_snapshot_metadata(
    snapshot: &OfferRevisionQuotaSnapshot,
) -> Result<serde_json::Value, PartnerQuotaError> {
    validate_snapshot(snapshot)?;
    if snapshot.schema_version != PARTNER_QUOTA_SCHEMA_VERSION {
        return Err(PartnerQuotaError::InvalidSchemaVersion {
            expected: PARTNER_QUOTA_SCHEMA_VERSION,
            actual: snapshot.schema_version,
        });
    }
    let mut value = serde_json::to_value(snapshot)?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "policy_sha256".to_string(),
            serde_json::Value::String(snapshot.policy_sha256.clone()),
        );
    }
    Ok(value)
}

/// Query only the active/trialing contract row used by quota resolution tests.
pub fn contract_exists_for_customer(
    conn: &mut PgConnection,
    contract_id: Uuid,
    customer_org_id: Uuid,
    customer_branch_id: Option<Uuid>,
) -> Result<bool, PartnerQuotaError> {
    #[derive(diesel::QueryableByName)]
    struct ExistsRow {
        #[diesel(sql_type = Bool)]
        present: bool,
    }
    let row = diesel::sql_query(
        "SELECT EXISTS(SELECT 1 FROM billing_recurring br \
           JOIN branches b ON b.id = br.branch_id \
          WHERE br.id = $1 AND b.org_id = $2 \
            AND ($3::uuid IS NULL OR br.branch_id = $3)) AS present",
    )
    .bind::<SqlUuid, _>(contract_id)
    .bind::<SqlUuid, _>(customer_org_id)
    .bind::<Nullable<SqlUuid>, _>(customer_branch_id)
    .get_result::<ExistsRow>(conn)
    .optional()
    .map_err(|error| PartnerQuotaError::Database(error.to_string()))?
    .map(|row| row.present)
    .unwrap_or(false);
    Ok(row)
}
