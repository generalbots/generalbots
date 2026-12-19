//! Offline Rust botcheck regression for issue #4511:
//! Vibe VM Run dependency planning/installation must resolve the manifest for
//! the project entry, fail required npm/pip installs instead of returning
//! success, validate cached installed state, invalidate stale stamps before an
//! install, and keep the healthy unchanged fast path.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4511_vibe_dependency_install`

#![cfg(any(
    feature = "runner",
    feature = "site",
    feature = "tools",
    feature = "audit"
))]

use std::fs;
use std::path::Path;

#[path = "../../../../../botserver/crates/botvibe/src/vm_incus/run_deps/mod.rs"]
mod run_deps;
#[path = "../vibe/vibe_dependency_install_support/mod.rs"]
mod support;

use run_deps::{plan_dependencies, run_dependency_phase, DependencyAction, PackageManager};
use support::{fail, file, require_failure, require_plan, FakeProvider, APP, STAMP};

#[test]
fn missing_npm_or_pip_with_working_interpreter_fails_required_install() {
    let node_files = vec![file(
        "package.json",
        r#"{"dependencies":{"express":"^4.0.0"}}"#,
    )];
    let node_plan = require_plan(&node_files, false, "server.js");
    assert_eq!(node_plan.manager, PackageManager::Npm);
    assert_eq!(node_plan.modules, vec!["express".to_string()]);
    let mut provider = FakeProvider::new();
    provider.npm_ok = false;
    provider.apt_ok = false;
    let failure = require_failure(run_dependency_phase(
        &mut provider,
        "vm",
        false,
        Some(&node_plan),
        Some("hash-a"),
    ));
    assert_eq!(failure.manager, PackageManager::Npm);
    assert_eq!(failure.phase, "provision");
    assert!(
        failure.exit_outcome.contains("exit code"),
        "missing npm must report an exit outcome: {}",
        failure.exit_outcome
    );
    assert!(
        failure.diagnostic.contains("apt-get update failed"),
        "missing npm should report the package-manager bootstrap diagnostic: {}",
        failure.diagnostic
    );
    assert_eq!(provider.npm_install_count, 0);
    let summary = failure.summary();
    assert!(summary.contains("npm"), "summary names npm: {summary}");
    assert!(summary.contains("provision"), "summary names phase: {summary}");

    let python_files = vec![
        file("app.py", "print('ok')\n"),
        file("requirements.txt", "flask==3.0.0\n"),
    ];
    let python_plan = require_plan(&python_files, true, "app.py");
    let mut provider = FakeProvider::new();
    provider.pip_ok = false;
    provider.apt_ok = false;
    let failure = require_failure(run_dependency_phase(
        &mut provider,
        "vm",
        true,
        Some(&python_plan),
        None,
    ));
    assert_eq!(failure.manager, PackageManager::Pip);
    assert_eq!(failure.phase, "provision");
    assert!(failure.exit_outcome.contains("exit code"));
    assert!(failure.diagnostic.contains("apt-get update failed"));
    assert_eq!(provider.pip_install_count, 0);
    assert!(failure.summary().contains("pip"));
}

#[test]
fn offline_npm_and_pip_failures_report_bounded_diagnostics_without_stamping() {
    let node_files = vec![file(
        "package.json",
        r#"{"dependencies":{"left-pad":"^1.3.0"}}"#,
    )];
    let node_plan = require_plan(&node_files, false, "server.js");
    let mut provider = FakeProvider::new();
    provider.fail_npm_install = Some(fail(
        1,
        "npm ERR! network request to https://registry.npmjs.org failed\nnpm ERR! code ENOTFOUND\n",
    ));
    let failure = require_failure(run_dependency_phase(
        &mut provider,
        "vm",
        false,
        Some(&node_plan),
        Some("hash-a"),
    ));
    assert_eq!(failure.manager, PackageManager::Npm);
    assert_eq!(failure.exit_outcome, "exit code 1");
    assert!(
        failure.diagnostic.contains("npm ERR! network request"),
        "npm diagnostic must survive: {}",
        failure.diagnostic
    );
    assert!(!provider.files.contains_key(STAMP));
    assert_eq!(provider.npm_install_count, 1);
    let summary = failure.summary();
    assert!(summary.contains("exit code 1"));
    assert!(summary.contains("phase provision"));
    assert!(summary.contains("npm ERR! network request"));

    let python_files = vec![
        file("app.py", "print('ok')\n"),
        file("requirements.txt", "flask==3.0.0\n"),
    ];
    let python_plan = require_plan(&python_files, true, "app.py");
    let long_diagnostic = format!("ERROR: {}\nsecond line", "x".repeat(500));
    let mut provider = FakeProvider::new();
    provider.fail_pip_install = Some(fail(2, &long_diagnostic));
    let failure = require_failure(run_dependency_phase(
        &mut provider,
        "vm",
        true,
        Some(&python_plan),
        None,
    ));
    assert_eq!(failure.manager, PackageManager::Pip);
    assert_eq!(failure.exit_outcome, "exit code 2");
    assert!(failure.diagnostic.starts_with("pip install failed: ERROR:"));
    assert!(!failure.diagnostic.contains('\n'));
    assert!(
        failure.diagnostic.chars().count() <= 300,
        "diagnostic must stay bounded: {}",
        failure.diagnostic.chars().count()
    );
    assert_eq!(provider.pip_install_count, 1);
}

