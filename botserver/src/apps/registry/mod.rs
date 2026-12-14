//! Enterprise-grade application catalog.
//!
//! Single source of truth for every application in the suite. The frontend
//! launchers (start menu, apps menu) consume this catalog through
//! `GET /api/apps/catalog` instead of maintaining their own duplicate lists.

use serde::Serialize;

pub use launch::{has_launch_route, launch_blocker, OpenBlocker};
pub use ownership::{ownership_of, AppOwnership, AppStatus, OWNERSHIP, UNOWNED};
pub use requires::{is_available, unavailable_reason, AppRequirement};

/// Launch surface of an application. Widgets additionally declare a
/// [`WidgetSpec`] so the desktop can render them as live tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AppKind {
    /// Regular app opened as a desktop window (#1160).
    App,
    /// Always-visible desktop tile; also windowable and isolable.
    Widget,
}

/// Launcher split of the 7.0 app list (#2097). Every registry entry declares
/// exactly one value, so no launcher (start menu, sidebar rail, spotlight,
/// command palette) has to keep its own list of app ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LauncherVisibility {
    /// Shown in every launcher, Preview mode on or off.
    Always,
    /// Withheld from the launchers until Preview mode is on.
    Preview,
    /// Reachable only through a deep link or another app (#3377, #3378):
    /// the entry keeps its id, URL and permissions, but no launcher, search,
    /// shortcut or default pin advertises it.
    Internal,
    /// Operator console (#3436): listed only for an administrator account.
    Admin,
}

/// Compact render hints for widget-capable apps (#1160).
#[derive(Debug, Clone, Serialize)]
pub struct WidgetSpec {
    /// Full web page rendered in a sandboxed iframe (cross-origin safe).
    pub url: Option<String>,
    /// Minimum grid cells, e.g. (2, 2).
    pub size_w: u16,
    pub size_h: u16,
    /// Optional poll interval in seconds; `None` means static.
    pub refresh_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppDefinition {
    pub id: String,
    pub title: String,
    pub category: String,
    pub color: String,
    pub url: String,
    pub description: String,
    pub keywords: String,
    pub icon: String,
    /// Whether this app is a windowable app or a desktop widget.
    pub kind: AppKind,
    /// Whether launchers list this app always or only in Preview mode.
    pub launcher_visibility: LauncherVisibility,
    /// Owning team (#2120), e.g. `desktop` or `office`. Never empty.
    pub owner: &'static str,
    /// Support status declared by the supported matrix (#2120).
    pub status: AppStatus,
    /// Widget render spec for `kind == Widget` (and for apps that expose one).
    pub widget: Option<WidgetSpec>,
    /// Vibe-published apps may opt in to auto-pin on the launcher (#1160).
    pub launcher_default: bool,
    /// Provision component this app cannot work without (#2479). `None` means
    /// the app is self-contained.
    pub requires: Option<AppRequirement>,
}

pub const CATEGORIES: &[(&str, &str)] = &[
    ("ai", "AI & Assistants"),
    ("business", "Business"),
    ("office", "Office & Productivity"),
    ("dev", "Development"),
    ("system", "System & Tools"),
];

pub fn category_labels() -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (key, label) in CATEGORIES {
        map.insert((*key).to_string(), serde_json::json!(label));
    }
    serde_json::Value::Object(map)
}
/// Identity and presentation of one catalog entry. Grouped so the `app` and
/// `widget_app` constructors keep short argument lists.
#[derive(Debug, Clone, Copy)]
pub struct AppSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub color: &'static str,
    pub url: &'static str,
    pub description: &'static str,
    pub keywords: &'static str,
    pub icon: &'static str,
}

fn definition(spec: AppSpec, kind: AppKind, widget: Option<WidgetSpec>) -> AppDefinition {
    let AppSpec {
        id,
        title,
        category,
        color,
        url,
        description,
        keywords,
        icon,
    } = spec;
    // #2120 — owner and status come from the matrix projection. A missing row
    // is never silent: the runtime logs it and the guard test fails the build.
    let ownership = ownership_of(id);
    if ownership.is_none() {
        log::error!("app registry: `{id}` has no row in the supported matrix; treated as preview-only (#2120)");
    }
    AppDefinition {
        id: id.to_string(),
        title: title.to_string(),
        category: category.to_string(),
        color: color.to_string(),
        url: url.to_string(),
        description: description.to_string(),
        keywords: keywords.to_string(),
        icon: icon.to_string(),
        kind,
        launcher_visibility: LauncherVisibility::Preview,
        owner: ownership.map(|entry| entry.owner).unwrap_or(UNOWNED),
        status: ownership
            .map(|entry| entry.status)
            .unwrap_or(AppStatus::Preview),
        widget,
        launcher_default: false,
        requires: None,
    }
}

