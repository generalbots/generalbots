//! #3113 — the set `install_all` installs on a fresh server.
//!
//! `install_all` installs the plan produced by
//! `botcorepkg::install_plan::plan` over the live component registry; these
//! tests hold that plan to the promise the issue makes: the infrastructure
//! defaults (proxy, DNS, mail, media) are part of a fresh install and are
//! installed after what they depend on.

use super::*;
use crate::package_manager::component::ComponentConfig;
use std::collections::HashMap;

fn registry() -> HashMap<String, ComponentConfig> {
    botcorepkg::installer::PackageManager::all_components()
}

fn server_plan() -> Vec<&'static str> {
    botcorepkg::install_plan::plan(&registry(), false)
}

fn position(plan: &[&'static str], name: &str) -> usize {
    plan.iter()
        .position(|entry| *entry == name)
        .unwrap_or(usize::MAX)
}

#[test]
fn a_fresh_server_installs_the_infrastructure_defaults() {
    let plan = server_plan();
    for required in ["proxy", "dns", "email", "meet"] {
        assert!(
            plan.contains(&required),
            "install_all must install '{required}' on a fresh server: {plan:?}"
        );
    }
}

#[test]
fn the_install_order_respects_the_declared_dependencies() {
    let plan = server_plan();
    assert_eq!(plan.first().copied(), Some("vault"), "{plan:?}");
    assert!(position(&plan, "dns") < position(&plan, "proxy"), "{plan:?}");
    assert!(
        position(&plan, "tables") < position(&plan, "directory"),
        "{plan:?}"
    );
    assert!(position(&plan, "tables") < position(&plan, "alm"), "{plan:?}");
    assert!(position(&plan, "alm") < position(&plan, "alm-ci"), "{plan:?}");
    assert!(
        position(&plan, "timeseries_db") < position(&plan, "observability"),
        "{plan:?}"
    );
}

#[test]
fn the_desktop_edition_keeps_its_reduced_plan() {
    let plan = botcorepkg::install_plan::plan(&registry(), true);
    assert_eq!(
        plan,
        botcorepkg::install_plan::DESKTOP_COMPONENTS.to_vec(),
        "the desktop edition installs no server infrastructure"
    );
}
