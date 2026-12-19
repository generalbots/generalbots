use crate::apps_ui::batch_10::batch_common::cdp_client::BrowserInfo;
use crate::apps_ui::batch_10::batch_common::cdp_page::*;
use crate::apps_ui::batch_10::batch_common::cdp_ws::CdpError;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

pub(crate) type Listeners = Rc<RefCell<HashMap<String, Vec<Box<dyn FnMut(&Value)>>>>>;
pub(crate) type Sent = Arc<Mutex<Vec<(String, Value)>>>;

pub(crate) struct MockConnection {
    pub(crate) sent: Sent,
    pub(crate) send_fn: Box<dyn FnMut(&str, &Value) -> Result<Value, CdpError>>,
    pub(crate) once_fn: Box<dyn FnMut(&str) -> Result<Value, CdpError>>,
    pub(crate) listeners: Listeners,
    pub(crate) closed: Rc<Cell<bool>>,
}

impl PageConnection for MockConnection {
    fn send(
        &mut self,
        method: &str,
        params: Value,
        _timeout_ms: Option<u64>,
    ) -> Result<Value, CdpError> {
        self.sent
            .lock()
            .map(|mut items| items.push((method.to_string(), params.clone())))
            .ok();
        (self.send_fn)(method, &params)
    }

    fn once(&mut self, method: &str, _timeout_ms: Option<u64>) -> Result<Value, CdpError> {
        (self.once_fn)(method)
    }

    fn on(&mut self, method: &str, handler: Box<dyn FnMut(&Value)>) {
        self.listeners
            .borrow_mut()
            .entry(method.to_string())
            .or_default()
            .push(handler);
    }

    fn close(&mut self) {
        self.closed.set(true);
    }
}

pub(crate) fn browser_info(endpoint: &str) -> BrowserInfo {
    BrowserInfo {
        endpoint: endpoint.to_string(),
        browser: "Chrome/999.0.0.0".to_string(),
        version: json!({}),
        websocket_debugger_url: String::new(),
        family: "chrome".to_string(),
    }
}

pub(crate) fn mock_page<F, G>(send_fn: F, once_fn: G) -> (CdpPage, Sent, Listeners, Rc<Cell<bool>>)
where
    F: FnMut(&str, &Value) -> Result<Value, CdpError> + 'static,
    G: FnMut(&str) -> Result<Value, CdpError> + 'static,
{
    let sent: Sent = Arc::new(Mutex::new(Vec::new()));
    let listeners: Listeners = Rc::new(RefCell::new(HashMap::new()));
    let closed = Rc::new(Cell::new(false));
    let connection = MockConnection {
        sent: Arc::clone(&sent),
        send_fn: Box::new(send_fn),
        once_fn: Box::new(once_fn),
        listeners: Rc::clone(&listeners),
        closed: Rc::clone(&closed),
    };
    let page = CdpPage::from_connection(
        Box::new(connection),
        "http://127.0.0.1:1".to_string(),
        None,
        false,
        browser_info("http://127.0.0.1:1"),
    );
    (page, sent, listeners, closed)
}

