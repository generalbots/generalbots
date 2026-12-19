//! Customer-facing migration review construction.

use super::model::*;
use super::planning::{binding_error, compute_plan_revision, options_secret, preflight};
use uuid::Uuid;

/// Builds the customer-facing review. The caller must have validated options.
pub fn build_review(
    job_id: Uuid,
    manifest: &InventoryManifest,
    source: &SourceScope,
    destination: &DestinationTarget,
    customer: &CustomerAuthorization,
    options: &ReviewOptions,
    window: Option<&MigrationWindow>,
) -> Result<MigrationReview, MigrationRefusal> {
    super::inventory::validate_manifest(manifest)?;
    if let Some(key) = options_secret(options) {
        return Err(MigrationRefusal::SecretInBundle { key });
    }
    if let Some(problem) = binding_error(options) {
        return Err(MigrationRefusal::Malformed { field: problem });
    }
    if let Some(window) = window {
        if window.starts_at >= window.ends_at {
            return Err(MigrationRefusal::WindowInvalid {
                reason: "window must end after it starts".to_string(),
            });
        }
        if window.timezone.trim().is_empty() || window.operational_owner.trim().is_empty() {
            return Err(MigrationRefusal::WindowInvalid {
                reason: "window timezone and operational owner are required".to_string(),
            });
        }
    }
    let report = preflight(manifest, customer, destination, options);
    let plan_revision = compute_plan_revision(manifest, source, destination, options, window);
    let seller_transfer_required = destination.seller_id != source.seller_id;
    let last_reversible_point = if window.is_some() {
        "before the first destination write after cutover; routing rollback is verified"
    } else {
        "before the first destination write after cutover"
    };
    Ok(MigrationReview {
        job_id,
        plan_revision,
        manifest_sha256: manifest.sha256.clone(),
        estimated_downtime_secs: options.estimated_downtime_secs,
        copy_size_bytes: manifest.total_bytes,
        item_counts: manifest.counts.clone(),
        unsupported_dependencies: manifest.unsupported.clone(),
        exclusions: manifest.exclusions.clone(),
        renewed_permissions: options.renewed_permissions.clone(),
        operational_owner: options.operational_owner.clone(),
        cutover_timezone: options.cutover_timezone.clone(),
        last_reversible_point: last_reversible_point.to_string(),
        recovery_objective: RecoveryObjective {
            rpo_secs: options.recovery_objective_secs / 2,
            rto_secs: options.recovery_objective_secs,
        },
        seller_transfer_required,
        historical_seller_id: source.seller_id,
        accounting_stays_at_issuer: true,
        credential_bindings: options.credential_bindings.clone(),
        retention_days: options.retention_days,
        preflight: report,
    })
}
