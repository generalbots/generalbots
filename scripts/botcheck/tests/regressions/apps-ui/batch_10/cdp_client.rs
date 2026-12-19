//! Port of botui/tests/lib/cdp_client.cjs — DevTools discovery and CDP connection.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::apps_ui::batch_10::batch_common::cdp_ws::{CdpError, CdpSocket};
use crate::apps_ui::batch_10::common;

#[derive(Debug, Clone)]
pub struct BrowserInfo {
    pub endpoint: String,
    pub browser: String,
    pub version: Value,
    pub websocket_debugger_url: String,
    pub family: String,
}

pub fn endpoint_url(endpoint: &str, path: &str) -> String {
    format!("{}{}", endpoint.trim_end_matches('/'), path)
}

pub fn http_json(url: &str, method: &str, timeout_ms: u64) -> Result<Value, CdpError> {
    let parsed = common::parse_url(url, 80)
        .map_err(|message| CdpError::failure("INVALID_URL", message))?;
    let path = parsed.path.split('?').next().unwrap_or("/").to_string();
    let response = common::http_request(
        url,
        method,
        &[("accept", "application/json")],
        timeout_ms,
        None,
    )
    .map_err(|error| {
        let message = error.message.clone();
        match error.code.as_str() {
            "TIMEOUT" => CdpError::failure(
                "TIMEOUT",
                format!("{path} timed out after {timeout_ms} ms"),
            ),
            _ => CdpError::with_cause(&error.code, message.clone(), message),
        }
    })?;
    if response.status != 200 {
        return Err(CdpError::failure(
            &format!("HTTP_{}", response.status),
            format!("{method} {path} returned {}", response.status),
        ));
    }
    serde_json::from_str(&response.body).map_err(|error| {
        CdpError::with_cause(
            "NOT_JSON",
            format!("{path} did not answer with JSON"),
            error.to_string(),
        )
    })
}