pub(crate) fn sent_expressions(sent: &Sent) -> Vec<String> {
    sent.lock()
        .map(|items| {
            items
                .iter()
                .filter(|(method, _)| method == "Runtime.evaluate")
                .filter_map(|(_, params)| {
                    params
                        .get("expression")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn evaluate_sends_runtime_options_and_trims_exception() {
    let (mut page, sent, _listeners, _closed) = mock_page(
        |_method, params| -> Result<Value, CdpError> {
            let expression = params.get("expression").and_then(Value::as_str).unwrap_or("");
            if expression == "boom" {
                Ok(json!({
                    "exceptionDetails": {
                        "exception": { "description": "Error: one\ntwo\nthree\nfour" }
                    }
                }))
            } else if expression.contains("undefined-result") {
                Ok(json!({}))
            } else {
                Ok(json!({"result": {"type": "string", "value": "fake-eval"}}))
            }
        },
        |_method| -> Result<Value, CdpError> { Ok(json!({})) },
    );
    match page.evaluate("1 + 1") {
        Ok(value) => assert_eq!(value, Value::String("fake-eval".to_string())),
        Err(error) => assert!(false, "evaluate failed: {}", error.message),
    }
    let first = sent
        .lock()
        .map(|items| items.first().cloned())
        .ok()
        .flatten();
    match first {
        Some((method, params)) => {
            assert_eq!(method, "Runtime.evaluate");
            assert_eq!(params.get("expression").and_then(Value::as_str), Some("1 + 1"));
            assert_eq!(params.get("awaitPromise").and_then(Value::as_bool), Some(true));
            assert_eq!(params.get("returnByValue").and_then(Value::as_bool), Some(true));
            assert_eq!(params.get("userGesture").and_then(Value::as_bool), Some(true));
        }
        None => assert!(false, "expected a Runtime.evaluate command"),
    }
    match page.evaluate("boom") {
        Ok(_) => assert!(false, "exception must fail"),
        Err(error) => {
            assert_eq!(error.code, "EVAL_ERROR");
            assert_eq!(error.message, "Error: one\ntwo\nthree");
        }
    }
    match page.evaluate("undefined-result") {
        Ok(value) => assert_eq!(value, Value::Null),
        Err(error) => assert!(false, "null result failed: {}", error.message),
    }
    let arg = Value::String("a\"b".to_string());
    match page.evaluate_fun("(x) => x", Some(&arg)) {
        Ok(_) => {}
        Err(error) => assert!(false, "evaluate_fun failed: {}", error.message),
    }
    let expressions = sent_expressions(&sent);
    assert!(expressions.contains(&"((x) => x)(\"a\\\"b\")".to_string()));
    match page.evaluate_fun("(x) => x", None) {
        Ok(_) => {}
        Err(error) => assert!(false, "evaluate_fun without arg failed: {}", error.message),
    }
    assert!(sent_expressions(&sent).contains(&"((x) => x)()".to_string()));
}

#[test]
fn goto_and_set_content_handle_navigation_and_load_fallback() {
    let ready = Rc::new(RefCell::new("complete".to_string()));
    let ready_send = Rc::clone(&ready);
    let (mut page, sent, _listeners, _closed) = mock_page(
        move |method, params| -> Result<Value, CdpError> {
            if method == "Page.navigate" {
                let url = params.get("url").and_then(Value::as_str).unwrap_or("");
                if url == "bad" {
                    return Ok(json!({"errorText": "ERR_NAME_NOT_RESOLVED"}));
                }
                return Ok(json!({}));
            }
            if method == "Runtime.evaluate" {
                let expression = params.get("expression").and_then(Value::as_str).unwrap_or("");
                if expression == "document.readyState" {
                    let ready_value = ready_send.borrow().clone();
                    return Ok(json!({"result": {"value": ready_value}}));
                }
                if expression == "location.href" {
                    return Ok(json!({"result": {"value": "https://example.test/page"}}));
                }
                if expression.contains("document.open()") {
                    return Ok(json!({"result": {"value": "complete"}}));
                }
            }
            Ok(json!({"result": {"value": true}}))
        },
        |method| -> Result<Value, CdpError> {
            if method == "Page.loadEventFired" {
                Ok(json!({"timestamp": 1}))
            } else {
                Err(CdpError::failure("CDP_TIMEOUT", "missing event"))
            }
        },
    );
    match page.goto("https://example.test/", None) {
        Ok(()) => {}
        Err(error) => assert!(false, "goto failed: {} {}", error.code, error.message),
    }
    match page.goto("bad", None) {
        Ok(()) => assert!(false, "navigation errorText must fail"),
        Err(error) => {
            assert_eq!(error.code, "NAVIGATION");
            assert!(error.message.contains("ERR_NAME_NOT_RESOLVED"));
        }
    }
    match page.set_content("<b>hi</b>") {
        Ok(value) => assert_eq!(value, Value::String("complete".to_string())),
        Err(error) => assert!(false, "setContent failed: {} {}", error.code, error.message),
    }
    let expressions = sent_expressions(&sent);
    assert!(expressions.iter().any(|value| value.contains("document.open()")));
    assert!(expressions.iter().any(|value| value.contains("\"<b>hi</b>\"")));
    let navigated = sent
        .lock()
        .map(|items| {
            items
                .iter()
                .filter(|(method, _)| method == "Page.navigate")
                .filter_map(|(_, params)| params.get("url").and_then(Value::as_str).map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert!(navigated.contains(&"https://example.test/".to_string()));
    assert!(navigated.contains(&"about:blank".to_string()));

    *ready.borrow_mut() = "complete".to_string();
    let (mut page2, _sent2, _listeners2, _closed2) = mock_page(
        |method, params| -> Result<Value, CdpError> {
            if method == "Page.navigate" {
                return Ok(json!({}));
            }
            let expression = params.get("expression").and_then(Value::as_str).unwrap_or("");
            if expression == "document.readyState" {
                return Ok(json!({"result": {"value": "complete"}}));
            }
            Ok(json!({"result": {"value": null}}))
        },
        |_method| -> Result<Value, CdpError> { Err(CdpError::failure("CDP_TIMEOUT", "no load event")) },
    );
    match page2.goto("https://fallback.test/", Some(10)) {
        Ok(()) => {}
        Err(error) => assert!(false, "readyState fallback should accept complete: {}", error.message),
    }
    let (mut page3, _sent3, _listeners3, _closed3) = mock_page(
        |method, params| -> Result<Value, CdpError> {
            if method == "Page.navigate" {
                return Ok(json!({}));
            }
            let expression = params.get("expression").and_then(Value::as_str).unwrap_or("");
            if expression == "document.readyState" {
                return Ok(json!({"result": {"value": "interactive"}}));
            }
            Ok(json!({"result": {"value": null}}))
        },
        |_method| -> Result<Value, CdpError> { Err(CdpError::failure("CDP_TIMEOUT", "no load event")) },
    );
    match page3.goto("https://fallback.test/", Some(10)) {
        Ok(()) => assert!(false, "incomplete readyState must fail"),
        Err(error) => {
            assert_eq!(error.code, "NAVIGATION");
            assert!(error.message.contains("did not finish loading"));
        }
    }
}

#[test]
fn page_helpers_send_expected_dom_expressions_and_wrap_script_errors() {
    let (mut page, sent, _listeners, _closed) = mock_page(
        |_method, params| -> Result<Value, CdpError> {
            let expression = params.get("expression").and_then(Value::as_str).unwrap_or("");
            if expression == "throw" {
                return Err(CdpError::failure("EVAL_ERROR", "boom"));
            }
            Ok(json!({"result": {"value": true}}))
        },
        |_method| -> Result<Value, CdpError> { Ok(json!({})) },
    );
    match page.click("#go") {
        Ok(_) => {}
        Err(error) => assert!(false, "click failed: {}", error.message),
    }
    match page.fill("#name", "Ada") {
        Ok(_) => {}
        Err(error) => assert!(false, "fill failed: {}", error.message),
    }
    match page.input_value("#name") {
        Ok(_) => {}
        Err(error) => assert!(false, "inputValue failed: {}", error.message),
    }
    match page.is_visible("#thing") {
        Ok(_) => {}
        Err(error) => assert!(false, "isVisible failed: {}", error.message),
    }
    match page.add_script_tag(&TagOptions {
        content: Some("window.x = 1".to_string()),
        path: None,
    }) {
        Ok(_) => {}
        Err(error) => assert!(false, "addScriptTag inline failed: {}", error.message),
    }
    match page.add_style_tag(&TagOptions {
        content: Some(".a { color: red; }".to_string()),
        path: None,
    }) {
        Ok(_) => {}
        Err(error) => assert!(false, "addStyleTag inline failed: {}", error.message),
    }
    let expressions = sent_expressions(&sent);
    assert!(expressions.iter().any(|value| value.contains("no element matches")));
    assert!(expressions.iter().any(|value| value.contains("\"#name\"") && value.contains("\"Ada\"")));
    assert!(expressions.iter().any(|value| value.contains("element.value")));
    assert!(expressions.iter().any(|value| value.contains("getComputedStyle")));
    assert!(expressions.iter().any(|value| value.contains("document.createElement(\"style\")") && value.contains(".a { color: red; }")));
    assert!(expressions.contains(&"window.x = 1".to_string()));
    match page.add_script_tag(&TagOptions {
        content: Some("throw".to_string()),
        path: None,
    }) {
        Ok(_) => assert!(false, "failing script must throw"),
        Err(error) => {
            assert_eq!(error.code, "SCRIPT_ERROR");
            assert_eq!(error.message, "script <inline> failed: boom");
        }
    }
    match page.add_script_tag(&TagOptions {
        content: None,
        path: Some("/nonexistent/script.js".to_string()),
    }) {
        Ok(_) => assert!(false, "missing script path must fail"),
        Err(error) => assert_eq!(error.code, "FILE"),
    }
    let fixture_path = crate::apps_ui::batch_10::batch_common::common::root()
        .join("scripts/botcheck/tests/regressions/apps-ui/batch_10/common_tests.rs")
        .to_string_lossy()
        .into_owned();
    match page.add_style_tag(&TagOptions {
        content: None,
        path: Some(fixture_path),
    }) {
        Ok(_) => {}
        Err(error) => assert!(false, "style path read failed: {} {}", error.code, error.message),
    }
    assert!(sent_expressions(&sent).iter().any(|value| value.contains("use crate::apps_ui::batch_10::common")));
}

#[test]
fn visible_predicate_and_wait_loops_match_contract() {
    let hidden = VisibleElement {
        width: 0.0,
        height: 40.0,
        visibility: "visible".to_string(),
        display: "block".to_string(),
    };
    let visible = VisibleElement {
        width: 100.0,
        height: 40.0,
        visibility: "visible".to_string(),
        display: "block".to_string(),
    };
    let css_hidden = VisibleElement {
        width: 100.0,
        height: 40.0,
        visibility: "hidden".to_string(),
        display: "block".to_string(),
    };
    assert!(visible_state("detached", None));
    assert!(!visible_state("detached", Some(&visible)));
    assert!(!visible_state("visible", None));
    assert!(visible_state("attached", Some(&hidden)));
    assert!(visible_state("visible", Some(&visible)));
    assert!(!visible_state("visible", Some(&hidden)));
    assert!(visible_state("hidden", Some(&hidden)));
    assert!(!visible_state("hidden", Some(&visible)));
    assert!(!visible_state("visible", Some(&css_hidden)));
    assert!(VISIBLE_PREDICATE_FN.contains("document.querySelector"));
    assert!(VISIBLE_PREDICATE_FN.contains("getBoundingClientRect"));

    let selector_calls = Rc::new(Cell::new(0u32));
    let selector_counter = Rc::clone(&selector_calls);
    let (mut page, _sent, _listeners, _closed) = mock_page(
        move |_method, params| -> Result<Value, CdpError> {
            let expression = params.get("expression").and_then(Value::as_str).unwrap_or("");
            if expression.contains("#gone") {
                return Ok(json!({"result": {"value": false}}));
            }
            if expression.contains("document.querySelector") && expression.contains("#later") {
                let count = selector_counter.get() + 1;
                selector_counter.set(count);
                return Ok(json!({"result": {"value": count >= 2}}));
            }
            Ok(json!({"result": {"value": true}}))
        },
        |_method| -> Result<Value, CdpError> { Ok(json!({})) },
    );
    match page.wait_for_selector("#later", None, Some(1000)) {
        Ok(found) => assert!(found),
        Err(error) => assert!(false, "waitForSelector failed: {}", error.message),
    }
    assert!(selector_calls.get() >= 2);
    match page.wait_for_selector("#gone", None, Some(20)) {
        Ok(_) => {}
        Err(error) => {
            assert_eq!(error.code, "POLL_TIMEOUT");
            assert_eq!(error.message, "timed out after 20 ms waiting for #gone to be visible");
        }
    }
    let function_calls = Rc::new(Cell::new(0u32));
    let function_counter = Rc::clone(&function_calls);
    let (mut page_fun, _sent_fun, _listeners_fun, _closed_fun) = mock_page(
        move |_method, _params| -> Result<Value, CdpError> {
            let count = function_counter.get() + 1;
            function_counter.set(count);
            if count == 1 {
                Ok(json!({"result": {"value": false}}))
            } else {
                Ok(json!({"result": {"value": "ok"}}))
            }
        },
        |_method| -> Result<Value, CdpError> { Ok(json!({})) },
    );
    match page_fun.wait_for_function("() => document.title\nsecond line", None, Some(1000)) {
        Ok(passed) => assert!(passed),
        Err(error) => assert!(false, "waitForFunction failed: {}", error.message),
    }
    let (mut page_timeout, _sent_timeout, _listeners_timeout, _closed_timeout) = mock_page(
        |_method, _params| -> Result<Value, CdpError> { Ok(json!({"result": {"value": false}})) },
        |_method| -> Result<Value, CdpError> { Ok(json!({})) },
    );
    match page_timeout.wait_for_function("() => false", None, Some(20)) {
        Ok(_) => {}
        Err(error) => {
            assert_eq!(error.code, "POLL_TIMEOUT");
            assert!(error.message.contains("timed out after 20 ms waiting for () => false to return true"));
        }
    }
}

