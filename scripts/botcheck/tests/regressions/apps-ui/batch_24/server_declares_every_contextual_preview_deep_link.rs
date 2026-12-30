use super::common::{compile_regex, find_root, must_all, read_repo, read_suite};
use std::collections::BTreeMap;

#[derive(Default, Clone)]
struct DeepLinkSim {
    active_window: Option<String>,
    open_windows: Vec<(String, Option<String>)>,
    opened: Vec<(String, Option<String>)>,
    confirmations: usize,
    app_params: BTreeMap<String, String>,
    fetches: Vec<String>,
    deep_link_events: Vec<(String, BTreeMap<String, String>)>,
    preview_mode_on: bool,
}

impl DeepLinkSim {
    fn is_preview_id(&self, app_id: &str) -> bool {
        // Preview is an internal app and internal apps are never Preview-mode
        // discoveries (isInternalAppId("preview") == true).
        app_id != "preview"
    }

    fn normalize(&self, app_id: &str, params: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut next = params.clone();
        if app_id == "preview" {
            if !next.contains_key("path") {
                if let Some(file) = next.get("file").cloned() {
                    next.insert("path".into(), file);
                }
            }
            if !next.contains_key("conversation") {
                if let Some(conv) = next.get("conversation_id").cloned() {
                    next.insert("conversation".into(), conv);
                }
            }
        }
        next
    }

    fn open_deep_link(
        &mut self,
        app_id: &str,
        params: &BTreeMap<String, String>,
        owner_id: Option<String>,
    ) {
        let params = self.normalize(app_id, params);
        let mut owner = owner_id;
        if app_id == "preview" && (owner.is_none() || owner.as_deref() == Some(app_id)) {
            if let Some(caller) = self.active_window.clone() {
                if caller != app_id {
                    owner = Some(caller);
                }
            }
        }
        if !self.preview_mode_on && self.is_preview_id(app_id) {
            self.offer_preview_app(app_id, params, owner);
            return;
        }
        self.opened.push((app_id.to_string(), owner));
        self.active_window = Some(app_id.to_string());
        self.app_params = params.clone();
        let mut query = String::new();
        for (key, value) in &params {
            if !query.is_empty() {
                query.push('&');
            }
            let encoded = value.replace('/', "%2F");
            query.push_str(&format!("{key}={encoded}"));
        }
        let url = if app_id == "preview" {
            format!("/suite/partials/preview.html?{query}")
        } else {
            format!("/suite/partials/{app_id}.html?{query}")
        };
        self.fetches.push(url);
        self.deep_link_events
            .push((app_id.to_string(), params));
    }

    fn offer_preview_app(
        &mut self,
        app_id: &str,
        params: BTreeMap<String, String>,
        owner_id: Option<String>,
    ) {
        if app_id == "preview" {
            self.open_deep_link(app_id, &params, owner_id);
            return;
        }
        self.confirmations += 1;
        self.open_deep_link(app_id, &params, owner_id);
    }

    fn has_window(&self, id: &str) -> bool {
        self.open_windows.iter().any(|(wid, _)| wid == id)
    }

    fn focus(&mut self, id: &str) {
        self.active_window = Some(id.to_string());
    }

    fn close_now(&mut self, id: &str, force: bool) {
        let owner = self
            .open_windows
            .iter()
            .find(|(wid, _)| wid == id)
            .and_then(|(_, owner)| owner.clone());
        self.open_windows.retain(|(wid, _)| wid != id);
        let children = self
            .open_windows
            .iter()
            .filter(|(_, child_owner)| child_owner.as_deref() == Some(id))
            .map(|(wid, _)| wid.clone())
            .collect::<Vec<_>>();
        for child in children {
            self.close_now(&child, true);
        }
        if !force {
            if let Some(owner) = owner {
                if owner != id && self.has_window(&owner) {
                    self.focus(&owner);
                }
            }
        }
    }
}

