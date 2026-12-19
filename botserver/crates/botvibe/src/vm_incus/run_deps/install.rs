//! Dependency installation, cache validation, and runtime checks for the Vibe
//! dev Run (#4511). Split from `run_deps/mod.rs` per AGENTS.md file size rules.

use super::*;
use super::cache::install_npm_plan;

fn apt_install<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    manager: PackageManager,
    packages: &[&str],
) -> Result<(), DependencyFailure> {
    let env = ["DEBIAN_FRONTEND=noninteractive"];
    let update = exec(provider, vm, &["apt-get", "update"], &env, 300);
    if !succeeded(&update) {
        return Err(failure(manager, &update, "apt-get update failed"));
    }
    let mut argv = vec!["apt-get", "install", "-y"];
    argv.extend_from_slice(packages);
    let install = exec(provider, vm, &argv, &env, 300);
    if !succeeded(&install) {
        return Err(failure(manager, &install, "runtime installation failed"));
    }
    Ok(())
}

fn ensure_python_runtime<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
) -> Result<(), DependencyFailure> {
    let probe = exec(provider, vm, &["python3", "--version"], &[], 30);
    if succeeded(&probe) {
        return Ok(());
    }
    apt_install(
        provider,
        vm,
        PackageManager::Pip,
        &["python3", "python3-pip"],
    )?;
    let verify = exec(provider, vm, &["python3", "--version"], &[], 30);
    if !succeeded(&verify) {
        return Err(failure(
            PackageManager::Pip,
            &verify,
            "python3 runtime unavailable after installation",
        ));
    }
    Ok(())
}

fn ensure_pip<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
) -> Result<(), DependencyFailure> {
    let probe = exec(provider, vm, &["python3", "-m", "pip", "--version"], &[], 30);
    if succeeded(&probe) {
        return Ok(());
    }
    apt_install(provider, vm, PackageManager::Pip, &["python3-pip"])?;
    let verify = exec(provider, vm, &["python3", "-m", "pip", "--version"], &[], 30);
    if !succeeded(&verify) {
        return Err(failure(
            PackageManager::Pip,
            &verify,
            "pip package manager unavailable",
        ));
    }
    Ok(())
}

fn ensure_node_runtime<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
) -> Result<(), DependencyFailure> {
    let probe = exec(provider, vm, &["node", "--version"], &[], 30);
    if succeeded(&probe) {
        return Ok(());
    }
    apt_install(
        provider,
        vm,
        PackageManager::Npm,
        &["nodejs", "npm"],
    )?;
    let verify = exec(provider, vm, &["node", "--version"], &[], 30);
    if !succeeded(&verify) {
        return Err(failure(
            PackageManager::Npm,
            &verify,
            "node runtime unavailable after installation",
        ));
    }
    Ok(())
}

fn ensure_npm<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
) -> Result<(), DependencyFailure> {
    let probe = exec(provider, vm, &["npm", "--version"], &[], 30);
    if succeeded(&probe) {
        return Ok(());
    }
    apt_install(provider, vm, PackageManager::Npm, &["npm"])?;
    let verify = exec(provider, vm, &["npm", "--version"], &[], 30);
    if !succeeded(&verify) {
        return Err(failure(
            PackageManager::Npm,
            &verify,
            "npm package manager unavailable",
        ));
    }
    Ok(())
}

fn install_pip_plan<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    plan: &DependencyPlan,
) -> Result<DependencyReport, DependencyFailure> {
    let manifest_path = format!("{APP_ROOT}/{}", plan.manifest);
    let install = exec(
        provider,
        vm,
        &[
            "python3",
            "-m",
            "pip",
            "install",
            "-r",
            &manifest_path,
            "--break-system-packages",
        ],
        &[],
        300,
    );
    if !succeeded(&install) {
        return Err(failure(PackageManager::Pip, &install, "pip install failed"));
    }
    Ok(DependencyReport {
        action: DependencyAction::Installed,
        manager: Some(PackageManager::Pip),
        warnings: Vec::new(),
    })
}

/// Ensure the runtime exists, resolve the package manager when dependencies
/// are declared, install them, and validate any cached installed state.
pub(crate) fn run_dependency_phase<P: DependencyProvider>(
    provider: &mut P,
    vm: &str,
    is_python: bool,
    plan: Option<&DependencyPlan>,
    npm_hash: Option<&str>,
) -> Result<DependencyReport, DependencyFailure> {
    if is_python {
        ensure_python_runtime(provider, vm)?;
        let Some(plan) = plan else {
            return Ok(DependencyReport {
                action: DependencyAction::NoDependencies,
                manager: None,
                warnings: Vec::new(),
            });
        };
        if plan.manager != PackageManager::Pip {
            return Err(DependencyFailure {
                phase: "provision",
                manager: plan.manager,
                exit_outcome: "not started".to_string(),
                diagnostic: "dependency plan does not match the Python runtime".to_string(),
            });
        }
        ensure_pip(provider, vm)?;
        install_pip_plan(provider, vm, plan)
    } else {
        ensure_node_runtime(provider, vm)?;
        let Some(plan) = plan else {
            return Ok(DependencyReport {
                action: DependencyAction::NoDependencies,
                manager: None,
                warnings: Vec::new(),
            });
        };
        if plan.manager != PackageManager::Npm {
            return Err(DependencyFailure {
                phase: "provision",
                manager: plan.manager,
                exit_outcome: "not started".to_string(),
                diagnostic: "dependency plan does not match the Node runtime".to_string(),
            });
        }
        ensure_npm(provider, vm)?;
        let Some(hash) = npm_hash else {
            return Err(DependencyFailure {
                phase: "provision",
                manager: PackageManager::Npm,
                exit_outcome: "not started".to_string(),
                diagnostic: "npm dependency cache hash was not computed".to_string(),
            });
        };
        install_npm_plan(provider, vm, plan, hash)
    }
}
