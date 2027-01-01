use super::*;

impl std::fmt::Display for ProductConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IoError(e) => write!(f, "IO error reading .product file: {}", e),
            Self::ParseError(msg) => write!(f, "Parse error in .product file: {}", msg),
            Self::LockError => write!(f, "Failed to acquire lock on product configuration"),
        }
    }
}
impl std::error::Error for ProductConfigError {}
/// Helper function to get product name
pub fn get_product_name() -> String {
    PRODUCT_CONFIG
        .read()
        .map(|c| c.name.clone())
        .unwrap_or_else(|_| "General Bots".to_string())
}
/// Helper function to check whether an app is a preview application (#1348).
/// When the product configuration cannot be read, the answer is `false`: an
/// unreadable configuration must not promote unreleased apps into the launcher.
pub fn is_app_preview(app: &str) -> bool {
    PRODUCT_CONFIG
        .read()
        .map(|c| c.is_app_preview(app))
        .unwrap_or(false)
}
/// Whether this deployment runs as a shell / desktop OS (#1852).
///
/// `shell_mode=true` is set by the desktop-local product file (shared by the
/// Tauri app and the kiosk image); the `desktop-local` feature is a fallback
/// for installs that predate the flag. The OS API refuses to serve anything
/// when this is false, even if a caller guesses the route.
pub fn is_shell_mode() -> bool {
    if cfg!(feature = "desktop-local") {
        return true;
    }
    PRODUCT_CONFIG.read().map(|c| c.shell_mode).unwrap_or(false)
}

/// Public base URL for composed share links (#1863).
///
/// `PUBLIC_BASE_URL` in the environment wins so a deployment can pin one value
/// without touching the product file; otherwise `public_base_url=` from the
/// `.product` file is used. An empty value means "no public base" and callers
/// keep returning a path-relative link.
pub fn get_public_base_url() -> Option<String> {
    std::env::var("PUBLIC_BASE_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            PRODUCT_CONFIG
                .read()
                .ok()
                .and_then(|config| config.public_base_url.clone())
                .map(|value| value.trim().trim_end_matches('/').to_string())
                .filter(|value| !value.is_empty())
        })
}

/// Helper function to get default theme
pub fn get_default_theme() -> String {
    PRODUCT_CONFIG
        .read()
        .map(|c| c.theme.clone())
        .unwrap_or_else(|_| "sentient".to_string())
}
/// Helper function to replace branding in text
pub fn replace_branding(text: &str) -> String {
    PRODUCT_CONFIG
        .read()
        .map(|c| c.replace_branding(text))
        .unwrap_or_else(|_| text.to_string())
}
/// Helper function to get product config for serialization
pub fn get_product_config_json() -> serde_json::Value {
    // Get compiled features from our new module
    let compiled = crate::features::COMPILED_FEATURES;

    // #2103 — one version for every surface. The release workflow injects the
    // tag as `BOTSERVER_BUILD_VERSION`; a local build falls back to the
    // workspace version. Commit and date travel with it so a bug report can
    // identify the exact binary.
    let version = super::build_info::version();
    let commit = super::build_info::commit();
    let build_date = super::build_info::build_date();

    // Get current config
    let config = match PRODUCT_CONFIG.read() {
        Ok(guard) => Some(guard),
        Err(e) => { log::debug!("product config lock poisoned: {e}"); None }
    };

    // Effective apps come straight from the .product file. There is no runtime
    // guard: the `apps` list controls what the launcher and sidebar show, and
    // nothing more. Removing an app from it does not disable its routes.
    let effective_apps: Vec<String> = match config.as_ref() {
        Some(config) => config.get_enabled_apps().into_iter().collect(),
        None => {
            // A poisoned product-config lock must not masquerade as an empty
            // .product file.
            log::warn!("Product config lock poisoned while listing enabled apps");
            Vec::new()
        }
    };

    // #1889 — the explicit `edition=` key wins; the flag-based fallback keeps
    // older product files working until they declare it.
    let edition = config
        .as_ref()
        .and_then(|c| c.edition.as_deref())
        .map(|value| value.to_lowercase())
        .filter(|value| value == "cloud" || value == "desktop" || value == "os")
        .unwrap_or_else(|| {
            let shell = config.as_ref().map(|c| c.shell_mode).unwrap_or(false);
            if shell || cfg!(feature = "desktop-local") {
                "os".to_string()
            } else {
                "cloud".to_string()
            }
        });

    match config {
        Some(c) => serde_json::json!({
            "name": c.name,
            "edition": edition,
            "shell": c.shell.as_deref().unwrap_or("desktop"),
            "apps": effective_apps,
            "preview_apps": c.get_preview_apps(),
            "compiled_features": compiled,
            "version": version,
            "commit": commit,
            "build_date": build_date,
            "theme": c.theme,
            "logo": c.logo,
            "favicon": c.favicon,
            "primary_color": c.primary_color,
            "accent": super::appearance::installation_accent(),
            "docs_url": c.docs_url,
            "copyright": c.get_copyright(),
            "search_enabled": c.search_enabled.unwrap_or(false),
            "menu_launcher_enabled": c.menu_launcher_enabled.unwrap_or(false),
            "sidebar": c.sidebar,
            "suite_default_app": c.suite_default_app,
            "suite_default_app_admin": c.suite_default_app_admin,
            "hidden_apps": c.get_hidden_apps(),
            "no_security": c.no_security,
            "shell_mode": c.shell_mode || cfg!(feature = "desktop-local"),
            "public_base_url": get_public_base_url(),
            "services_off": c.get_services_off(),
        }),
        None => serde_json::json!({
            "name": "General Bots",
            "apps": compiled, // If no config, show all compiled
            "preview_apps": Vec::<String>::new(),
            "compiled_features": compiled,
            "version": version,
            "commit": commit,
            "build_date": build_date,
            "theme": "sentient",
            "search_enabled": false,
            "menu_launcher_enabled": false,
            "sidebar": null,
            "suite_default_app": null,
            "suite_default_app_admin": null,
            "hidden_apps": Vec::<String>::new(),
            "edition": "cloud",
            "shell": "desktop",
            "no_security": false,
            "shell_mode": false,
            "public_base_url": get_public_base_url(),
        }),
    }
}
/// Get workspace manifest with detailed feature information
pub fn get_workspace_manifest() -> serde_json::Value {
    let manifest = crate::manifest::WorkspaceManifest::new();
    serde_json::to_value(manifest).unwrap_or_else(|_| serde_json::json!({}))
}
