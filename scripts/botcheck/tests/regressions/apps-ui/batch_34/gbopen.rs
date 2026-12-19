use crate::apps_ui::batch_34::folder_root::support::require;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenHandle {
    pub url: String,
    pub name: String,
    pub features: String,
    pub opener: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagerCall {
    pub app_id: String,
    pub params: Vec<(String, String)>,
    pub opts: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowNode {
    pub href: String,
    pub origin: String,
    pub parent: Option<usize>,
    pub manager: bool,
    pub manager_calls: Vec<ManagerCall>,
    pub opened: Vec<OpenHandle>,
    pub window_deep_link: bool,
    pub window_deep_links: Vec<String>,
    pub tauri: bool,
    pub tauri_reject: bool,
    pub tauri_invokes: Vec<(String, String)>,
}

pub struct GbOpenEnv {
    pub wins: Vec<WindowNode>,
    pub current: usize,
}

#[derive(Debug, Clone, Default)]
pub struct OpenOpts {
    pub target: Option<String>,
    pub features: Option<String>,
    pub tauri: Option<bool>,
}

impl GbOpenEnv {
    pub fn fake_window() -> Self {
        let node = WindowNode {
            href: "https://chat.example.test/suite/desktop.html".to_string(),
            origin: "https://chat.example.test".to_string(),
            parent: None,
            manager: false,
            manager_calls: Vec::new(),
            opened: Vec::new(),
            window_deep_link: false,
            window_deep_links: Vec::new(),
            tauri: false,
            tauri_reject: false,
            tauri_invokes: Vec::new(),
        };
        Self { wins: vec![node], current: 0 }
    }

    pub fn open_handle(&self) -> &WindowNode {
        &self.wins[self.current]
    }

    pub fn push_window(&mut self, manager: bool, parent: Option<usize>) -> usize {
        let id = self.wins.len();
        self.wins.push(WindowNode {
            href: "https://chat.example.test/suite/desktop.html".to_string(),
            origin: "https://chat.example.test".to_string(),
            parent,
            manager,
            manager_calls: Vec::new(),
            opened: Vec::new(),
            window_deep_link: false,
            window_deep_links: Vec::new(),
            tauri: false,
            tauri_reject: false,
            tauri_invokes: Vec::new(),
        });
        id
    }

    fn popup(&mut self, url: &str, name: Option<&str>, features: Option<&str>) -> OpenHandle {
        let target = if url.is_empty() { "about:blank" } else { url };
        let handle = OpenHandle {
            url: target.to_string(),
            name: name.unwrap_or("_blank").to_string(),
            features: features.unwrap_or("").to_string(),
            opener: None,
        };
        self.wins[self.current].opened.push(handle.clone());
        handle
    }

    fn is_http_url(value: &str) -> bool {
        let lower = value.to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    }

    fn invoke_tauri(&mut self, url: &str) -> bool {
        let current = self.current;
        if !self.wins[current].tauri {
            return false;
        }
        self.wins[current]
            .tauri_invokes
            .push(("plugin:opener|open_url".to_string(), url.to_string()));
        if self.wins[current].tauri_reject {
            self.wins[current].opened.push(OpenHandle {
                url: url.to_string(),
                name: "_blank".to_string(),
                features: "noopener,noreferrer".to_string(),
                opener: None,
            });
        }
        true
    }

    pub fn external(&mut self, url: &str, opts: &OpenOpts) -> Result<Option<OpenHandle>, String> {
        let value = url.to_string();
        if value.is_empty() {
            return Ok(None);
        }
        let name = opts.target.clone().unwrap_or_else(|| "_blank".to_string());
        let features = opts
            .features
            .clone()
            .unwrap_or_else(|| "noopener,noreferrer".to_string());
        let allow_tauri = opts.tauri.unwrap_or(true);
        if allow_tauri && Self::is_http_url(&value) && self.invoke_tauri(&value) {
            return Ok(None);
        }
        Ok(Some(self.popup(&value, Some(&name), Some(&features))))
    }

    pub fn open(&mut self, url: &str, opts: &OpenOpts) -> Result<Option<OpenHandle>, String> {
        self.external(url, opts)
    }

    pub fn popup_call(&mut self, url: &str, name: Option<&str>, features: Option<&str>) -> OpenHandle {
        self.popup(url, name, features)
    }

    fn manager_for_current(&self) -> Option<usize> {
        let mut current = Some(self.current);
        let mut depth = 0;
        while let Some(index) = current {
            if depth >= 10 {
                return None;
            }
            if self.wins[index].manager {
                return Some(index);
            }
            current = self.wins[index].parent;
            depth += 1;
        }
        None
    }

    pub fn app(
        &mut self,
        app_id: &str,
        params: &[(String, String)],
        opts: &BTreeMap<String, String>,
    ) -> Result<bool, String> {
        if app_id.is_empty() {
            return Ok(false);
        }
        if let Some(manager) = self.manager_for_current() {
            self.wins[manager].manager_calls.push(ManagerCall {
                app_id: app_id.to_string(),
                params: params.to_vec(),
                opts: opts.clone(),
            });
            return Ok(true);
        }
        let current = self.current;
        if self.wins[current].window_deep_link {
            self.wins[current].window_deep_links.push(app_id.to_string());
            return Ok(true);
        }
        let qs: Vec<String> = params
            .iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(key, value)| format!("{}={}", encode_uri_component(key), encode_uri_component(value)))
            .collect();
        let route = format!(
            "/suite/desktop.html?app={}{}",
            encode_uri_component(app_id),
            if qs.is_empty() { String::new() } else { format!("&{}", qs.join("&")) }
        );
        let opts = OpenOpts { tauri: Some(false), ..OpenOpts::default() };
        let _ = self.external(&route, &opts)?;
        Ok(false)
    }

    pub fn route(&mut self, url: &str, opts: &OpenOpts) -> Result<Option<OpenHandle>, String> {
        let value = url.to_string();
        if value.is_empty() {
            return Ok(None);
        }
        let parsed = match parse_url(&self.wins[self.current].href, &value) {
            Ok(parsed) => parsed,
            Err(_) => return self.external(&value, opts),
        };
        if parsed.origin != self.wins[self.current].origin {
            return self.external(&parsed.href, opts);
        }
        let mut app_id: Option<String> = None;
        if parsed.pathname == "/suite/desktop.html" {
            app_id = parsed
                .params
                .iter()
                .find(|(key, _)| key == "app")
                .map(|(_, value)| value.clone());
        }
        if app_id.is_none() && parsed.pathname.starts_with("/suite/settings/") {
            app_id = Some("settings".to_string());
        }
        if let Some(id) = app_id {
            let params: Vec<(String, String)> = parsed
                .params
                .iter()
                .filter(|(key, _)| key != "app")
                .cloned()
                .collect();
            let _ = self.app(&id, &params, &BTreeMap::new())?;
            return Ok(None);
        }
        self.external(&parsed.href, opts)
    }
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) {
            out.push(ch);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

struct ParsedUrl {
    href: String,
    origin: String,
    pathname: String,
    params: Vec<(String, String)>,
}

fn query_pairs(query: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut parts = pair.splitn(2, '=');
        let key = parts.next().unwrap_or("");
        let value = parts.next().unwrap_or("");
        out.push((decode_component(key), decode_component(value)));
    }
    out
}

fn decode_component(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '%' && index + 2 < chars.len() {
            let hex: String = chars[index + 1..index + 3].iter().collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                out.push(byte as char);
                index += 3;
                continue;
            }
        }
        out.push(if chars[index] == '+' { ' ' } else { chars[index] });
        index += 1;
    }
    out
}

