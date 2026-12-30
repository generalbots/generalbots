//! `vm_lifecycle::tests` — split per #1443.

use super::*;

#[test]
fn protected_container_names_are_rejected() {
    // #1397 — platform service containers must never be claimed by projects
    for name in ["tables", "system", "bot", "proxy", "TABLES", "vault"] {
        assert!(
            VmLifecycle::is_protected_container_name(name),
            "{name} should be protected"
        );
    }
    for name in ["my-app", "contato-calc", "expense-tracker"] {
        assert!(
            !VmLifecycle::is_protected_container_name(name),
            "{name} should be allowed"
        );
    }
}

#[test]
fn container_names_are_env_scoped() {
    let branch = Uuid::nil();
    let tag = VmLifecycle::tenant_tag(branch);
    assert_eq!(
        VmLifecycle::container_name("My App", "development", false, branch),
        format!("my-app-{tag}-development")
    );
    assert_eq!(
        VmLifecycle::container_name("My App", "production", false, branch),
        format!("my-app-{tag}-prod")
    );
    assert_eq!(
        VmLifecycle::container_name("Web", "development", true, branch),
        format!("web-{tag}-development-runner")
    );
}

/// #2648 — the same project name in two branches must never resolve to
/// the same Incus container (that used to share one VM and its
/// `DATABASE_URL` across tenants).
#[test]
fn container_names_are_tenant_scoped_and_deterministic() {
    let branch_a = Uuid::new_v4();
    let branch_b = Uuid::new_v4();
    assert_ne!(branch_a, branch_b);
    let a = VmLifecycle::container_name("Customer Portal", "development", false, branch_a);
    let b = VmLifecycle::container_name("Customer Portal", "development", false, branch_b);
    assert_ne!(a, b, "two tenants must never share a container name");
    assert_eq!(
        a,
        VmLifecycle::container_name("Customer Portal", "development", false, branch_a),
        "the name must be stable across calls/restarts"
    );
    // Both stay valid Incus/DNS labels: lowercase, digits, hyphens only.
    for name in [&a, &b] {
        assert!(name.len() < 64, "name too long for a DNS label: {name}");
        assert!(
            name.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "invalid container name: {name}"
        );
    }
}

