//! The default install set of a fresh server and the order it is installed in
//! (epic #3114, issue #3113).
//!
//! Before #3113 the install plan was a hardcoded list of data services
//! (`tables`, `cache`, `drive`, `directory`, `llm`, `vector_db`, `alm`,
//! `alm-ci`) with `vault` special-cased in front. `proxy`, `dns`, `email` and
//! `meet` were registered components — with renderers that write their
//! configuration — that no install ever installed, so a new server came up
//! without the services that make it a server.
//!
//! The list below is the **membership** of the plan; the **order** is derived
//! from the `dependencies` each registration declares
//! (`installer_regs/`), so a component that needs another one is never
//! installed before it even when the list is edited. A dependency outside the
//! list is installed by `PackageManager::install` itself, which already pulls
//! missing dependencies before a component.
//!
//! The desktop editions keep a reduced plan: no reverse proxy, DNS, mail or
//! media server on a single-user machine.

use crate::component::ComponentConfig;
use std::collections::HashMap;

/// Components a fresh server installs, in the order they are installed.
///
/// Every name is a key of `installer_regs`; the tests fail when one is not
/// registered, so a typo cannot silently drop a service from a new server.
pub const SERVER_COMPONENTS: &[&'static str] = &[
    // Secrets and the internal CA first: the certificates every other
    // generated configuration references are created by this step.
    "vault",
    // Data services. `tables` (PostgreSQL) must be up before `directory` and
    // `alm` open their database connection at boot.
    "tables",
    "cache",
    "vector_db",
    "drive",
    // Identity and the local model stack.
    "directory",
    "llm",
    // Tenant infrastructure: the proxy's host names and its upstream
    // resolution come from DNS, so DNS installs first; mail and media present
    // certificates from the CA created with `vault`.
    "dns",
    "email",
    "proxy",
    "meet",
    // Source control and its CI runner (the runner needs the forge).
    "alm",
    "alm-ci",
    // Metrics pipeline: the aggregator reads the time-series database.
    "timeseries_db",
    "observability",
];

/// Components the desktop editions install. The desktop has no tenant domain,
/// so it needs no proxy, DNS, mail or media server.
pub const DESKTOP_COMPONENTS: &[&'static str] =
    &["tables", "cache", "drive", "directory", "llm", "vector_db"];

/// The installed set for an edition, before dependencies are ordered.
pub fn default_components(desktop: bool) -> &'static [&'static str] {
    if desktop {
        DESKTOP_COMPONENTS
    } else {
        SERVER_COMPONENTS
    }
}

/// The install plan: [`default_components`] in dependency order, as declared by
/// the registrations in `components`.
pub fn plan(components: &HashMap<String, ComponentConfig>, desktop: bool) -> Vec<&'static str> {
    dependency_order(default_components(desktop), components)
}

/// Orders `names` so a declared dependency that is also in `names` comes
/// first. The declared order is kept otherwise; a name whose dependencies are
/// not in the list is ready immediately, because installing it pulls them.
///
/// A cycle (which the registry does not have) is not fatal: the remaining names
/// keep their declared order instead of looping.
pub fn dependency_order(
    names: &[&'static str],
    components: &HashMap<String, ComponentConfig>,
) -> Vec<&'static str> {
    let dependencies_of = |name: &str| {
        components
            .get(name)
            .map(|component| component.dependencies.as_slice())
            .unwrap_or(&[])
    };

    let mut ordered: Vec<&'static str> = Vec::with_capacity(names.len());
    let mut pending: Vec<&'static str> = names.to_vec();
    while !pending.is_empty() {
        let ready = pending.iter().position(|name| {
            dependencies_of(name)
                .iter()
                .all(|dependency| !pending.iter().any(|other| *other == dependency.as_str()))
        });
        match ready {
            Some(index) => ordered.push(pending.remove(index)),
            None => {
                ordered.append(&mut pending);
            }
        }
    }
    ordered
}

#[cfg(test)]
#[path = "install_plan_tests.rs"]
mod tests;
