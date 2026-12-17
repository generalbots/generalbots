//! #1951/#4522 — publish an imported checkout into internal Git (ALM/Forgejo).

use super::checkout_policy;
use crate::harness::cmd::{run, run_with_env};
use crate::projects::Project;
use crate::vm_lifecycle::VmLifecycle;
use botlib::security::git_auth::{git_auth_env, plain_clone_url};
use botlib::security::redact::redact_alm_secret;
use log::{info, warn};
use std::path::Path;

/// Retry an import whose external clone already landed in the workspace but
/// whose internal publish did not finish (#4522). The publish is idempotent.
pub(super) async fn finish_existing_import(project: &Project, cwd: &Path) -> Result<(), String> {
    let (alm_base, _alm_token, _org) = botcoresecrets::alm_config();
    let org = VmLifecycle::alm_org(project.branch_id);
    let repo = VmLifecycle::project_slug(&project.name);
    let expected = plain_clone_url(&alm_base, &org, &repo);
    let origin = run(
        "git",
        &[
            "remote".to_string(),
            "get-url".to_string(),
            "origin".to_string(),
        ],
        cwd,
        15,
    )
    .ok()
    .filter(|out| out.exit_code == Some(0))
    .map(|out| out.stdout.trim().to_string())
    .unwrap_or_default();
    let ready = project
        .payload
        .get("checkout_state")
        .and_then(serde_json::Value::as_str)
        == Some("ready");
    if ready && !expected.is_empty() && origin == expected {
        info!(
            "Vibe import {}: already published to internal {org}/{repo}",
            project.name
        );
        return Ok(());
    }
    info!(
        "Vibe import {}: checkout exists, resuming internal publish",
        project.name
    );
    import_into_internal(project, cwd).await
}

/// #1951 — publishes an imported checkout into the internal Git (ALM/Forgejo)
/// and leaves that repository as `origin`, so Run/Deploy treat the project
/// like any other git-mode one.
pub(super) async fn import_into_internal(project: &Project, cwd: &Path) -> Result<(), String> {
    let options = checkout_policy::CheckoutOptions::from_project(project);
    let (alm_base, alm_token, _org) = botcoresecrets::alm_config();
    if alm_base.is_empty() || alm_token.is_empty() {
        return Err(format!(
            "import project '{}' needs ALM config (vault secret/gbo/alm) — got base='{alm_base}' token={}",
            project.name,
            if alm_token.is_empty() { "empty" } else { "set" }
        ));
    }
    let org = VmLifecycle::alm_org(project.branch_id);
    let repo = VmLifecycle::project_slug(&project.name);
    let client = botdeployment::ForgejoClient::new(alm_base.clone(), alm_token.clone());
    if let Err(e) = client
        .create_repository(
            &org,
            &repo,
            &format!("Imported project {}", project.name),
            false,
        )
        .await
    {
        return Err(format!("import create Forgejo repo {org}/{repo}: {e}"));
    }
    // #2861: token-free origin + ephemeral auth env on the pushes below.
    let internal_url = plain_clone_url(&alm_base, &org, &repo);
    let auth_env = git_auth_env(&alm_token);
    // The external remote is replaced on purpose: after the import the
    // internal repository is the source of truth.
    if let Err(e) = run(
        "git",
        &[
            "remote".to_string(),
            "remove".to_string(),
            "origin".to_string(),
        ],
        cwd,
        15,
    ) {
        warn!("Vibe git_mode: remove stale origin remote failed: {e}");
    }
    super::git(
        cwd,
        &["remote", "add", "origin", &internal_url],
        "remote add origin (import)",
    )?;
    let started = std::time::Instant::now();
    let push = run_with_env(
        "git",
        &[
            "push".to_string(),
            "--all".to_string(),
            "--force".to_string(),
            "origin".to_string(),
        ],
        cwd,
        options.import_push_timeout_secs,
        &auth_env,
    )
    .map_err(|e| {
        let elapsed = started.elapsed().as_secs();
        let stats = checkout_policy::dir_stats(cwd);
        let message = match e {
            crate::harness::cmd::GuardError::Timeout => {
                checkout_policy::import_push_timeout_error(
                    &format!("{org}/{repo}"),
                    elapsed,
                    options.import_push_timeout_secs,
                    stats,
                )
            }
            _ => format!(
                "import push --all {org}/{repo} failed after {elapsed}s (timeout {}s, checkout {} bytes in {} files): {e}",
                options.import_push_timeout_secs,
                stats.bytes,
                stats.files
            ),
        };
        redact_alm_secret(&message, &alm_token)
    })?;
    if push.exit_code != Some(0) {
        let elapsed = started.elapsed().as_secs();
        let stats = checkout_policy::dir_stats(cwd);
        return Err(redact_alm_secret(
            &checkout_policy::import_push_exit_error(
                &format!("{org}/{repo}"),
                elapsed,
                options.import_push_timeout_secs,
                push.stderr.trim(),
                stats,
            ),
            &alm_token,
        ));
    }
    if let Ok(tags) = run_with_env(
        "git",
        &[
            "push".to_string(),
            "--tags".to_string(),
            "--force".to_string(),
            "origin".to_string(),
        ],
        cwd,
        options.import_push_timeout_secs,
        &auth_env,
    ) {
        if tags.exit_code != Some(0) {
            warn!(
                "Vibe import {}: push --tags failed: {}",
                project.name,
                redact_alm_secret(tags.stderr.trim(), &alm_token)
            );
        }
    }
    info!(
        "Vibe import {}: pushed to internal {org}/{repo}",
        project.name
    );
    Ok(())
}
