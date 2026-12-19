//! Port of botui/tests/lib/cdp_page.cjs — tiny DevTools page API.

use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::apps_ui::batch_10::batch_common::cdp_client::{
    close_target, create_target, list_targets, BrowserInfo, CdpConnection,
};
use crate::apps_ui::batch_10::batch_common::cdp_ws::CdpError;

pub const MAX_TABS: usize = 4;
pub const DEFAULT_TIMEOUT: u64 = 5000;

pub use crate::apps_ui::batch_10::batch_common::cdp_page_scripts::{
    visible_state, VisibleElement, CLICK_FN, FILL_FN, INPUT_VALUE_FN, SET_CONTENT_FN, STYLE_FN,
    VISIBLE_PREDICATE_FN,
};

pub trait PageConnection {
    fn send(
        &mut self,
        method: &str,
        params: Value,
        timeout_ms: Option<u64>,
    ) -> Result<Value, CdpError>;
    fn once(&mut self, method: &str, timeout_ms: Option<u64>) -> Result<Value, CdpError>;
    fn on(&mut self, method: &str, handler: Box<dyn FnMut(&Value)>);
    fn close(&mut self);
}

impl PageConnection for CdpConnection {
    fn send(
        &mut self,
        method: &str,
        params: Value,
        timeout_ms: Option<u64>,
    ) -> Result<Value, CdpError> {
        CdpConnection::send(self, method, params, timeout_ms)
    }

    fn once(&mut self, method: &str, timeout_ms: Option<u64>) -> Result<Value, CdpError> {
        CdpConnection::once(self, method, timeout_ms)
    }

    fn on(&mut self, method: &str, handler: Box<dyn FnMut(&Value)>) {
        CdpConnection::on(self, method, handler);
    }

    fn close(&mut self) {
        CdpConnection::close(self);
    }
}

#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    pub timeout: Option<u64>,
    pub viewport: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Default)]
pub struct TagOptions {
    pub content: Option<String>,
    pub path: Option<String>,
}

fn quote_arg(arg: Option<&Value>) -> String {
    match arg {
        Some(value) => serde_json::to_string(value).unwrap_or_default(),
        None => String::new(),
    }
}

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|item| item != 0.0 && !item.is_nan()).unwrap_or(false),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

pub struct CdpPage {
    connection: Box<dyn PageConnection>,
    pub endpoint: String,
    pub target_id: Option<String>,
    pub created: bool,
    pub browser_info: BrowserInfo,
    pub default_timeout: u64,
    pub errors: Rc<RefCell<Vec<String>>>,
}

