//! Offline Rust botcheck regression for issue #4472:
//! the Vibe app Run path must use the wizard-selected development VM tier,
//! keep the small default for legacy records, enforce role and metering limits,
//! refuse a mismatched existing VM without resizing or allocating a second
//! machine, and skip VM provisioning for static Websites/bots. Captured
//! provider calls cover Node and Python reruns reusing one instance.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4472_vibe_app_run_tier`

#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "../../../../../botserver/crates/botvibe/src/projects_api/workspace_run_tier_plan.rs"]
mod workspace_run_tier_plan;
#[path = "../vibe/vibe_app_run_tier_support/mod.rs"]
mod support;

use support::{run_with_flags, CapturedCall, RecordingProvisioner};
use workspace_run_tier_plan::{
    check_vm_reuse_fields, development_request, normalize_tier, prepare_run_vm,
    project_uses_dev_vm, RunVmFailureKind,
};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

#[test]
fn wizard_projects_load_three_tiers_and_legacy_records_default_to_small() -> Result<(), String> {
    for tier in ["small", "medium", "large"] {
        let request = development_request(&serde_json::json!({ "env_tier": tier }))?;
        assert_eq!(request.tier, tier);
        assert_eq!(request.env, "development");
        assert!(!request.runner_enabled);
    }
    assert_eq!(normalize_tier(" Medium ")?, "medium");
    assert_eq!(development_request(&serde_json::json!({}))?.tier, "small");
    for invalid in [
        serde_json::json!("giant"),
        serde_json::json!(null),
        serde_json::json!(4),
    ] {
        assert!(
            development_request(&serde_json::json!({ "env_tier": invalid })).is_err(),
            "invalid tier must be rejected: {invalid}"
        );
    }
    assert!(project_uses_dev_vm("apps"));
    assert!(project_uses_dev_vm("custom"));
    for static_or_bot in ["website", "Website", "bot", "Bot"] {
        assert!(
            !project_uses_dev_vm(static_or_bot),
            "{static_or_bot} must not provision a development VM"
        );
    }

    let wizard = read_repo("botui/ui/suite/vibe/vibe-new-project.js");
    contains(&wizard, "var TIERS = [\"small\", \"medium\", \"large\"];", "tier picker");
    contains(&wizard, "env_tier: tier,", "wizard sends selected tier");
    contains(&wizard, "vibe-new-app-runtime", "Apps runtime description key");
    for locale in LOCALES {
        let catalog = read_repo(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        contains(&catalog, "vibe-new-app-runtime", "runtime description locale key");
    }
    Ok(())
}

#[test]
fn run_preparation_uses_saved_tier_and_enforces_role_and_metering() -> Result<(), String> {
    for tier in ["small", "medium", "large"] {
        let mut provider = RecordingProvisioner::new("project-tier", "branch-1");
        let authorize_calls = Cell::new(0);
        let meter_calls = Cell::new(0);
        let row = prepare_run_vm(
            &mut provider,
            "apps",
            &serde_json::json!({ "env_tier": tier }),
            "tier-app",
            || {
                authorize_calls.set(authorize_calls.get() + 1);
                Ok(())
            },
            || {
                meter_calls.set(meter_calls.get() + 1);
                Ok(())
            },
        )
        .map_err(|failure| failure.message)?;
        assert_eq!(row.tier, tier);
        assert_eq!(row.env, "development");
        assert_eq!(row.status, "running");
        assert_eq!(row.project_id, "project-tier");
        assert_eq!(row.branch_id, "branch-1");
        assert!(!row.runner_enabled);
        assert_eq!(
            authorize_calls.get(),
            if tier == "small" { 0 } else { 1 },
            "only larger tiers require an administrator"
        );
        assert_eq!(meter_calls.get(), 1);
        assert_eq!(provider.rows.len(), 1);
        assert_eq!(provider.provider_calls(), 1);
        assert_eq!(provider.provisions[0].tier, tier);
        assert_eq!(provider.provisions[0].env, "development");
        assert!(!provider.provisions[0].runner_enabled);
    }

    let mut provider = RecordingProvisioner::new("project-denied", "branch-1");
    let meter_calls = Cell::new(0);
    let denied = prepare_run_vm(
        &mut provider,
        "apps",
        &serde_json::json!({ "env_tier": "large" }),
        "denied-app",
        || Err("forbidden: role 'viewer' requires 'admin'".to_string()),
        || {
            meter_calls.set(meter_calls.get() + 1);
            Ok(())
        },
    );
    let denied = match denied {
        Err(failure) => failure,
        Ok(_) => panic!("non-admin large tier must be refused"),
    };
    assert_eq!(denied.kind, RunVmFailureKind::Forbidden);
    assert!(denied.message.contains("forbidden"), "{}", denied.message);
    assert_eq!(meter_calls.get(), 0);
    assert!(provider.rows.is_empty());
    assert_eq!(provider.provider_calls(), 0);

    let over_cap = prepare_run_vm(
        &mut provider,
        "apps",
        &serde_json::json!({ "env_tier": "small" }),
        "over-cap-app",
        || Ok(()),
        || Err("metering 'vm_hours' cap reached".to_string()),
    );
    let over_cap = match over_cap {
        Err(failure) => failure,
        Ok(_) => panic!("metering cap must refuse work before provisioning"),
    };
    assert_eq!(over_cap.kind, RunVmFailureKind::Forbidden);
    assert!(over_cap.message.contains("cap reached"), "{}", over_cap.message);
    assert!(provider.rows.is_empty());
    assert_eq!(provider.provider_calls(), 0);

    let invalid = prepare_run_vm(
        &mut provider,
        "apps",
        &serde_json::json!({ "env_tier": "giant" }),
        "invalid-app",
        || Ok(()),
        || Ok(()),
    );
    let invalid = match invalid {
        Err(failure) => failure,
        Ok(_) => panic!("invalid tier must be refused"),
    };
    assert_eq!(invalid.kind, RunVmFailureKind::Invalid);
    assert!(provider.rows.is_empty());
    assert_eq!(provider.provider_calls(), 0);
    Ok(())
}

#[test]
fn node_and_python_reruns_capture_provider_calls_and_reuse_one_instance() -> Result<(), String> {
    let branch = "branch-1";
    for (framework, project_name) in [("node", "node-app"), ("python", "python-app")] {
        let project_id = format!("project-{framework}");
        let mut provider = RecordingProvisioner::new(&project_id, branch);
        let payload = serde_json::json!({ "env_tier": "medium" });
        let first = run_with_flags(&mut provider, "apps", &payload, project_name, true)
            .map_err(|failure| failure.message)?;
        let second = run_with_flags(&mut provider, "apps", &payload, project_name, true)
            .map_err(|failure| failure.message)?;
        assert_eq!(first.id, second.id, "{framework} rerun must reuse the instance");
        assert_eq!(provider.rows.len(), 1, "{framework} must persist one row");
        assert_eq!(provider.provisions.len(), 1, "{framework} provisions once");
        assert_eq!(provider.reuses.len(), 1, "{framework} reuses on rerun");
        assert_eq!(
            provider.provisions[0],
            CapturedCall {
                project_name: project_name.to_string(),
                env: "development".to_string(),
                tier: "medium".to_string(),
                runner_enabled: false,
            }
        );
        assert_eq!(provider.reuses[0].tier, "medium");
        assert!(!provider.reuses[0].runner_enabled);
        assert_eq!(provider.rows[0].project_name, project_name);
        assert_eq!(provider.rows[0].tier, "medium");
        assert_eq!(provider.rows[0].status, "running");
    }
    Ok(())
}

#[test]
fn mismatched_or_foreign_existing_vm_is_explained_without_resize_or_second_machine()
-> Result<(), String> {
    let mut provider = RecordingProvisioner::new("project-mismatch", "branch-1");
    let medium = serde_json::json!({ "env_tier": "medium" });
    let created = run_with_flags(&mut provider, "apps", &medium, "mismatch-app", true)
        .map_err(|failure| failure.message)?;

    let large = serde_json::json!({ "env_tier": "large" });
    let mismatch = run_with_flags(&mut provider, "apps", &large, "mismatch-app", true);
    let mismatch = match mismatch {
        Err(failure) => failure,
        Ok(_) => panic!("existing medium VM must not silently become large"),
    };
    assert_eq!(mismatch.kind, RunVmFailureKind::Provision);
    assert!(mismatch.message.contains("medium VM"), "{}", mismatch.message);
    assert!(mismatch.message.contains("large"), "{}", mismatch.message);
    assert!(
        mismatch.message.contains("Update the project size"),
        "{}",
        mismatch.message
    );
    assert_eq!(provider.rows.len(), 1);
    assert_eq!(provider.rows[0].id, created.id);
    assert_eq!(provider.rows[0].tier, "medium");
    assert_eq!(provider.provisions.len(), 1);
    assert_eq!(provider.reuses.len(), 0);

    // A legacy project without a saved tier still asks for small, so a medium
    // VM is an explained mismatch rather than an implicit resize.
    let legacy = run_with_flags(&mut provider, "apps", &serde_json::json!({}), "mismatch-app", true);
    let legacy = match legacy {
        Err(failure) => failure,
        Ok(_) => panic!("legacy small request must not reuse a medium VM"),
    };
    assert!(legacy.message.contains("medium VM"), "{}", legacy.message);
    assert!(legacy.message.contains("small"), "{}", legacy.message);
    assert_eq!(provider.rows.len(), 1);
    assert_eq!(provider.rows[0].tier, "medium");

    provider.branch_id = "branch-2".to_string();
    let foreign = run_with_flags(&mut provider, "apps", &medium, "mismatch-app", true);
    let foreign = match foreign {
        Err(failure) => failure,
        Ok(_) => panic!("foreign branch must not adopt the existing VM"),
    };
    assert!(foreign.message.contains("branch"), "{}", foreign.message);
    assert_eq!(provider.rows.len(), 1);
    assert_eq!(provider.provisions.len(), 1);

    let direct = check_vm_reuse_fields("branch-a", "medium", "branch-b", Some("medium"));
    assert!(direct.is_err());
    Ok(())
}

#[test]
fn websites_and_bots_never_enter_vm_provisioning() -> Result<(), String> {
    let mut provider = RecordingProvisioner::new("project-static", "branch-1");
    for project_type in ["website", "bot"] {
        let authorized = Cell::new(false);
        let metered = Cell::new(false);
        let result = prepare_run_vm(
            &mut provider,
            project_type,
            &serde_json::json!({ "env_tier": "large" }),
            "static-site",
            || {
                authorized.set(true);
                Ok(())
            },
            || {
                metered.set(true);
                Ok(())
            },
        );
        let failure = match result {
            Err(failure) => failure,
            Ok(_) => panic!("{project_type} must not enter VM provisioning"),
        };
        assert_eq!(failure.kind, RunVmFailureKind::Invalid);
        assert!(!authorized.get());
        assert!(!metered.get());
    }
    assert!(provider.rows.is_empty());
    assert_eq!(provider.provider_calls(), 0);

    let files = read_repo("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
    let website_branch = "return run_website_via_proxy(&registry, &project).await;";
    assert_eq!(
        files.matches(website_branch).count(),
        1,
        "website early-return marker must be unique"
    );
    let website_at = files
        .find(website_branch)
        .unwrap_or_else(|| panic!("website early return missing"));
    let prepare_at = files
        .find("let vm = match super::workspace_run_tier::prepare_run_vm(")
        .unwrap_or_else(|| panic!("prepare_run_vm call missing"));
    assert!(
        website_at < prepare_at,
        "static websites must return before VM provisioning"
    );
    contains(
        &files,
        "return match botcoresecrets::hooks::call_bot_project_ops(\"run-test\", project_id)",
        "bot projects return before VM provisioning",
    );

    let tier = read_repo("botserver/crates/botvibe/src/projects_api/workspace_run_tier.rs");
    contains(&tier, "plan::prepare_run_vm(", "production Run uses shared plan preparation");
    contains(
        &tier,
        "self.lifecycle.create_project_vm_at_tier(",
        "production provisioner reaches lifecycle",
    );
    contains(
        &tier,
        "enforce_for_project(project.id, MeterKind::VmHours)",
        "production Run still enforces metering",
    );
    contains(
        &tier,
        "rbac.require_role(user_id, project.id, ProjectRole::Admin)",
        "production Run still requires admin for larger tiers",
    );

    let plan = read_repo("botserver/crates/botvibe/src/projects_api/workspace_run_tier_plan.rs");
    contains(&plan, "pub fn check_vm_reuse_fields(", "shared reuse mismatch policy");
    contains(&plan, "Update the project size to {}", "mismatch error names the effective size");

    let reap = read_repo("botserver/crates/botvibe/src/vm_lifecycle/reap.rs");
    contains(
        &reap,
        "workspace_run_tier_plan::check_vm_reuse_fields(",
        "lifecycle reuse check uses shared policy",
    );
    contains(
        &reap,
        "ON CONFLICT (project_id, env) DO NOTHING",
        "unique project/env upsert prevents a second VM row",
    );
    contains(
        &reap,
        "provision_container(&inst.container_name, &inst.tier, inst.id)",
        "provider provision uses the persisted tier",
    );
    let check_at = reap
        .find("check_vm_reuse(&inst, branch_id")
        .unwrap_or_else(|| panic!("reuse check missing"));
    let provision_at = reap
        .find("self.provision_container(&inst.container_name, &inst.tier, inst.id)")
        .unwrap_or_else(|| panic!("provision call missing"));
    assert!(
        check_at < provision_at,
        "tier/branch mismatch must be refused before provisioning"
    );
    assert!(
        !reap.contains("SET tier"),
        "existing VM rows must never be silently resized"
    );

    let lifecycle = read_repo("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");
    contains(&lifecycle, "workspace_run_tier_plan::VALID_TIERS", "one shared valid-tier list");
    contains(
        &lifecycle,
        "workspace_run_tier_plan::normalize_tier",
        "one shared tier validation",
    );
    let linux = read_repo("botserver/crates/botvibe/src/vm_incus/linux.rs");
    contains(&linux, "\"medium\" => (\"2\", \"2GiB\")", "medium provider limits");
    contains(&linux, "\"large\" => (\"4\", \"4GiB\")", "large provider limits");
    Ok(())
}
