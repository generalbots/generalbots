use crate::apps_ui::batch_10::batch_common::cdp_page::*;
use crate::apps_ui::batch_10::batch_common::cdp_page_tests::*;
use crate::apps_ui::batch_10::batch_common::cdp_ws::CdpError;
use crate::apps_ui::batch_10::batch_common::common::TestServer;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
#[test]
fn exception_events_viewport_and_close_created_only() {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = Arc::clone(&seen);
    let Some(server) = TestServer::start(move |method, path, _body| {
        log.lock().map(|mut items| items.push(format!("{method} {path}"))).ok();
        (200, "application/json".to_string(), "{}".to_string())
    }) else {
        return;
    };
    let endpoint = format!("http://127.0.0.1:{}", server.port);
    let (mut page, sent, listeners, closed) = mock_page(
        |_method, _params| -> Result<Value, CdpError> { Ok(json!({})) },
        |_method| -> Result<Value, CdpError> { Ok(json!({})) },
    );
    let event = json!({
        "exceptionDetails": { "exception": { "description": "ReferenceError: x is not defined" } }
    });
    {
        let mut guard = listeners.borrow_mut();
        if let Some(handlers) = guard.get_mut("Runtime.exceptionThrown") {
            for handler in handlers.iter_mut() {
                handler(&event);
            }
        }
    }
    let text_event = json!({"exceptionDetails": { "text": "plain failure" }});
    {
        let mut guard = listeners.borrow_mut();
        if let Some(handlers) = guard.get_mut("Runtime.exceptionThrown") {
            for handler in handlers.iter_mut() {
                handler(&text_event);
            }
        }
    }
    let fallback_event = json!({"exceptionDetails": {}});
    {
        let mut guard = listeners.borrow_mut();
        if let Some(handlers) = guard.get_mut("Runtime.exceptionThrown") {
            for handler in handlers.iter_mut() {
                handler(&fallback_event);
            }
        }
    }
    assert_eq!(
        *page.errors.borrow(),
        vec![
            "ReferenceError: x is not defined".to_string(),
            "plain failure".to_string(),
            "page error".to_string()
        ]
    );
    page.set_default_timeout(1234);
    assert_eq!(page.default_timeout, 1234);
    match page.set_viewport(390, 844) {
        Ok(_) => {}
        Err(error) => assert!(false, "setViewport failed: {}", error.message),
    }
    let metrics = sent
        .lock()
        .map(|items| {
            items
                .iter()
                .find(|(method, _)| method == "Emulation.setDeviceMetricsOverride")
                .map(|(_, params)| params.clone())
        })
        .ok()
        .flatten();
    match metrics {
        Some(params) => {
            assert_eq!(params.get("width").and_then(Value::as_u64), Some(390));
            assert_eq!(params.get("height").and_then(Value::as_u64), Some(844));
            assert_eq!(params.get("deviceScaleFactor").and_then(Value::as_u64), Some(1));
            assert_eq!(params.get("mobile").and_then(Value::as_bool), Some(false));
        }
        None => assert!(false, "viewport command was not sent"),
    }
    page.close();
    assert!(closed.get());

    let closed_created = Rc::new(Cell::new(false));
    let closed_flag = Rc::clone(&closed_created);
    let connection = MockConnection {
        sent: Arc::new(Mutex::new(Vec::new())),
        send_fn: Box::new(|_method: &str, _params: &Value| -> Result<Value, CdpError> { Ok(json!({})) }),
        once_fn: Box::new(|_method: &str| -> Result<Value, CdpError> { Ok(json!({})) }),
        listeners: Rc::new(RefCell::new(HashMap::new())),
        closed: closed_flag,
    };
    let mut created_page = CdpPage::from_connection(
        Box::new(connection),
        endpoint.clone(),
        Some("tab-2".to_string()),
        true,
        browser_info(&endpoint),
    );
    created_page.close();
    assert!(closed_created.get());
    let entries = seen.lock().map(|value| value.clone()).unwrap_or_default();
    assert!(entries.contains(&"GET /json/close/tab-2".to_string()));

    let before = entries.len();
    let connection_plain = MockConnection {
        sent: Arc::new(Mutex::new(Vec::new())),
        send_fn: Box::new(|_method: &str, _params: &Value| -> Result<Value, CdpError> { Ok(json!({})) }),
        once_fn: Box::new(|_method: &str| -> Result<Value, CdpError> { Ok(json!({})) }),
        listeners: Rc::new(RefCell::new(HashMap::new())),
        closed: Rc::new(Cell::new(false)),
    };
    let mut reused_page = CdpPage::from_connection(
        Box::new(connection_plain),
        endpoint.clone(),
        Some("tab-1".to_string()),
        false,
        browser_info(&endpoint),
    );
    reused_page.close();
    let after = seen.lock().map(|value| value.len()).unwrap_or(0);
    assert_eq!(before, after);
}

#[test]
fn open_rejects_tab_limit_and_list_failures() {
    let pages = (0..4)
        .map(|index| {
            json!({
                "id": format!("tab-{index}"),
                "type": "page",
                "url": format!("https://example.test/{index}"),
                "webSocketDebuggerUrl": format!("ws://127.0.0.1:1/devtools/page/tab-{index}")
            })
        })
        .collect::<Vec<_>>();
    let Some(server) = TestServer::start(move |_method, path, _body| {
        if path == "/json/list" {
            return (200, "application/json".to_string(), Value::Array(pages.clone()).to_string());
        }
        (500, "application/json".to_string(), "{}".to_string())
    }) else {
        return;
    };
    let endpoint = format!("http://127.0.0.1:{}", server.port);
    match CdpPage::open(&browser_info(&endpoint), OpenOptions::default()) {
        Ok(_) => assert!(false, "four open tabs must hit the tab limit"),
        Err(error) => {
            assert_eq!(error.code, "CDP_TAB_LIMIT");
            assert!(error.message.contains("4 tabs are already open"));
        }
    }
    let Some(bad_list) = TestServer::start(|_method, _path, _body| {
        (200, "application/json".to_string(), "{}".to_string())
    }) else {
        return;
    };
    let bad_endpoint = format!("http://127.0.0.1:{}", bad_list.port);
    match CdpPage::open(&browser_info(&bad_endpoint), OpenOptions::default()) {
        Ok(_) => assert!(false, "non-array target list must fail"),
        Err(error) => assert_eq!(error.code, "CDP_TARGETS"),
    }
}
