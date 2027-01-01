//! Product Configuration Module
//!
//! This module handles white-label settings loaded from the `.product` file.
//! It provides a global configuration that can be used throughout the application
//! to customize branding, enabled apps, and default theme.

pub(crate) use once_cell::sync::Lazy;
pub(crate) use std::collections::HashSet;
pub(crate) use std::fs;
pub(crate) use std::path::Path;
pub(crate) use std::sync::RwLock;
pub(crate) use tracing::{info, warn};

/// Global product configuration instance
pub static PRODUCT_CONFIG: Lazy<RwLock<ProductConfig>> = Lazy::new(|| {
    let config = match ProductConfig::load() {
        Ok(config) => config,
        Err(e) => {
            log::warn!("Could not load .product configuration, using defaults: {e}");
            ProductConfig::default()
        }
    };
    RwLock::new(config)
});

/// Product configuration structure
#[derive(Debug, Clone)]
pub struct ProductConfig {
    /// Product name (replaces "General Bots" throughout the application)
    pub name: String,

    /// Set of active apps
    pub apps: HashSet<String>,

    /// Applications that are only surfaced while Preview mode is on (#1348).
    /// A preview app is deliberately absent from `apps`, so it stays out of the
    /// launcher and the sidebar until the user turns the switch on.
    pub preview_apps: HashSet<String>,

    /// Default theme
    pub theme: String,

    /// Logo URL (optional)
    pub logo: Option<String>,

    /// Favicon URL (optional)
    pub favicon: Option<String>,

    /// Primary color override (optional)
    pub primary_color: Option<String>,

    /// Support email (optional)
    pub support_email: Option<String>,

    /// Documentation URL (optional)
    pub docs_url: Option<String>,

    /// Copyright text (optional)
    pub copyright: Option<String>,

    /// Search mechanism enabled (optional)
    /// Controls whether the omnibox/search toolbar is displayed in the suite
    pub search_enabled: Option<bool>,

    /// Menu launcher enabled (optional)
    /// Controls whether the apps menu launcher is displayed in the suite
    pub menu_launcher_enabled: Option<bool>,

    /// Sidebar visibility (optional)
    /// Controls whether the left sidebar is shown in the suite.
    /// When false, the sidebar is hidden and the main content takes full width.
    pub sidebar: Option<bool>,

    /// Suite default app (optional)
    /// The app that opens automatically when the suite loads (e.g. "chat").
    pub suite_default_app: Option<String>,

    /// Optional admin-only default landing app override (role-aware landing).
    pub suite_default_app_admin: Option<String>,

    /// Apps the profile hides even though they remain compiled and routed
    /// (e.g. the desktop edition hides integrations and automations). Unlike
    /// `apps`, this is an explicit deny list: a hidden app is never advertised
    /// and cannot be opened from the suite.
    pub hidden_apps: HashSet<String>,

    /// No-security mode (optional)
    /// When true, the UI skips authentication checks entirely.
    pub no_security: bool,

    /// Shell mode (optional, #1852)
    /// True for the Tauri desktop app, desktop-local build and the
    /// General Bots OS kiosk image. Settings uses it to expose the
    /// low-level "Operating System" panel, and the OS API refuses
    /// requests when it is false.
    pub shell_mode: bool,

    /// Explicit deployment edition (#1889): `cloud`, `desktop` or `os`.
    /// Settings derives its navigation from this value instead of inferring
    /// an edition from flags such as `no_security`.
    pub edition: Option<String>,

    /// Which front end the suite opens: `desktop` (the window-manager
    /// desktop, the default) or `assistant` (the chat-first shell of the
    /// government edition). `desktop.html` redirects when it is `assistant`.
    pub shell: Option<String>,

    /// Public base URL used to compose share links (#1863).
    /// When set (or when `PUBLIC_BASE_URL` is present in the environment),
    /// `/api/files/share-link` returns an absolute URL instead of the
    /// path-relative `/api/files/public/{token}`. The desktop keeps this
    /// optional: without it, links still work on the local machine.
    pub public_base_url: Option<String>,

    /// Bundled local services this edition does without (`services_off=`,
    /// see `services.rs`): never installed, started or awaited.
    pub services_off: HashSet<String>,

    /// The file path the configuration was loaded from, if any.  `None`
    /// means the built-in defaults were used (no `.product` file found).
    pub source_path: Option<String>,
}

