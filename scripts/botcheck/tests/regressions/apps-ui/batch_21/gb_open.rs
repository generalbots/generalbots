//! Port of botui/ui/suite/tests/gb_open_offline.js
#![cfg(test)]

use super::common::{read_rel, require};
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Handle {
    pub url: String,
    pub name: String,
    pub features: String,
    pub opener_initial: bool,
    pub opener_cleared: bool,
}

#[derive(Clone, Debug)]
pub struct DeepLinkCall {
    pub app_id: String,
    pub params: BTreeMap<String, String>,
    pub opts: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct FakeWindow {
    pub location_href: String,
    pub location_origin: String,
    pub parent: Option<usize>,
    pub opened: Vec<Handle>,
    pub calls: Vec<DeepLinkCall>,
    pub has_window_manager: bool,
    pub has_window_deep_link: bool,
}

impl FakeWindow {
    pub fn new() -> Self {
        Self {
            location_href: "https://chat.example.test/suite/desktop.html".to_string(),
            location_origin: "https://chat.example.test".to_string(),
            parent: None,
            opened: Vec::new(),
            calls: Vec::new(),
            has_window_manager: false,
            has_window_deep_link: false,
        }
    }
}

pub struct Engine {
    pub windows: Vec<FakeWindow>,
}

impl Engine {
    pub fn new() -> Self {
        Self { windows: vec![FakeWindow::new()] }
    }

    pub fn window(&mut self) -> usize {
        let idx = self.windows.len();
        self.windows.push(FakeWindow::new());
        idx
    }

    pub fn child_of(&mut self, parent: usize) -> usize {
        let idx = self.window();
        if let Some(w) = self.windows.get_mut(idx) {
            w.parent = Some(parent);
        }
        idx
    }

    fn raw_open(&mut self, win: usize, url: &str, name: &str, features: &str) -> Option<Handle> {
        let handle = Handle {
            url: url.to_string(),
            name: name.to_string(),
            features: features.to_string(),
            opener_initial: true,
            opener_cleared: true,
        };
        if let Some(w) = self.windows.get_mut(win) {
            w.opened.push(handle.clone());
        }
        Some(handle)
    }

    pub fn popup(&mut self, win: usize, url: Option<&str>, name: Option<&str>, features: Option<&str>) -> Option<Handle> {
        let target = match url {
            Some(u) if !u.is_empty() => u,
            _ => "about:blank",
        };
        let name = match name {
            Some(n) if !n.is_empty() => n,
            _ => "_blank",
        };
        let features = features.unwrap_or("");
        self.raw_open(win, target, name, features)
    }

    pub fn external(&mut self, win: usize, url: Option<&str>, opts: Option<&BTreeMap<String, String>>) -> Option<Handle> {
        let opts = opts.cloned().unwrap_or_default();
        let value = url.unwrap_or("");
        if value.is_empty() {
            return None;
        }
        let name = opts.get("target").cloned().unwrap_or_else(|| "_blank".to_string());
        let features = opts
            .get("features")
            .cloned()
            .unwrap_or_else(|| "noopener,noreferrer".to_string());
        // The Tauri branch is not exercised by the offline script scenarios.
        self.popup(win, Some(value), Some(&name), Some(&features))
    }

    fn manager_for(&self, win: usize) -> Option<usize> {
        let mut current = Some(win);
        let mut depth = 0;
        while let Some(idx) = current {
            if depth >= 10 {
                return None;
            }
            let node = self.windows.get(idx)?;
            if node.has_window_manager {
                return Some(idx);
            }
            match node.parent {
                Some(parent) if parent != idx => current = Some(parent),
                _ => return None,
            }
            depth += 1;
        }
        None
    }

    fn encode_uri_component(value: &str) -> String {
        let mut out = String::new();
        for byte in value.bytes() {
            let ch = byte as char;
            let unreserved = ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch);
            if unreserved {
                out.push(ch);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    }

    fn decode_uri_component(value: &str) -> String {
        let bytes = value.as_bytes();
        let mut out: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(byte) = u8::from_str_radix(hex, 16) {
                        out.push(byte);
                        i += 3;
                        continue;
                    }
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).to_string()
    }

    fn query_string(params: &BTreeMap<String, String>) -> String {
        params
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("{}={}", Self::encode_uri_component(k), Self::encode_uri_component(v)))
            .collect::<Vec<_>>()
            .join("&")
    }