#[test]
fn tenant_tag_is_short_hex_and_branch_specific() {
    let branch_a = Uuid::new_v4();
    let branch_b = Uuid::new_v4();
    let tag_a = VmLifecycle::tenant_tag(branch_a);
    let tag_b = VmLifecycle::tenant_tag(branch_b);
    assert_eq!(tag_a.len(), 8);
    assert_eq!(tag_b.len(), 8);
    assert_ne!(tag_a, tag_b);
    assert!(tag_a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(tag_a, VmLifecycle::tenant_tag(branch_a));
}

#[test]
fn validate_accepts_known_envs_and_tiers() {
    let ok_req = CreateVmRequest {
        env: "production".into(),
        tier: "medium".into(),
        runner_enabled: false,
    };
    assert!(VmLifecycle::validate(&ok_req).is_ok());
    let bad = CreateVmRequest {
        env: "moon".into(),
        tier: "small".into(),
        runner_enabled: false,
    };
    assert!(VmLifecycle::validate(&bad).is_err());
    let bad_tier = CreateVmRequest {
        env: "dev".into(),
        tier: "huge".into(),
        runner_enabled: false,
    };
    assert!(VmLifecycle::validate(&bad_tier).is_err());
}

#[test]
fn alm_mapping_org_is_branch_short() {
    let id = Uuid::new_v4();
    let org = VmLifecycle::alm_org(id);
    assert_eq!(org.len(), 8);
    assert_eq!(VmLifecycle::alm_repo("My Web App"), "my-web-app");
}

#[test]
fn skip_pattern_reports_unavailable_when_forced() {
    std::env::set_var("VIBE_INCUS_FORCE_UNAVAILABLE", "1");
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://127.0.0.1:1/nonexistent",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .min_idle(Some(0))
        .build(manager)
        .expect("pool builder");
    let lifecycle = VmLifecycle::new(pool);
    assert!(!lifecycle.linux_available());
    let err = lifecycle.linux_running("x").unwrap_err();
    assert!(err.contains("vm-skip"), "expected skip error, got {err}");
    std::env::remove_var("VIBE_INCUS_FORCE_UNAVAILABLE");
}

/// #1488 — the CodeGraph installer hangs off `linux_create`, and that is
/// the ONLY place a container is created, so no project kind can reach it
/// without a VM. This pins that coupling: if a future change provisions a
/// container by another route, this test is the reminder that the installer
/// travels with it and the kind gating has to be re-checked.
#[test]
fn codegraph_install_is_reachable_only_through_container_creation() {
    let source = include_str!("../vm_incus/linux.rs");
    let calls = source
        .lines()
        .filter(|line| line.contains("self.install_codegraph("))
        .count();
    assert_eq!(
        calls, 1,
        "install_codegraph must be called exactly once, from linux_create"
    );
    let in_create = source
        .split("pub(crate) fn linux_create")
        .nth(1)
        .and_then(|rest| rest.split("fn install_codegraph").next())
        .map(|body| body.contains("self.install_codegraph("))
        .unwrap_or(false);
    assert!(in_create, "the call must sit inside linux_create");
}

/// #1488/#3246 — installation is a code policy: the environment cannot
/// switch it off.
#[test]
fn codegraph_install_follows_the_policy_constant() {
    std::env::set_var("VIBE_CODEGRAPH_INSTALL", "0");
    let enabled = crate::settings::INSTALL_CODEGRAPH;
    std::env::remove_var("VIBE_CODEGRAPH_INSTALL");
    assert!(enabled);
}

/// #1488 — the CLI ships through the npm registry and the base image has
/// neither node nor npm, so the runtime must be provisioned inside
/// `install_codegraph` BEFORE the package install. Reversing that order
/// makes every fresh container fail with `npm: not found`.
#[test]
fn node_runtime_is_provisioned_before_the_codegraph_install() {
    let source = include_str!("../vm_incus/linux.rs");
    assert!(
        source.contains("const NODE_UPDATE_ARGS") && source.contains("const NODE_INSTALL_ARGS"),
        "the apt provisioning steps must exist"
    );
    let body = source
        .split("fn install_codegraph")
        .nth(1)
        .expect("install_codegraph must be defined");
    let probe = body
        .find("\"npm\"")
        .expect("npm must be probed before it is used");
    let update = body
        .find("NODE_UPDATE_ARGS")
        .expect("the package lists must be refreshed");
    let packages = body
        .find("NODE_INSTALL_ARGS")
        .expect("node/npm must be installed");
    let cli = body
        .find("CODEGRAPH_INSTALL_SCRIPT")
        .expect("the codegraph install must stay inside install_codegraph");
    assert!(
        probe < update && update < packages && packages < cli,
        "order must be: probe npm, apt update, apt install nodejs npm, install codegraph"
    );
}

/// #1488 — every `sh -lc` payload travels as one argv element through the
/// command guard, which rejects `; | & $ \` < >` outright: a single such
/// character turns the step into `shell injection attempt` and the install
/// silently never happens (found the hard way on a fresh container).
#[test]
fn installer_scripts_carry_no_shell_metacharacters() {
    let source = include_str!("../vm_incus/linux.rs");
    let literal = source
        .split_once("const CODEGRAPH_INSTALL_SCRIPT: &str =")
        .and_then(|(_, rest)| rest.trim_start().strip_prefix('"'))
        .and_then(|rest| rest.split_once("\";").map(|(value, _)| value))
        .expect("the installer constant must be defined");
    for forbidden in [';', '|', '&', '$', '`', '<', '>'] {
        assert!(
            !literal.contains(forbidden),
            "the installer script must not contain {forbidden:?}"
        );
    }
}


#[test]
fn terminal_and_vm_list_share_lifecycle_reconciliation() {
    let handlers = concat!(
        include_str!("../../../../src/api/terminal/routes/handlers.rs"),
        "\n",
        include_str!("../../../../src/api/terminal/routes/create.rs"),
    );
    assert!(handlers.matches("reconcile_terminal_vm(").count() >= 4);
    assert!(handlers.contains("sync_status"), "terminal must reconcile stored state");
    assert!(handlers.contains("find_by_container"), "terminal must resolve the VM row");
    assert!(handlers.contains("vm_status_refusal"), "terminal must distinguish lifecycle states");
    assert!(handlers.contains("terminal_reconcile_refusal"), "terminal must surface busy/reconcile failures");
    assert!(handlers.contains("VM_OPERATION_BUSY"), "terminal must distinguish a busy lifecycle operation");
    assert!(!handlers.contains("sync_status(vm.id).ok()"), "terminal must not discard reconcile errors");
    let vms = include_str!("../vms_api.rs");
    assert!(vms.contains("list_observed"));
    assert!(vms.contains("sync_status"));
    let preview = include_str!("../projects_api/workspace_preview.rs");
    assert!(preview.contains("hold_vm_activity"));
    let terminal_ws = include_str!("../../../../src/api/terminal/routes/authz.rs");
    for state in ["vm_stopped", "vm_not_found", "vm_failed", "vm_unavailable", "vm_busy"] {
        assert!(terminal_ws.contains(state), "missing terminal state {state}");
    }
}

#[test]
fn partial_cleanup_failure_is_surfaced_not_only_logged() {
    let message =
        super::reap::partial_cleanup_failure("incus create failed", "incus delete timed out");
    assert!(message.contains("incus create failed"), "{message}");
    assert!(message.contains("unresolved"), "{message}");
    assert!(message.contains("incus delete timed out"), "{message}");
    let source = include_str!("reap.rs");
    assert!(source.contains("self.set_failed(&inst.id, &failure)?;"));
    assert!(source.contains("partial_cleanup_failure(&failure, &cleanup)"));
    assert!(source.contains("let _activity = super::hold_vm_activity"));
    assert!(!source.contains("remove partial VM"));
}

#[test]
fn stale_run_and_stop_during_startup_are_rejected() {
    let source = include_str!("recovery.rs");
    let section = source
        .split("fn run_prepared_dev_app_phased")
        .nth(1)
        .and_then(|rest| rest.split("fn mark_unavailable").next())
        .expect("run_prepared_dev_app_phased");
    assert!(section.contains("startup_conflict(vm.updated_at == prepared.updated_at, &vm.status)"));
    assert!(section.contains("The VM changed during startup"));
    assert!(section.contains("vm_operation(&self.pool"));
    assert!(source.contains("pg_try_advisory_lock"));
}

#[test]
fn reap_only_stops_running_development_rows_and_never_deletes() {
    let source = include_str!("reap.rs");
    let runtime = include_str!("reap_runtime.rs");
    let sweep = include_str!("idle_sweep.rs");
    let section = source
        .split("pub fn reap(")
        .nth(1)
        .expect("reap entry point");
    assert!(section.contains("vm.status != \"running\" || vm.env == \"production\""));
    assert!(section.contains("run_lifecycle_reap"));
    assert!(runtime.contains("claim_idle_stop"));
    assert!(runtime.contains("stop_observed"));
    assert!(!section.contains("linux_delete"));
    assert!(!sweep.contains("linux_delete"));
    assert!(!sweep.contains("DELETE FROM"));
    assert!(sweep.contains("current.version() != listed.version()"));
    assert!(sweep.contains("claim_idle_stop(&current, idle)"));
    assert!(sweep.contains("IdleReapAction::Stop"));
    assert!(source.contains("pub(crate) fn check_vm_reuse"));
}

#[test]
fn later_run_restores_running_status_and_clears_stale_error() {
    use super::recovery::{reconcile_transition, ProviderState, ReconcileTransition};
    use super::restore_plan::{provision_step, ProvisionStep};
    assert_eq!(
        reconcile_transition("stopped", false, &Ok(ProviderState::Running)),
        ReconcileTransition::Set {
            status: "running",
            error: None
        }
    );
    assert_eq!(
        reconcile_transition("missing", true, &Ok(ProviderState::Running)),
        ReconcileTransition::Set {
            status: "running",
            error: None
        }
    );
    // A later Run starts the existing stopped container and keeps its files.
    assert_eq!(provision_step(true, false), ProvisionStep::Start);
    assert_eq!(provision_step(true, true), ProvisionStep::ReuseRunning);
    assert_eq!(provision_step(false, false), ProvisionStep::Create);
    let lifecycle = include_str!("lifecycle.rs");
    let provision = lifecycle
        .split("fn provision_container")
        .nth(1)
        .and_then(|rest| rest.split("fn set_failed").next())
        .expect("provision_container");
    assert!(provision.contains("provision_step(exists, running)"));
    assert!(provision.contains("ProvisionStep::Start => self.linux_start(container)?"));
    assert!(!provision.contains("linux_delete"));
    let run = include_str!("reap.rs");
    assert!(run.contains("ON CONFLICT (project_id, env) DO NOTHING"));
    assert!(run.contains("self.set_status(&inst.id, \"running\")"));
    assert!(!run.contains("DELETE FROM vm_instances"));
    // VM-hour settlement only charges an interval when the previous row was
    // running, and clears the checkpoint on stop so downtime is excluded.
    let metering = include_str!("../metering_vm_hours/sql.rs");
    assert!(metering.contains("WHERE $4 AND status = 'running' AND usage_checkpoint_at < $5"));
    assert!(metering.contains("THEN GREATEST($5, sample.usage_checkpoint_at) ELSE NULL END"));
    assert!(metering.contains("EXTRACT(EPOCH FROM ($5 - usage_checkpoint_at))::float8 / 3600.0"));
}


#[test]
fn failed_provision_retry_keeps_one_owned_row_and_confirmed_stop_path() {
    let source = include_str!("reap.rs");
    assert!(source.contains("ON CONFLICT (project_id, env) DO NOTHING"));
    assert!(source.contains("if !existed_before"));
    assert!(source.contains("failed_provision_probe"));
    assert!(source.contains("partial_cleanup_failure(&failure, &cleanup)"));
    assert!(source.contains("self.set_status(&inst.id, \"running\")"));
    let lifecycle = include_str!("lifecycle.rs");
    let stop = lifecycle
        .split("fn stop_observed")
        .nth(1)
        .and_then(|rest| rest.split("pub fn list(").next())
        .expect("stop_observed");
    assert!(stop.contains("StopPlan::AlreadyStopped => {}"));
    assert!(stop.contains("confirmed_stop = true"));
    assert!(stop.contains("persist_vm_observation(&inst.id, \"stopped\""));
    assert!(!source.contains("DELETE FROM vm_instances"));
}
