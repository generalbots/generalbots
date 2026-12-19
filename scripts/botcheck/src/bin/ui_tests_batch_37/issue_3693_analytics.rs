use std::collections::BTreeMap;

use super::support::{matches, require_match, suite};

const PANELS: &str = concat!(
    "<div id=\"analytics-app\" data-gb-app=\"analytics\">",
    "<div id=\"messagesChart\" hx-get=\"/api/ui/analytics/timeseries/messages\" ",
    "hx-trigger=\"load, every 60s\" hx-swap=\"innerHTML\">Loading chart data...</div>",
    "<div id=\"activityFeed\" hx-get=\"/api/ui/analytics/activity/recent\" ",
    "hx-trigger=\"load, every 15s\" hx-swap=\"innerHTML\">Loading activity...</div>",
    "</div>"
);

struct AppendedScript {
    src: String,
    async_flag: bool,
}

#[derive(Clone, Debug)]
struct BootstrapState {
    processed: bool,
}

struct AnalyticsEnv {
    ready_state: String,
    root_id: Option<String>,
    appended: Vec<AppendedScript>,
    htmx_present: bool,
    htmx_calls: Vec<String>,
    security_token: Option<String>,
    htmx_auth_installed: bool,
    bootstrap_state: Option<BootstrapState>,
    files: Vec<String>,
    dom_listeners: usize,
}

impl AnalyticsEnv {
    fn new(
        body: &str,
        ready_state: &str,
        security_token: Option<&str>,
        htmx_present: bool,
        htmx_auth_installed: bool,
    ) -> Self {
        let root_id = if body.contains("id=\"analytics-app\"") {
            Some("analytics-app".to_string())
        } else {
            None
        };
        Self {
            ready_state: ready_state.to_string(),
            root_id,
            appended: Vec::new(),
            htmx_present,
            htmx_calls: Vec::new(),
            security_token: security_token.map(str::to_string),
            htmx_auth_installed,
            bootstrap_state: None,
            files: Vec::new(),
            dom_listeners: 0,
        }
    }

    fn run_bootstrap(&mut self) {
        if self.bootstrap_state.is_some() {
            return;
        }
        self.bootstrap_state = Some(BootstrapState { processed: false });
        let mut files = Vec::new();
        if !self.htmx_present {
            files.push("/suite/js/vendor/htmx.min.js".to_string());
        }
        if self.security_token.is_none() {
            files.push("/suite/js/security-bootstrap/01_tokens.js?v=9".to_string());
            files.push("/suite/js/security-bootstrap/01a_token_storage.js?v=1".to_string());
            files.push("/suite/js/security-bootstrap/02_interceptors.js?v=9".to_string());
            files.push("/suite/js/security-bootstrap/99_init.js?v=9".to_string());
        }
        if !self.htmx_auth_installed {
            files.push("/suite/js/htmx-auth.js?v=1".to_string());
        }
        self.files = files;
        self.load_next(0);
    }

    fn load_next(&mut self, index: usize) {
        if index >= self.files.len() {
            self.process_placeholders();
            if self.ready_state == "loading" {
                self.dom_listeners += 1;
            }
            return;
        }
        let src = self.files[index].clone();
        self.appended.push(AppendedScript {
            src,
            async_flag: false,
        });
    }

    fn fire_script_onload(&mut self, index: usize) {
        self.load_next(index + 1);
    }

    fn run_to_end(&mut self) {
        let mut index = 0;
        while index < self.appended.len() {
            self.fire_script_onload(index);
            index += 1;
        }
    }

    fn process_placeholders(&mut self) {
        if !self.htmx_present {
            return;
        }
        if let Some(root) = &self.root_id {
            self.htmx_calls.push(root.clone());
            if let Some(state) = &mut self.bootstrap_state {
                state.processed = true;
            }
        } else {
            self.dom_listeners += 1;
        }
    }

    fn run_htmx_auth(&mut self) {
        self.htmx_auth_installed = true;
    }

    fn dispatch_config_request(&self, path: &str, headers: &mut BTreeMap<String, String>) {
        if !(path.starts_with("/api/") || path.starts_with("/suite/")) {
            return;
        }
        let token = match &self.security_token {
            Some(token) if !token.is_empty() => token.clone(),
            _ => return,
        };
        if !headers.contains_key("Authorization") {
            headers.insert("Authorization".to_string(), format!("Bearer {token}"));
        }
    }

    fn fire_dom_content_loaded(&mut self) {
        if self.dom_listeners > 0 {
            self.dom_listeners = 0;
            self.process_placeholders();
        }
    }
}

