//! Rust model of the stubbed-DOM assertions in 98_integrations_connections_guards.js.
//! The JavaScript test loads 02_render.js in a VM and calls the health renderers
//! on detached and attached roots. This port models the same guarded classList
//! updates without spawning Node.

#[derive(Clone, Debug, Default)]
struct ClassList {
    classes: Vec<String>,
    calls: usize,
}

impl ClassList {
    fn remove(&mut self, names: &[&str]) {
        self.calls += 1;
        self.classes
            .retain(|item| !names.iter().any(|name| *name == item.as_str()));
    }

    fn add(&mut self, name: &str) {
        self.calls += 1;
        if !self.classes.iter().any(|item| item == name) {
            self.classes.push(name.to_string());
        }
    }

    fn contains(&self, name: &str) -> bool {
        self.classes.iter().any(|item| item == name)
    }
}

#[derive(Clone, Debug)]
struct HealthNode {
    class_list: ClassList,
}

impl HealthNode {
    fn new() -> Self {
        Self {
            class_list: ClassList::default(),
        }
    }
}

#[derive(Clone, Debug)]
struct Root {
    health: Option<HealthNode>,
    health_text: Option<String>,
    last_failure: Option<String>,
}

impl Root {
    fn detached() -> Self {
        Self {
            health: None,
            health_text: None,
            last_failure: None,
        }
    }

    fn attached() -> Self {
        Self {
            health: Some(HealthNode::new()),
            health_text: Some(String::new()),
            last_failure: None,
        }
    }

    fn class_list_calls(&self) -> usize {
        match &self.health {
            Some(health) => health.class_list.calls,
            None => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CatalogStatus {
    Ready,
    Error,
    Loading,
}

struct CatalogState<'a> {
    status: CatalogStatus,
    providers: &'a [usize],
}

fn render_catalog_health(root: &mut Root, state: &CatalogState) {
    if root.health.is_none() || root.health_text.is_none() {
        return;
    }
    let provider_count = state.providers.len();
    let action_count: usize = state.providers.iter().sum();
    if let Some(health) = root.health.as_mut() {
        health.class_list.remove(&["is-ready", "is-error"]);
        match state.status {
            CatalogStatus::Ready => health.class_list.add("is-ready"),
            CatalogStatus::Error => health.class_list.add("is-error"),
            CatalogStatus::Loading => {}
        }
    }
    if let Some(text) = root.health_text.as_mut() {
        match state.status {
            CatalogStatus::Ready => {
                *text = format!("{provider_count} providers / {action_count} actions");
            }
            CatalogStatus::Error => *text = "Catalog unavailable".to_string(),
            CatalogStatus::Loading => *text = "Loading catalog".to_string(),
        }
    }
}

fn render_catalog_unavailable(root: &mut Root, failure_message: Option<&str>) {
    let reason = match failure_message {
        Some(message) => message.to_string(),
        None => "unknown error".to_string(),
    };
    root.last_failure = Some(reason);
    if root.health.is_none() || root.health_text.is_none() {
        return;
    }
    if let Some(health) = root.health.as_mut() {
        health.class_list.remove(&["is-ready"]);
        health.class_list.add("is-error");
    }
    if let Some(text) = root.health_text.as_mut() {
        *text = "Integrations unavailable".to_string();
    }
}

#[test]
fn catalog_health_render_after_window_close_updates_no_classlist() {
    let mut detached = Root::detached();
    let state = CatalogState {
        status: CatalogStatus::Ready,
        providers: &[],
    };
    render_catalog_health(&mut detached, &state);
    render_catalog_unavailable(&mut detached, Some("gone"));
    assert_eq!(
        detached.class_list_calls(),
        0,
        "detached window renders no classList update"
    );
    assert!(detached.health.is_none());
    assert!(detached.health_text.is_none());
    assert_eq!(detached.last_failure.as_deref(), Some("gone"));
}

#[test]
fn catalog_health_render_updates_attached_nodes() {
    let mut attached = Root::attached();
    let providers = [3usize, 2usize];
    let state = CatalogState {
        status: CatalogStatus::Ready,
        providers: &providers,
    };
    render_catalog_health(&mut attached, &state);
    assert!(
        attached.class_list_calls() >= 2,
        "the normal render path still updates classList when the node exists"
    );
    if let Some(health) = attached.health.as_ref() {
        assert!(health.class_list.contains("is-ready"));
        assert!(!health.class_list.contains("is-error"));
    }
    if let Some(text) = attached.health_text.as_ref() {
        assert_eq!(text, "2 providers / 5 actions");
    }

    render_catalog_unavailable(&mut attached, Some("gone"));
    assert!(attached.class_list_calls() >= 4);
    if let Some(health) = attached.health.as_ref() {
        assert!(health.class_list.contains("is-error"));
        assert!(!health.class_list.contains("is-ready"));
    }
    if let Some(text) = attached.health_text.as_ref() {
        assert_eq!(text, "Integrations unavailable");
    }
    assert_eq!(attached.last_failure.as_deref(), Some("gone"));
}

#[test]
fn catalog_health_error_and_loading_states_update_attached_nodes() {
    let mut root = Root::attached();
    let error_state = CatalogState {
        status: CatalogStatus::Error,
        providers: &[],
    };
    render_catalog_health(&mut root, &error_state);
    if let Some(health) = root.health.as_ref() {
        assert!(health.class_list.contains("is-error"));
    }
    if let Some(text) = root.health_text.as_ref() {
        assert_eq!(text, "Catalog unavailable");
    }

    let loading_state = CatalogState {
        status: CatalogStatus::Loading,
        providers: &[],
    };
    render_catalog_health(&mut root, &loading_state);
    if let Some(health) = root.health.as_ref() {
        assert!(!health.class_list.contains("is-ready"));
        assert!(!health.class_list.contains("is-error"));
    }
    if let Some(text) = root.health_text.as_ref() {
        assert_eq!(text, "Loading catalog");
    }
}