/// A regular application entry.
fn app(spec: AppSpec) -> AppDefinition {
    definition(spec, AppKind::App, None)
}

/// A regular application entry that every launcher always lists (#2097).
fn app_always(spec: AppSpec) -> AppDefinition {
    always_visible(app(spec))
}

/// An internal entry (#3377, #3378): kept in the catalog so authorized deep
/// links and app-to-app opens keep working, never listed by a launcher.
fn app_internal(spec: AppSpec) -> AppDefinition {
    internal(app(spec))
}

/// An operator-only entry (#3436): listed only for an administrator account.
fn app_admin(spec: AppSpec) -> AppDefinition {
    admin_only(app(spec))
}

/// Marks a published app to auto-pin on the launcher when the frontend first
/// sees it (Vibe `publish` with `launcher: true`, #1160).
pub fn with_launcher_default(mut definition: AppDefinition) -> AppDefinition {
    definition.launcher_default = true;
    definition
}

/// Declares the provision component an app needs to load (#2479). Without it a
/// laptop-only image advertises an app whose pane can never fill.
pub fn requiring(mut definition: AppDefinition, requirement: AppRequirement) -> AppDefinition {
    definition.requires = Some(requirement);
    definition
}

/// Marks an entry as always visible in the launchers (#2097). Entries built by
/// [`app`] and [`widget_app`] default to preview-only, so the "always visible"
/// list of the release lives here, next to the entry itself, instead of being
/// repeated in every `.product` file and frontend launcher.
pub fn always_visible(mut definition: AppDefinition) -> AppDefinition {
    definition.launcher_visibility = LauncherVisibility::Always;
    definition
}

/// Marks an entry as deep-link only (#3377, #3378): no launcher advertises it.
pub fn internal(mut definition: AppDefinition) -> AppDefinition {
    definition.launcher_visibility = LauncherVisibility::Internal;
    definition
}

/// Marks an entry as admin-only in the launchers (#3436).
pub fn admin_only(mut definition: AppDefinition) -> AppDefinition {
    definition.launcher_visibility = LauncherVisibility::Admin;
    definition
}

impl AppDefinition {
    /// `true` when launchers must show this app even with Preview mode off.
    pub fn is_always_visible(&self) -> bool {
        self.launcher_visibility == LauncherVisibility::Always
    }

    /// `true` when no launcher, search or pin surface may advertise the app.
    pub fn is_internal(&self) -> bool {
        self.launcher_visibility == LauncherVisibility::Internal
    }

    /// #3555 — one discoverability verdict shared by the launcher, search,
    /// restored sessions, the catalog and the App Store. Internal and
    /// admin-only entries stay reachable by deep link but are not advertised
    /// as applications.
    pub fn is_discoverable(&self) -> bool {
        !self.is_internal() && self.launcher_visibility != LauncherVisibility::Admin
    }
}

/// Launcher split of one registry id (#2097). `None` means the id is not a
/// registry app — core-only surfaces (`auth`, `admin`) and the dynamic
/// `bot-*` / `vibeapp-*` tiles appended by the catalog.
pub fn launcher_visibility_of(id: &str) -> Option<LauncherVisibility> {
    all_apps()
        .into_iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.launcher_visibility)
}

/// `true` when `id` is a registry app the launchers always list.
pub fn is_always_visible(id: &str) -> bool {
    launcher_visibility_of(id) == Some(LauncherVisibility::Always)
}

/// `true` when `id` is a registry app withheld until Preview mode is on.
pub fn is_preview_only(id: &str) -> bool {
    launcher_visibility_of(id) == Some(LauncherVisibility::Preview)
}

pub fn all_apps() -> Vec<AppDefinition> {
    let mut apps = entries::entries();
    apps.extend(entries_extra::entries());
    apps
}

mod entries;
mod entries_extra;
mod launch;
mod ownership;
mod requires;

#[cfg(test)]
mod gblite_profile_tests;
#[cfg(test)]
mod ownership_guard_tests;

#[cfg(test)]
mod launcher_split_tests;