#[test]
fn analytics_source_order_and_loader_contracts() {
    let page = suite("analytics/analytics.html");
    let bootstrap = suite("analytics/analytics-bootstrap.js");
    let htmx_auth = suite("js/htmx-auth.js");

    let bootstrap_tag = page.find("analytics-bootstrap.js");
    let first_panel = page.find("hx-get=");
    assert!(bootstrap_tag.is_some(), "#3693 the page ships the analytics bootstrap script");
    assert!(first_panel.is_some(), "#3693 the page still declares hx-get panels");
    match (bootstrap_tag, first_panel) {
        (Some(tag), Some(panel)) => assert!(
            tag < panel,
            "#3693 the bootstrap is included before the first hx-get placeholder (source order)"
        ),
        _ => {}
    }

    require_match(
        &bootstrap,
        r"/suite/js/vendor/htmx\.min\.js",
        "#3693 the bootstrap declares the local htmx loader",
    );
    require_match(
        &bootstrap,
        r"/suite/js/htmx-auth\.js",
        "#3693 the bootstrap includes htmx-auth",
    );
    match (bootstrap.find("htmx.min.js"), bootstrap.find("htmx-auth.js")) {
        (Some(htmx), Some(auth)) => {
            assert!(htmx < auth, "#3693 htmx is requested before htmx-auth");
        }
        _ => assert!(false, "#3693 htmx and htmx-auth scripts must both be declared"),
    }
    require_match(
        &bootstrap,
        r"!window\.htmx",
        "#3693 the loader is skipped when htmx already exists",
    );
    require_match(
        &bootstrap,
        r"htmx\.process\s*\(",
        "#3693 the loader processes the placeholders after loading",
    );
    assert!(
        matches(&bootstrap, r"security-bootstrap/01_tokens\.js")
            && matches(&bootstrap, r"security-bootstrap/02_interceptors\.js"),
        "#3693 the standalone route loads the shared credential transports"
    );
    require_match(
        &bootstrap,
        r#"document\.readyState === "loading""#,
        "#3693 a second pass runs when the document was still parsing",
    );
    assert!(
        matches(&htmx_auth, r"window\.__GB_HTMX_AUTH__")
            && matches(&htmx_auth, r"htmx:configRequest"),
        "#3693 htmx-auth installs the configRequest header transport"
    );
    require_match(
        &htmx_auth,
        r#"detail\.headers\.Authorization = "Bearer ""#,
        "#3693 htmx-auth adds the Authorization header",
    );
}

#[test]
fn analytics_standalone_boot_loads_htmx_auth_then_processes() {
    let mut env = AnalyticsEnv::new(
        PANELS,
        "complete",
        Some("head.body.signature"),
        false,
        false,
    );
    env.run_bootstrap();

    assert_eq!(env.appended.len(), 1, "standalone boot starts with the htmx request");
    assert!(
        matches(&env.appended[0].src, r"htmx\.min\.js$"),
        "the first script is the local htmx build"
    );
    assert!(
        env.appended.iter().all(|script| !script.async_flag),
        "the loader preserves execution order with async=false"
    );

    env.htmx_present = true;
    env.fire_script_onload(0);
    assert_eq!(
        env.htmx_calls.len(),
        0,
        "placeholders are not processed before the auth transport settled"
    );
    assert_eq!(env.appended.len(), 2, "the auth transport is requested after htmx loads");
    assert!(
        matches(&env.appended[1].src, r"htmx-auth\.js"),
        "the second script is htmx-auth"
    );

    env.run_htmx_auth();
    env.fire_script_onload(1);
    assert_eq!(
        env.htmx_calls.len(),
        1,
        "the placeholders are processed exactly once after load"
    );
    assert_eq!(
        env.htmx_calls[0], "analytics-app",
        "htmx.process receives the analytics root that holds the panels"
    );
    assert!(
        env.bootstrap_state.as_ref().map_or(false, |state| state.processed),
        "the bootstrap records that processing happened"
    );

    let mut headers = BTreeMap::new();
    env.dispatch_config_request("/api/ui/analytics/timeseries/messages", &mut headers);
    assert_eq!(
        headers.get("Authorization").map(String::as_str),
        Some("Bearer head.body.signature"),
        "htmx:configRequest carries the bearer token"
    );

    let mut outside = BTreeMap::new();
    env.dispatch_config_request("/favicon.ico", &mut outside);
    assert!(
        !outside.contains_key("Authorization"),
        "the transport leaves paths outside /api and /suite unauthenticated"
    );

    let before = env.appended.len();
    env.run_bootstrap();
    assert_eq!(
        env.appended.len(),
        before,
        "re-running the bootstrap does not load a second htmx copy"
    );
}

#[test]
fn analytics_credential_bootstrap_when_absent() {
    let mut env = AnalyticsEnv::new(PANELS, "complete", None, true, false);
    env.run_bootstrap();
    assert_eq!(
        env.appended.len(),
        1,
        "a credential-less page starts by requesting the credential stack"
    );
    env.run_to_end();

    let sources: Vec<&str> = env.appended.iter().map(|script| script.src.as_str()).collect();
    assert_eq!(
        sources.len(),
        5,
        "the loader requests the credential stack plus htmx-auth"
    );
    assert!(
        sources.last().map_or(false, |src| matches(src, r"htmx-auth\.js")),
        "htmx-auth loads after the credential transports"
    );
    assert_eq!(
        sources
            .iter()
            .filter(|src| matches(src, r"security-bootstrap/"))
            .count(),
        4,
        "all four shared credential modules are requested"
    );
    assert_eq!(
        env.htmx_calls.len(),
        1,
        "placeholders are processed only after the whole credential stack settles"
    );
}

#[test]
fn analytics_desktop_shell_path_loads_nothing_and_processes() {
    let mut env = AnalyticsEnv::new(
        PANELS,
        "complete",
        Some("head.body.signature"),
        true,
        true,
    );
    env.run_bootstrap();
    assert_eq!(
        env.appended.len(),
        0,
        "the desktop shell path loads no scripts: htmx and htmx-auth already exist"
    );
    assert_eq!(
        env.htmx_calls.len(),
        1,
        "the desktop shell path still processes the injected panels"
    );
    assert_eq!(
        env.htmx_calls[0], "analytics-app",
        "the desktop shell path processes the analytics root"
    );
}

#[test]
fn analytics_parsing_document_processes_and_reprocesses_on_dom_ready() {
    let mut env = AnalyticsEnv::new(
        "<div id=\"analytics-app\"></div>",
        "loading",
        Some("head.body.signature"),
        true,
        false,
    );
    env.run_bootstrap();
    env.run_to_end();
    assert_eq!(
        env.htmx_calls.len(),
        1,
        "a document still parsing is processed once the loader settles"
    );

    env.fire_dom_content_loaded();
    assert_eq!(
        env.htmx_calls.len(),
        2,
        "DOMContentLoaded re-processes the placeholders that appeared later"
    );
}
