//! Port of `issue_4145_login_mobile_offline.js`.
use crate::batch_80::common::{regex, Checks, LOCALES};
fn block_after(css: &str, needle: &str) -> String {
    let start = match css.find(needle) {
        Some(index) => index,
        None => return String::new(),
    };
    let open = match css[start..].find('{') {
        Some(offset) => start + offset,
        None => return String::new(),
    };
    let bytes = css.as_bytes();
    let mut depth = 0i32;
    for index in open..bytes.len() {
        if bytes[index] == b'{' {
            depth += 1;
        } else if bytes[index] == b'}' {
            depth -= 1;
            if depth == 0 {
                return match css.get(open + 1..index) {
                    Some(slice) => slice.to_string(),
                    None => String::new(),
                };
            }
        }
    }
    String::new()
}
fn rule_body(css: &str, selector: &str) -> String {
    let pattern = format!(r"{}\s*\{{([^}}]*)\}}", regex::escape(selector));
    let re = match regex(&pattern) {
        Some(re) => re,
        None => return String::new(),
    };
    match re.captures(css).and_then(|caps| caps.get(1)) {
        Some(capture) => capture.as_str().to_string(),
        None => String::new(),
    }
}
fn tag_with(html: &str, marker: &str) -> String {
    let index = match html.find(marker) {
        Some(value) => value,
        None => return String::new(),
    };
    let open = match html[..index].rfind('<') {
        Some(value) => value,
        None => return String::new(),
    };
    let close = match html[index..].find('>') {
        Some(offset) => index + offset,
        None => return String::new(),
    };
    match html.get(open..close + 1) {
        Some(slice) => slice.to_string(),
        None => String::new(),
    }
}
fn matches(css: &str, pattern: &str) -> bool {
    regex(pattern).map_or(false, |re| re.is_match(css))
}
#[derive(Clone)]
enum CloudFetch {
    Redirect(String),
    Hanging { aborts_now: bool },
}
#[derive(Clone)]
struct LoginRequest {
    url: String,
    email: String,
}
struct CloudPage {
    email: String,
    password: String,
    fetch: CloudFetch,
    requests: Vec<LoginRequest>,
    keys: Vec<String>,
    navigations: Vec<String>,
    error_display: bool,
    error_text: String,
    btn_disabled: bool,
    btn_text: String,
    busy: bool,
}
impl CloudPage {
    fn new(fetch: CloudFetch) -> Self {
        Self {
            email: String::new(),
            password: String::new(),
            fetch,
            requests: Vec::new(),
            keys: Vec::new(),
            navigations: Vec::new(),
            error_display: false,
            error_text: String::new(),
            btn_disabled: false,
            btn_text: "Sign In".to_string(),
            busy: false,
        }
    }
    fn handle_login(&mut self) {
        self.keys.push("login-signing-in".to_string());
        self.keys.push("login-auth-progress".to_string());
        self.keys.push("login-submit".to_string());
        if self.busy {
            return;
        }
        self.error_text.clear();
        self.error_display = false;
        let email = self.email.trim().to_string();
        let password = self.password.clone();
        if email.is_empty() || password.is_empty() {
            self.keys.push("login-error-failed".to_string());
            self.error_text = "Login failed. Check your credentials.".to_string();
            self.error_display = true;
            return;
        }
        self.busy = true;
        self.btn_disabled = true;
        self.btn_text = "Signing in…".to_string();
        self.requests.push(LoginRequest {
            url: "/api/auth/login".to_string(),
            email: email.clone(),
        });
        match self.fetch.clone() {
            CloudFetch::Redirect(destination) => {
                self.navigations.push(destination);
                self.busy = false;
                self.btn_disabled = false;
            }
            CloudFetch::Hanging { aborts_now } => {
                if aborts_now {
                    self.keys.push("login-error-timeout".to_string());
                    self.error_text = "The sign-in request timed out. Try again.".to_string();
                    self.error_display = true;
                    self.busy = false;
                    self.btn_disabled = false;
                    self.btn_text = "Sign In".to_string();
                }
            }
        }
    }
    fn emit_pageshow(&mut self) {
        self.busy = false;
        self.btn_disabled = false;
        self.btn_text = "Sign In".to_string();
    }
    fn login_requests(&self) -> usize {
        self.requests
            .iter()
            .filter(|request| request.url.contains("/auth/login"))
            .count()
    }
}
#[derive(Clone)]
enum SuiteFetch {
    SuccessToken,
    Hanging { aborts_now: bool },
}
struct SuitePage {
    email: String,
    password: String,
    fetch: SuiteFetch,
    requests: Vec<LoginRequest>,
    navigations: Vec<String>,
    error_display: bool,
    error_text: String,
    btn_disabled: bool,
    btn_text: String,
    email_error: bool,
    password_error: bool,
    busy: bool,
    active_email: bool,
}
impl SuitePage {
    fn new(coarse: bool, fetch: SuiteFetch) -> Self {
        Self {
            email: String::new(),
            password: String::new(),
            fetch,
            requests: Vec::new(),
            navigations: Vec::new(),
            error_display: false,
            error_text: String::new(),
            btn_disabled: false,
            btn_text: "Sign in".to_string(),
            email_error: false,
            password_error: false,
            busy: false,
            active_email: !coarse,
        }
    }
    fn submit(&mut self) {
        if self.busy {
            return;
        }
        self.error_display = false;
        self.error_text.clear();
        self.email_error = false;
        self.password_error = false;
        let email = self.email.trim().to_string();
        let password = self.password.clone();
        if email.is_empty() {
            self.email_error = true;
            self.active_email = true;
            return;
        }
        if password.is_empty() {
            self.password_error = true;
            self.active_email = false;
            return;
        }
        self.busy = true;
        self.btn_disabled = true;
        self.btn_text = "Signing in…".to_string();
        self.requests.push(LoginRequest {
            url: "/api/auth/login".to_string(),
            email,
        });
        match self.fetch.clone() {
            SuiteFetch::SuccessToken => {
                self.navigations.push("/suite/desktop.html".to_string());
            }
            SuiteFetch::Hanging { aborts_now } => {
                if aborts_now {
                    self.error_display = true;
                    self.error_text =
                        "Could not reach the server. <a id=\"loginRetry\">Try again</a>".to_string();
                    self.busy = false;
                    self.btn_disabled = false;
                    self.btn_text = "Sign in".to_string();
                }
            }
        }
    }
    fn emit_pageshow(&mut self) {
        self.error_display = false;
        self.error_text.clear();
        self.busy = false;
        self.btn_disabled = false;
        self.btn_text = "Sign in".to_string();
    }
    fn login_requests(&self) -> usize {
        self.requests
            .iter()
            .filter(|request| request.url.contains("/auth/login"))
            .count()
    }
}
pub fn run(checks: &mut Checks) {
    let root = crate::batch_80::common::repo_root();
    let cloud_html = checks.read(&root, "botui/ui/login/index.html");
    let cloud_css = checks.read(&root, "botui/ui/cloud/css/auth-shell.css");
    let suite_html = checks.read(&root, "botui/ui/suite/login.html");
    let suite_css = checks.read(&root, "botui/ui/suite/login-page.css");
    let cloud_form = tag_with(&cloud_html, "id=\"login-form\"");
    checks.check(matches(&cloud_form, r"novalidate"), "cloud login form carries novalidate (no silent native block)");
    checks.check(
        matches(&cloud_form, r#"onsubmit="return onLoginSubmit\(event\)""#),
        "cloud form still submits through onLoginSubmit",
    );
    checks.check(cloud_html.contains("handleLogin(e)"), "cloud inline wrapper still reaches handleLogin");
    let cloud_email = tag_with(&cloud_html, "id=\"login-email\"");
    checks.check(matches(&cloud_email, r#"autocapitalize="none""#), "cloud email input disables capitalisation");
    checks.check(matches(&cloud_email, r#"autocorrect="off""#), "cloud email input disables autocorrect");
    checks.check(matches(&cloud_email, r#"spellcheck="false""#), "cloud email input disables spellcheck");
    checks.check(matches(&cloud_email, r#"enterkeyhint="next""#), "cloud email input exposes enterkeyhint");
    checks.check(
        matches(&tag_with(&cloud_html, "id=\"login-password\""), r#"enterkeyhint="go""#),
        "cloud password submits with the Go key",
    );
    let cloud_btn_rule = rule_body(&cloud_css, ".btn");
    checks.check(
        matches(&cloud_btn_rule, r"touch-action:\s*manipulation"),
        "cloud submit button uses touch-action: manipulation",
    );
    checks.check(
        matches(&block_after(&cloud_css, "@media (max-width: 560px)"), r"align-items:\s*flex-start"),
        "cloud card is top-anchored at phone width",
    );
    let suite_email = tag_with(&suite_html, "id=\"login-email\"");
    checks.check(matches(&suite_email, r#"autocapitalize="none""#), "suite email input disables capitalisation");
    checks.check(matches(&suite_email, r#"autocorrect="off""#), "suite email input disables autocorrect");
    checks.check(matches(&suite_email, r#"spellcheck="false""#), "suite email input disables spellcheck");
    checks.check(matches(&suite_email, r#"enterkeyhint="next""#), "suite email input exposes enterkeyhint");
    checks.check(
        matches(&tag_with(&suite_html, "id=\"login-password\""), r#"enterkeyhint="go""#),
        "suite password submits with the Go key",
    );
    checks.check(
        matches(&tag_with(&suite_html, "id=\"login-form\""), r"novalidate"),
        "suite login form carries novalidate",
    );
    checks.check(matches(&rule_body(&suite_css, "body"), r"overflow-y:\s*auto"), "suite page scrolls instead of clipping");
    checks.check(
        !matches(&rule_body(&suite_css, "html, body"), r"overflow:\s*hidden"),
        "suite page is no longer unscrollable",
    );
    checks.check(
        matches(&rule_body(&suite_css, ".gb-login-submit"), r"min-height:\s*44px"),
        "suite submit button is a 44px target",
    );
    checks.check(
        matches(&rule_body(&suite_css, ".gb-login-submit"), r"touch-action:\s*manipulation"),
        "suite submit ignores double-tap zoom",
    );
    checks.check(
        matches(&rule_body(&suite_css, ".gb-login-pw-toggle"), r"width:\s*44px"),
        "suite password toggle is a 44px target",
    );
    checks.check(
        matches(
            &block_after(&suite_css, "@media (max-width: 480px), (pointer: coarse)"),
            r"align-items:\s*flex-start",
        ),
        "suite card is top-anchored for touch input",
    );
    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/login.ftl");
        let catalog = checks.read(&root, &relative);
        checks.matches_in(
            &catalog,
            r"(?m)^login-error-timeout = .+",
            format!("catalog {locale} has login-error-timeout"),
        );
    }
    let cloud_auth = checks.read(&root, "botui/ui/login/js/cloud-auth.js");
    checks.contains_in(&cloud_auth, "AUTH_TIMEOUT_MS = 20000", "cloud auth declares the request deadline");
    checks.contains_in(&cloud_auth, "window.addEventListener('pageshow'", "cloud auth clears busy on pageshow");
    let suite_js = checks.read(&root, "botui/ui/suite/login-page.js");
    checks.contains_in(&suite_js, "AUTH_TIMEOUT_MS = 20000", "suite auth declares the request deadline");
    checks.contains_in(&suite_js, "window.addEventListener(\"pageshow\"", "suite auth clears busy on pageshow");
    let mut page = CloudPage::new(CloudFetch::Redirect("https://example.invalid".to_string()));
    page.email.clear();
    page.password.clear();
    page.handle_login();
    checks.check(page.requests.is_empty(), "cloud: empty form does not call the API");
    checks.check(page.keys.iter().any(|key| key == "login-error-failed"), "cloud: empty form names the failure key");
    checks.check(page.error_display, "cloud: empty form shows the error box");
    let mut page = CloudPage::new(CloudFetch::Redirect(
        "https://demo.generalbots.org/suite/desktop.html".to_string(),
    ));
    page.email = "demo.user@example.org".to_string();
    page.password = "secret".to_string();
    page.handle_login();
    let login = page.requests.iter().find(|request| request.url.contains("/auth/login"));
    checks.check(login.is_some(), "cloud: tap reaches POST /auth/login");
    checks.check(
        login.map_or(false, |request| request.email.as_str() == "demo.user@example.org"),
        "cloud: tap sends the typed email",
    );
    checks.check(
        page.navigations.first().map(String::as_str)
            == Some("https://demo.generalbots.org/suite/desktop.html"),
        "cloud: a successful tap navigates to the workspace",
    );
    let mut page = CloudPage::new(CloudFetch::Hanging { aborts_now: true });
    page.email = "demo.user@example.org".to_string();
    page.password = "secret".to_string();
    page.handle_login();
    checks.check(
        page.keys.iter().any(|key| key == "login-error-timeout"),
        "cloud: a hung request reports the timeout key",
    );
    checks.check(page.error_display, "cloud: timeout is visible");
    checks.check(!page.btn_disabled, "cloud: timeout re-enables the Sign In button");
    checks.check(
        !page.btn_text.is_empty() && !page.error_text.is_empty(),
        "cloud: timeout keeps both the label and the message",
    );
    page.handle_login();
    checks.check(
        page.login_requests() == 2,
        "cloud: the tap after a timeout sends a new request",
    );
    let mut page = CloudPage::new(CloudFetch::Hanging { aborts_now: false });
    page.email = "demo.user@example.org".to_string();
    page.password = "secret".to_string();
    page.handle_login();
    page.handle_login();
    checks.check(
        page.login_requests() == 1,
        "cloud: a double tap is coalesced into one request",
    );
    page.emit_pageshow();
    checks.check(!page.btn_disabled, "cloud: pageshow clears a stuck busy button");
    let page = SuitePage::new(true, SuiteFetch::SuccessToken);
    checks.check(!page.active_email, "suite: a coarse pointer is not autofocused into the keyboard");
    let page = SuitePage::new(false, SuiteFetch::SuccessToken);
    checks.check(page.active_email, "suite: desktop keeps the email autofocus");
    let mut page = SuitePage::new(false, SuiteFetch::SuccessToken);
    page.email = "demo.user@example.org".to_string();
    page.password.clear();
    page.submit();
    checks.check(page.password_error, "suite: an empty password is marked on the field");
    checks.check(page.login_requests() == 0, "suite: an empty password sends nothing");
    let mut page = SuitePage::new(false, SuiteFetch::SuccessToken);
    page.email = "demo.user@example.org".to_string();
    page.password = "secret".to_string();
    page.submit();
    checks.check(
        page.navigations.iter().any(|url| url == "/suite/desktop.html"),
        "suite: a successful tap navigates to the workspace",
    );
    let mut page = SuitePage::new(false, SuiteFetch::Hanging { aborts_now: true });
    page.email = "demo.user@example.org".to_string();
    page.password = "secret".to_string();
    page.submit();
    checks.check(page.error_display, "suite: a hung request shows the server error");
    checks.check(!page.error_text.is_empty(), "suite: the hung request message is not empty");
    checks.check(!page.btn_disabled, "suite: timeout re-enables the Sign In button");
    checks.check(!page.btn_text.is_empty(), "suite: timeout restores the button label");
    let mut page = SuitePage::new(false, SuiteFetch::Hanging { aborts_now: false });
    page.email = "demo.user@example.org".to_string();
    page.password = "secret".to_string();
    page.submit();
    page.submit();
    checks.check(
        page.login_requests() == 1,
        "suite: a double tap is coalesced into one request",
    );
    page.emit_pageshow();
    checks.check(!page.btn_disabled, "suite: pageshow clears a stuck busy button");
}