impl CdpPage {
    pub fn from_connection(
        mut connection: Box<dyn PageConnection>,
        endpoint: String,
        target_id: Option<String>,
        created: bool,
        browser_info: BrowserInfo,
    ) -> Self {
        let errors = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&errors);
        connection.on(
            "Runtime.exceptionThrown",
            Box::new(move |params: &Value| {
                let details = params.get("exceptionDetails");
                let exception = details.and_then(|item| item.get("exception"));
                let text = exception
                    .and_then(|item| item.get("description"))
                    .and_then(Value::as_str)
                    .or_else(|| details.and_then(|item| item.get("text")).and_then(Value::as_str))
                    .unwrap_or("page error");
                sink.borrow_mut().push(text.to_string());
            }),
        );
        Self {
            connection,
            endpoint,
            target_id,
            created,
            browser_info,
            default_timeout: DEFAULT_TIMEOUT,
            errors,
        }
    }

    pub fn open(browser_info: &BrowserInfo, options: OpenOptions) -> Result<Self, CdpError> {
        let timeout = options.timeout.unwrap_or(10000);
        let targets = match list_targets(&browser_info.endpoint) {
            Ok(value) => value,
            Err(error) => {
                return Err(CdpError::with_cause(
                    "CDP_TARGETS",
                    format!("cannot list tabs at {}", browser_info.endpoint),
                    error.message,
                ));
            }
        };
        let pages: Vec<Value> = targets
            .into_iter()
            .filter(|target| {
                target.get("type").and_then(Value::as_str) == Some("page")
                    && target.get("webSocketDebuggerUrl").and_then(Value::as_str).is_some()
            })
            .collect();
        let mut target = pages
            .iter()
            .find(|entry| {
                entry
                    .get("url")
                    .and_then(Value::as_str)
                    .map(|url| url.is_empty() || url == "about:blank")
                    .unwrap_or(true)
            })
            .cloned();
        let mut created = false;
        if target.is_none() {
            if pages.len() >= MAX_TABS {
                return Err(CdpError::failure(
                    "CDP_TAB_LIMIT",
                    format!(
                        "{} tabs are already open; the contracts keep at most {}",
                        pages.len(),
                        MAX_TABS
                    ),
                ));
            }
            target = Some(create_target(&browser_info.endpoint, "about:blank")?);
            created = true;
        }
        let target = match target {
            Some(value) => value,
            None => return Err(CdpError::failure("CDP_TARGETS", "no page target available")),
        };
        let socket_url = match target.get("webSocketDebuggerUrl").and_then(Value::as_str) {
            Some(value) => value.to_string(),
            None => {
                return Err(CdpError::failure(
                    "CDP_TARGETS",
                    "page target has no webSocketDebuggerUrl",
                ));
            }
        };
        let connection = CdpConnection::connect(&socket_url, Some(timeout))?;
        let target_id = target.get("id").and_then(Value::as_str).map(str::to_string);
        let mut page = Self::from_connection(
            Box::new(connection),
            browser_info.endpoint.clone(),
            target_id,
            created,
            browser_info.clone(),
        );
        page.connection.send("Page.enable", json!({}), None)?;
        page.connection.send("Runtime.enable", json!({}), None)?;
        if let Some((width, height)) = options.viewport {
            page.set_viewport(width, height)?;
        }
        Ok(page)
    }

    pub fn set_default_timeout(&mut self, ms: u64) {
        self.default_timeout = ms;
    }

    pub fn set_viewport(&mut self, width: u32, height: u32) -> Result<Value, CdpError> {
        self.connection.send(
            "Emulation.setDeviceMetricsOverride",
            json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": false}),
            None,
        )
    }

    pub fn evaluate(&mut self, expression: &str) -> Result<Value, CdpError> {
        let response = self.connection.send(
            "Runtime.evaluate",
            json!({
                "expression": expression,
                "awaitPromise": true,
                "returnByValue": true,
                "userGesture": true
            }),
            None,
        )?;
        if let Some(details) = response.get("exceptionDetails") {
            let exception = details.get("exception");
            let text = exception
                .and_then(|item| item.get("description"))
                .and_then(Value::as_str)
                .or_else(|| details.get("text").and_then(Value::as_str))
                .unwrap_or("evaluation failed");
            let trimmed = text.split('\n').take(3).collect::<Vec<_>>().join("\n");
            return Err(CdpError::failure("EVAL_ERROR", trimmed));
        }
        Ok(response
            .get("result")
            .and_then(|item| item.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    pub fn evaluate_fun(
        &mut self,
        function_source: &str,
        arg: Option<&Value>,
    ) -> Result<Value, CdpError> {
        let expression = format!("({function_source})({})", quote_arg(arg));
        self.evaluate(&expression)
    }

    pub fn goto(&mut self, url: &str, timeout_ms: Option<u64>) -> Result<(), CdpError> {
        let timeout = timeout_ms.unwrap_or(self.default_timeout * 3);
        let result = self
            .connection
            .send("Page.navigate", json!({"url": url}), None)?;
        if let Some(error_text) = result.get("errorText").and_then(Value::as_str) {
            if !error_text.is_empty() {
                return Err(CdpError::failure(
                    "NAVIGATION",
                    format!("navigation to {url} failed: {error_text}"),
                ));
            }
        }
        if self
            .connection
            .once("Page.loadEventFired", Some(timeout))
            .is_err()
        {
            let ready = self.evaluate("document.readyState")?;
            if ready != Value::String("complete".to_string()) {
                return Err(CdpError::failure(
                    "NAVIGATION",
                    format!("navigation to {url} did not finish loading"),
                ));
            }
        }
        Ok(())
    }

    pub fn set_content(&mut self, html: &str) -> Result<Value, CdpError> {
        let href = self.evaluate("location.href")?;
        if href != Value::String("about:blank".to_string()) {
            self.goto("about:blank", Some(3000))?;
        }
        let markup = Value::String(html.to_string());
        self.evaluate_fun(SET_CONTENT_FN, Some(&markup))
    }

    fn tag_source(options: &TagOptions) -> Result<String, CdpError> {
        if let Some(content) = &options.content {
            return Ok(content.clone());
        }
        match &options.path {
            Some(path) => std::fs::read_to_string(path.as_str())
                .map_err(|error| CdpError::failure("FILE", format!("{path}: {error}"))),
            None => Err(CdpError::failure("FILE", "tag options need content or path")),
        }
    }

    pub fn add_script_tag(&mut self, options: &TagOptions) -> Result<Value, CdpError> {
        let source = Self::tag_source(options)?;
        match self.evaluate(&source) {
            Ok(value) => Ok(value),
            Err(error) => {
                let label = options
                    .path
                    .clone()
                    .unwrap_or_else(|| "<inline>".to_string());
                Err(CdpError::with_cause(
                    "SCRIPT_ERROR",
                    format!("script {label} failed: {}", error.message),
                    error.message,
                ))
            }
        }
    }

    pub fn add_style_tag(&mut self, options: &TagOptions) -> Result<Value, CdpError> {
        let css = Self::tag_source(options)?;
        let rules = Value::String(css);
        self.evaluate_fun(STYLE_FN, Some(&rules))
    }

    pub fn click(&mut self, selector: &str) -> Result<Value, CdpError> {
        let target = Value::String(selector.to_string());
        self.evaluate_fun(CLICK_FN, Some(&target))
    }

    pub fn fill(&mut self, selector: &str, value: &str) -> Result<Value, CdpError> {
        let args = json!({"selector": selector, "value": value});
        self.evaluate_fun(FILL_FN, Some(&args))
    }

    pub fn input_value(&mut self, selector: &str) -> Result<Value, CdpError> {
        let target = Value::String(selector.to_string());
        self.evaluate_fun(INPUT_VALUE_FN, Some(&target))
    }

    pub fn is_visible(&mut self, selector: &str) -> Result<Value, CdpError> {
        let args = json!({"selector": selector, "state": "visible"});
        self.evaluate_fun(VISIBLE_PREDICATE_FN, Some(&args))
    }

    pub fn wait_for_selector(
        &mut self,
        selector: &str,
        state: Option<&str>,
        timeout_ms: Option<u64>,
    ) -> Result<bool, CdpError> {
        let state = state.unwrap_or("visible").to_string();
        let selector_owned = selector.to_string();
        let label = format!("waiting for {selector} to be {state}");
        let state_owned = state.clone();
        self.poll(
            move |page| {
                let args = json!({
                    "selector": selector_owned.clone(),
                    "state": state_owned.clone()
                });
                match page.evaluate_fun(VISIBLE_PREDICATE_FN, Some(&args)) {
                    Ok(Value::Bool(true)) => true,
                    _ => false,
                }
            },
            timeout_ms,
            &label,
        )
    }

    pub fn wait_for_function(
        &mut self,
        function_source: &str,
        arg: Option<&Value>,
        timeout_ms: Option<u64>,
    ) -> Result<bool, CdpError> {
        let source = function_source.to_string();
        let owned_arg = arg.cloned();
        let first_line = source.split('\n').next().unwrap_or("").to_string();
        let label = format!("waiting for {first_line} to return true");
        self.poll(
            move |page| match page.evaluate_fun(&source, owned_arg.as_ref()) {
                Ok(value) => js_truthy(&value),
                Err(_) => false,
            },
            timeout_ms,
            &label,
        )
    }

    pub fn poll<F>(
        &mut self,
        mut check: F,
        timeout_ms: Option<u64>,
        label: &str,
    ) -> Result<bool, CdpError>
    where
        F: FnMut(&mut Self) -> bool,
    {
        let limit = timeout_ms.unwrap_or(self.default_timeout);
        let deadline = Instant::now() + Duration::from_millis(limit);
        loop {
            if check(self) {
                return Ok(true);
            }
            if Instant::now() > deadline {
                return Err(CdpError::failure(
                    "POLL_TIMEOUT",
                    format!("timed out after {limit} ms {label}"),
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn close(&mut self) {
        self.connection.close();
        if self.created {
            if let Some(id) = self.target_id.as_deref() {
                let _ = close_target(&self.endpoint, Some(id));
            }
        }
    }
}
