//! Port of botui/tests/lib/cdp_ws.cjs — raw RFC 6455 WebSocket client for CDP.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::apps_ui::batch_10::common;

pub const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
pub const OPCODE_CONTINUATION: u8 = 0x0;
pub const OPCODE_TEXT: u8 = 0x1;
pub const OPCODE_BINARY: u8 = 0x2;
pub const OPCODE_CLOSE: u8 = 0x8;
pub const OPCODE_PING: u8 = 0x9;
pub const OPCODE_PONG: u8 = 0xa;
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdpError {
    pub code: String,
    pub message: String,
    pub cause: Option<String>,
}

impl CdpError {
    pub fn failure(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            cause: None,
        }
    }

    pub fn with_cause(code: &str, message: impl Into<String>, cause: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            cause: Some(cause.into()),
        }
    }
}

pub fn accept_key(key: &str) -> String {
    common::base64_encode(&common::sha1(format!("{key}{WS_GUID}").as_bytes()))
}

pub struct Frame {
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

pub fn encode_frame(opcode: u8, payload: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
    let length = payload.len();
    let mut out = Vec::new();
    out.push(0x80 | (opcode & 0x0f));
    let mask_bit = if mask.is_some() { 0x80u8 } else { 0u8 };
    if length < 126 {
        out.push(mask_bit | (length as u8));
    } else if length < 65536 {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(length as u16).to_be_bytes());
    } else {
        out.push(mask_bit | 127);
        out.extend_from_slice(&(length as u64).to_be_bytes());
    }
    if let Some(mask_bytes) = mask {
        out.extend_from_slice(&mask_bytes);
        for (index, byte) in payload.iter().enumerate() {
            out.push(byte ^ mask_bytes[index & 3]);
        }
    } else {
        out.extend_from_slice(payload);
    }
    out
}

pub fn parse_frame(buffer: &[u8]) -> Result<Option<(Frame, usize)>, CdpError> {
    if buffer.len() < 2 {
        return Ok(None);
    }
    let first = buffer[0];
    let second = buffer[1];
    let fin = (first & 0x80) != 0;
    let opcode = first & 0x0f;
    let masked = (second & 0x80) != 0;
    let mut length = (second & 0x7f) as u64;
    let mut offset = 2usize;
    if length == 126 {
        if buffer.len() < 4 {
            return Ok(None);
        }
        length = u16::from_be_bytes([buffer[2], buffer[3]]) as u64;
        offset = 4;
    } else if length == 127 {
        if buffer.len() < 10 {
            return Ok(None);
        }
        let mut raw = [0u8; 8];
        raw.copy_from_slice(&buffer[2..10]);
        length = u64::from_be_bytes(raw);
        if length > MAX_SAFE_INTEGER {
            return Err(CdpError::failure(
                "WS_FRAME",
                "frame length exceeds the safe integer range",
            ));
        }
        offset = 10;
    }
    let mask_size = if masked { 4 } else { 0 };
    let length_usize = usize::try_from(length)
        .map_err(|_| CdpError::failure("WS_FRAME", "frame length is too large"))?;
    let total = offset
        .checked_add(mask_size)
        .and_then(|value| value.checked_add(length_usize))
        .ok_or_else(|| CdpError::failure("WS_FRAME", "frame length overflow"))?;
    if buffer.len() < total {
        return Ok(None);
    }
    let mask = if masked {
        Some([
            buffer[offset],
            buffer[offset + 1],
            buffer[offset + 2],
            buffer[offset + 3],
        ])
    } else {
        None
    };
    let payload_start = offset + mask_size;
    let mut payload = buffer[payload_start..payload_start + length_usize].to_vec();
    if let Some(mask_bytes) = mask {
        for (index, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask_bytes[index & 3];
        }
    }
    Ok(Some((
        Frame {
            fin,
            opcode,
            payload,
        },
        total,
    )))
}

pub struct CdpSocket {
    stream: TcpStream,
    buffer: Vec<u8>,
    fragments: Vec<u8>,
    fragment_opcode: u8,
    closed: bool,
}

