//! Launchability verdict of one catalog entry (#3541).
//!
//! The App Store previews an app before the user installs anything, so it must
//! answer one question honestly: would opening this app work? `compiled` says
//! whether the running binary ships the surface, `available` says whether the
//! image provisions the components it needs (#2479), and `url` says whether a
//! window has a route to load. The same verdict is published by
//! `GET /api/apps/catalog` so the launcher and the store never disagree.

use serde::Serialize;

/// First reason a catalog app cannot be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenBlocker {
    /// The running binary does not compile this app's routes.
    NotCompiled,
    /// The image does not provision a component the app declares.
    MissingComponent,
    /// The catalog entry has no route a window can load.
    NoRoute,
}

impl OpenBlocker {
    /// Stable wire code used by the catalog and translated by the UI.
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotCompiled => "not_compiled",
            Self::MissingComponent => "missing_component",
            Self::NoRoute => "no_route",
        }
    }
}

/// `true` when `url` is a route a window manager can actually fetch.
///
/// An empty value, a bare `#` and a fragment-only placeholder all render an
/// empty pane, so they are not launch routes. The registry never ships one
/// today; the check keeps a future entry from claiming to be openable.
pub fn has_launch_route(url: &str) -> bool {
    let route = url.trim();
    !route.is_empty() && !route.starts_with('#')
}

/// First reason `id` cannot be opened, or `None` when it can.
///
/// The order is deliberate: a build that lacks the app cannot open it even if
/// the image has every component, and a missing component explains more than a
/// route that may still exist in the client bundle.
pub fn launch_blocker(compiled: bool, available: bool, url: &str) -> Option<OpenBlocker> {
    if !compiled {
        return Some(OpenBlocker::NotCompiled);
    }
    if !available {
        return Some(OpenBlocker::MissingComponent);
    }
    if !has_launch_route(url) {
        return Some(OpenBlocker::NoRoute);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{has_launch_route, launch_blocker, OpenBlocker};

    #[test]
    fn compiled_available_app_with_a_route_opens() {
        assert_eq!(launch_blocker(true, true, "/suite/calendar/calendar.html"), None);
    }

    #[test]
    fn a_build_that_lacks_the_app_is_blocked_first() {
        assert_eq!(
            launch_blocker(false, false, ""),
            Some(OpenBlocker::NotCompiled)
        );
    }

    #[test]
    fn a_missing_component_is_reported_before_the_route() {
        assert_eq!(
            launch_blocker(true, false, "/suite/mail/mail.html"),
            Some(OpenBlocker::MissingComponent)
        );
    }

    #[test]
    fn empty_and_placeholder_urls_are_not_routes() {
        assert_eq!(launch_blocker(true, true, ""), Some(OpenBlocker::NoRoute));
        assert_eq!(launch_blocker(true, true, "   "), Some(OpenBlocker::NoRoute));
        assert_eq!(launch_blocker(true, true, "#"), Some(OpenBlocker::NoRoute));
        assert!(!has_launch_route("#section"));
        assert!(has_launch_route(" /suite/notes/notes.html "));
    }

    #[test]
    fn wire_codes_are_stable_for_the_ui() {
        assert_eq!(OpenBlocker::NotCompiled.code(), "not_compiled");
        assert_eq!(OpenBlocker::MissingComponent.code(), "missing_component");
        assert_eq!(OpenBlocker::NoRoute.code(), "no_route");
    }
}
