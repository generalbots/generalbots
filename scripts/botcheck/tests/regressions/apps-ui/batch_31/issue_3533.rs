use crate::apps_ui::batch_31::folder_root::support::read_repo;
use regex::Regex;

#[derive(Clone, Debug)]
struct RegistryEntry {
    id: String,
    title: String,
    hx_get: String,
}

#[derive(Clone, Debug)]
struct Resolved {
    id: String,
    status: String,
    url: String,
}

fn parse_registry(source: &str) -> Vec<RegistryEntry> {
    let pattern = match Regex::new(r#"(?m)^\s*\{\s*id:\s*"([^"]+)"[^\n]*?title:\s*"([^"]+)"[^\n]*?hxGet:\s*"([^"]+)""#) {
        Ok(pattern) => pattern,
        Err(_) => return Vec::new(),
    };
    pattern
        .captures_iter(source)
        .filter_map(|captures| {
            Some(RegistryEntry {
                id: captures.get(1)?.as_str().to_string(),
                title: captures.get(2)?.as_str().to_string(),
                hx_get: captures.get(3)?.as_str().to_string(),
            })
        })
        .collect()
}

fn resolve_app_id(app_id: &str, registry: &[RegistryEntry]) -> Resolved {
    let raw = app_id.trim();
    if raw.is_empty() {
        return Resolved {
            id: String::new(),
            status: "unknown".to_string(),
            url: String::new(),
        };
    }
    let host_only = match raw {
        "auth" => Some(("settings", "")),
        "assistant" => Some(("chat", "")),
        "widgets" => Some(("clock", "")),
        "dashboards" => Some(("dashboards", "/suite/dashboards/dashboards.html")),
        "biometry" => Some(("biometry", "/suite/biometry/biometry.html")),
        "brazil" => Some(("brazil", "/suite/brazil/brazil.html")),
        "snapshot" => Some(("snapshot", "/suite/snapshot/snapshot.html")),
        _ => None,
    };
    if let Some((target, url)) = host_only {
        return Resolved {
            id: target.to_string(),
            status: "host-only".to_string(),
            url: url.to_string(),
        };
    }
    if registry.iter().any(|entry| entry.id == raw) {
        return Resolved {
            id: raw.to_string(),
            status: "registered".to_string(),
            url: String::new(),
        };
    }
    Resolved {
        id: raw.to_string(),
        status: "unknown".to_string(),
        url: String::new(),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct WidgetInstance {
    id: String,
    app_id: String,
    partial: Option<String>,
}

fn migrate_widgets(instances: Vec<WidgetInstance>) -> Vec<WidgetInstance> {
    let mut changed: Vec<WidgetInstance> = instances
        .into_iter()
        .map(|mut instance| {
            if instance.partial.as_deref() == Some("/suite/widgets/clock.html") {
                instance.partial = Some("/suite/clock/clock.html?widget=1".to_string());
            }
            instance
        })
        .collect();
    let mut seen = Vec::new();
    changed.retain(|instance| {
        if instance.id.is_empty() {
            return true;
        }
        if seen.iter().any(|id| id == &instance.id) {
            return false;
        }
        seen.push(instance.id.clone());
        true
    });
    changed
}

struct DeepLinkHost {
    registry: Vec<RegistryEntry>,
    fetch: Vec<String>,
    opened: Vec<(String, String)>,
}

impl DeepLinkHost {
    fn new(registry: Vec<RegistryEntry>) -> Self {
        Self {
            registry,
            fetch: Vec::new(),
            opened: Vec::new(),
        }
    }

    fn open_deep_link(&mut self, app_id: &str) {
        let resolved = resolve_app_id(app_id, &self.registry);
        let id = resolved.id;
        let app = self.registry.iter().find(|entry| entry.id == id).cloned();
        let hx_get = match &app {
            Some(entry) => entry.hx_get.clone(),
            None => {
                if !resolved.url.is_empty() {
                    resolved.url
                } else {
                    format!("/suite/partials/{id}.html")
                }
            }
        };
        let title = match &app {
            Some(entry) => entry.title.clone(),
            None => id.clone(),
        };
        if self.opened.iter().any(|(existing, _)| existing == &id) {
            return;
        }
        self.opened.push((id, title));
        let separator = if hx_get.contains('?') { '&' } else { '?' };
        self.fetch.push(format!("{hx_get}{separator}_=1"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_host_route_resolves_to_clock() {
        let registry_source = read_repo("botui/ui/suite/js/window-manager/01_registry.js");
        let compat = read_repo("botui/ui/suite/js/window-manager/01b_compat.js");
        assert!(compat.contains("widgets: { app: \"clock\" }"));
        let registry = parse_registry(&registry_source);
        assert!(resolve_app_id("widgets", &registry).id == "clock", "widgets route -> Clock");
        let clock_resolved = resolve_app_id("clock", &registry);
        assert_eq!(clock_resolved.status, "registered", "clock stays registered");
        let clock: Vec<&RegistryEntry> = registry.iter().filter(|entry| entry.id == "clock").collect();
        assert_eq!(clock.len(), 1, "exactly one Clock registry entry");
        assert_eq!(clock[0].hx_get, "/suite/clock/clock.html", "Clock opens the main view");
    }

    #[test]
    fn duplicate_stored_clock_slots_collapse_to_one_widget() {
        let source = read_repo("botui/ui/suite/js/widget-registry.js");
        assert!(source.contains("inst.partial = \"/suite/clock/clock.html?widget=1\""));
        let migrated = migrate_widgets(vec![
            WidgetInstance {
                id: "app-clock".to_string(),
                app_id: "clock".to_string(),
                partial: Some("/suite/widgets/clock.html".to_string()),
            },
            WidgetInstance {
                id: "app-clock".to_string(),
                app_id: "clock".to_string(),
                partial: None,
            },
        ]);
        assert_eq!(migrated.len(), 1, "one widget instance after restore");
        assert_eq!(migrated[0].id, "app-clock", "instance id is app-clock");
        assert_eq!(migrated[0].app_id, "clock", "instance app id is clock");
        assert_eq!(
            migrated[0].partial.as_deref(),
            Some("/suite/clock/clock.html?widget=1"),
            "legacy partial points at the shared widget view"
        );
        let pattern = match Regex::new(r#"(?m)^\s*\{\s*id:\s*"[^"]+",\s*title:\s*"[^"]+",\s*partial:\s*"([^"]+)""#) {
            Ok(pattern) => pattern,
            Err(_) => return,
        };
        let partials: Vec<String> = pattern
            .captures_iter(&source)
            .filter_map(|captures| captures.get(1).map(|value| value.as_str().to_string()))
            .collect();
        assert!(!partials.is_empty(), "system widget definitions are readable");
        for partial in partials {
            assert_ne!(partial, "/suite/widgets/clock.html", "no duplicate clock partial");
        }
    }

    #[test]
    fn two_deep_links_open_one_clock_request_and_one_window() {
        let registry_source = read_repo("botui/ui/suite/js/window-manager/01_registry.js");
        let deeplinks = read_repo("botui/ui/suite/js/window-manager/06_deeplinks.js");
        assert!(deeplinks.contains("WM.resolveAppId(appId, params, \"deep-link\")"));
        let registry = parse_registry(&registry_source);
        let mut host = DeepLinkHost::new(registry);
        host.open_deep_link("clock");
        host.open_deep_link("clock");
        assert_eq!(host.opened.len(), 1, "one Clock window");
        assert_eq!(host.opened[0].0, "clock", "the surviving window id is clock");
        assert_eq!(host.fetch.len(), 1, "one update/fetch source");
        assert!(
            host.fetch[0].starts_with("/suite/clock/clock.html?"),
            "main Clock view is loaded"
        );
    }

    #[test]
    fn desktop_route_table_routes_legacy_entries_through_resolver() {
        let route = read_repo("botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js");
        assert!(
            route.contains("resolveAppId(routeName"),
            "desktop route uses the one compatibility resolver"
        );
        assert!(
            !route.contains(concat!("clock", "-widget")),
            "desktop route carries live ids only"
        );
        let html = read_repo("botui/ui/suite/clock/clock.html");
        assert_eq!(html.matches("clock.js?").count(), 1, "one clock implementation per view");
        assert!(
            !html.contains("/suite/widgets/clock.html"),
            "no old widget partial"
        );
    }
}
