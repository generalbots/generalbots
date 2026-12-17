//! Administrator credentials and the final wizard handoff.

use log::{info, warn};
use tauri::Manager;

use super::paths::{marker_path, stack_path, workspace_path};
use super::types::{AdminDraft, FinishRequest};
use super::window::reveal_suite_signed_in;

/// Writes the administrator account the wizard showed on the finish screen.
/// The login fallback reads this file from the stack directory; the password is
/// never logged and the file is restricted to the current user.
fn write_admin_credentials(request: &FinishRequest) -> Result<(), String> {
    write_admin_credentials_draft(&request.admin)
}

/// Defaults the administrator user id to `local-{email}` when the wizard did
/// not assign one.
fn resolve_user_id(user_id: &str, email: &str) -> String {
    let user_id = user_id.trim();
    if user_id.is_empty() {
        format!("local-{}", email.trim())
    } else {
        user_id.to_string()
    }
}

/// Derives the non-reversible credentials record persisted for the local
/// administrator. The plaintext password is never written to disk (#2231):
/// only a per-file salt and the SHA-256 digest of `salt || password` are.
fn password_record(password: &str) -> Result<(String, String), String> {
    // #2635 — Argon2id PHC with a random salt; the server verifies the same
    // string and migrates any legacy SHA-256 record it still finds.
    use argon2::password_hash::{rand_core::OsRng, SaltString};
    use argon2::{Argon2, PasswordHasher};
    let salt = SaltString::generate(&mut OsRng);
    let phc = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| format!("hash administrator password: {e}"))?
        .to_string();
    Ok((salt.to_string(), phc))
}

/// The sign-in page only accepts an email address, so an administrator saved
/// under any other identifier (`admin`) could never sign in again.
fn is_email_like(value: &str) -> bool {
    match value.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && !value.chars().any(char::is_whitespace)
        }
        None => false,
    }
}

/// Writes the administrator account from the wizard draft. The accounts step
/// runs before Finish, so it saves the same file early and signs in with it.
pub(crate) fn write_admin_credentials_draft(admin: &AdminDraft) -> Result<(), String> {
    if admin.email.trim().is_empty() || admin.password.is_empty() {
        return Ok(());
    }
    if !is_email_like(admin.email.trim()) {
        return Err(
            "The administrator email must be an email address, for example admin@localhost."
                .to_string(),
        );
    }
    let dir = stack_path().join("conf").join("directory");
    let user_id = resolve_user_id(&admin.user_id, &admin.email);
    let (salt, hash) = password_record(&admin.password)?;
    let payload = serde_json::json!({
        "email": admin.email.trim(),
        "password_salt": salt,
        "password_hash": hash,
        "user_id": user_id,
    });
    let raw = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("serialize administrator credentials: {e}"))?;
    let path = dir.join("admin-credentials.json");
    super::private_file::write_private_file(&path, raw.as_bytes())
        .map_err(|e| format!("write administrator credentials: {e}"))?;
    info!(
        "wizard: administrator credentials written to {}",
        path.display()
    );
    Ok(())
}

/// The network mode persisted to the stack `.env`: only `p2p` is opt-in,
/// anything else falls back to the offline default.
fn network_mode(requested: &str) -> &'static str {
    if requested == "p2p" {
        "p2p"
    } else {
        "offline"
    }
}

/// Sets `key=value` in a `.env` body, replacing an existing assignment in
/// place and appending when the key is new.
///
/// The appended line is always preceded by a newline: concatenating it onto a
/// file whose last line has no terminator would glue two assignments together.
fn merge_env_line(existing: &str, key: &str, value: &str) -> String {
    let new_line = format!("{key}={value}");
    let prefix = format!("{key}=");
    if existing.lines().any(|line| line.starts_with(&prefix)) {
        let lines: Vec<&str> = existing
            .lines()
            .map(|line| {
                if line.starts_with(&prefix) {
                    new_line.as_str()
                } else {
                    line
                }
            })
            .collect();
        format!("{}\n", lines.join("\n"))
    } else if existing.is_empty() {
        format!("{new_line}\n")
    } else if existing.ends_with('\n') {
        format!("{existing}{new_line}\n")
    } else {
        format!("{existing}\n{new_line}\n")
    }
}

/// Writes `GB_NETWORK_MODE=<mode>` to the stack `.env`, creating or updating
/// the existing file. #1865 — this is the file botserver loads at boot
/// (`{BOTSERVER_STACK_PATH}/.env`); the previous `conf/.env` path was never
/// read, so the first-run answer had no effect.
fn write_network_mode(mode: &str) -> Result<(), String> {
    let env_path = stack_path().join(".env");
    let existing = std::fs::read_to_string(&env_path).unwrap_or_default();
    let updated = merge_env_line(&existing, "GB_NETWORK_MODE", mode);
    super::private_file::write_private_file(&env_path, updated.as_bytes())
        .map_err(|e| format!("write network mode to .env: {e}"))?;
    info!(
        "wizard: GB_NETWORK_MODE={mode} written to {}",
        env_path.display()
    );
    Ok(())
}