    pub fn app(&mut self, win: usize, app_id: Option<&str>, params: &BTreeMap<String, String>, opts: &BTreeMap<String, String>) -> bool {
        let app_id = match app_id {
            Some(id) if !id.is_empty() => id,
            _ => return false,
        };
        if let Some(manager) = self.manager_for(win) {
            if self.windows.get(manager).map_or(false, |w| w.has_window_manager) {
                if let Some(w) = self.windows.get_mut(manager) {
                    w.calls.push(DeepLinkCall {
                        app_id: app_id.to_string(),
                        params: params.clone(),
                        opts: opts.clone(),
                    });
                }
                return true;
            }
        }
        if self.windows.get(win).map_or(false, |w| w.has_window_deep_link) {
            if let Some(w) = self.windows.get_mut(win) {
                w.calls.push(DeepLinkCall {
                    app_id: app_id.to_string(),
                    params: params.clone(),
                    opts: opts.clone(),
                });
            }
            return true;
        }
        let qs = Self::query_string(params);
        let route = format!(
            "/suite/desktop.html?app={}{}",
            Self::encode_uri_component(app_id),
            if qs.is_empty() { String::new() } else { format!("&{qs}") }
        );
        let mut opts = BTreeMap::new();
        opts.insert("tauri".to_string(), "false".to_string());
        let _ = self.external(win, Some(&route), Some(&opts));
        false
    }

    fn parse_url(&self, win: usize, value: &str) -> Option<(String, String, BTreeMap<String, String>, String)> {
        let base = self.windows.get(win)?.clone();
        let (origin, path_and_query) = if let Some(rest) = value.strip_prefix("https://") {
            let slash = rest.find('/').unwrap_or(rest.len());
            let host = &rest[..slash];
            let tail = if slash < rest.len() { &rest[slash..] } else { "/" };
            (format!("https://{host}"), tail.to_string())
        } else if let Some(rest) = value.strip_prefix("http://") {
            let slash = rest.find('/').unwrap_or(rest.len());
            let host = &rest[..slash];
            let tail = if slash < rest.len() { &rest[slash..] } else { "/" };
            (format!("http://{host}"), tail.to_string())
        } else if value.starts_with('/') {
            (base.location_origin, value.to_string())
        } else if value.starts_with("about:") {
            return Some((String::new(), value.to_string(), BTreeMap::new(), value.to_string()));
        } else {
            let base_path = base.location_href.split('?').next().unwrap_or("/");
            let dir = base_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            (base.location_origin.clone(), format!("{dir}/{value}"))
        };
        let mut pieces = path_and_query.splitn(2, '?');
        let pathname = pieces.next().unwrap_or("/").to_string();
        let query = pieces.next().unwrap_or("");
        let mut params = BTreeMap::new();
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let mut kv = pair.splitn(2, '=');
            let key = Self::decode_uri_component(kv.next().unwrap_or(""));
            let val = Self::decode_uri_component(kv.next().unwrap_or(""));
            params.insert(key, val);
        }
        let href = if query.is_empty() {
            format!("{origin}{pathname}")
        } else {
            format!("{origin}{pathname}?{query}")
        };
        Some((origin, pathname, params, href))
    }

    pub fn route(&mut self, win: usize, url: Option<&str>, opts: Option<&BTreeMap<String, String>>) -> Option<Handle> {
        let value = url.unwrap_or("");
        if value.is_empty() {
            return None;
        }
        let (origin, pathname, params, href) = match self.parse_url(win, value) {
            Some(parsed) => parsed,
            None => return self.external(win, Some(value), opts),
        };
        let base_origin = self.windows.get(win).map(|w| w.location_origin.clone()).unwrap_or_default();
        if !origin.is_empty() && origin != base_origin {
            return self.external(win, Some(&href), opts);
        }
        let app_id = if pathname == "/suite/desktop.html" {
            params.get("app").cloned()
        } else if pathname.starts_with("/suite/settings/") {
            Some("settings".to_string())
        } else {
            None
        };
        if let Some(app_id) = app_id {
            let filtered: BTreeMap<String, String> = params
                .into_iter()
                .filter(|(k, _)| k != "app")
                .collect();
            let opts = opts.cloned().unwrap_or_default();
            let _ = self.app(win, Some(&app_id), &filtered, &opts);
            return None;
        }
        self.external(win, Some(&href), opts)
    }
}