fn parse_url(base_href: &str, value: &str) -> Result<ParsedUrl, String> {
    let (origin, raw) = if value.starts_with("http://") || value.starts_with("https://") {
        let scheme_end = value.find("://").ok_or_else(|| "missing ://".to_string())?;
        let after = &value[scheme_end + 3..];
        let authority_end = after
            .find(|ch| ch == '/' || ch == '?' || ch == '#')
            .unwrap_or(after.len());
        let origin = format!("{}://{}", &value[..scheme_end], &after[..authority_end]);
        let rest = after[authority_end..].to_string();
        (origin, rest)
    } else {
        let (base_origin, _) = split_origin_base(base_href)?;
        (base_origin, value.to_string())
    };
    let no_hash = raw.split('#').next().unwrap_or("").to_string();
    let (path, query) = match no_hash.find('?') {
        Some(index) => (&no_hash[..index], &no_hash[index + 1..]),
        None => (no_hash.as_str(), ""),
    };
    let pathname = if path.is_empty() { "/".to_string() } else { path.to_string() };
    let params = query_pairs(query);
    let href = if query.is_empty() {
        format!("{origin}{pathname}")
    } else {
        format!("{origin}{pathname}?{query}")
    };
    Ok(ParsedUrl { href, origin, pathname, params })
}

fn split_origin_base(base_href: &str) -> Result<(String, String), String> {
    let parsed = parse_url("https://example.invalid/", base_href)?;
    Ok((parsed.origin, parsed.pathname))
}

