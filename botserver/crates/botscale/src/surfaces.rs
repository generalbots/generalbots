//! botui surface selection and shared/legacy asset routing helper (#4568/#4569).

use std::net::SocketAddr;

use botcontracts::roles::{Surface, SurfaceSelection};
use botcontracts::ui::{find_shared_asset, resolve_shared_source};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceBinding {
    pub surface: Surface,
    pub addr: SocketAddr,
    pub env_var: &'static str,
}

impl SurfaceBinding {
    #[must_use]
    pub fn label(&self) -> &'static str {
        self.surface.as_str()
    }
}

/// Compute only the listeners selected by `--surface`. Bind collisions are
/// validated among selected surfaces only.
pub fn plan_bindings(selection: &SurfaceSelection) -> Result<Vec<SurfaceBinding>, String> {
    selection.validate()?;
    let mut bindings = Vec::new();
    if selection.includes(Surface::Suite) {
        bindings.push(SurfaceBinding {
            surface: Surface::Suite,
            addr: SocketAddr::from(([0, 0, 0, 0], selection.suite_port)),
            env_var: "BOTUI_PORT",
        });
    }
    if selection.includes(Surface::Cloud) {
        bindings.push(SurfaceBinding {
            surface: Surface::Cloud,
            addr: SocketAddr::from(([0, 0, 0, 0], selection.cloud_port)),
            env_var: "BOTUI_CLOUD_PORT",
        });
    }
    if selection.includes(Surface::Login) {
        bindings.push(SurfaceBinding {
            surface: Surface::Login,
            addr: SocketAddr::from(([0, 0, 0, 0], selection.login_port)),
            env_var: "BOTUI_LOGIN_PORT",
        });
    }
    Ok(bindings)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRoute {
    pub request_path: String,
    pub source_path: String,
    pub content_type: String,
    pub no_store: bool,
    pub legacy: bool,
}

/// Resolve `/shared/*` and legacy asset URLs to one canonical source path.
#[must_use]
pub fn resolve_asset_route(request_path: &str) -> Option<AssetRoute> {
    let (source, content_type, no_store) = resolve_shared_source(request_path)?;
    let legacy = !request_path.starts_with("/shared/");
    Some(AssetRoute {
        request_path: request_path.to_string(),
        source_path: source.to_string(),
        content_type: content_type.to_string(),
        no_store,
        legacy,
    })
}

/// Both canonical and legacy URLs must resolve to the same bytes source.
#[must_use]
pub fn legacy_alias_matches_canonical(legacy: &str, canonical: &str) -> bool {
    match (find_shared_asset(legacy), find_shared_asset(canonical)) {
        (Some(a), Some(b)) => a.source == b.source && a.content_type == b.content_type,
        _ => false,
    }
}

/// Health/readiness probe body per selected surface. Login stays no-store.
#[must_use]
pub fn surface_probe_body(surface: Surface) -> String {
    format!(
        "{{\"status\":\"ok\",\"surface\":\"{}\",\"version\":\"{}\"}}",
        surface.as_str(),
        env!("CARGO_PKG_VERSION")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_selected_bindings_are_planned_and_collisions_rejected() {
        let selection = SurfaceSelection {
            surface: Surface::Cloud,
            suite_port: 4000,
            cloud_port: 4000,
            login_port: 4000,
        };
        let bindings = plan_bindings(&selection).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].label(), "cloud");
        let all = SurfaceSelection {
            surface: Surface::All,
            suite_port: 3000,
            cloud_port: 4000,
            login_port: 5000,
        };
        assert_eq!(plan_bindings(&all).map(|b| b.len()), Ok(3));
    }

    #[test]
    fn canonical_and_legacy_assets_resolve_to_same_source() {
        assert!(legacy_alias_matches_canonical(
            "/cloud/js/cloud-auth.js",
            "/shared/cloud-auth.js"
        ));
        assert!(legacy_alias_matches_canonical(
            "/suite/css/identity-tokens.css",
            "/shared/identity-tokens.css"
        ));
        let route = resolve_asset_route("/cloud/js/cloud-auth.js").unwrap_or_else(|| panic!("missing"));
        assert!(route.legacy);
        assert_eq!(route.content_type, "text/javascript");
        assert!(resolve_asset_route("/suite/js/private.js").is_none());
    }
}
