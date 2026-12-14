//! Offline dispatch tests for the HTTP request forms (#3560).
//!
//! The registered forms are `POST|PUT|PATCH "url", data` and
//! `DELETE HTTP "url"`. A recorder replaces transport, so every case here
//! proves the method, the argument order and the body type without a socket.

use super::register_http_operations::{
    register_body_request, register_url_request, RequestRunner,
};
use reqwest::Method;
use rhai::{Dynamic, Engine};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

type Recorded = (Method, String, Option<Value>);

struct Recorder {
    calls: Mutex<Vec<Recorded>>,
}

impl Recorder {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
        })
    }

    fn runner(recorder: &Arc<Self>) -> RequestRunner {
        let recorder = Arc::clone(recorder);
        Arc::new(move |method, url, body| {
            let mut calls = match recorder.calls.lock() {
                Ok(calls) => calls,
                Err(e) => return Err(format!("recorder lock poisoned: {e}")),
            };
            calls.push((method, url, body));
            Ok(json!({ "status": 200, "data": { "ok": true } }))
        })
    }

    fn calls(&self) -> Vec<Recorded> {
        match self.calls.lock() {
            Ok(calls) => calls.clone(),
            Err(e) => panic!("recorder lock poisoned: {e}"),
        }
    }
}

#[test]
fn post_takes_the_url_then_one_map_body() {
    let recorder = Recorder::new();
    let mut engine = Engine::new();
    register_body_request(
        &mut engine,
        "POST",
        Method::POST,
        Recorder::runner(&recorder),
    );

    let evaluated = engine.eval::<Dynamic>(
        r#"POST "https://api.example.test/orders", #{ name: "a, b", note: "quoted \"text\"" }"#,
    );
    assert!(evaluated.is_ok(), "the registered form must evaluate: {evaluated:?}");

    let calls = recorder.calls();
    assert_eq!(calls.len(), 1, "a valid call invokes the runner once");
    let (method, url, body) = &calls[0];
    assert_eq!(*method, Method::POST, "the keyword selects the method");
    assert_eq!(url, "https://api.example.test/orders", "the url is first");
    let body = body.as_ref().and_then(Value::as_object).expect("body map");
    assert_eq!(body.get("name").and_then(Value::as_str), Some("a, b"));
    assert_eq!(
        body.get("note").and_then(Value::as_str),
        Some("quoted \"text\"")
    );
}

#[test]
fn put_takes_a_variable_body_after_the_url() {
    let recorder = Recorder::new();
    let mut engine = Engine::new();
    register_body_request(&mut engine, "PUT", Method::PUT, Recorder::runner(&recorder));

    let evaluated = engine.eval::<Dynamic>(
        r#"payload = #{ status: "active", label: "x, y" }; PUT "https://api.example.test/items/42", payload"#,
    );
    assert!(evaluated.is_ok(), "the registered form must evaluate: {evaluated:?}");

    let calls = recorder.calls();
    assert_eq!(calls.len(), 1, "a valid call invokes the runner once");
    let (method, url, body) = &calls[0];
    assert_eq!(*method, Method::PUT, "the keyword selects the method");
    assert_eq!(url, "https://api.example.test/items/42", "the url is first");
    let body = body.as_ref().and_then(Value::as_object).expect("body map");
    assert_eq!(body.get("status").and_then(Value::as_str), Some("active"));
    assert_eq!(body.get("label").and_then(Value::as_str), Some("x, y"));
}

#[test]
fn with_and_one_argument_forms_never_reach_the_runner() {
    let recorder = Recorder::new();
    let mut engine = Engine::new();
    register_body_request(
        &mut engine,
        "POST",
        Method::POST,
        Recorder::runner(&recorder),
    );

    for source in [
        r#"POST "https://api.example.test/orders" WITH #{ name: "widget" }"#,
        r#"POST "https://api.example.test/orders""#,
    ] {
        assert!(
            engine.eval::<Dynamic>(source).is_err(),
            "form must be rejected: {source}"
        );
    }
    assert!(
        recorder.calls().is_empty(),
        "a validation failure must not invoke the runner"
    );
}

#[test]
fn delete_http_keeps_its_url_only_form() {
    let recorder = Recorder::new();
    let mut engine = Engine::new();
    register_url_request(
        &mut engine,
        "DELETE HTTP",
        Method::DELETE,
        Recorder::runner(&recorder),
    );

    let evaluated =
        engine.eval::<Dynamic>(r#"DELETE HTTP "https://api.example.test/orders/7""#);
    assert!(evaluated.is_ok(), "the registered form must evaluate: {evaluated:?}");

    let calls = recorder.calls();
    assert_eq!(calls.len(), 1, "a valid call invokes the runner once");
    let (method, url, body) = &calls[0];
    assert_eq!(*method, Method::DELETE);
    assert_eq!(url, "https://api.example.test/orders/7");
    assert!(body.is_none(), "DELETE HTTP sends no body argument");
}
