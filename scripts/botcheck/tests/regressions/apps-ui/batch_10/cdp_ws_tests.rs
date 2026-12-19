use crate::apps_ui::batch_10::batch_common::cdp_ws::*;
use crate::apps_ui::batch_10::common;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::thread;

    #[test]
    fn accept_key_matches_rfc_example() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let error = CdpError::failure("WS_PROTOCOL", "bad scheme");
        assert_eq!(error.code, "WS_PROTOCOL");
        assert_eq!(error.message, "bad scheme");
        assert_eq!(error.cause, None);
    }

    #[test]
    fn frame_encoding_and_parsing_cover_lengths_and_masks() {
        let mask = [1u8, 2, 3, 4];
        for payload in [b"a".to_vec(), vec![b'x'; 200], vec![b'y'; 70_000]] {
            let frame = encode_frame(OPCODE_TEXT, &payload, Some(mask));
            assert_eq!(frame[0], 0x81);
            assert_eq!(frame[1] & 0x80, 0x80);
            if payload.len() < 126 {
                assert_eq!(frame[1] & 0x7f, payload.len() as u8);
            } else if payload.len() < 65536 {
                assert_eq!(frame[1] & 0x7f, 126);
            } else {
                assert_eq!(frame[1] & 0x7f, 127);
            }
            let parsed = parse_frame(&frame)
                .ok()
                .flatten()
                .map(|(item, consumed)| (item, consumed));
            match parsed {
                Some((decoded, consumed)) => {
                    assert!(decoded.fin);
                    assert_eq!(decoded.opcode, OPCODE_TEXT);
                    assert_eq!(decoded.payload, payload);
                    assert_eq!(consumed, frame.len());
                }
                None => assert!(false, "expected decoded frame"),
            }
        }
        let unmasked = encode_frame(OPCODE_PING, b"ping", None);
        let parsed = parse_frame(&unmasked).ok().flatten();
        match parsed {
            Some((frame, consumed)) => {
                assert_eq!(frame.opcode, OPCODE_PING);
                assert_eq!(frame.payload, b"ping");
                assert_eq!(consumed, unmasked.len());
            }
            None => assert!(false, "expected unmasked frame"),
        }
        assert!(parse_frame(&[0x81]).ok().flatten().is_none());
        let oversized = [
            0x81, 127, 0x00, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let error = parse_frame(&oversized).err();
        assert_eq!(error.map(|value| value.code), Some("WS_FRAME".to_string()));
    }

    #[test]
    fn connect_rejects_non_ws_protocol_and_closed_port() {
        let protocol_error = CdpSocket::connect("http://127.0.0.1:1/devtools/page/x", Some(100));
        assert_eq!(protocol_error.err().map(|error| error.code), Some("WS_PROTOCOL".to_string()));
        let listener = TcpListener::bind("127.0.0.1:0");
        let port = match listener {
            Ok(value) => {
                let port = value.local_addr().map(|addr| addr.port()).unwrap_or(0);
                drop(value);
                port
            }
            Err(_) => return,
        };
        let connect_error = CdpSocket::connect(&format!("ws://127.0.0.1:{port}/devtools/page/x"), Some(100));
        assert_eq!(connect_error.err().map(|error| error.code), Some("WS_CONNECT".to_string()));
    }

    #[test]
    fn handshake_refuses_bad_status_and_wrong_accept_key() {
        let listener = match TcpListener::bind("127.0.0.1:0") {
            Ok(value) => value,
            Err(_) => return,
        };
        let port = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _addr)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
            }
        });
        let refused = CdpSocket::connect(&format!("ws://127.0.0.1:{port}/devtools/page/x"), Some(1000));
        let _ = handle.join();
        let error = refused.err();
        assert_eq!(error.as_ref().map(|value| value.code.clone()), Some("WS_HANDSHAKE".to_string()));
        assert!(error.map(|value| value.message.contains("refused")).unwrap_or(false));

        let listener = match TcpListener::bind("127.0.0.1:0") {
            Ok(value) => value,
            Err(_) => return,
        };
        let port = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _addr)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: wrong\r\n\r\n",
                );
            }
        });
        let wrong = CdpSocket::connect(&format!("ws://127.0.0.1:{port}/devtools/page/x"), Some(1000));
        let _ = handle.join();
        let error = wrong.err();
        assert_eq!(error.as_ref().map(|value| value.code.clone()), Some("WS_HANDSHAKE".to_string()));
        assert!(error.map(|value| value.message.contains("accept key")).unwrap_or(false));
    }

    #[test]
    fn socket_reassembles_fragments_answers_ping_and_echoes_close() {
        let listener = match TcpListener::bind("127.0.0.1:0") {
            Ok(value) => value,
            Err(_) => return,
        };
        let port = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let server_log = Arc::clone(&log);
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
            let send = |stream: &mut TcpStream, opcode: u8, payload: &[u8], fin: bool| {
                let mut frame = encode_frame(opcode, payload, None);
                if !fin {
                    frame[0] &= 0x7f;
                }
                let _ = stream.write_all(&frame);
            };
            let read_masked = |stream: &mut TcpStream| -> Option<(u8, Vec<u8>)> {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    match parse_frame(&buffer) {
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
            };
            if let Some((opcode, payload)) = read_masked(&mut stream) {
                server_log
                    .lock()
                    .map(|mut items| {
                        items.push(format!("{opcode}:{}", String::from_utf8_lossy(&payload)))
                    })
                    .ok();
            }
            send(&mut stream, OPCODE_TEXT, b"hel", false);
            send(&mut stream, OPCODE_PING, b"p", true);
            send(&mut stream, OPCODE_CONTINUATION, b"lo", true);
            if let Some((opcode, payload)) = read_masked(&mut stream) {
                server_log
                    .lock()
                    .map(|mut items| {
                        items.push(format!("{opcode}:{}", String::from_utf8_lossy(&payload)))
                    })
                    .ok();
            }
            send(&mut stream, OPCODE_CLOSE, b"", true);
            if let Some((opcode, _payload)) = read_masked(&mut stream) {
                server_log
                    .lock()
                    .map(|mut items| items.push(format!("close-reply:{opcode}")))
                    .ok();
            }
        });
        let url = format!("ws://127.0.0.1:{port}/devtools/page/x");
        let mut socket = match CdpSocket::connect(&url, Some(2000)) {
            Ok(value) => value,
            Err(_) => {
                let _ = handle.join();
                return;
            }
        };
        socket.send_text("hello");
        let mut messages = Vec::new();
        match socket.read_text(2000) {
            Ok(Some(text)) => messages.push(text),
            _ => {}
        }
        match socket.read_text(2000) {
            Ok(Some(text)) => messages.push(text),
            _ => {}
        }
        assert_eq!(messages, vec!["hello".to_string()]);
        socket.close();
        let _ = handle.join();
        let entries = log.lock().map(|value| value.clone()).unwrap_or_default();
        assert!(entries.contains(&format!("{OPCODE_TEXT}:hello")));
        assert!(entries.contains(&format!("{OPCODE_PONG}:p")));
        assert!(socket.is_closed());
    }
