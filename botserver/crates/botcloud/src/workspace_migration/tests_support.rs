use super::super::engine::WorkspaceMigrationJob;
use super::super::inventory::build_manifest;
use super::super::model::*;
use chrono::{DateTime, Duration, TimeZone, Utc};
use serde_json::json;
use std::collections::BTreeMap;
use uuid::Uuid;


pub(super) fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

pub(super) fn source() -> SourceScope {
    SourceScope {
        org_id: Uuid::from_u128(10),
        branch_id: Uuid::from_u128(11),
        workspace_id: Uuid::from_u128(12),
        seller_id: Uuid::from_u128(13),
    }
}

pub(super) fn destination(seller_id: Uuid) -> DestinationTarget {
    DestinationTarget {
        org_id: Uuid::from_u128(20),
        branch_id: Uuid::from_u128(21),
        workspace_id: Uuid::from_u128(22),
        provider: "hetzner".to_string(),
        region: "eu-central".to_string(),
        owner_id: Uuid::from_u128(30),
        ownership_verified: true,
        approved_regions: vec!["eu-central".to_string()],
        capacity_bytes: Some(10_000_000),
        supported_features: vec![
            "workspaces",
            "drive",
            "structured_records",
            "xrm",
            "conversations",
            "automations",
            "model_settings",
            "integrations",
            "routing",
            "identity",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
        compatibility_version: "2026.12".to_string(),
        required_compatibility: "2026.12".to_string(),
        seller_id,
        secret_store_ref: "vault://private-cloud/tenant-30".to_string(),
    }
}

pub(super) fn customer() -> CustomerAuthorization {
    CustomerAuthorization {
        customer_owner_id: Uuid::from_u128(30),
        source_org_id: source().org_id,
        authorized: true,
    }
}

pub(super) fn options() -> ReviewOptions {
    ReviewOptions {
        operational_owner: "migration-ops".to_string(),
        cutover_timezone: "America/Sao_Paulo".to_string(),
        estimated_downtime_secs: 900,
        recovery_objective_secs: 1800,
        renewed_permissions: vec!["workspace-admin".to_string(), "bot-editor".to_string()],
        credential_bindings: vec![CredentialBinding {
            name: "llm".to_string(),
            source_secret_ref: "vault://standard/org-10/llm".to_string(),
            destination_secret_ref: "vault://private-cloud/tenant-30/llm".to_string(),
            approved: true,
        }],
        retention_days: 30,
    }
}

pub(super) fn window() -> MigrationWindow {
    MigrationWindow {
        starts_at: t0() - Duration::hours(1),
        ends_at: t0() + Duration::hours(2),
        timezone: "America/Sao_Paulo".to_string(),
        operational_owner: "migration-ops".to_string(),
    }
}

fn item(
    scope: &SourceScope,
    category: InventoryCategory,
    key: &str,
    digest: &str,
    bytes: u64,
    metadata: serde_json::Value,
) -> InventoryItem {
    InventoryItem {
        category,
        key: key.to_string(),
        digest: digest.to_string(),
        bytes,
        version: Some("v1".to_string()),
        updated_at: Some(t0() - Duration::days(1)),
        owner_org_id: scope.org_id,
        owner_branch_id: scope.branch_id,
        owner_workspace_id: scope.workspace_id,
        metadata,
    }
}

pub(super) fn inventory(scope: &SourceScope) -> Vec<InventoryItem> {
    vec![
        item(scope, InventoryCategory::Branches, "branch:main", "h-branch", 10, json!({})),
        item(scope, InventoryCategory::Bots, "bot:sales", "h-bot", 20, json!({})),
        item(scope, InventoryCategory::PublishedUrls, "url:sales.example", "h-url", 5, json!({})),
        item(scope, InventoryCategory::Aliases, "alias:sales", "h-alias", 5, json!({})),
        item(scope, InventoryCategory::MembersRoles, "member:owner", "h-member", 15, json!({"role": "admin"})),
        item(scope, InventoryCategory::DriveObjects, "drive:doc/1", "h-drive-1", 1000, json!({"version": 1})),
        item(scope, InventoryCategory::StructuredRecords, "table:orders", "h-table", 500, json!({})),
        item(scope, InventoryCategory::Xrm, "xrm:contact/1", "h-xrm", 200, json!({})),
        item(scope, InventoryCategory::Conversations, "chat:session/1", "h-chat", 300, json!({})),
        item(scope, InventoryCategory::Automations, "cron:digest", "h-cron", 40, json!({})),
        item(scope, InventoryCategory::ModelSettings, "model:default", "h-model", 30, json!({"provider": "local"})),
        item(scope, InventoryCategory::Integrations, "integration:mail", "h-int", 60, json!({"secret_ref": "vault://int"})),
    ]
}

pub(super) fn make_job(seller_id: Uuid) -> WorkspaceMigrationJob {
    WorkspaceMigrationJob::plan_from_inventory(
        Uuid::from_u128(100),
        source(),
        destination(seller_id),
        customer(),
        options(),
        Some(window()),
        inventory(&source()),
        vec![Exclusion {
            category: InventoryCategory::DriveObjects,
            key: "drive:tmp/cache".to_string(),
            reason: "regenerable cache".to_string(),
        }],
        Vec::new(),
        t0(),
    )
    .expect("plan")
}

pub(super) fn approve(job: &mut WorkspaceMigrationJob, actor: Uuid, role: &str, kind: ApprovalKind) {
    let revision = job.plan_revision().to_string();
    job.approve(kind, actor, role, &revision, ApprovalDecision::Approved, "ok", t0())
        .expect("approval");
}

pub(super) fn owner() -> Uuid {
    customer().customer_owner_id
}

pub(super) fn backup(job: &WorkspaceMigrationJob) -> BackupRef {
    BackupRef {
        id: Uuid::from_u128(200),
        uri_ref: "backup://encrypted/workspace-12".to_string(),
        sha256: job.manifest.sha256.clone(),
        encrypted: true,
        key_ref: "vault://backup/keys/12".to_string(),
        created_at: t0(),
    }
}

pub(super) fn checks(job: &WorkspaceMigrationJob) -> CutoverChecks {
    CutoverChecks {
        critical_counts: job.manifest.counts.clone(),
        content_hashes: job
            .manifest
            .items
            .iter()
            .map(|item| (item.key.clone(), item.digest.clone()))
            .collect(),
        access_checks_passed: true,
        permissions_verified: true,
        routes_checked: true,
        dns_ready: true,
        links_rewritten: true,
        integrations_rebound: true,
        worker_ownership_moved: true,
        synthetic_bot_ok: true,
        duplicate_jobs_disabled: true,
    }
}

pub(super) fn live_job() -> WorkspaceMigrationJob {
    let mut job = make_job(source().seller_id);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    job.set_backup(backup(&job), owner(), t0()).expect("backup");
    let digest = job.manifest.sha256.clone();
    job.rehearse_restore(&digest, owner(), t0()).expect("rehearsal");
    let empty = BTreeMap::new();
    job.apply_copy_step(MigrationStep::CopySnapshot, &empty, owner(), t0())
        .expect("copy snapshot");
    job.verify_final(checks(&job), owner(), t0()).expect("verify");
    job.freeze_source(owner(), t0()).expect("freeze");
    job.switch_cutover(owner(), None, t0()).expect("switch");
    job
}

pub(super) fn comparison(
    job: &WorkspaceMigrationJob,
    complete: bool,
    disposition: Option<ConflictDisposition>,
) -> RollbackComparison {
    let revision = job.cutover_revision.clone().expect("cutover revision");
    let source_records: BTreeMap<_, _> = job
        .manifest
        .items
        .iter()
        .map(|item| (item.key.clone(), item.digest.clone()))
        .collect();
    let mut destination_records = source_records.clone();
    destination_records.insert("drive:destination-only".to_string(), "h-dest-only".to_string());
    RollbackComparison {
        observation_id: Uuid::from_u128(555),
        cutover_revision: revision,
        observed_at: t0(),
        source: SideLedger {
            side: "source".to_string(),
            complete,
            expected_records: 12,
            records: source_records,
            owner: "source-operator".to_string(),
        },
        destination: SideLedger {
            side: "destination".to_string(),
            complete: true,
            expected_records: 13,
            records: destination_records,
            owner: "destination-operator".to_string(),
        },
        conflicts: vec![RollbackConflict {
            key: "drive:destination-only".to_string(),
            kind: ConflictKind::DestinationOnly,
            detail: "created at destination after cutover".to_string(),
            disposition,
        }],
    }
}

pub(super) fn manifest_for(
    scope: &SourceScope,
    generated_at: DateTime<Utc>,
) -> InventoryManifest {
    let dest = destination(scope.seller_id);
    build_manifest(
        scope.clone(),
        dest.org_id,
        dest.branch_id,
        dest.workspace_id,
        inventory(scope),
        Vec::new(),
        Vec::new(),
        generated_at,
    )
    .expect("manifest")
}

pub(super) fn rehearsed_job() -> WorkspaceMigrationJob {
    let mut job = make_job(source().seller_id);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    job.set_backup(backup(&job), owner(), t0()).expect("backup");
    let digest = job.manifest.sha256.clone();
    job.rehearse_restore(&digest, owner(), t0()).expect("rehearsal");
    job
}

pub(super) fn verified_job() -> WorkspaceMigrationJob {
    let mut job = rehearsed_job();
    job.verify_final(checks(&job), owner(), t0()).expect("verify");
    job
}

pub(super) fn written_job() -> WorkspaceMigrationJob {
    let mut job = live_job();
    job.record_destination_write(
        DestinationWrite {
            object_key: "drive:destination-only".to_string(),
            digest: "h-dest-only".to_string(),
            bytes: 42,
            wrote_at: t0(),
            actor: "customer".to_string(),
        },
        owner(),
        t0(),
    )
    .expect("write");
    job
}