pub fn detect_browser(env: &HashMap<String, String>) -> Result<BrowserInfo, CdpError> {
    let raw_endpoint = env
        .get("GB_CDP_ENDPOINT")
        .cloned()
        .unwrap_or_else(|| "http://127.0.0.1:9222".to_string());
    let endpoint = raw_endpoint.trim_end_matches('/').to_string();
    let version = match http_json(&endpoint_url(&endpoint, "/json/version"), "GET", 2000) {
        Ok(value) => value,
        Err(error) => {
            let detail = if error.code.is_empty() {
                error.message.clone()
            } else {
                error.code.clone()
            };
            return Err(CdpError::with_cause(
                "CDP_ENDPOINT_UNREACHABLE",
                format!("no Chrome/Firefox DevTools endpoint at {endpoint} ({detail})"),
                error.message,
            ));
        }
    };
    let browser = version
        .get("Browser")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let socket = version
        .get("webSocketDebuggerUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let browser_pattern = Regex::new("(?i)chrome|firefox|edg/")
        .map_err(|error| CdpError::failure("HARNESS", error.to_string()))?;
    if !socket.starts_with("ws://") || !browser_pattern.is_match(&browser) {
        return Err(CdpError::failure(
            "CDP_NOT_BROWSER",
            format!("{endpoint} answered but is not a Chrome/Firefox DevTools endpoint"),
        ));
    }
    let firefox = Regex::new("(?i)firefox")
        .map(|pattern| pattern.is_match(&browser))
        .unwrap_or(false);
    Ok(BrowserInfo {
        endpoint,
        browser,
        version,
        websocket_debugger_url: socket,
        family: if firefox { "firefox" } else { "chrome" }.to_string(),
    })
}

pub fn list_targets(endpoint: &str) -> Result<Vec<Value>, CdpError> {
    let value = http_json(&endpoint_url(endpoint, "/json/list"), "GET", 2000)?;
    match value.as_array() {
        Some(items) => Ok(items.clone()),
        None => Err(CdpError::failure(
            "CDP_TARGETS",
            format!("{endpoint}/json/list did not return an array"),
        )),
    }
}

pub fn create_target(endpoint: &str, url: &str) -> Result<Value, CdpError> {
    let path = format!("/json/new?{}", common::encode_uri_component(url));
    let put = http_json(&endpoint_url(endpoint, &path), "PUT", 3000);
    match put {
        Ok(target) => {
            if target
                .get("webSocketDebuggerUrl")
                .and_then(Value::as_str)
                .map(|value| !value.is_empty())
                .unwrap_or(false)
            {
                return Ok(target);
            }
        }
        Err(error) => {
            let retry = Regex::new("^HTTP_40[45]$")
                .map(|pattern| pattern.is_match(&error.code))
                .unwrap_or(false);
            if !retry {
                return Err(error);
            }
        }
    }
    http_json(&endpoint_url(endpoint, &path), "GET", 3000)
}

pub fn close_target(endpoint: &str, id: Option<&str>) -> Result<(), CdpError> {
    let Some(id) = id else { return Ok(()); };
    if id.is_empty() {
        return Ok(());
    }
    let _ = http_json(
        &endpoint_url(
            endpoint,
            &format!("/json/close/{}", common::encode_uri_component(id)),
        ),
        "GET",
        2000,
    );
    Ok(())
}

pub struct CdpConnection {
    socket: CdpSocket,
    next_id: u32,
    listeners: HashMap<String, Vec<Box<dyn FnMut(&Value)>>>,
}

impl CdpConnection {
    pub fn connect(url: &str, timeout_ms: Option<u64>) -> Result<Self, CdpError> {
        Ok(Self {
            socket: CdpSocket::connect(url, timeout_ms)?,
            next_id: 1,
            listeners: HashMap::new(),
        })
    }

    pub fn on(&mut self, method: &str, handler: Box<dyn FnMut(&Value)>) {
        self.listeners
            .entry(method.to_string())
            .or_default()
            .push(handler);
    }

    fn emit(&mut self, method: &str, params: &Value) {
        if let Some(handlers) = self.listeners.get_mut(method) {
            for handler in handlers.iter_mut() {
                handler(params);
            }
        }
    }

    pub fn send(
        &mut self,
        method: &str,
        params: Value,
        timeout_ms: Option<u64>,
    ) -> Result<Value, CdpError> {
        if self.socket.is_closed() {
            return Err(CdpError::failure(
                "CDP_CLOSED",
                format!("{method}: the browser connection is closed"),
            ));
        }
        let id = self.next_id;
        self.next_id += 1;
        let timeout = timeout_ms.unwrap_or(15000);
        let message = json!({"id": id, "method": method, "params": params});
        let text = serde_json::to_string(&message)
            .map_err(|error| CdpError::failure("CDP_FRAME", error.to_string()))?;
        self.socket.send_text(&text);
        loop {
            match self.socket.read_text(timeout) {
                Ok(Some(text)) => {
                    let parsed: Value = match serde_json::from_str(&text) {
                        Ok(value) => value,
                        Err(_) => continue,
                    };
                    if parsed.get("id").and_then(Value::as_u64) == Some(id as u64) {
                        if let Some(error) = parsed.get("error") {
                            let detail = error
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("protocol error");
                            return Err(CdpError::failure(
                                "CDP_ERROR",
                                format!("{method}: {detail}"),
                            ));
                        }
                        return Ok(parsed.get("result").cloned().unwrap_or_else(|| json!({})));
                    }
                    if let Some(event_name) = parsed.get("method").and_then(Value::as_str) {
                        let event_params =
                            parsed.get("params").cloned().unwrap_or_else(|| json!({}));
                        self.emit(event_name, &event_params);
                    }
                }
                Ok(None) => {
                    return Err(CdpError::failure(
                        "CDP_CLOSED",
                        format!("{method}: the browser connection closed"),
                    ));
                }
                Err(error) if error.code == "TIMEOUT" => {
                    return Err(CdpError::failure(
                        "CDP_TIMEOUT",
                        format!("{method} timed out after {timeout} ms"),
                    ));
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub fn once(&mut self, method: &str, timeout_ms: Option<u64>) -> Result<Value, CdpError> {
        let timeout = timeout_ms.unwrap_or(15000);
        loop {
            match self.socket.read_text(timeout) {
                Ok(Some(text)) => {
                    let parsed: Value = match serde_json::from_str(&text) {
                        Ok(value) => value,
                        Err(_) => continue,
                    };
                    if let Some(event_name) = parsed.get("method").and_then(Value::as_str) {
                        let params = parsed.get("params").cloned().unwrap_or_else(|| json!({}));
                        if event_name == method {
                            return Ok(params);
                        }
                        self.emit(event_name, &params);
                    }
                }
                Ok(None) => {
                    return Err(CdpError::failure(
                        "CDP_CLOSED",
                        format!("{method}: the browser connection closed"),
                    ));
                }
                Err(error) if error.code == "TIMEOUT" => {
                    return Err(CdpError::failure(
                        "CDP_TIMEOUT",
                        format!("{method} did not fire within {timeout} ms"),
                    ));
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub fn close(&mut self) {
        self.socket.close();
    }
}