/// Opens the suite once the stack answers, and closes the wizard.
pub fn handoff(app: &tauri::AppHandle, request: &FinishRequest) -> Result<(), String> {
    let stack = stack_path();
    std::fs::create_dir_all(&stack).map_err(|e| format!("create stack folder: {e}"))?;
    write_admin_credentials(request)?;

    // Persist the network mode chosen on the wizard Network step.
    let network_mode = network_mode(&request.network.mode);
    if let Err(e) = write_network_mode(network_mode) {
        warn!("wizard: could not persist network mode: {e}");
    }

    // The accent picked on the first step; the suite reads it from the stack.
    if let Err(e) = super::appearance::write_accent(&request.appearance.accent) {
        warn!("wizard: could not persist the accent: {e}");
    }

    // #4179 — after the executable and icons exist, register the General Bots
    // group and desktop shortcut. Installer scripts already did this on
    // Windows/macOS; the Linux fallback is repeatable/idempotent.
    match crate::desktop::desktop_registration::register_installed() {
        Ok(info) => info!(
            "wizard: desktop registration ready ({}, {})",
            info.group_path, info.desktop_shortcut
        ),
        Err(reason) => warn!("wizard: desktop shortcuts not registered yet: {reason}"),
    }

    let marker = serde_json::json!({
        "completed_at": chrono::Utc::now().to_rfc3339(),
        "desktop_local": cfg!(feature = "desktop-local"),
        "workspace": workspace_path().to_string_lossy(),
        "network_mode": network_mode,
        "desktop_registration": crate::desktop::desktop_registration::current(),
    });
    let raw =
        serde_json::to_string_pretty(&marker).map_err(|e| format!("serialize marker: {e}"))?;
    std::fs::write(marker_path(), raw).map_err(|e| format!("write marker: {e}"))?;

    // Mark first-run as done BEFORE closing the wizard, so the window-close
    // handler in main.rs sees this and does not trigger the abort path.
    if let Some(ws) = app.try_state::<super::WizardState>() {
        ws.handoff_complete
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    // The credentials file keeps only a salted digest, so this is the last
    // moment the password is available for the automatic sign-in.
    reveal_suite_signed_in(
        app,
        request.admin.email.trim().to_string(),
        request.admin.password.clone(),
    );

    if let Some(wizard) = app.get_webview_window("wizard") {
        if let Err(e) = wizard.close() {
            warn!("could not close the wizard window: {e}");
        }
    }
    info!("first-run wizard completed; suite handed off");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_email_like, merge_env_line, network_mode, resolve_user_id};

    #[test]
    fn the_administrator_identifier_must_be_an_email() {
        assert!(is_email_like("admin@localhost"));
        assert!(is_email_like("ana.silva@example.org"));
        assert!(!is_email_like("admin"));
        assert!(!is_email_like("@localhost"));
        assert!(!is_email_like("admin@"));
        assert!(!is_email_like("a@b@c"));
        assert!(!is_email_like("ad min@localhost"));
    }

    #[test]
    fn only_p2p_is_an_opt_in_network_mode() {
        assert_eq!(network_mode("p2p"), "p2p");
        assert_eq!(network_mode("offline"), "offline");
        // Anything unrecognised (empty, older drafts, typos) stays offline.
        assert_eq!(network_mode(""), "offline");
        assert_eq!(network_mode("P2P"), "offline");
        assert_eq!(network_mode("online"), "offline");
    }

    #[test]
    fn a_missing_env_file_gets_the_assignment() {
        assert_eq!(
            merge_env_line("", "GB_NETWORK_MODE", "p2p"),
            "GB_NETWORK_MODE=p2p\n"
        );
    }

    #[test]
    fn an_existing_assignment_is_replaced_in_place() {
        let updated = merge_env_line(
            "A=1\nGB_NETWORK_MODE=offline\nB=2\n",
            "GB_NETWORK_MODE",
            "p2p",
        );
        assert_eq!(updated, "A=1\nGB_NETWORK_MODE=p2p\nB=2\n");
    }

    #[test]
    fn a_new_key_is_appended_on_its_own_line() {
        // The last line has no terminator: gluing the assignment onto it would
        // produce a single unreadable `B=2GB_NETWORK_MODE=p2p` line.
        let updated = merge_env_line("A=1\nB=2", "GB_NETWORK_MODE", "offline");
        assert_eq!(updated, "A=1\nB=2\nGB_NETWORK_MODE=offline\n");
        assert!(updated.lines().all(|line| line.contains('=')));
        assert_eq!(updated.lines().count(), 3);
    }

    #[test]
    fn a_terminated_file_is_appended_without_a_blank_line() {
        let updated = merge_env_line("A=1\n", "GB_NETWORK_MODE", "p2p");
        assert_eq!(updated, "A=1\nGB_NETWORK_MODE=p2p\n");
    }

    #[test]
    fn a_prefixed_key_is_not_mistaken_for_the_same_key() {
        let updated = merge_env_line("GB_NETWORK_MODE_OLD=1\n", "GB_NETWORK_MODE", "p2p");
        assert_eq!(updated, "GB_NETWORK_MODE_OLD=1\nGB_NETWORK_MODE=p2p\n");
    }

    #[test]
    fn the_administrator_id_defaults_to_the_email() {
        assert_eq!(
            resolve_user_id("", " admin@example.com "),
            "local-admin@example.com"
        );
        assert_eq!(resolve_user_id("   ", "a@b.c"), "local-a@b.c");
        assert_eq!(resolve_user_id(" 42 ", "a@b.c"), "42");
        assert_eq!(resolve_user_id("local-x@y.z", "a@b.c"), "local-x@y.z");
    }
}
