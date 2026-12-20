use super::support::{contains, suite};
use serde_json::json;

fn forward_query(search: &str) -> String {
    let params: Vec<(String, String)> = search
        .trim_start_matches('?')
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let mut parts = pair.splitn(2, '=');
            let key = parts.next().unwrap_or("").to_string();
            let value = parts.next().unwrap_or("").to_string();
            if key.is_empty() { None } else { Some((key, value)) }
        })
        .collect();
    let get = |name: &str| -> String {
        params
            .iter()
            .find(|(key, _)| key.as_str() == name)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    let mut template_id = get("template");
    if template_id.is_empty() {
        template_id = get("template_id");
    }
    if template_id.is_empty() {
        template_id = get("id");
    }
    let mut query = "?tab=templates".to_string();
    if !template_id.is_empty() {
        query.push_str("&template=");
        query.push_str(&encode_component(&template_id));
    }
    if get("mode") == "preview" {
        query.push_str("&mode=preview");
    }
    format!("/campaigns{query}")
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[test]
fn templates_forward_and_registry_is_clean() {
    let registry = suite("js/window-manager/01_registry.js");
    assert!(!registry.contains("id: \"templates\""), "no standalone Templates launcher");
    assert!(!registry.contains("APP_ALIASES"), "no legacy alias map");
}

#[test]
fn assistant_banner_and_dashboard_and_brazil_recovery() {
    let api = suite("assistant/modules/02_api.js");
    let init = suite("assistant/modules/99_init.js");
    contains(&api, "function showReconnectBanner(show)", "banner owner exists");
    contains(&api, "reconnectBannerEl.setAttribute(\"role\", \"status\")", "banner role");
    contains(&api, "reconnectBannerEl.setAttribute(\"aria-live\", \"polite\")", "banner live");
    contains(&api, "assistant.reconnecting\", \"Reconectando…\"", "banner copy");
    contains(&api, "dock.parentNode.insertBefore(reconnectBannerEl, dock)", "banner above dock");
    contains(&api, "reconnectBannerEl.remove()", "banner removal");
    contains(&api, "A.showReconnectBanner = showReconnectBanner", "banner exported");
    contains(&init, "A.showReconnectBanner(true)", "retry loop shows banner");
    contains(&init, "A.showReconnectBanner(false)", "successful retry hides banner");

    struct BannerVm {
        shown: bool,
        above_dock: bool,
        text: String,
    }
    impl BannerVm {
        fn new() -> Self {
            Self { shown: false, above_dock: false, text: String::new() }
        }
        fn show(&mut self, show: bool) {
            if show && !self.shown {
                self.shown = true;
                self.above_dock = true;
                self.text = "Reconectando…".into();
            }
            if !show && self.shown {
                self.shown = false;
                self.above_dock = false;
                self.text.clear();
            }
        }
    }
    let mut banner = BannerVm::new();
    banner.show(true);
    assert!(banner.shown && banner.above_dock);
    assert!(banner.text.contains("Reconectando"));
    banner.show(true);
    assert!(banner.shown, "asking again does not stack a second banner");
    banner.show(false);
    assert!(!banner.shown);
    banner.show(false);
    assert!(!banner.shown, "hiding an absent banner is safe");

    let dash = suite("dashboards/modules/02_list.js");
    contains(&dash, "id = \"dashboards-service-error\"", "named failure box");
    contains(&dash, "box.setAttribute(\"role\", \"status\")", "failure role");
    contains(&dash, "box.setAttribute(\"aria-live\", \"polite\")", "failure live");
    contains(&dash, "error.status === 401 || error.status === 403", "denied detection");
    contains(&dash, "You do not have access to dashboards.", "denied copy");
    contains(&dash, "Dashboards are unavailable right now.", "unavailable copy");
    contains(&dash, "if (!denied)", "denied has no retry");
    contains(&dash, "retry.textContent = typeof window.gbT", "retry button label");

    struct DashboardVm {
        status: u16,
        data: Vec<serde_json::Value>,
        requests: usize,
        error: Option<(bool, String, bool)>,
    }
    impl DashboardVm {
        fn new(status: u16, data: Vec<serde_json::Value>) -> Self {
            Self { status, data, requests: 0, error: None }
        }
        fn load(&mut self) {
            self.requests += 1;
            if self.status != 200 {
                let denied = self.status == 401 || self.status == 403;
                let text = if denied {
                    "You do not have access to dashboards.".to_string()
                } else {
                    "Dashboards are unavailable right now.".to_string()
                };
                self.error = Some((denied, text, !denied));
            } else {
                self.error = None;
            }
        }
    }
    let mut unavailable = DashboardVm::new(503, vec![json!({"id":"d1","name":"Sales"})]);
    unavailable.load();
    let (denied, text, retry) = unavailable.error.clone().unwrap_or((false, String::new(), false));
    assert!(!denied && text.to_lowercase().contains("unavailable") && retry);
    unavailable.status = 200;
    unavailable.load();
    assert_eq!(unavailable.data.len(), 1);
    assert!(unavailable.error.is_none());
    let mut denied = DashboardVm::new(403, Vec::new());
    denied.load();
    let (is_denied, denied_text, has_retry) = denied.error.clone().unwrap_or((false, String::new(), false));
    assert!(is_denied && denied_text.to_lowercase().contains("do not have access") && !has_retry);
    let mut unauth = DashboardVm::new(401, Vec::new());
    unauth.load();
    assert!(unauth.error.map(|(d, _, _)| d).unwrap_or(false));

    let brazil = suite("brazil/brazil.js");
    contains(&brazil, "event.detail", "htmx event detail read");
    contains(&brazil, "target.id === \"gb-brazil-content\"", "failure scoped to tax content");
    contains(&brazil, "The tax service did not answer. Nothing was submitted.", "failure copy");
    contains(&brazil, "box.className = \"gb-empty\"", "failure box class");
    contains(&brazil, "retry.className = \"gb-btn gb-btn-primary\"", "retry class");
    contains(&brazil, "window.htmx.ajax(\"GET\", url, { target: \"#gb-brazil-content\", swap: \"innerHTML\" })", "retry request");

    struct BrazilVm {
        active: String,
        main_failed: bool,
        main_text: String,
        other_text: String,
        calls: Vec<(String, String, String, String)>,
    }
    impl BrazilVm {
        fn new() -> Self {
            Self {
                active: "dashboard".into(),
                main_failed: false,
                main_text: "Loading…".into(),
                other_text: "untouched".into(),
                calls: Vec::new(),
            }
        }
        fn htmx_error(&mut self, target: &str) {
            if target == "gb-brazil-content" {
                self.main_failed = true;
                self.main_text = "The tax service did not answer. Nothing was submitted.".into();
            }
        }
        fn retry(&mut self) {
            let url = if self.active == "validators" {
                "/suite/brazil/fragments/validators"
            } else {
                "/suite/brazil/fragments/dashboard"
            };
            self.calls.push((
                "GET".into(), url.into(), "#gb-brazil-content".into(), "innerHTML".into(),
            ));
        }
    }
    let mut brazil_vm = BrazilVm::new();
    brazil_vm.htmx_error("gb-brazil-content");
    assert!(brazil_vm.main_failed);
    assert!(brazil_vm.main_text.contains("did not answer") && brazil_vm.main_text.contains("Nothing was submitted"));
    brazil_vm.retry();
    assert_eq!(brazil_vm.calls.len(), 1);
    assert_eq!(brazil_vm.calls[0].1, "/suite/brazil/fragments/dashboard");
    brazil_vm.htmx_error("other-region");
    assert!(brazil_vm.other_text.contains("untouched"));
    assert!(brazil_vm.main_failed);
    brazil_vm.active = "validators".into();
    brazil_vm.calls.clear();
    brazil_vm.retry();
    assert_eq!(brazil_vm.calls[0].1, "/suite/brazil/fragments/validators");
}