impl CdpSocket {
    pub fn connect(url: &str, timeout_ms: Option<u64>) -> Result<Self, CdpError> {
        let timeout = timeout_ms.unwrap_or(5000);
        let parsed = common::parse_url(url, 80)
            .map_err(|message| CdpError::failure("WS_PROTOCOL", message))?;
        if parsed.scheme != "ws" {
            return Err(CdpError::failure(
                "WS_PROTOCOL",
                format!("unsupported CDP URL protocol: {}:", parsed.scheme),
            ));
        }
        let address = format!("{}:{}", parsed.host, parsed.port)
            .to_socket_addrs()
            .map_err(|error| CdpError::with_cause("WS_CONNECT", format!("cannot reach {url}"), error.to_string()))?
            .next()
            .ok_or_else(|| CdpError::failure("WS_CONNECT", format!("cannot reach {url}")))?;
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(timeout))
            .map_err(|error| CdpError::with_cause("WS_CONNECT", format!("cannot reach {url}"), error.to_string()))?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(timeout)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(timeout)));
        let key = common::base64_encode(&common::random_bytes(16));
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: {}:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            parsed.path, parsed.host, parsed.port, key
        );
        stream
            .write_all(request.as_bytes())
            .map_err(|error| CdpError::with_cause("WS_CONNECT", format!("cannot reach {url}"), error.to_string()))?;
        let mut handshake = Vec::new();
        let mut chunk = [0u8; 1024];
        let header_end = loop {
            if let Some(position) = common::find_bytes(&handshake, b"\r\n\r\n") {
                break position;
            }
            if handshake.len() > 65536 {
                return Err(CdpError::failure(
                    "WS_HANDSHAKE",
                    "WebSocket handshake response too large",
                ));
            }
            match stream.read(&mut chunk) {
                Ok(0) => {
                    return Err(CdpError::failure(
                        "WS_HANDSHAKE",
                        "WebSocket handshake closed early",
                    ));
                }
                Ok(count) => handshake.extend_from_slice(&chunk[..count]),
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Err(CdpError::failure(
                        "WS_TIMEOUT",
                        format!("WebSocket handshake with {url} timed out"),
                    ));
                }
                Err(error) => {
                    return Err(CdpError::with_cause(
                        "WS_CONNECT",
                        format!("cannot reach {url}"),
                        error.to_string(),
                    ));
                }
            }
        };
        let head = String::from_utf8_lossy(&handshake[..header_end]).to_string();
        let status = head.split("\r\n").next().unwrap_or("").to_string();
        if !status.contains(" 101 ") {
            return Err(CdpError::failure(
                "WS_HANDSHAKE",
                format!("WebSocket upgrade refused: {status}"),
            ));
        }
        let expected = accept_key(&key);
        let expected_line = format!("sec-websocket-accept: {}", expected.to_ascii_lowercase());
        if !head.to_ascii_lowercase().contains(&expected_line) {
            return Err(CdpError::failure(
                "WS_HANDSHAKE",
                "WebSocket handshake returned a wrong accept key",
            ));
        }
        let rest = handshake[header_end + 4..].to_vec();
        Ok(Self {
            stream,
            buffer: rest,
            fragments: Vec::new(),
            fragment_opcode: 0,
            closed: false,
        })
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn next_frame(&mut self) -> Result<Option<Frame>, CdpError> {
        match parse_frame(&self.buffer)? {
            Some((frame, consumed)) => {
                self.buffer.drain(..consumed);
                Ok(Some(frame))
            }
            None => Ok(None),
        }
    }

    pub fn raw(&mut self, opcode: u8, payload: &[u8]) {
        if self.closed {
            return;
        }
        let random = common::random_bytes(4);
        let mask = [random[0], random[1], random[2], random[3]];
        let frame = encode_frame(opcode, payload, Some(mask));
        let _ = self.stream.write_all(&frame);
    }

    pub fn send_text(&mut self, text: &str) {
        self.raw(OPCODE_TEXT, text.as_bytes());
    }

    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.raw(OPCODE_CLOSE, &[]);
        let _ = self.stream.shutdown(Shutdown::Both);
        self.closed = true;
    }

    pub fn try_next_text(&mut self) -> Result<Option<String>, CdpError> {
        loop {
            let frame = match self.next_frame()? {
                Some(frame) => frame,
                None => return Ok(None),
            };
            match frame.opcode {
                OPCODE_PING => self.raw(OPCODE_PONG, &frame.payload),
                OPCODE_PONG => continue,
                OPCODE_CLOSE => {
                    self.raw(OPCODE_CLOSE, &[]);
                    let _ = self.stream.shutdown(Shutdown::Both);
                    self.closed = true;
                    return Ok(None);
                }
                OPCODE_TEXT | OPCODE_CONTINUATION | OPCODE_BINARY => {
                    if frame.opcode != OPCODE_CONTINUATION {
                        self.fragment_opcode = frame.opcode;
                    }
                    self.fragments.extend_from_slice(&frame.payload);
                    if !frame.fin {
                        continue;
                    }
                    let payload = std::mem::take(&mut self.fragments);
                    if self.fragment_opcode == OPCODE_TEXT {
                        return Ok(Some(String::from_utf8_lossy(&payload).into_owned()));
                    }
                }
                _ => continue,
            }
        }
    }

    pub fn read_text(&mut self, timeout_ms: u64) -> Result<Option<String>, CdpError> {
        lets_continue(timeout_ms, self)
    }
}

fn lets_continue(timeout_ms: u64, socket: &mut CdpSocket) -> Result<Option<String>, CdpError> {
    let _ = socket
        .stream
        .set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(text) = socket.try_next_text()? {
            return Ok(Some(text));
        }
        if socket.closed {
            return Ok(None);
        }
        match socket.stream.read(&mut chunk) {
            Ok(0) => {
                socket.closed = true;
                return Ok(None);
            }
            Ok(count) => socket.buffer.extend_from_slice(&chunk[..count]),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(CdpError::failure("TIMEOUT", "socket read timed out"));
            }
            Err(_) => {
                socket.closed = true;
                return Ok(None);
            }
        }
    }
}