/// Error type for product configuration
#[derive(Debug)]
pub enum ProductConfigError {
    IoError(std::io::Error),
    ParseError(String),
    LockError,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = ProductConfig::default();
        assert_eq!(config.name, "General Bots");
        assert_eq!(config.theme, "sentient");
        assert!(config.is_app_enabled("chat"));
        assert!(config.is_app_enabled("drive"));
    }

    /// #2103 — `/api/product` must report the build version, not a literal.
    /// The fallback is the Cargo package version, so a local test compares
    /// against exactly that unless the build injected a release tag.
    #[test]
    fn product_json_reports_the_build_version() {
        let json = get_product_config_json();
        assert_eq!(
            json.get("version").and_then(|value| value.as_str()),
            Some(build_info::version().as_str())
        );
        assert!(json
            .get("commit")
            .and_then(|value| value.as_str())
            .is_some());
        assert!(json
            .get("build_date")
            .and_then(|value| value.as_str())
            .is_some());
    }

    #[test]
    fn test_parse_config() {
        let content = r#"
# Test config
name=My Custom Bot
apps=chat,drive,tasks
theme=dark
        "#;

        let config = ProductConfig::parse(content).unwrap();
        assert_eq!(config.name, "My Custom Bot");
        assert_eq!(config.theme, "dark");
        assert!(config.is_app_enabled("chat"));
        assert!(config.is_app_enabled("drive"));
        assert!(config.is_app_enabled("tasks"));
        assert!(!config.is_app_enabled("mail"));
        assert!(!config.is_app_enabled("calendar"));
    }

    #[test]
    fn test_replace_branding() {
        let config = ProductConfig {
            name: "Acme Bot".to_string(),
            ..Default::default()
        };

        assert_eq!(
            config.replace_branding("Welcome to General Bots"),
            "Welcome to Acme Bot"
        );
    }

    #[test]
    fn test_hidden_apps_override_enabled_apps() {
        let content =
            "apps=chat,drive,integrations,automations\nhidden_apps= integrations , Automations ";
        let config = ProductConfig::parse(content).unwrap();

        assert_eq!(
            config.get_hidden_apps(),
            vec!["automations", "integrations"]
        );
        assert!(config.is_app_enabled("chat"));
        // Hidden wins over enabled: the surface stays compiled and routed but
        // the profile never advertises it.
        assert!(!config.is_app_enabled("integrations"));
        assert!(!config.is_app_enabled("automations"));
    }

    #[test]
    fn test_public_base_url_is_parsed_without_trailing_slash() {
        let config =
            ProductConfig::parse("apps=chat,drive\npublic_base_url=https://files.example.com/")
                .unwrap();

        assert_eq!(
            config.public_base_url.as_deref(),
            Some("https://files.example.com")
        );
    }

    #[test]
    fn test_preview_apps_are_parsed_and_stay_disabled() {
        let content = "apps=chat,drive\npreview_apps=designer, marketPlace ,fraud";
        let config = ProductConfig::parse(content).unwrap();

        assert!(config.is_app_preview("designer"));
        assert!(config.is_app_preview("DESIGNER"));
        assert!(config.is_app_preview("marketplace"));
        assert!(!config.is_app_preview("chat"));

        // A preview application is not an active application: the Preview
        // switch decides what is visible, not whether the app is installed.
        assert!(!config.is_app_enabled("designer"));
        assert_eq!(
            config.get_preview_apps(),
            vec!["designer", "fraud", "marketplace"]
        );
    }

    #[test]
    fn test_missing_preview_key_leaves_the_set_empty() {
        let config = ProductConfig::parse("apps=chat").unwrap();
        assert!(config.get_preview_apps().is_empty());
        assert!(!config.is_app_preview("chat"));
    }

    #[test]
    fn test_role_aware_default_landing_is_parsed() {
        let config = ProductConfig::parse(
            "apps=chat,workspace\nsuite_default_app=workspace\nsuite_default_app_admin=settings",
        )
        .unwrap();
        assert_eq!(config.suite_default_app.as_deref(), Some("workspace"));
        assert_eq!(config.suite_default_app_admin.as_deref(), Some("settings"));
    }

    #[test]
    fn test_case_insensitive_apps() {
        let content = "apps=Chat,DRIVE,Tasks";
        let config = ProductConfig::parse(content).unwrap();

        assert!(config.is_app_enabled("chat"));
        assert!(config.is_app_enabled("CHAT"));
        assert!(config.is_app_enabled("Chat"));
        assert!(config.is_app_enabled("drive"));
        assert!(config.is_app_enabled("tasks"));
    }
}

pub mod appearance;
pub mod build_info;
mod get_product_name;
mod load;
mod services;

pub use get_product_name::*;
pub use services::{is_service_off, services_on, uses_builtin_cache, SERVICES_ON_ENV, SWITCHABLE_SERVICES};
