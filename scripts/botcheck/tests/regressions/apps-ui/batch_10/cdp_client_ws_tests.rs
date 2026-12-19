use crate::apps_ui::batch_10::batch_common::cdp_client::*;
use crate::apps_ui::batch_10::batch_common::cdp_ws::{accept_key, encode_frame, parse_frame, OPCODE_CLOSE, OPCODE_PONG, OPCODE_TEXT};
use crate::apps_ui::batch_10::common;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
fn read_client_frame(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Option<(u8, Vec<u8>)> {
    let mut chunk = [0u8; 4096];
    loop {
        match parse_frame(buffer) {
            Ok(Some((frame, consumed))) => {
                buffer.drain(..consumed);
                return Some((frame.opcode, frame.payload));
            }
            Ok(None) => {}
            Err(_) => return None,
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
        }
    }
}

fn start_ws<F>(handler: F) -> Option<(u16, thread::JoinHandle<()>)>
where
    F: Fn(&Value, &mut TcpStream) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let handle = thread::spawn(move || {
        let Ok((mut stream, _addr)) = listener.accept() else { return; };
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while stream.read(&mut byte).unwrap_or(0) == 1 {
            request.push(byte[0]);
            if common::find_bytes(&request, b"\r\n\r\n").is_some() {
                break;
            }
        }
        let text = String::from_utf8_lossy(&request).to_string();
        let key = text
            .lines()
            .find_map(|line| line.strip_prefix("Sec-WebSocket-Key: "))
            .unwrap_or("")
            .trim()
            .to_string();
        let accept = accept_key(&key);
        let response = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        let _ = stream.write_all(response.as_bytes());
        let mut buffer = Vec::new();
        while let Some((opcode, payload)) = read_client_frame(&mut stream, &mut buffer) {
            if opcode == OPCODE_CLOSE {
                let _ = stream.write_all(&encode_frame(OPCODE_CLOSE, &[], None));
                break;
            }
            if opcode == OPCODE_PONG {
                continue;
            }
            if opcode != OPCODE_TEXT {
                continue;
            }
            let Ok(message) = serde_json::from_slice::<Value>(&payload) else { continue; };
            handler(&message, &mut stream);
        }
    });
    Some((port, handle))
}

#[test]
fn connection_dispatches_events_errors_timeouts_and_close() {
    let received = Arc::new(Mutex::new(Vec::<Value>::new()));
    let server_received = Arc::clone(&received);
    let Some((port, handle)) = start_ws(move |message, stream| {
        server_received.lock().map(|mut items| items.push(message.clone())).ok();
        let id = message.get("id").cloned().unwrap_or(json!(0));
        let method = message.get("method").and_then(Value::as_str).unwrap_or("");
        let send = |stream: &mut TcpStream, body: Value| {
            let text = body.to_string();
            let _ = stream.write_all(&encode_frame(OPCODE_TEXT, text.as_bytes(), None));
        };
        match method {
            "Runtime.evaluate" => {
                send(stream, json!({"method":"Runtime.consoleAPICalled","params":{"type":"log","counter":7}}));
                send(stream, json!({"id":id,"result":{"result":{"type":"string","value":"fake-eval"}}}));
            }
            "Noise.command" => {
                let _ = stream.write_all(&encode_frame(OPCODE_TEXT, b"not json", None));
                send(stream, json!({"id":id,"result":{"ok":true}}));
            }
            "Bad.command" => {
                send(stream, json!({"id":id,"error":{"message":"boom"}}));
            }
            "Trigger.event" => {
                send(stream, json!({"id":id,"result":{"ok":true}}));
                send(stream, json!({"method":"Page.loadEventFired","params":{"timestamp":1}}));
            }
            "Slow.command" => {
                thread::sleep(Duration::from_millis(180));
                send(stream, json!({"id":id,"result":{"late":true}}));
            }
            _ => send(stream, json!({"id":id,"result":{}})),
        }
    }) else {
        return;
    };
    let url = format!("ws://127.0.0.1:{port}/devtools/page/tab-1");
    let mut connection = match CdpConnection::connect(&url, Some(2000)) {
        Ok(value) => value,
        Err(error) => {
            let _ = handle.join();
            assert!(false, "connect failed: {} {}", error.code, error.message);
            return;
        }
    };
    let events = Arc::new(Mutex::new(Vec::<Value>::new()));
    let event_sink = Arc::clone(&events);
    connection.on(
        "Runtime.consoleAPICalled",
        Box::new(move |params: &Value| {
            event_sink.lock().map(|mut items| items.push(params.clone())).ok();
        }),
    );
    match connection.send("Runtime.evaluate", json!({"expression":"1+1"}), Some(2000)) {
        Ok(value) => assert_eq!(
            value.pointer("/result/value").and_then(Value::as_str),
            Some("fake-eval")
        ),
        Err(error) => assert!(false, "evaluate failed: {} {}", error.code, error.message),
    }
    let observed = events.lock().map(|value| value.clone()).unwrap_or_default();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed.first().and_then(|value| value.get("counter")).and_then(Value::as_u64), Some(7));

    match connection.send("Noise.command", json!({}), Some(2000)) {
        Ok(value) => assert_eq!(value.get("ok").and_then(Value::as_bool), Some(true)),
        Err(error) => assert!(false, "invalid JSON frame should be ignored: {}", error.message),
    }
    match connection.send("Bad.command", json!({}), Some(2000)) {
        Ok(_) => assert!(false, "protocol error must fail"),
        Err(error) => {
            assert_eq!(error.code, "CDP_ERROR");
            assert_eq!(error.message, "Bad.command: boom");
        }
    }
    match connection.send("Trigger.event", json!({}), Some(2000)) {
        Ok(_) => {}
        Err(error) => assert!(false, "trigger failed: {}", error.message),
    }
    match connection.once("Page.loadEventFired", Some(1000)) {
        Ok(params) => assert_eq!(params.get("timestamp").and_then(Value::as_u64), Some(1)),
        Err(error) => assert!(false, "once failed: {} {}", error.code, error.message),
    }
    match connection.once("Page.unknown", Some(50)) {
        Ok(_) => assert!(false, "missing event must time out"),
        Err(error) => {
            assert_eq!(error.code, "CDP_TIMEOUT");
            assert_eq!(error.message, "Page.unknown did not fire within 50 ms");
        }
    }
    match connection.send("Slow.command", json!({}), Some(50)) {
        Ok(_) => assert!(false, "slow command must time out"),
        Err(error) => {
            assert_eq!(error.code, "CDP_TIMEOUT");
            assert_eq!(error.message, "Slow.command timed out after 50 ms");
        }
    }
    connection.close();
    match connection.send("After.close", json!({}), Some(100)) {
        Ok(_) => assert!(false, "closed connection must reject"),
        Err(error) => {
            assert_eq!(error.code, "CDP_CLOSED");
            assert_eq!(error.message, "After.close: the browser connection is closed");
        }
    }
    let _ = handle.join();
    let methods = received
        .lock()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("method").and_then(Value::as_str).map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert!(methods.contains(&"Runtime.evaluate".to_string()));
    assert!(methods.contains(&"Bad.command".to_string()));
}