#[test]
fn nested_python_manifest_is_resolved_from_the_project_entry() {
    let nested_files = vec![
        file("service/app.py", "print('ok')\n"),
        file("service/requirements.txt", "flask==3.0.0\n"),
    ];
    let nested_plan = require_plan(&nested_files, true, "service/app.py");
    assert_eq!(nested_plan.manager, PackageManager::Pip);
    assert_eq!(nested_plan.manifest, "service/requirements.txt");
    assert_eq!(nested_plan.app_dir, "service");
    let mut provider = FakeProvider::new();
    let report = match run_dependency_phase(
        &mut provider,
        "vm",
        true,
        Some(&nested_plan),
        None,
    ) {
        Ok(report) => report,
        Err(failure) => panic!("nested requirements install failed: {}", failure.summary()),
    };
    assert_eq!(report.action, DependencyAction::Installed);
    assert_eq!(
        provider.pip_manifests,
        vec!["/opt/vibe/app/service/requirements.txt".to_string()]
    );
    assert!(
        !provider
            .commands
            .iter()
            .flatten()
            .any(|arg| arg.as_str() == "/opt/vibe/app/requirements.txt"),
        "nested app must not fall back to the absent root requirements path"
    );

    let fallback_files = vec![
        file("main.py", "print('ok')\n"),
        file("service/requirements.txt", "requests==2.31.0\n"),
    ];
    let fallback_plan = require_plan(&fallback_files, true, "main.py");
    assert_eq!(fallback_plan.manifest, "service/requirements.txt");
    let mut provider = FakeProvider::new();
    match run_dependency_phase(&mut provider, "vm", true, Some(&fallback_plan), None) {
        Ok(report) => assert_eq!(report.action, DependencyAction::Installed),
        Err(failure) => panic!("fallback nested requirements install failed: {}", failure.summary()),
    }
    assert_eq!(
        provider.pip_manifests,
        vec!["/opt/vibe/app/service/requirements.txt".to_string()]
    );
}

#[test]
fn retained_stamp_with_missing_modules_reinstalls_and_failed_install_cannot_skip() {
    let files = vec![file(
        "package.json",
        r#"{"dependencies":{"express":"^4.0.0"}}"#,
    )];
    let plan = require_plan(&files, false, "server.js");
    let hash = "hash-a";
    let module_dir = format!("{APP}/node_modules/express");
    let mut provider = FakeProvider::new();
    provider.files.insert(STAMP.to_string(), hash.to_string());
    provider.fail_npm_install = Some(fail(1, "npm ERR! network down\n"));

    let first = run_dependency_phase(&mut provider, "vm", false, Some(&plan), Some(hash));
    assert!(first.is_err(), "missing modules must not be reused as healthy");
    assert_eq!(provider.npm_install_count, 1);
    assert!(
        !provider.files.contains_key(STAMP),
        "a failed reinstall must invalidate the retained stamp"
    );

    provider.fail_npm_install = None;
    provider.npm_install_creates = vec![module_dir.clone()];
    let second = run_dependency_phase(&mut provider, "vm", false, Some(&plan), Some(hash));
    match second {
        Ok(report) => assert_eq!(report.action, DependencyAction::Installed),
        Err(failure) => panic!("successful retry failed: {}", failure.summary()),
    }
    assert_eq!(provider.npm_install_count, 2);
    assert!(provider.dirs.contains(&module_dir));
    assert_eq!(
        provider.files.get(STAMP).map(String::as_str),
        Some(hash)
    );

    let third = run_dependency_phase(&mut provider, "vm", false, Some(&plan), Some(hash));
    match third {
        Ok(report) => assert_eq!(report.action, DependencyAction::ReusedCache),
        Err(failure) => panic!("healthy cached run failed: {}", failure.summary()),
    }
    assert_eq!(
        provider.npm_install_count, 2,
        "second healthy run must not reinstall dependencies"
    );
}

