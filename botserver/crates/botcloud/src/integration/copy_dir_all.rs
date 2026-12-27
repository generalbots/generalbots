use super::*;
use botsecurity::path_guard::{PathGuard, PathGuardConfig};

/// Guard for a signup-supplied template path. Hidden segments and symlinks are
/// not traversal on their own, so the guard allows both and relies on the
/// canonical containment check to reject anything that escapes the templates
/// directory. The extension deny list is irrelevant for a directory path.
pub(super) fn template_path_guard() -> PathGuard {
    PathGuard::new(
        PathGuardConfig::new()
            .allow_hidden(true)
            .allow_symlinks(true)
            .with_denied_extensions(Vec::new())
            .with_max_depth(16),
    )
}

/// Recursively copy a directory from src to dst using std::fs.
pub(crate) fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    // Containment barrier: every entry must canonicalize inside `src`, so a
    // crafted or symlinked entry name cannot escape the source directory.
    let canon_src = src.canonicalize()?;
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if let Ok(canon_entry) = src_path.canonicalize() {
            if !canon_entry.starts_with(&canon_src) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "copy_dir_all: entry escapes source directory",
                ));
            }
        }
        if ty.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}
/// Resolves the OC client binary. Bare `oc` on PATH is dangerous: an unrelated
/// tool can own that name on some images, and invoking it instead of the OC
/// client silently broke bucket provisioning at signup (the wrong binary
/// printed its help text and no `.gborg` bucket was created).
/// Preference order: the configured path, then the standard stack locations.
pub fn resolve_oc_binary(configured: &str) -> String {
    for cand in [
        configured,
        "/opt/gbo/bin/oc",
        "/opt/gbo/bin/mc",
        "/tmp/oc",
        "/tmp/mc",
        "/usr/local/bin/oc",
        "/usr/local/bin/mc",
    ] {
        if cand.is_empty() {
            continue;
        }
        if Path::new(cand).exists() {
            return cand.to_string();
        }
    }
    // Keep a deterministic, image-specific path when the binary is absent so
    // startup diagnostics name the missing dependency instead of rejecting an
    // empty command string.
    "/opt/gbo/bin/mc".to_string()
}

#[cfg(test)]
mod oc_resolution_tests {
    use super::resolve_oc_binary;

