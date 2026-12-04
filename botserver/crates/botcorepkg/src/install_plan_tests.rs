use super::*;
use crate::installer::PackageManager;

/// Position of `name` in the plan, or `usize::MAX` when it is absent (which is
/// a failure for the caller, never a silent pass).
fn position(plan: &[&'static str], name: &str) -> usize {
    plan.iter()
        .position(|entry| *entry == name)
        .unwrap_or(usize::MAX)
}

fn registered() -> HashMap<String, ComponentConfig> {
    PackageManager::all_components()
}

#[test]
fn a_fresh_server_installs_proxy_dns_email_and_meet() {
    let plan = plan(&registered(), false);
    for required in ["proxy", "dns", "email", "meet"] {
        assert!(
            plan.contains(&required),
            "the default server install set must include '{required}' (#3113): {plan:?}"
        );
    }
}

#[test]
fn every_default_component_is_registered() {
    let components = registered();
    for name in SERVER_COMPONENTS {
        assert!(
            components.contains_key(*name),
            "'{name}' is in the default install set but has no registration"
        );
    }
}

#[test]
fn vault_is_installed_first() {
    let plan = plan(&registered(), false);
    assert_eq!(
        plan.first().copied(),
        Some("vault"),
        "the secrets engine and the internal CA must exist before anything they sign"
    );
}

#[test]
fn dns_is_installed_before_the_proxy() {
    let plan = plan(&registered(), false);
    assert!(
        position(&plan, "dns") < position(&plan, "proxy"),
        "the proxy's host names come from DNS: {plan:?}"
    );
}

#[test]
fn tables_is_installed_before_the_services_that_open_a_database_connection() {
    let plan = plan(&registered(), false);
    for dependent in ["directory", "alm"] {
        assert!(
            position(&plan, "tables") < position(&plan, dependent),
            "'{dependent}' starts with a PostgreSQL connection: {plan:?}"
        );
    }
}

#[test]
fn every_declared_dependency_inside_the_plan_comes_first() {
    let components = registered();
    let plan = plan(&components, false);
    for (index, name) in plan.iter().enumerate() {
        let Some(component) = components.get(*name) else {
            continue;
        };
        for dependency in &component.dependencies {
            let dependency_index = position(&plan, dependency);
            assert!(
                dependency_index == usize::MAX || dependency_index < index,
                "'{name}' needs '{dependency}' installed before it: {plan:?}"
            );
        }
    }
}

#[test]
fn installing_again_keeps_the_same_plan() {
    // The plan is a pure function of the registry: two calls cannot differ, so
    // a second install walks the same components and `is_installed` skips the
    // ones already on disk.
    let components = registered();
    assert_eq!(plan(&components, false), plan(&components, false));
}

#[test]
fn a_late_dependency_is_moved_ahead_of_its_dependent() {
    let mut components = registered();
    let base = components.get("cache").cloned();
    assert!(base.is_some(), "the cache component is registered");
    let Some(base) = base else { return };
    let mut dependent = base.clone();
    dependent.name = "zz-dependent".to_string();
    dependent.dependencies = vec!["aa-dependency".to_string()];
    let mut dependency = base;
    dependency.name = "aa-dependency".to_string();
    dependency.dependencies = Vec::new();
    components.insert(dependent.name.clone(), dependent);
    components.insert(dependency.name.clone(), dependency);

    let ordered = dependency_order(&["zz-dependent", "aa-dependency"], &components);
    assert_eq!(ordered, vec!["aa-dependency", "zz-dependent"]);
}

#[test]
fn declared_order_is_kept_without_dependencies() {
    let ordered = dependency_order(&["cache", "drive", "tables"], &registered());
    assert_eq!(ordered, vec!["cache", "drive", "tables"]);
}

#[test]
fn a_cycle_does_not_drop_a_component() {
    let mut components = registered();
    let base = components.get("cache").cloned();
    assert!(base.is_some(), "the cache component is registered");
    let Some(base) = base else { return };
    let mut first = base.clone();
    first.name = "first".to_string();
    first.dependencies = vec!["second".to_string()];
    let mut second = base;
    second.name = "second".to_string();
    second.dependencies = vec!["first".to_string()];
    components.insert(first.name.clone(), first);
    components.insert(second.name.clone(), second);

    let ordered = dependency_order(&["first", "second"], &components);
    assert_eq!(ordered, vec!["first", "second"]);
}

#[test]
fn the_desktop_edition_does_not_install_server_infrastructure() {
    let plan = plan(&registered(), true);
    assert_eq!(plan, DESKTOP_COMPONENTS.to_vec());
    for absent in ["proxy", "dns", "email", "meet"] {
        assert!(
            !plan.contains(&absent),
            "the desktop edition has no '{absent}'"
        );
    }
}
