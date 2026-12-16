//! Preflight validation, migration review and plan-revision hashing.

use super::inventory::{scan_for_secret, sha256_hex};
use super::model::*;
use serde_json::{json, Value};
use uuid::Uuid;

fn check(id: &str, ready: bool, evidence: String, owner: &str) -> PreflightCheck {
    PreflightCheck {
        id: id.to_string(),
        state: if ready { CheckState::Ready } else { CheckState::Blocked },
        evidence,
        owner: owner.to_string(),
    }
}

/// Destination features the manifest requires based on the data it contains.
#[must_use]
pub fn required_features(manifest: &InventoryManifest) -> Vec<&'static str> {
    let mut features = Vec::new();
    for item in &manifest.items {
        let feature = match item.category {
            InventoryCategory::DriveObjects => Some("drive"),
            InventoryCategory::StructuredRecords => Some("structured_records"),
            InventoryCategory::Xrm => Some("xrm"),
            InventoryCategory::Conversations => Some("conversations"),
            InventoryCategory::Automations => Some("automations"),
            InventoryCategory::ModelSettings => Some("model_settings"),
            InventoryCategory::Integrations => Some("integrations"),
            InventoryCategory::PublishedUrls | InventoryCategory::Aliases => Some("routing"),
            InventoryCategory::MembersRoles => Some("identity"),
            InventoryCategory::Branches | InventoryCategory::Bots => Some("workspaces"),
        };
        if let Some(feature) = feature {
            if !features.contains(&feature) {
                features.push(feature);
            }
        }
    }
    features
}

fn accounting_transfer_requested(manifest: &InventoryManifest) -> bool {
    manifest.items.iter().any(|item| {
        item.metadata
            .get("move_historical_accounting")
            .and_then(Value::as_bool)
            == Some(true)
    })
}

fn capacity_check(manifest: &InventoryManifest, destination: &DestinationTarget) -> Result<(), MigrationRefusal> {
    match destination.capacity_bytes {
        None => Err(MigrationRefusal::CapacityUnknown),
        Some(available) if available < manifest.total_bytes => Err(MigrationRefusal::CapacityInsufficient {
            needed: manifest.total_bytes,
            available,
        }),
        Some(_) => Ok(()),
    }
}

fn region_check(destination: &DestinationTarget) -> Result<(), MigrationRefusal> {
    let approved = destination
        .approved_regions
        .iter()
        .any(|region| region.eq_ignore_ascii_case(destination.region.trim()));
    if approved {
        Ok(())
    } else {
        Err(MigrationRefusal::RegionNotApproved {
            region: destination.region.clone(),
        })
    }
}

fn compatibility_check(destination: &DestinationTarget, manifest: &InventoryManifest) -> Result<(), MigrationRefusal> {
    if destination.compatibility_version.trim() != destination.required_compatibility.trim() {
        return Err(MigrationRefusal::CompatibilityBlocked {
            expected: destination.required_compatibility.clone(),
            actual: destination.compatibility_version.clone(),
        });
    }
    let needed = required_features(manifest);
    let missing: Vec<&str> = needed
        .into_iter()
        .filter(|feature| {
            !destination
                .supported_features
                .iter()
                .any(|supported| supported.eq_ignore_ascii_case(feature))
        })
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(MigrationRefusal::CompatibilityBlocked {
            expected: missing.join(","),
            actual: destination.supported_features.join(","),
        })
    }
}

fn ownership_check(customer: &CustomerAuthorization, destination: &DestinationTarget) -> Result<(), MigrationRefusal> {
    if destination.ownership_verified && destination.owner_id == customer.customer_owner_id {
        Ok(())
    } else {
        Err(MigrationRefusal::OwnershipUnverified)
    }
}