    #[test]
    fn empty_configuration_never_returns_an_empty_command() {
        let resolved = resolve_oc_binary("");
        assert!(!resolved.is_empty() || cfg!(target_os = "windows"));
    }
}
/// Creates OtterIO `.gborg` bucket for the org and uploads bot files.
/// Kept for existing callers; resumable signup uses
/// `super::bucket_provision::create_bot_bucket_resumable` directly so a
/// missing template stays a recovery choice instead of silently becoming a
/// generic bot.
pub fn create_bot_bucket(
    config: &SaasConfig, org_slug: &str, bot_slug: &str, bot_name: &str,
    template: Option<&str>,
) -> Result<(), String> {
    super::bucket_provision::create_bot_bucket_resumable(
        config, org_slug, bot_slug, bot_name, template,
    )
    .map_err(|error| error.to_string())
}
/// Creates a trial subscription in billing_recurring for the given plan and trial days.
pub fn create_trial_subscription(
    pool: &DbPool,
    branch_id: Uuid,
    customer_name: &str,
    customer_email: &str,
    plan: &str,
    trial_days: i32,
) -> Result<Uuid, String> {
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let sub_id = Uuid::new_v4();
    let now = Utc::now();
    let trial_end = now.date_naive() + Duration::days(trial_days as i64);

    let plan_key = botbilling::entitlements::resolve_plan_key_for_contract(
        Some(plan),
        None,
        0,
    )
    .map_err(|e| e.to_string())?;
    diesel::sql_query(
        r#"INSERT INTO billing_recurring
           (id, branch_id, customer_name, customer_email, status, frequency, interval_count,
            amount, currency, description, next_invoice_date, start_date, last_invoice_id,
            invoices_generated, created_at, updated_at, plan_key)
           VALUES ($1, $2, $3, $4, 'trialing', 'monthly', 1, 0.0, 'USD',
                   $5, $6, $7, NULL, 0, $8, $8, $9)"#,
    )
    .bind::<DieselUuid, _>(sub_id)
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(customer_name)
    .bind::<Nullable<Text>, _>(Some(customer_email.to_string()))
    .bind::<Nullable<Text>, _>(Some(format!("{plan} - {trial_days} Day Trial")))
    .bind::<Date, _>(trial_end)
    .bind::<Date, _>(now.date_naive())
    .bind::<Timestamptz, _>(now)
    .bind::<Text, _>(&plan_key)
    .execute(&mut conn)
    .map_err(|e| format!("Insert trial subscription: {e}"))?;

    Ok(sub_id)
}
/// Creates an active free subscription in billing_recurring.
/// No trial, no amount — starts immediately as 'active' with $0.00.
pub fn create_free_subscription(
    pool: &DbPool,
    branch_id: Uuid,
    customer_name: &str,
    customer_email: &str,
) -> Result<Uuid, String> {
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let sub_id = Uuid::new_v4();
    let now = Utc::now();

    diesel::sql_query(
        r#"INSERT INTO billing_recurring
           (id, branch_id, customer_name, customer_email, status, frequency, interval_count,
            amount, currency, description, next_invoice_date, start_date, last_invoice_id,
            invoices_generated, created_at, updated_at, plan_key)
           VALUES ($1, $2, $3, $4, 'active', 'monthly', 1, 0.0, 'USD',
                   'Free Plan', $7, $5, NULL, 0, $6, $6, 'free')"#,
    )
    .bind::<DieselUuid, _>(sub_id)
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(customer_name)
    .bind::<Nullable<Text>, _>(Some(customer_email.to_string()))
    .bind::<Date, _>(now.date_naive())
    .bind::<Date, _>(now.date_naive())
    .bind::<Timestamptz, _>(now)
    .execute(&mut conn)
    .map_err(|e| format!("Insert free subscription: {e}"))?;

    Ok(sub_id)
}
/// Creates a default cloud workspace for the organization.
pub fn create_cloud_workspace(pool: &DbPool, branch_id: Uuid, name: &str) -> Result<Uuid, String> {
    #[derive(QueryableByName)]
    struct BranchOrgRow {
        #[diesel(sql_type = DieselUuid)]
        org_id: Uuid,
    }
    let mut conn = pool.get().map_err(|e| format!("DB pool: {e}"))?;
    let org_id = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<DieselUuid, _>(branch_id)
        .get_result::<BranchOrgRow>(&mut conn)
        .map(|row| row.org_id)
        .map_err(|e| format!("Branch lookup for workspace: {e}"))?;
    let id = Uuid::new_v4();
    let now = Utc::now();
    let description = format!("Default workspace for {}", name);

    botbilling::entitlements::with_org_entitlement(
        &mut conn,
        org_id,
        Some(branch_id),
        botbilling::entitlements::EntitlementResource::Workspaces,
        |tx| {
            diesel::sql_query(
                r#"INSERT INTO cloud_workspaces (id, org_id, branch_id, name, description, icon, created_at, updated_at)
                   VALUES ($1, $2, $3, $4, $5, 'default', $6, $6)"#,
            )
            .bind::<DieselUuid, _>(id)
            .bind::<DieselUuid, _>(org_id)
            .bind::<DieselUuid, _>(branch_id)
            .bind::<Text, _>(name)
            .bind::<Nullable<Text>, _>(Some(description.as_str()))
            .bind::<Timestamptz, _>(now)
            .execute(tx)?;
            Ok(id)
        },
    )
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod template_path_guard_tests {
    use super::template_path_guard;
    use std::path::Path;

    const ROOT: &str = "/srv/gb/templates";

    #[test]
    fn hostile_template_paths_are_rejected() {
        let guard = template_path_guard();
        let root = Path::new(ROOT);
        for hostile in [
            "../secret",
            "/etc/passwd",
            "core/../../secret",
            "a\0b.gbai",
            "a\\b.gbai",
            ".",
            "",
        ] {
            assert!(
                guard
                    .validate_relative_under(root, Path::new(hostile))
                    .is_err(),
                "{hostile:?} must be rejected"
            );
        }
        let deep = vec!["a"; 20].join("/");
        assert!(guard.validate_relative_under(root, Path::new(&deep)).is_err());
    }

    #[test]
    fn valid_template_paths_resolve_under_the_templates_dir() {
        let guard = template_path_guard();
        let root = Path::new(ROOT);
        assert_eq!(
            guard
                .validate_relative_under(root, Path::new("core/default.gbai"))
                .ok(),
            Some(root.join("core/default.gbai"))
        );
        assert_eq!(
            guard
                .validate_relative_under(root, Path::new("./apps/site.gbai"))
                .ok(),
            Some(root.join("apps/site.gbai"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn template_symlink_escape_is_rejected() {
        let base = std::env::temp_dir().join(format!("botcloud-tpl-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("botcloud-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&base).expect("create templates dir");
        std::fs::create_dir_all(&outside).expect("create outside dir");
        std::fs::write(outside.join("secret.gbai"), "x").expect("write outside file");
        std::os::unix::fs::symlink(&outside, base.join("escape")).expect("create symlink");
        let guard = template_path_guard();
        assert!(guard
            .validate_relative_under(&base, Path::new("escape/secret.gbai"))
            .is_err());
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