pub fn run_fixture_checks() -> Result<(), String> {
    // 1. External links get one safe tab; open alias is the same call.
    let mut env = GbOpenEnv::fake_window();
    let handle = env.external("https://example.test/docs", &OpenOpts::default())?;
    let handle = handle.ok_or_else(|| "external should open a tab".to_string())?;
    require(env.wins[0].opened.len() == 1, "external opens one tab")?;
    require(handle.name == "_blank", "external uses _blank")?;
    require(handle.features == "noopener,noreferrer", "external keeps noopener/noreferrer")?;
    require(handle.opener.is_none(), "external clears opener")?;
    require(env.open("https://example.test/docs2", &OpenOpts::default())?.is_some(), "open is alias of external")?;
    require(env.external("", &OpenOpts::default())?.is_none(), "empty target opens nothing")?;

    // 2. Blank/owned handle.
    let mut env = GbOpenEnv::fake_window();
    let handle = env.popup_call("about:blank", None, None);
    require(handle.url == "about:blank" && handle.opener.is_none(), "popup opens about:blank and clears opener")?;
    require(env.wins[0].opened.len() == 1, "popup opens one window")?;

    // 3. App via WindowManager.
    let mut env = GbOpenEnv::fake_window();
    env.wins[0].manager = true;
    let params = vec![("run".to_string(), "42".to_string())];
    let mut opts = BTreeMap::new();
    opts.insert("ownerId".to_string(), "chat".to_string());
    require(env.app("terminal", &params, &opts)?, "app reports in-app window")?;
    require(env.wins[0].manager_calls.len() == 1, "app uses openDeepLink")?;
    require(env.wins[0].manager_calls[0].app_id == "terminal", "app id forwarded")?;
    require(env.wins[0].manager_calls[0].params == params, "params forwarded")?;
    require(env.wins[0].manager_calls[0].opts.get("ownerId") == Some(&"chat".to_string()), "options forwarded")?;
    require(env.wins[0].opened.is_empty(), "app does not open browser tab")?;

    // 4. Without manager fallback desktop route.
    let mut env = GbOpenEnv::fake_window();
    let in_app = env.app("terminal", &params, &BTreeMap::new())?;
    require(!in_app, "app reports external fallback")?;
    require(env.wins[0].opened.len() == 1, "fallback opens one tab")?;
    require(
        env.wins[0].opened[0].url == "/suite/desktop.html?app=terminal&run=42",
        format!("fallback route, got {}", env.wins[0].opened[0].url),
    )?;
    require(env.wins[0].opened[0].opener.is_none(), "fallback clears opener")?;

    // 5. Routes map to apps.
    let mut env = GbOpenEnv::fake_window();
    env.wins[0].manager = true;
    env.route("/suite/desktop.html?app=calendar&date=2026-12-14", &OpenOpts::default())?;
    require(env.wins[0].manager_calls.len() == 1, "route maps app id")?;
    require(env.wins[0].manager_calls[0].app_id == "calendar", "route calendar app")?;
    require(
        env.wins[0].manager_calls[0].params == vec![("date".to_string(), "2026-12-14".to_string())],
        "route forwards query params without app",
    )?;
    env.route("/suite/settings/index.html?section=model", &OpenOpts::default())?;
    require(env.wins[0].manager_calls.len() == 2, "route settings count")?;
    require(env.wins[0].manager_calls[1].app_id == "settings", "route maps settings")?;
    require(
        env.wins[0].manager_calls[1].params == vec![("section".to_string(), "model".to_string())],
        "route forwards settings section",
    )?;
    require(env.wins[0].opened.is_empty(), "route uses window manager")?;

    // 6. Off-origin and non-app routes external.
    let mut env = GbOpenEnv::fake_window();
    env.route("https://outside.example.test/help", &OpenOpts::default())?;
    require(env.wins[0].opened.len() == 1, "off-origin opens one tab")?;
    require(env.wins[0].opened[0].url == "https://outside.example.test/help", "off-origin target kept")?;
    env.route("/suite/meet/room?room=7", &OpenOpts::default())?;
    require(env.wins[0].opened.len() == 2, "non-app suite route opens one tab")?;

    // 7. Nested frame reuses parent manager.
    let mut env = GbOpenEnv::fake_window();
    let parent = env.push_window(true, None);
    let child = env.push_window(false, Some(parent));
    env.current = child;
    require(env.app("photos", &[], &BTreeMap::new())?, "nested frame in-app window")?;
    require(env.wins[parent].manager_calls.len() == 1 && env.wins[parent].manager_calls[0].app_id == "photos", "nested uses parent manager")?;

    // 8. Tauri opener first, failed invoke falls back.
    let mut env = GbOpenEnv::fake_window();
    env.wins[0].tauri = true;
    let result = env.external("https://example.test/tauri", &OpenOpts::default())?;
    require(result.is_none(), "tauri external returns no tab")?;
    require(env.wins[0].tauri_invokes.len() == 1, "tauri invoke once")?;
    require(env.wins[0].tauri_invokes[0].0 == "plugin:opener|open_url", "tauri opener plugin")?;
    require(env.wins[0].tauri_invokes[0].1 == "https://example.test/tauri", "tauri carries url")?;
    require(env.wins[0].opened.is_empty(), "tauri path opens no browser tab")?;
    let mut env = GbOpenEnv::fake_window();
    env.wins[0].tauri = true;
    env.wins[0].tauri_reject = true;
    env.external("https://example.test/fallback", &OpenOpts::default())?;
    require(env.wins[0].opened.len() == 1, "failed Tauri invoke opens one safe tab")?;
    require(env.wins[0].opened[0].opener.is_none(), "Tauri fallback clears opener")?;
    Ok(())
}