fn declared_preview_keys(root: &std::path::Path) -> Vec<String> {
    let source = read_repo(root, "botserver/src/apps/commands/app_deep_links_extra.rs");
    let start = match source.find("\"preview\",") {
        Some(start) => start,
        None => {
            assert!(false, "preview declared");
            return Vec::new();
        }
    };
    let tail = &source[start..];
    let end = match tail.find("];") {
        Some(end) => end,
        None => {
            assert!(false, "preview table closed");
            return Vec::new();
        }
    };
    let block = &tail[..end];
    let re = compile_regex(r#"key:\s*"([a-z_]+)""#);
    re.captures_iter(block)
        .map(|caps| caps[1].to_string())
        .collect()
}

#[test]
fn server_declares_every_contextual_preview_deep_link_key() {
    let root = find_root();
    let keys = declared_preview_keys(&root);
    for key in ["path", "file", "conversation", "conversation_id"] {
        assert!(
            keys.iter().any(|entry| entry == key),
            "app_deep_links_extra.rs must declare {key}: {keys:?}"
        );
    }
}

#[test]
fn internal_preview_deep_link_opens_directly_with_context() {
    let root = find_root();
    let registry = read_suite(&root, "js/window-manager/01_registry.js");
    let line_re = compile_regex(r#"(?m)^\s*\{ id: "preview".*$"#);
    let preview_line = match line_re.find(&registry).map(|m| m.as_str()) {
        Some(line) => line,
        None => {
            assert!(false, "preview registry entry");
            return;
        }
    };
    assert!(preview_line.contains("internal: true"));
    assert!(registry.contains("hxGet: \"/suite/partials/preview.html\""));
    let deeplinks = read_suite(&root, "js/window-manager/06_deeplinks.js");
    must_all(
        &deeplinks,
        &[
            "function normalizeContextParams(appId, params)",
            "if (!next.path && next.file) next.path = next.file;",
            "next.conversation = next.conversation_id;",
            "function isInternalSurface(appId)",
            "if (isInternalSurface(appId))",
            "window.__gbAppParams__",
            "\"gb:deep-link\"",
        ],
        "preview deep-link module",
    );

    let mut sim = DeepLinkSim::default();
    let mut params = BTreeMap::new();
    params.insert("file".into(), "output/report.pdf".into());
    params.insert("conversation_id".into(), "conv-1".into());
    sim.open_deep_link("preview", &params, Some("chat".into()));
    assert_eq!(sim.confirmations, 0);
    assert_eq!(sim.opened.len(), 1);
    assert_eq!(sim.opened[0].0, "preview");
    assert_eq!(sim.opened[0].1.as_deref(), Some("chat"));
    assert_eq!(
        sim.app_params.get("path").map(String::as_str),
        Some("output/report.pdf")
    );
    assert_eq!(
        sim.app_params.get("conversation").map(String::as_str),
        Some("conv-1")
    );
    assert_eq!(
        sim.app_params.get("file").map(String::as_str),
        Some("output/report.pdf")
    );
    assert_eq!(
        sim.app_params.get("conversation_id").map(String::as_str),
        Some("conv-1")
    );
    let fetch = match sim
        .fetches
        .iter()
        .find(|url| url.starts_with("/suite/partials/preview.html"))
    {
        Some(fetch) => fetch,
        None => {
            assert!(false, "preview partial fetched");
            return;
        }
    };
    assert!(fetch.starts_with("/suite/partials/preview.html?"));
    assert!(fetch.contains("path=output%2Freport.pdf"));
    assert!(fetch.contains("conversation=conv-1"));
    let event = match sim.deep_link_events.first() {
        Some(event) => event,
        None => {
            assert!(false, "gb:deep-link dispatched");
            return;
        }
    };
    assert_eq!(event.0, "preview");
    assert_eq!(
        event.1.get("path").map(String::as_str),
        Some("output/report.pdf")
    );
    assert_eq!(
        event.1.get("conversation").map(String::as_str),
        Some("conv-1")
    );
}

#[test]
fn ownerless_preview_deep_link_inherits_active_caller() {
    let mut sim = DeepLinkSim {
        active_window: Some("drive".into()),
        ..DeepLinkSim::default()
    };
    let mut params = BTreeMap::new();
    params.insert("path".into(), "output/saved.pdf".into());
    params.insert("conversation".into(), "conv-3".into());
    sim.open_deep_link("preview", &params, None);
    assert_eq!(sim.opened.len(), 1);
    assert_eq!(sim.opened[0].1.as_deref(), Some("drive"));
}

#[test]
fn stale_preview_arg_cannot_force_preview_mode_offer() {
    let mut sim = DeepLinkSim::default();
    let mut params = BTreeMap::new();
    params.insert("path".into(), "output/notes.md".into());
    params.insert("conversation".into(), "conv-2".into());
    sim.offer_preview_app("preview", params, None);
    assert_eq!(sim.confirmations, 0);
    assert_eq!(sim.opened.len(), 1);
    assert_eq!(sim.opened[0].1, None);
}

#[test]
fn closing_owned_preview_returns_focus_to_caller() {
    let root = find_root();
    let state_js = read_suite(&root, "js/window-manager/04_window_state.js");
    must_all(
        &state_js,
        &[
            "const ownerId = closing && closing.ownerId;",
            "if (!opts.force && ownerId && ownerId !== id && this.getWindow(ownerId))",
            "this.focus(ownerId);",
            "_closeNow(childId, { force: true })",
        ],
        "window close focus",
    );

    let mut sim = DeepLinkSim {
        open_windows: vec![
            ("chat".into(), None),
            ("preview".into(), Some("chat".into())),
        ],
        active_window: Some("preview".into()),
        ..DeepLinkSim::default()
    };
    sim.close_now("preview", false);
    assert_eq!(sim.active_window.as_deref(), Some("chat"));
    assert!(!sim.has_window("preview"));
    assert!(sim.has_window("chat"));

    let mut forced = DeepLinkSim {
        open_windows: vec![
            ("chat".into(), None),
            ("preview".into(), Some("chat".into())),
        ],
        active_window: Some("preview".into()),
        ..DeepLinkSim::default()
    };
    forced.close_now("preview", true);
    assert_eq!(forced.active_window.as_deref(), Some("preview"));

    let mut unowned = DeepLinkSim {
        open_windows: vec![("preview".into(), None)],
        active_window: Some("preview".into()),
        ..DeepLinkSim::default()
    };
    unowned.close_now("preview", false);
    assert_eq!(unowned.active_window.as_deref(), Some("preview"));
}