fn binding_error(options: &ReviewOptions) -> Option<String> {
    if options.operational_owner.trim().is_empty() {
        return Some("operational_owner is required".to_string());
    }
    if options.cutover_timezone.trim().is_empty() {
        return Some("cutover_timezone is required".to_string());
    }
    if options.retention_days == 0 {
        return Some("retention_days must be positive".to_string());
    }
    if options.credential_bindings.is_empty() {
        return Some("at least one credential binding is required".to_string());
    }
    for binding in &options.credential_bindings {
        if binding.name.trim().is_empty()
            || binding.source_secret_ref.trim().is_empty()
            || binding.destination_secret_ref.trim().is_empty()
        {
            return Some(format!("binding {} has an empty reference", binding.name));
        }
        if !binding.approved {
            return Some(format!("binding {} is not approved", binding.name));
        }
    }
    if let Ok(value) = serde_json::to_value(options) {
        if let Some(key) = scan_for_secret(&value) {
            return Some(format!("secret value present in bundle field {key}"));
        }
    }
    None
}

/// Pure deterministic preflight report. Every check carries an owner so a
/// blocked plan tells the customer who must act.
#[must_use]
pub fn preflight(
    manifest: &InventoryManifest,
    customer: &CustomerAuthorization,
    destination: &DestinationTarget,
    options: &ReviewOptions,
) -> PreflightReport {
    let mut checks = Vec::new();

    let authorized = customer.authorized && customer.source_org_id == manifest.source.org_id;
    checks.push(check(
        "authorization",
        authorized,
        if authorized {
            format!("customer owner {} is authorized for source org", customer.customer_owner_id)
        } else {
            "customer owner is not authorized for the source organization".to_string()
        },
        "customer_owner",
    ));

    let isolation_ready = manifest.items.iter().all(|item| {
        item.owner_org_id == manifest.source.org_id
            && item.owner_branch_id == manifest.source.branch_id
            && item.owner_workspace_id == manifest.source.workspace_id
    });
    checks.push(check(
        "tenant_isolation",
        isolation_ready,
        if isolation_ready {
            format!("{} item(s) scoped to workspace {}", manifest.items.len(), manifest.source.workspace_id)
        } else {
            "inventory includes an item outside the source workspace".to_string()
        },
        "migration_engine",
    ));

    let ownership = ownership_check(customer, destination);
    checks.push(check(
        "destination_ownership",
        ownership.is_ok(),
        match &ownership {
            Ok(()) => format!("destination owner {} verified", destination.owner_id),
            Err(refusal) => refusal.to_string(),
        },
        "customer_owner",
    ));

    let capacity = capacity_check(manifest, destination);
    checks.push(check(
        "capacity",
        capacity.is_ok(),
        match &capacity {
            Ok(()) => format!(
                "{} byte(s) available for {} byte(s)",
                destination.capacity_bytes.unwrap_or(0),
                manifest.total_bytes
            ),
            Err(refusal) => refusal.to_string(),
        },
        "destination_provider",
    ));

    let region = region_check(destination);
    checks.push(check(
        "region",
        region.is_ok(),
        match &region {
            Ok(()) => format!("region {} is approved", destination.region),
            Err(refusal) => refusal.to_string(),
        },
        "migration_operator",
    ));

    let compatibility = compatibility_check(destination, manifest);
    checks.push(check(
        "compatibility",
        compatibility.is_ok(),
        match &compatibility {
            Ok(()) => format!(
                "destination {} supports required features {:?}",
                destination.compatibility_version,
                required_features(manifest)
            ),
            Err(refusal) => refusal.to_string(),
        },
        "migration_engine",
    ));

    let accounting_bad = accounting_transfer_requested(manifest);
    checks.push(check(
        "historical_accounting",
        !accounting_bad,
        if accounting_bad {
            "historical seller accounting must stay at the issuer".to_string()
        } else {
            format!(
                "historical accounting stays at issuer {}",
                manifest.source.seller_id
            )
        },
        "billing_owner",
    ));

    let binding_problem = binding_error(options);
    checks.push(check(
        "credential_rebinding",
        binding_problem.is_none(),
        binding_problem.clone().unwrap_or_else(|| {
            format!(
                "{} credential binding(s) approved; destination credentials rebind from {}",
                options.credential_bindings.len(),
                destination.secret_store_ref
            )
        }),
        "migration_operator",
    ));

    let secret_keys: Vec<String> = manifest
        .items
        .iter()
        .filter_map(|item| scan_for_secret(&item.metadata))
        .collect();
    checks.push(check(
        "secret_scan",
        secret_keys.is_empty(),
        if secret_keys.is_empty() {
            "no direct secret values in migration bundle".to_string()
        } else {
            format!("secret value found in metadata: {}", secret_keys.join(", "))
        },
        "migration_engine",
    ));

    let unsupported_ready = manifest.unsupported.is_empty();
    checks.push(check(
        "unsupported_data",
        unsupported_ready,
        if unsupported_ready {
            "no unsupported data items".to_string()
        } else {
            format!(
                "{} unsupported item(s): {}",
                manifest.unsupported.len(),
                manifest
                    .unsupported
                    .iter()
                    .map(|item| item.key.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        },
        "customer_owner",
    ));

    let ready = checks.iter().all(PreflightCheck::is_ready);
    PreflightReport { checks, ready }
}

/// Returns the first typed refusal explaining why preflight is blocked.
pub fn preflight_refusal(
    manifest: &InventoryManifest,
    customer: &CustomerAuthorization,
    destination: &DestinationTarget,
    options: &ReviewOptions,
) -> Option<MigrationRefusal> {
    if !(customer.authorized && customer.source_org_id == manifest.source.org_id) {
        return Some(MigrationRefusal::Unauthorized);
    }
    if !manifest.items.iter().all(|item| {
        item.owner_org_id == manifest.source.org_id
            && item.owner_branch_id == manifest.source.branch_id
            && item.owner_workspace_id == manifest.source.workspace_id
    }) {
        return Some(MigrationRefusal::NeighborIncluded {
            item: "outside-workspace".to_string(),
        });
    }
    if let Err(refusal) = ownership_check(customer, destination) {
        return Some(refusal);
    }
    if let Err(refusal) = capacity_check(manifest, destination) {
        return Some(refusal);
    }
    if let Err(refusal) = region_check(destination) {
        return Some(refusal);
    }
    if let Err(refusal) = compatibility_check(destination, manifest) {
        return Some(refusal);
    }
    if accounting_transfer_requested(manifest) {
        return Some(MigrationRefusal::PreflightBlocked {
            checks: vec!["historical_accounting".to_string()],
        });
    }
    if let Some(key) = manifest
        .items
        .iter()
        .find_map(|item| scan_for_secret(&item.metadata))
    {
        return Some(MigrationRefusal::SecretInBundle { key });
    }
    if !manifest.unsupported.is_empty() {
        return Some(MigrationRefusal::UnsupportedData {
            count: manifest.unsupported.len(),
        });
    }
    if let Some(problem) = binding_error(options) {
        return Some(MigrationRefusal::PreflightBlocked {
            checks: vec![problem],
        });
    }
    None
}

/// Hash that approvals bind to. Any manifest, destination, option or window
/// change produces a new revision, making older approvals stale.
#[must_use]
pub fn compute_plan_revision(
    manifest: &InventoryManifest,
    source: &SourceScope,
    destination: &DestinationTarget,
    options: &ReviewOptions,
    window: Option<&MigrationWindow>,
) -> String {
    let payload = json!({
        "manifest_sha256": manifest.sha256,
        "source": source,
        "destination": destination,
        "options": options,
        "window": window,
    });
    match serde_json::to_vec(&payload) {
        Ok(bytes) => sha256_hex(&bytes),
        Err(error) => {
            tracing::error!("workspace migration plan revision failed: {error}");
            sha256_hex(b"plan-revision-error")
        }
    }
}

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
    if let Some(problem) = binding_error(options) {
        return Err(MigrationRefusal::Malformed { field: problem });
    }
    if let Some(window) = window {
        if window.starts_at >= window.ends_at {
            return Err(MigrationRefusal::WindowInvalid {
                reason: "window must end after it starts".to_string(),
            });
        }
        if window.timezone.trim().is_empty() {
            return Err(MigrationRefusal::WindowInvalid {
                reason: "window timezone is required".to_string(),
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