#[test]
fn dependency_free_apps_skip_install_even_when_package_managers_are_offline() {
    let node_files = vec![
        file(
            "package.json",
            r#"{"name":"starter","scripts":{"start":"node server.js"}}"#,
        ),
        file("server.js", "console.log('ok')\n"),
    ];
    let no_node_deps = match plan_dependencies(&node_files, false, Some("server.js")) {
        Ok(plan) => plan,
        Err(error) => panic!("plan empty package.json failed: {error}"),
    };
    assert!(
        no_node_deps.is_none(),
        "a package.json without dependencies needs no npm install"
    );
    let mut provider = FakeProvider::new();
    provider.npm_ok = false;
    let report = match run_dependency_phase(&mut provider, "vm", false, None, None) {
        Ok(report) => report,
        Err(failure) => panic!("dependency-free node app failed: {}", failure.summary()),
    };
    assert_eq!(report.action, DependencyAction::NoDependencies);
    assert_eq!(provider.npm_install_count, 0);
    assert!(!provider.commands.iter().any(|argv| argv.first().map(String::as_str) == Some("npm")));

    let python_files = vec![file("app.py", "print('ok')\n")];
    assert!(match plan_dependencies(&python_files, true, Some("app.py")) {
        Ok(plan) => plan.is_none(),
        Err(error) => panic!("plan python without requirements failed: {error}"),
    });
    let mut provider = FakeProvider::new();
    provider.pip_ok = false;
    let report = match run_dependency_phase(&mut provider, "vm", true, None, None) {
        Ok(report) => report,
        Err(failure) => panic!("dependency-free python app failed: {}", failure.summary()),
    };
    assert_eq!(report.action, DependencyAction::NoDependencies);
    assert_eq!(provider.pip_install_count, 0);
    assert!(!provider.commands.iter().any(|argv| argv.first().map(String::as_str) == Some("python3")
        && argv.get(1).map(String::as_str) == Some("-m")));

    let empty_requirements = vec![
        file("app.py", "print('ok')\n"),
        file("requirements.txt", "# no dependencies yet\n\n"),
    ];
    assert!(match plan_dependencies(&empty_requirements, true, Some("app.py")) {
        Ok(plan) => plan.is_none(),
        Err(error) => panic!("plan empty requirements failed: {error}"),
    });
}

#[test]
fn run_health_uses_planner_and_propagates_failures_before_service_start() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let run_health = fs::read_to_string(
        root.join("botserver/crates/botvibe/src/vm_incus/run_health.rs"),
    )
    .unwrap_or_else(|error| panic!("read run_health.rs: {error}"));
    for needle in [
        "plan_dependencies",
        "run_dependency_phase",
        "sanitize_message(&failure.summary())",
        "return Err(summary)",
        "failure.phase",
        "failure.manager.as_str()",
        "failure.exit_outcome",
    ] {
        assert!(
            run_health.contains(needle),
            "run_health must surface dependency failure detail: missing {needle:?}"
        );
    }
    let deploy = fs::read_to_string(
        root.join("botserver/crates/botvibe/src/vm_incus/run_deploy.rs"),
    )
    .unwrap_or_else(|error| panic!("read run_deploy.rs: {error}"));
    for needle in [
        "install_run_dependencies",
        "install_staged_run_dependencies",
    ] {
        let install = deploy
            .find(needle)
            .unwrap_or_else(|| panic!("run_deploy must install dependencies via {needle}"));
        let start = deploy
            .find("\"start Vibe application\"")
            .unwrap_or_else(|| panic!("run_deploy must start the service"));
        assert!(
            install < start,
            "dependency failures ({needle}) must stop the launch before the service starts"
        );
    }
    let staged = fs::read_to_string(
        root.join("botserver/crates/botvibe/src/vm_incus/run_revision_deps.rs"),
    )
    .unwrap_or_else(|error| panic!("read run_revision_deps.rs: {error}"));
    for needle in [
        "node_cache_healthy",
        "missing_node_modules",
        "python_cache_healthy",
        "npm install completed without required modules",
        "pip install completed without the dependency target directory",
        "npm dependency install failed",
        "pip dependency install failed",
        "reset_cache_dir",
    ] {
        assert!(
            staged.contains(needle),
            "staged dependency install must validate cached state and surface failures: missing {needle:?}"
        );
    }
}
