//! Platform-depth routes: sandbox backends and the translation workspace.
//!
//! Both families were mounted by the router and absent from the default-deny
//! catalogue, so every role — admin included — received 403 "No matching route
//! permission found" before the handler ran. Proven live on #3100: the sandbox
//! selector card rendered empty and `POST /api/translation/jobs` could not
//! create a draft. The handlers keep their own ownership and role checks; this
//! table only lets an authenticated caller reach them.

use super::super::RoutePermission;

pub(super) fn routes() -> Vec<RoutePermission> {
    vec![
        // #3100 — the suite Settings sandbox selector reads the backend list and
        // the conversation's current choice, and writes the choice back.
        RoutePermission::new("/api/sandbox/backends", "GET", ""),
        RoutePermission::new("/api/sandbox/selection", "GET", ""),
        RoutePermission::new("/api/sandbox/session", "PUT", ""),
        // #3100/#3096 — the translation workspace: detect, glossaries, drafts,
        // per-segment saves, translate stream, approve and restore a version.
        // A caller only ever reaches its own jobs; the handlers enforce that.
        RoutePermission::new("/api/translation/**", "GET", ""),
        RoutePermission::new("/api/translation/**", "POST", ""),
        RoutePermission::new("/api/translation/**", "PUT", ""),
        RoutePermission::new("/api/translation/**", "PATCH", ""),
        RoutePermission::new("/api/translation/**", "DELETE", ""),
    ]
}
