//! Dependency cache validation and npm stamp handling for the Vibe dev Run
//! (#4511). Split from `install.rs` per AGENTS.md file size rules.

use super::*;

fn npm_modules_missing<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    plan: &DependencyPlan,
) -> Vec<String> {
    let root = app_dir_path(&plan.app_dir);
    let mut missing = Vec::new();
    for module in &plan.modules {
        if !safe_module_name(module) {
            missing.push(module.clone());
            continue;
        }
        let module_path = format!("{root}/node_modules/{module}");
        let probe = exec(provider, vm, &["test", "-d", &module_path], &[], 15);
        if !succeeded(&probe) {
            missing.push(module.clone());
        }
    }
    missing
}

fn stamp_matches<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    plan: &DependencyPlan,
    expected_hash: &str,
) -> bool {
    let Some(stamp) = plan.stamp.as_deref() else {
        return false;
    };
    let stamp_path = format!("{APP_ROOT}/{stamp}");
    match exec(provider, vm, &["cat", &stamp_path], &[], 15) {
        Ok(output) if output.exit_code == Some(0) => output.stdout.trim() == expected_hash,
        _ => false,
    }
}

fn clear_stamp<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    plan: &DependencyPlan,
) -> Result<(), DependencyFailure> {
    let Some(stamp) = plan.stamp.as_deref() else {
        return Ok(());
    };
    let stamp_path = format!("{APP_ROOT}/{stamp}");
    let result = exec(provider, vm, &["rm", "-f", &stamp_path], &[], 15);
    if succeeded(&result) {
        Ok(())
    } else {
        Err(failure(
            PackageManager::Npm,
            &result,
            "could not invalidate dependency cache marker",
        ))
    }
}

fn js_string_literal(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn write_stamp<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    plan: &DependencyPlan,
    hash: &str,
) -> Result<(), String> {
    let Some(stamp) = plan.stamp.as_deref() else {
        return Ok(());
    };
    let stamp_path = format!("{APP_ROOT}/{stamp}");
    let script = format!(
        "require('fs').writeFileSync('{}','{}')",
        js_string_literal(&stamp_path),
        js_string_literal(hash)
    );
    let argv = vec!["node".to_string(), "-e".to_string(), script];
    let result = exec_owned(provider, vm, &argv, &[], 15);
    if succeeded(&result) {
        Ok(())
    } else {
        Err(result_diagnostic(&result))
    }
}

pub(super) fn install_npm_plan<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    plan: &DependencyPlan,
    hash: &str,
) -> Result<DependencyReport, DependencyFailure> {
    let mut warnings = Vec::new();
    if stamp_matches(provider, vm, plan, hash) {
        let missing = npm_modules_missing(provider, vm, plan);
        if missing.is_empty() {
            return Ok(DependencyReport {
                action: DependencyAction::ReusedCache,
                manager: Some(PackageManager::Npm),
                warnings,
            });
        }
        warnings.push(format!(
            "dependency cache marker matched but required modules are missing: {}",
            bounded_diagnostic(&missing.join(", "))
        ));
    }
    clear_stamp(provider, vm, plan)?;
    let prefix = app_dir_path(&plan.app_dir);
    let install = exec(
        provider,
        vm,
        &[
            "npm",
            "install",
            "--prefix",
            &prefix,
            "--no-audit",
            "--no-fund",
        ],
        &["DEBIAN_FRONTEND=noninteractive"],
        300,
    );
    if !succeeded(&install) {
        return Err(failure(PackageManager::Npm, &install, "npm install failed"));
    }
    let missing = npm_modules_missing(provider, vm, plan);
    if !missing.is_empty() {
        let diagnostic = format!(
            "npm install completed without required modules: {}",
            bounded_diagnostic(&missing.join(", "))
        );
        return Err(DependencyFailure {
            phase: "provision",
            manager: PackageManager::Npm,
            exit_outcome: result_outcome(&install),
            diagnostic,
        });
    }
    if let Err(error) = write_stamp(provider, vm, plan, hash) {
        warnings.push(format!(
            "dependency cache marker was not recorded: {}",
            bounded_diagnostic(&error)
        ));
    }
    Ok(DependencyReport {
        action: DependencyAction::Installed,
        manager: Some(PackageManager::Npm),
        warnings,
    })
}
