//! Shared UI asset registry and compatibility aliases (#4569).

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedAsset {
    /// Path served by the canonical `/shared/*` route.
    pub canonical: &'static str,
    /// Repository-relative source under `botui/ui/` used while migrating.
    pub source: &'static str,
    /// Existing URLs that must keep working for cached clients/desktop builds.
    pub legacy_aliases: &'static [&'static str],
    pub content_type: &'static str,
    pub no_store: bool,
}

/// Canonical shared resources plus every observed legacy URL. Keeping this as
/// data makes route tests and cross-surface reference checks use one table.
pub const SHARED_ASSETS: &[SharedAsset] = &[
    SharedAsset {
        canonical: "/shared/identity-tokens.css",
        source: "suite/css/identity-tokens.css",
        legacy_aliases: &["/suite/css/identity-tokens.css", "/suite/css/palette-tokens.css"],
        content_type: "text/css",
        no_store: false,
    },
    SharedAsset {
        canonical: "/shared/identity/fonts.css",
        source: "suite/identity/fonts.css",
        legacy_aliases: &["/suite/identity/fonts.css"],
        content_type: "text/css",
        no_store: false,
    },
    SharedAsset {
        canonical: "/shared/identity/textsize.js",
        source: "suite/identity/textsize.js",
        legacy_aliases: &[],
        content_type: "text/javascript",
        no_store: false,
    },
    SharedAsset {
        canonical: "/shared/cloud-auth.js",
        source: "cloud/js/cloud-auth.js",
        legacy_aliases: &["/cloud/js/cloud-auth.js"],
        content_type: "text/javascript",
        no_store: false,
    },
    SharedAsset {
        canonical: "/shared/messageTypes.js",
        source: "shared/messageTypes.js",
        legacy_aliases: &[],
        content_type: "text/javascript",
        no_store: false,
    },
];

#[must_use]
pub fn find_shared_asset(path: &str) -> Option<&'static SharedAsset> {
    let normalized = path.trim();
    SHARED_ASSETS
        .iter()
        .find(|asset| asset.canonical == normalized || asset.legacy_aliases.contains(&normalized))
}

/// Map a public URL (canonical or legacy) to the underlying `botui/ui` source
/// path. Returns `None` for any path outside the allowlist.
#[must_use]
pub fn resolve_shared_source(path: &str) -> Option<(&'static str, &'static str, bool)> {
    find_shared_asset(path).map(|asset| (asset.source, asset.content_type, asset.no_store))
}

#[must_use]
pub fn legacy_alias_paths() -> Vec<&'static str> {
    SHARED_ASSETS
        .iter()
        .flat_map(|asset| asset.legacy_aliases.iter().copied())
        .collect()
}

/// Validate that every legacy alias in the requested list has a canonical
/// asset and that no two assets claim the same URL.
pub fn validate_registry(required_legacy: &[&str]) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for asset in SHARED_ASSETS {
        if !asset.canonical.starts_with("/shared/") {
            return Err(format!("canonical path must live under /shared/: {}", asset.canonical));
        }
        if !seen.insert(asset.canonical) {
            return Err(format!("duplicate shared path {}", asset.canonical));
        }
        for alias in asset.legacy_aliases {
            if !seen.insert(*alias) {
                return Err(format!("duplicate legacy alias {alias}"));
            }
        }
    }
    for required in required_legacy {
        if find_shared_asset(*required).is_none() {
            return Err(format!("legacy URL {required} has no canonical shared asset"));
        }
    }
    Ok(())
}

/// Detect a new private cross-surface import while allowing `/shared/*` and
/// legacy compatibility URLs. Used by the offline static guard test.
#[must_use]
pub fn cross_surface_reference_violation(referrer: &str, target: &str) -> Option<String> {
    if referrer.starts_with("suite/") && target.starts_with("cloud/") {
        return Some(format!("{referrer} imports private cloud asset {target}"));
    }
    if referrer.starts_with("cloud/") && target.starts_with("suite/") {
        return Some(format!("{referrer} imports private suite asset {target}"));
    }
    if referrer.starts_with("login/") && (target.starts_with("suite/") || target.starts_with("cloud/")) {
        return Some(format!("{referrer} imports private asset {target}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_observed_legacy_urls_resolve() {
        for legacy in [
            "/cloud/js/cloud-auth.js",
            "/suite/css/identity-tokens.css",
            "/suite/identity/fonts.css",
        ] {
            assert!(resolve_shared_source(legacy).is_some(), "{legacy}");
        }
        assert!(resolve_shared_source("/etc/passwd").is_none());
    }

    #[test]
    fn registry_validation_and_cross_surface_guard() {
        assert!(validate_registry(&[
            "/cloud/js/cloud-auth.js",
            "/suite/css/identity-tokens.css",
            "/suite/identity/fonts.css"
        ])
        .is_ok());
        assert!(validate_registry(&["/suite/private/secret.js"]).is_err());
        assert!(cross_surface_reference_violation("login/index.html", "suite/js/secret.js").is_some());
        assert!(cross_surface_reference_violation("suite/a.js", "/shared/messageTypes.js").is_none());
    }
}