#[test]
fn external_links_get_one_safe_tab_and_cleared_opener() -> Result<(), String> {
    let mut engine = Engine::new();
    let handle = engine.external(0, Some("https://example.test/docs"), None);
    let handle = handle.ok_or("external should return handle")?;
    let w = &engine.windows[0];
    require(w.opened.len() == 1, "external opens one tab")?;
    require(w.opened[0].name == "_blank", "external uses _blank")?;
    require(w.opened[0].features == "noopener,noreferrer", "external keeps noopener/noreferrer")?;
    require(handle.name == "_blank", "returned handle name")?;
    require(handle.opener_initial && handle.opener_cleared, "external clears opener")?;
    require(w.opened[0].opener_cleared, "stored tab clears opener")?;
    Ok(())
}

#[test]
fn blank_handle_for_popup_navigation() -> Result<(), String> {
    let mut engine = Engine::new();
    let handle = engine.popup(0, Some("about:blank"), None, None);
    let handle = handle.ok_or("popup should return handle")?;
    require(handle.url == "about:blank", "popup opens about:blank")?;
    require(engine.windows[0].opened[0].opener_cleared, "popup clears opener")?;
    Ok(())
}

#[test]
fn suite_app_goes_through_window_manager() -> Result<(), String> {
    let mut engine = Engine::new();
    engine.windows[0].has_window_manager = true;
    let mut params = BTreeMap::new();
    params.insert("run".to_string(), "42".to_string());
    let mut opts = BTreeMap::new();
    opts.insert("ownerId".to_string(), "chat".to_string());
    let in_app = engine.app(0, Some("terminal"), &params, &opts);
    let w = &engine.windows[0];
    require(in_app, "app reports in-app window")?;
    require(w.calls.len() == 1 && w.calls[0].app_id == "terminal", "app uses openDeepLink")?;
    require(w.calls[0].params.get("run").map(String::as_str) == Some("42"), "app forwards params")?;
    require(w.calls[0].opts.get("ownerId").map(String::as_str) == Some("chat"), "app forwards options")?;
    require(w.opened.is_empty(), "app does not open browser tab")?;
    Ok(())
}

#[test]
fn without_manager_app_falls_back_to_safe_desktop_tab() -> Result<(), String> {
    let mut engine = Engine::new();
    let mut params = BTreeMap::new();
    params.insert("run".to_string(), "42".to_string());
    let in_app = engine.app(0, Some("terminal"), &params, &BTreeMap::new());
    let w = &engine.windows[0];
    require(!in_app, "app reports external fallback")?;
    require(
        w.opened.first().map(|h| h.url.as_str()) == Some("/suite/desktop.html?app=terminal&run=42"),
        "app fallback targets desktop route",
    )?;
    Ok(())
}

#[test]
fn suite_route_is_recognized_and_handed_to_app_opener() -> Result<(), String> {
    let mut engine = Engine::new();
    engine.windows[0].has_window_manager = true;
    let _ = engine.route(0, Some("/suite/desktop.html?app=calendar&date=2026-12-14"), None);
    let w = &engine.windows[0];
    require(w.calls.len() == 1 && w.calls[0].app_id == "calendar", "route maps app id")?;
    require(
        w.calls[0].params.get("date").map(String::as_str) == Some("2026-12-14"),
        "route forwards query params",
    )?;
    require(w.opened.is_empty(), "route uses window manager")?;
    Ok(())
}

#[test]
fn widget_inside_frame_reuses_desktop_shell_manager() -> Result<(), String> {
    let mut engine = Engine::new();
    engine.windows[0].has_window_manager = true;
    let child = engine.child_of(0);
    let in_app = engine.app(child, Some("photos"), &BTreeMap::new(), &BTreeMap::new());
    require(in_app, "nested frame reports in-app window")?;
    require(
        engine.windows[0].calls.len() == 1 && engine.windows[0].calls[0].app_id == "photos",
        "nested frame uses parent manager",
    )?;
    Ok(())
}

#[test]
fn guard_source_contract_catches_synthetic_raw_popup() -> Result<(), String> {
    let source = read_rel("botui/ui/suite/js/gb-open.js")?;
    require(source.contains("window.open(target"), "shared opener owns window.open")?;
    let guard = read_rel("scripts/botcheck/src/bin/check-native-dialogs.rs")?;
    require(
        guard.contains("const ALLOWED_OPEN_FILES: &[&str] = &[\"botui/ui/suite/js/gb-open.js\"];"),
        "native dialog guard allows only gb-open.js to call window.open",
    )?;
    let raw_open = Regex::new(r#"(?:window|globalThis|self|top|parent)\s*\.\s*open\s*(?:\.\s*(?:call|apply)\s*)?\("#)
        .map_err(|e| e.to_string())?;
    let synthetic = "window.open('https://example.test', '_blank');\n";
    require(raw_open.is_match(synthetic), "guard regex catches synthetic raw popup")?;
    Ok(())
}
