//! Fake duplex peer (`test_peer.py`).

use crate::util::send_line;
use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::{BufRead, Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

fn put(bytes: &[u8]) -> Result<(), String> {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    out.write_all(bytes).map_err(|error| error.to_string())?;
    out.write_all(b"\n").map_err(|error| error.to_string())?;
    out.flush().map_err(|error| error.to_string())
}

fn beat(path: &str) {
    loop {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(b"x");
            let _ = file.flush();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn beat_worker(path: &str) -> i32 {
    beat(path);
    0
}

fn trim_line(mut bytes: &[u8]) -> &[u8] {
    while let Some(last) = bytes.last() {
        if *last == b'\r' || *last == b'\n' {
            bytes = &bytes[..bytes.len() - 1];
        } else {
            break;
        }
    }
    bytes
}

pub fn run(mode: &str, arg: &str) -> i32 {
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    match mode {
        "echo" => {
            let mut buffer: Vec<u8> = Vec::new();
            loop {
                buffer.clear();
                match reader.read_until(b'\n', &mut buffer) {
                    Ok(0) => break,
                    Ok(_) => {
                        let trimmed = trim_line(&buffer);
                        let mut line = b"ECHO ".to_vec();
                        line.extend_from_slice(trimmed);
                        if let Err(error) = put(&line) {
                            eprintln!("{error}");
                            return 1;
                        }
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        return 1;
                    }
                }
            }
            let stderr = std::io::stderr();
            let mut lock = stderr.lock();
            let _ = lock.write_all(b"peer: stdin closed\n");
            let _ = lock.flush();
            0
        }
        "exit3" => {
            let stderr = std::io::stderr();
            let mut lock = stderr.lock();
            let _ = lock.write_all(b"peer: failing on purpose\n");
            let _ = lock.flush();
            if let Err(error) = put(b"bye") {
                eprintln!("{error}");
                return 1;
            }
            3
        }
        "big" => {
            let length: usize = match arg.trim().parse::<usize>() {
                Ok(value) => value,
                Err(error) => {
                    eprintln!("invalid literal for int(): {error}");
                    return 1;
                }
            };
            let payload = vec![b'a'; length];
            if let Err(error) = put(&payload) {
                eprintln!("{error}");
                return 1;
            }
            let mut sink = Vec::new();
            let _ = reader.read_to_end(&mut sink);
            0
        }
        "stubborn" => {
            let path = arg.to_string();
            let spawn = std::thread::Builder::new().spawn(move || beat(&path));
            if spawn.is_err() {
                return 1;
            }
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(arg) {
                let _ = file.write_all(b"x");
                let _ = file.flush();
            }
            if let Err(error) = put(b"ready") {
                eprintln!("{error}");
                return 1;
            }
            let mut sink = Vec::new();
            let _ = reader.read_to_end(&mut sink);
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        "tree" => {
            let current = match std::env::current_exe() {
                Ok(path) => path,
                Err(error) => {
                    eprintln!("{error}");
                    return 1;
                }
            };
            let child = Command::new(current)
                .arg("__duplex-beat")
                .arg(arg)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if child.is_err() {
                return 1;
            }
            if let Err(error) = put(b"ready") {
                eprintln!("{error}");
                return 1;
            }
            let mut sink = Vec::new();
            let _ = reader.read_to_end(&mut sink);
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        "rpc" => {
            loop {
                let mut line: Vec<u8> = Vec::new();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) => {
                        eprintln!("{error}");
                        return 1;
                    }
                }
                let message: Value = match serde_json::from_slice(&line) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("{error}");
                        return 1;
                    }
                };
                let method = message.get("method").filter(|value| !value.is_null());
                let rid = message.get("id").filter(|value| !value.is_null());
                let (Some(method), Some(rid)) = (method, rid) else {
                    continue;
                };
                let params = message.get("params").cloned().unwrap_or(Value::Null);
                let method_text = method.as_str().unwrap_or("");
                let result = match method_text {
                    "echo" => send_line(&json!({"id": rid, "result": params})),
                    "fail" => send_line(&json!({
                        "id": rid,
                        "error": {"code": -32000, "message": "nope", "data": params},
                    })),
                    "notify3" => {
                        let mut outcome = Ok(());
                        for n in 0..3 {
                            outcome = send_line(&json!({"method": "tick", "params": {"n": n}}));
                            if outcome.is_err() {
                                break;
                            }
                        }
                        if outcome.is_ok() {
                            outcome = send_line(&json!({"id": rid, "result": "done"}));
                        }
                        outcome
                    }
                    "ask" => {
                        let requested_method = params
                            .get("method")
                            .cloned()
                            .unwrap_or(Value::Null);
                        let sent = send_line(&json!({
                            "jsonrpc": "2.0",
                            "id": "s-1",
                            "method": requested_method,
                            "params": {"q": "ação"},
                        }));
                        if let Err(error) = sent {
                            Err(error)
                        } else {
                            let mut response_line: Vec<u8> = Vec::new();
                            match reader.read_until(b'\n', &mut response_line) {
                                Ok(0) => Err("unexpected end of input".to_string()),
                                Ok(_) => match serde_json::from_slice::<Value>(&response_line) {
                                    Ok(response) => {
                                        send_line(&json!({"id": rid, "result": response}))
                                    }
                                    Err(error) => Err(error.to_string()),
                                },
                                Err(error) => Err(error.to_string()),
                            }
                        }
                    }
                    "die" => return 5,
                    _ => Ok(()),
                };
                if let Err(error) = result {
                    eprintln!("{error}");
                    return 1;
                }
            }
            0
        }
        _ => 0,
    }
}
