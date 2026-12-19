//! `proxy_sites::site_files` — release-time preservation of proxy-owned files
//! such as `.well-known/` (ACME challenges and security metadata, #4519).

use super::*;

/// Files preserved from the live release into every incoming release.
pub(crate) const PRESERVED_SITE_DIRS: [&str; 1] = [".well-known"];

/// Copy a preserved directory from the currently live site directory into a
/// staged release directory before the atomic swap. A missing source is a
/// no-op (first publish, or a site that never had one).
pub(crate) fn preserve_well_known(
    from_site_dir: &str,
    into_site_dir: &str,
) -> Result<(), String> {
    for relative in PRESERVED_SITE_DIRS {
        let source = format!("{from_site_dir}/{relative}");
        let exists = proxy_exec(
            &["test".to_string(), "-d".to_string(), source.clone()],
            15,
        )?;
        if exists.exit_code != Some(0) {
            continue;
        }
        let destination = format!("{into_site_dir}/{relative}");
        if let Err(error) = proxy_exec(
            &["rm".to_string(), "-rf".to_string(), destination.clone()],
            30,
        ) {
            log::warn!("Vibe site files: clean preserved {relative} failed: {error}");
        }
        must_run(
            "create preserved dir",
            &["mkdir".to_string(), "-p".to_string(), destination.clone()],
            20,
        )?;
        must_run(
            "copy preserved dir",
            &[
                "cp".to_string(),
                "-a".to_string(),
                format!("{source}/."),
                format!("{destination}/"),
            ],
            60,
        )?;
    }
    Ok(())
}
