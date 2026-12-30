//! Port of the content, catalog, release, bulletin and i18n scripts.
//!
//! Subcommand names are the Python script stems; each keeps that script's CLI
//! flags, exit codes and output. The repository root is resolved from
//! `CARGO_MANIFEST_DIR` (`scripts/botcheck/../..`).

#![allow(dead_code)]

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

type R<T> = Result<T, String>;

fn root() -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match fs::canonicalize(&p) {
        Ok(v) => v,
        Err(_) => p,
    }
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn read_lossy(path: &Path, replace: bool) -> R<String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if replace {
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    } else {
        match String::from_utf8(bytes) {
            Ok(s) => Ok(s),
            Err(e) => Ok(String::from_utf8_lossy(e.as_bytes()).into_owned()),
        }
    }
}

fn read_utf8(path: &Path) -> R<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_ignore(path: &Path) -> R<String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = String::new();
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
    }
    Ok(out)
}

fn read_replace(path: &Path) -> R<String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn posix(path: &Path) -> String {
    let mut parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::RootDir => parts.push(String::new()),
            Component::CurDir => {}
            Component::ParentDir => parts.push("..".to_string()),
            Component::Normal(v) => parts.push(v.to_string_lossy().into_owned()),
            Component::Prefix(v) => parts.push(v.as_os_str().to_string_lossy().into_owned()),
        }
    }
    if parts.first().is_some_and(|s| s.is_empty()) {
        format!("/{}", parts[1..].join("/"))
    } else {
        parts.join("/")
    }
}

fn rel_posix(path: &Path, base: &Path) -> String {
    match path.strip_prefix(base) {
        Ok(p) => posix(p),
        Err(_) => posix(path),
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = fs::read_dir(&cur) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| posix(a).cmp(&posix(b)));
    out
}

fn list_dir_files(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() && p.file_name().and_then(|s| s.to_str()).is_some_and(|n| n.ends_with(suffix)) {
            out.push(p);
        }
    }
    out.sort_by(|a, b| posix(a).cmp(&posix(b)));
    out
}

fn re(pattern: &str) -> R<Regex> {
    Regex::new(pattern).map_err(|e| format!("regex {pattern}: {e}"))
}

fn re_find_all<'a>(rx: &Regex, text: &'a str) -> Vec<Vec<&'a str>> {
    rx.captures_iter(text)
        .map(|c| (0..c.len()).map(|i| c.get(i).map_or("", |m| m.as_str())).collect())
        .collect()
}

fn re_groups<'a>(rx: &Regex, text: &'a str) -> Vec<&'a str> {
    rx.find_iter(text).map(|m| m.as_str()).collect()
}

fn write_file(path: &Path, content: &str) -> R<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::write(path, content).map_err(|e| format!("{}: {e}", path.display()))
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;
    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = if i < 16 {
                ((b & c) | ((!b) & d), i)
            } else if i < 32 {
                ((d & b) | ((!d) & c), (5 * i + 1) % 16)
            } else if i < 48 {
                (b ^ c ^ d, (3 * i + 5) % 16)
            } else {
                (c ^ (b | (!d)), (7 * i) % 16)
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]).rotate_left(S[i]),
            );
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

fn hex_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 15) as usize] as char);
    }
    s
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

// ─── ordered JSON (Python json compatible) ──────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
enum JVal {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<JVal>),
    Obj(Vec<(String, JVal)>),
}

impl JVal {
    fn get(&self, key: &str) -> Option<&JVal> {
        match self {
            JVal::Obj(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            JVal::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            JVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_i64(&self) -> Option<i64> {
        match self {
            JVal::Num(s) => s.parse::<i64>().ok(),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&Vec<JVal>> {
        match self {
            JVal::Arr(a) => Some(a),
            _ => None,
        }
    }
    fn as_obj(&self) -> Option<&Vec<(String, JVal)>> {
        match self {
            JVal::Obj(o) => Some(o),
            _ => None,
        }
    }
    fn s(v: &str) -> JVal {
        JVal::Str(v.to_string())
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(text: &'a str) -> Self {
        Self { bytes: text.as_bytes(), pos: 0 }
    }
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }
    fn parse(&mut self) -> R<JVal> {
        self.skip_ws();
        let v = self.value()?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err("extra data".to_string());
        }
        Ok(v)
    }
    fn value(&mut self) -> R<JVal> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return Err("unexpected end of JSON".to_string());
        }
        match self.bytes[self.pos] {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Ok(JVal::Str(self.string()?)),
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Ok(JVal::Bool(true))
                } else {
                    Err("invalid literal".to_string())
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Ok(JVal::Bool(false))
                } else {
                    Err("invalid literal".to_string())
                }
            }
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok(JVal::Null)
                } else {
                    Err("invalid literal".to_string())
                }
            }
            _ => self.number(),
        }
    }
    fn object(&mut self) -> R<JVal> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'}' {
            self.pos += 1;
            return Ok(JVal::Obj(items));
        }
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'"' {
                return Err("expected object key".to_string());
            }
            let key = self.string()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b':' {
                return Err("expected ':'".to_string());
            }
            self.pos += 1;
            let val = self.value()?;
            items.push((key, val));
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return Err("unterminated object".to_string());
            }
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Ok(JVal::Obj(items));
                }
                _ => return Err("expected ',' or '}'".to_string()),
            }
        }
    }
    fn array(&mut self) -> R<JVal> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b']' {
            self.pos += 1;
            return Ok(JVal::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return Err("unterminated array".to_string());
            }
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Ok(JVal::Arr(items));
                }
                _ => return Err("expected ',' or ']'".to_string()),
            }
        }
    }
    fn string(&mut self) -> R<String> {
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return Err("bad escape".to_string());
                }
                let e = self.bytes[self.pos];
                self.pos += 1;
                match e {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.hex4()?;
                        let ch = if (0xd800..0xdc00).contains(&code)
                            && self.pos + 6 <= self.bytes.len()
                            && self.bytes[self.pos] == b'\\'
                            && self.bytes[self.pos + 1] == b'u'
                        {
                            self.pos += 2;
                            let low = self.hex4()?;
                            let c = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                            char::from_u32(c).unwrap_or('\u{fffd}')
                        } else {
                            char::from_u32(code).unwrap_or('\u{fffd}')
                        };
                        out.push(ch);
                    }
                    _ => return Err("bad escape".to_string()),
                }
            } else {
                let rest = std::str::from_utf8(&self.bytes[self.pos..]).map_err(err)?;
                let ch = rest.chars().next().ok_or_else(|| "bad utf8".to_string())?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated string".to_string())
    }
    fn hex4(&mut self) -> R<u32> {
        if self.pos + 4 > self.bytes.len() {
            return Err("bad \\u escape".to_string());
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]).map_err(err)?;
        self.pos += 4;
        u32::from_str_radix(s, 16).map_err(err)
    }
    fn number(&mut self) -> R<JVal> {
        let start = self.pos;
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'-' | b'+' | b'0'..=b'9' | b'.' | b'e' | b'E')
        {
            self.pos += 1;
        }
        if start == self.pos {
            return Err("invalid JSON value".to_string());
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(err)?;
        if s.parse::<f64>().is_err() {
            return Err("invalid number".to_string());
        }
        Ok(JVal::Num(s.to_string()))
    }
}

fn parse_json(text: &str) -> R<JVal> {
    JsonParser::new(text).parse()
}

fn json_escape(s: &str, ensure_ascii: bool) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ensure_ascii && (c as u32) > 0x7f => {
                let cp = c as u32;
                if cp <= 0xffff {
                    out.push_str(&format!("\\u{:04x}", cp));
                } else {
                    let v = cp - 0x10000;
                    let hi = 0xd800 + (v >> 10);
                    let lo = 0xdc00 + (v & 0x3ff);
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", hi, lo));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_to_string(v: &JVal, indent: Option<usize>, ensure_ascii: bool, sort_keys: bool) -> String {
    fn val(v: &JVal, level: usize, indent: Option<usize>, ensure_ascii: bool, sort_keys: bool) -> String {
        match v {
            JVal::Null => "null".to_string(),
            JVal::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            JVal::Num(n) => n.clone(),
            JVal::Str(s) => json_escape(s, ensure_ascii),
            JVal::Arr(items) => {
                if items.is_empty() {
                    return "[]".to_string();
                }
                match indent {
                    None => {
                        let parts: Vec<String> = items.iter().map(|x| val(x, level, indent, ensure_ascii, sort_keys)).collect();
                        format!("[{}]", parts.join(", "))
                    }
                    Some(step) => {
                        let pad = " ".repeat((level + 1) * step);
                        let pad_end = " ".repeat(level * step);
                        let parts: Vec<String> = items
                            .iter()
                            .map(|x| format!("{pad}{}", val(x, level + 1, indent, ensure_ascii, sort_keys)))
                            .collect();
                        format!("[\n{}\n{}]", parts.join(",\n"), pad_end)
                    }
                }
            }
            JVal::Obj(items) => {
                if items.is_empty() {
                    return "{}".to_string();
                }
                let mut ordered: Vec<&(String, JVal)> = items.iter().collect();
                if sort_keys {
                    ordered.sort_by(|a, b| a.0.cmp(&b.0));
                }
                match indent {
                    None => {
                        let parts: Vec<String> = ordered
                            .iter()
                            .map(|(k, x)| format!("{}: {}", json_escape(k, ensure_ascii), val(x, level, indent, ensure_ascii, sort_keys)))
                            .collect();
                        format!("{{{}}}", parts.join(", "))
                    }
                    Some(step) => {
                        let pad = " ".repeat((level + 1) * step);
                        let pad_end = " ".repeat(level * step);
                        let parts: Vec<String> = ordered
                            .iter()
                            .map(|(k, x)| {
                                format!(
                                    "{pad}{}: {}",
                                    json_escape(k, ensure_ascii),
                                    val(x, level + 1, indent, ensure_ascii, sort_keys)
                                )
                            })
                            .collect();
                        format!("{{\n{}\n{}}}", parts.join(",\n"), pad_end)
                    }
                }
            }
        }
    }
    val(v, 0, indent, ensure_ascii, sort_keys)
}

fn json_eq(a: &JVal, b: &JVal) -> bool {
    match (a, b) {
        (JVal::Null, JVal::Null) => true,
        (JVal::Bool(x), JVal::Bool(y)) => x == y,
        (JVal::Num(x), JVal::Num(y)) => x == y,
        (JVal::Str(x), JVal::Str(y)) => x == y,
        (JVal::Arr(x), JVal::Arr(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| json_eq(a, b)),
        (JVal::Obj(x), JVal::Obj(y)) => {
            x.len() == y.len()
                && x.iter().all(|(k, v)| y.iter().find(|(k2, _)| k2 == k).is_some_and(|(_, v2)| json_eq(v, v2)))
        }
        _ => false,
    }
}

fn py_repr_jval(v: &JVal) -> String {
    match v {
        JVal::Null => "None".to_string(),
        JVal::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        JVal::Num(n) => n.clone(),
        JVal::Str(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
        JVal::Arr(items) => format!("[{}]", items.iter().map(py_repr_jval).collect::<Vec<_>>().join(", ")),
        JVal::Obj(items) => format!(
            "{{{}}}",
            items
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr_jval(&JVal::Str(k.clone())), py_repr_jval(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

// ─── catalog_common + connector/skills/catalog generators ───────────────────

mod catalog {
    use super::*;

    const CONN_BEGIN: &str = "<!-- BEGIN GENERATED CONNECTOR CATALOG -->";
    const CONN_END: &str = "<!-- END GENERATED CONNECTOR CATALOG -->";
    const SKILL_BEGIN: &str = "<!-- BEGIN GENERATED SKILLS CATALOG -->";
    const SKILL_END: &str = "<!-- END GENERATED SKILLS CATALOG -->";
    const MAX_PAGE_LINES: usize = 400;
    const TOC_TITLE: &str = "## Table of Contents";
    const TOC_MIN_WORDS: usize = 2000;
    const TOC_MIN_HEADINGS: usize = 3;

    fn cell(text: &str) -> String {
        text.replace('|', "\\|").replace('\n', " ").trim().to_string()
    }

    fn anchor(text: &str) -> String {
        let Ok(rx) = re(r"[^\w\s-]") else { return text.to_lowercase() };
        let slug = rx.replace_all(&text.to_lowercase(), "").trim().to_string();
        let Ok(rx2) = re(r"\s+") else { return slug };
        rx2.replace_all(&slug, "-").into_owned()
    }

    fn heading_id(title: &str) -> String {
        let mut kept = String::new();
        for ch in title.to_lowercase().chars() {
            if ch.is_alphanumeric() || ch == '_' || ch == '-' || ch == ' ' {
                kept.push(ch);
            }
        }
        kept.replace(' ', "-")
    }

    fn sections(body: &str) -> Vec<(usize, String, String)> {
        let mut found = Vec::new();
        let mut fenced = false;
        let Ok(rx) = re(r"^(##|###)\s+(.+?)\s*$") else { return found };
        for line in body.lines() {
            if line.starts_with("```") {
                fenced = !fenced;
            } else if !fenced {
                if let Some(c) = rx.captures(line) {
                    let level = c.get(1).map_or("", |m| m.as_str()).len();
                    let title = c.get(2).map_or("", |m| m.as_str()).to_string();
                    let slug = heading_id(&title);
                    found.push((level, title, slug));
                }
            }
        }
        found
    }

    pub(super) fn insert_toc(body: &str) -> String {
        if body.contains(TOC_TITLE) || body.split_whitespace().count() <= TOC_MIN_WORDS {
            return body.to_string();
        }
        let headings = sections(body);
        if headings.len() < TOC_MIN_HEADINGS {
            return body.to_string();
        }
        let lines: Vec<&str> = body.lines().collect();
        let mut insert_at = lines.len();
        let mut fenced = false;
        let Ok(head_rx) = re(r"^#{2,3} ") else { return body.to_string() };
        for (index, line) in lines.iter().enumerate() {
            if line.starts_with("```") {
                fenced = !fenced;
            } else if !fenced && head_rx.is_match(line) {
                insert_at = index;
                break;
            }
        }
        let mut block: Vec<String> = vec![TOC_TITLE.to_string(), String::new()];
        let nested = headings.iter().any(|(level, _, _)| *level == 2);
        for (level, title, slug) in &headings {
            let indent = if nested && *level == 3 { "  " } else { "" };
            block.push(format!("{indent}- [{title}](#{slug})"));
        }
        block.push(String::new());
        let tail = if body.ends_with('\n') { "\n" } else { "" };
        let mut combined: Vec<String> = Vec::new();
        combined.extend(lines[..insert_at].iter().map(|s| (*s).to_string()));
        combined.extend(block);
        combined.extend(lines[insert_at..].iter().map(|s| (*s).to_string()));
        format!("{}{}", combined.join("\n"), tail)
    }

    fn update_summary(current: &str, block: &str, begin: &str, end: &str, anchor_line: &str) -> String {
        if let (Some(start), Some(end_pos)) = (current.find(begin), current.find(end)) {
            let stop = end_pos + end.len() + 1;
            let stop = stop.min(current.len());
            let mut out = String::new();
            out.push_str(&current[..start]);
            out.push_str(block);
            out.push_str(&current[stop..]);
            return out;
        }
        let marker = format!("{anchor_line}\n");
        if !current.contains(&marker) {
            return format!("{current}\n{block}");
        }
        let replacement = format!("{marker}{block}");
        current.replacen(&marker, &replacement, 1)
    }

    // ── connector catalog ──
    #[derive(Clone, Default)]
    struct AuthProfile {
        method: String,
        fields: Vec<(String, bool)>,
        least_privilege: String,
    }

    #[derive(Clone, Default)]
    struct Provider {
        slug: String,
        name: String,
        category: String,
        strategy: String,
        planned: bool,
        priority: String,
        module: String,
        docs: String,
        auth: String,
        actions: String,
        llm_available: bool,
        source: String,
        action_list: Vec<(String, String, String)>,
        implemented: usize,
        status: String,
        auth_profile: AuthProfile,
        page: String,
    }

    fn category_order() -> Vec<&'static str> {
        vec![
            "featured", "llm", "productivity", "developer", "startups",
            "small_business", "finance", "banking", "social_messaging", "lifestyle",
        ]
    }

    fn category_title(cat: &str) -> String {
        match cat {
            "featured" => "Featured",
            "llm" => "LLM Providers",
            "productivity" => "Productivity",
            "developer" => "Developer",
            "startups" => "Startups",
            "small_business" => "Small Business",
            "finance" => "Finance",
            "banking" => "Banking",
            "social_messaging" => "Social & Messaging",
            "lifestyle" => "Lifestyle",
            other => other,
        }
        .to_string()
    }

    fn strategy_label(s: &str) -> String {
        match s {
            "integrate" => "Integrate",
            "improve" => "Improve",
            "new_app" => "New app",
            "verify" => "Verify",
            other => other,
        }
        .to_string()
    }

    fn auth_label(method: &str) -> String {
        match method {
            "oauth2" => "OAuth 2.0",
            "api_key" => "API key",
            "basic" => "Basic",
            "token" => "Token",
            "protocol" => "Protocol",
            "access_key" => "Access key",
            "unknown" => "Unknown",
            "unsupported" => "Unsupported",
            other => other,
        }
        .to_string()
    }

    fn snake(variant: &str) -> String {
        match variant {
            "OAuth2" => "oauth2".to_string(),
            "ApiKey" => "api_key".to_string(),
            "Basic" => "basic".to_string(),
            "Token" => "token".to_string(),
            "Protocol" => "protocol".to_string(),
            "AccessKey" => "access_key".to_string(),
            "Unknown" => "unknown".to_string(),
            "Unsupported" => "unsupported".to_string(),
            other => other.to_lowercase(),
        }
    }

    fn catalog_dir() -> PathBuf {
        root().join("botserver/src/apps/integration_catalog")
    }
    fn adapters_dir() -> PathBuf {
        root().join("botserver/crates/botintegrations/src/providers")
    }
    fn skills_dir() -> PathBuf {
        root().join("botskills")
    }
    fn book_dir() -> PathBuf {
        root().join("botbook/src")
    }
    fn conn_dir() -> PathBuf {
        book_dir().join("06-channels/connectors")
    }
    fn skills_page() -> PathBuf {
        book_dir().join("13-ai-os/skills-catalog.md")
    }
    fn summary_path() -> PathBuf {
        book_dir().join("SUMMARY.md")
    }

    fn parse_providers() -> R<Vec<Provider>> {
        let call_rx = re(r#"provider\(\s*""#)?;
        let head_rx = re(r#"^provider\(\s*"([a-z0-9_-]+)",\s*"([^"]+)""#)?;
        let cat_rx = re(r"category: Category::(\w+)")?;
        let strat_rx = re(r"strategy: Strategy::(\w+)")?;
        let prio_rx = re(r"priority: Priority::(\w+)")?;
        let mod_rx = re(r#"module: Some\("([^"]+)"\)"#)?;
        let docs_rx = re(r#"official_docs: Some\("([^"]+)"\)"#)?;
        let auth_rx = re(r"auth: &(\w+)")?;
        let actions_rx = re(r"actions: (\w+)")?;
        let mut providers = Vec::new();
        let providers_dir = catalog_dir().join("providers");
        for path in list_dir_files(&providers_dir, ".rs") {
            let text = read_replace(&path)?;
            let starts: Vec<usize> = call_rx.find_iter(&text).map(|m| m.start()).collect();
            for (index, start) in starts.iter().enumerate() {
                let end = if index + 1 < starts.len() { starts[index + 1] } else { text.len() };
                let chunk = &text[*start..end];
                let Some(head) = head_rx.captures(chunk) else { continue };
                let slug = head.get(1).map_or("", |m| m.as_str()).to_string();
                let name = head.get(2).map_or("", |m| m.as_str()).to_string();
                let category = cat_rx.captures(chunk).map_or("Unknown".to_string(), |c| c.get(1).map_or("Unknown", |m| m.as_str()).to_lowercase())
                    .replace("smallbusiness", "small_business").replace("socialmessaging", "social_messaging");
                let strategy = strat_rx.captures(chunk).map_or("Unknown".to_string(), |c| c.get(1).map_or("Unknown", |m| m.as_str()).to_string())
                    .replace("NewApp", "new_app").to_lowercase();
                let priority = prio_rx.captures(chunk).map_or("?".to_string(), |c| c.get(1).map_or("?", |m| m.as_str()).to_lowercase());
                let module = mod_rx.captures(chunk).map_or(String::new(), |c| c.get(1).map_or("", |m| m.as_str()).to_string());
                let docs = docs_rx.captures(chunk).map_or(String::new(), |c| c.get(1).map_or("", |m| m.as_str()).to_string());
                let auth = auth_rx.captures(chunk).map_or("UNKNOWN".to_string(), |c| c.get(1).map_or("UNKNOWN", |m| m.as_str()).to_string());
                let actions = actions_rx.captures(chunk).map_or(String::new(), |c| c.get(1).map_or("", |m| m.as_str()).to_string());
                let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                providers.push(Provider {
                    slug,
                    name,
                    category,
                    strategy,
                    planned: chunk.contains("planned: true"),
                    priority,
                    module,
                    docs,
                    auth,
                    actions,
                    llm_available: chunk.contains("llm_available: true"),
                    source: format!("botserver/src/apps/integration_catalog/providers/{fname}"),
                    ..Default::default()
                });
            }
        }
        Ok(providers)
    }

    fn parse_auth() -> R<BTreeMap<String, AuthProfile>> {
        let text = read_replace(&catalog_dir().join("auth.rs"))?;
        let set_rx = re(r"(?s)(?:const|static) (\w+): &\[AuthField\] = &\[(.*?)\n\];")?;
        let field_rx = re(r#"field\(\s*"([^"]+)",\s*"[^"]*",\s*InputType::\w+,\s*(true|false),\s*(true|false)"#)?;
        let mut field_sets: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
        for c in set_rx.captures_iter(&text) {
            let name = c.get(1).map_or("", |m| m.as_str()).to_string();
            let body = c.get(2).map_or("", |m| m.as_str());
            let fields = field_rx
                .captures_iter(body)
                .map(|f| (
                    f.get(1).map_or("", |m| m.as_str()).to_string(),
                    f.get(3).is_some_and(|m| m.as_str() == "true"),
                ))
                .collect();
            field_sets.insert(name, fields);
        }
        let prof_rx = re(r"(?s)static (\w+): AuthProfile = AuthProfile \{(.*?)\n\};")?;
        let method_rx = re(r"method: AuthMethod::(\w+)")?;
        let fields_rx = re(r"fields: (\w+)")?;
        let least_rx = re(r#"least_privilege: "((?:[^"\\]|\\.)*)""#)?;
        let mut profiles = BTreeMap::new();
        for c in prof_rx.captures_iter(&text) {
            let name = c.get(1).map_or("", |m| m.as_str()).to_string();
            let body = c.get(2).map_or("", |m| m.as_str());
            let method = method_rx.captures(body).map_or("unknown".to_string(), |m| snake(m.get(1).map_or("unknown", |x| x.as_str())));
            let fields = fields_rx
                .captures(body)
                .and_then(|m| field_sets.get(m.get(1).map_or("", |x| x.as_str())).cloned())
                .unwrap_or_default();
            let least_privilege = least_rx.captures(body).map_or(String::new(), |m| m.get(1).map_or("", |x| x.as_str()).to_string());
            profiles.insert(name, AuthProfile { method, fields, least_privilege });
        }
        Ok(profiles)
    }

    fn parse_actions() -> R<BTreeMap<String, Vec<(String, String, String)>>> {
        let set_rx = re(r"(?s)const (\w+): &\[ActionTemplate\] = &\[(.*?)\n\];")?;
        let act_rx = re(r#"\b(read|write|destructive)\(\s*"([^"]+)",\s*"([^"]+)""#)?;
        let mut sets = BTreeMap::new();
        for path in list_dir_files(&catalog_dir().join("actions"), ".rs") {
            let text = read_replace(&path)?;
            for c in set_rx.captures_iter(&text) {
                let name = c.get(1).map_or("", |m| m.as_str()).to_string();
                let body = c.get(2).map_or("", |m| m.as_str());
                let mut list = Vec::new();
                for a in act_rx.captures_iter(body) {
                    let kind = a.get(1).map_or("read", |m| m.as_str());
                    let risk = match kind { "write" => "medium", "destructive" => "high", _ => "low" };
                    list.push((
                        a.get(2).map_or("", |m| m.as_str()).to_string(),
                        a.get(3).map_or("", |m| m.as_str()).to_string(),
                        risk.to_string(),
                    ));
                }
                sets.insert(name, list);
            }
        }
        Ok(sets)
    }

    fn string_list(text: &str, name: &str) -> R<Vec<String>> {
        let pattern = format!(r#"(?s)const {name}: &\[&str\] = &\[(.*?)\];"#);
        let rx = re(&pattern)?;
        let Some(c) = rx.captures(text) else { return Ok(Vec::new()) };
        let body = c.get(1).map_or("", |m| m.as_str());
        let str_rx = re(r#""([^"]+)""#)?;
        Ok(str_rx.find_iter(body).map(|m| m.as_str().trim_matches('"').to_string()).collect())
    }

    fn parse_adapters() -> R<BTreeMap<String, BTreeSet<String>>> {
        let spec_rx = re(r"(?s)pub const (\w+_SPEC): ProviderSpec = ProviderSpec \{(.*?)\n\};")?;
        let slug_rx = re(r#"slug:\s*"([a-z0-9_-]+)""#)?;
        let keys_rx = re(r"action_keys:\s*(\w+)")?;
        let provider_rx = re(r#"fn provider\(&self\) -> &'static str \{\s*"([a-z0-9_-]+)""#)?;
        let names_rx = re(r"(?s)fn implemented_actions\(&self\) -> &'static \[&'static str\] \{\s*(?:&\[(.*?)\]|(\w+))")?;
        let str_rx = re(r#""([^"]+)""#)?;
        let mut registry: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let adapters = adapters_dir();
        if !adapters.exists() {
            return Ok(registry);
        }
        for path in walk(&adapters) {
            if path.extension().and_then(|s| s.to_str()) != Some("rs") {
                continue;
            }
            let text = read_replace(&path)?;
            for c in spec_rx.captures_iter(&text) {
                let body = c.get(2).map_or("", |m| m.as_str());
                let slug = slug_rx.captures(body).map(|m| m.get(1).map_or("", |x| x.as_str()).to_string());
                let keys = keys_rx.captures(body).map(|m| m.get(1).map_or("", |x| x.as_str()).to_string());
                if let Some(slug) = slug {
                    let entry = registry.entry(slug).or_default();
                    if let Some(keys) = keys {
                        for item in string_list(&text, &keys)? {
                            entry.insert(item);
                        }
                    }
                }
            }
            if let Some(p) = provider_rx.captures(&text) {
                let slug = p.get(1).map_or("", |m| m.as_str()).to_string();
                let mut implemented = Vec::new();
                if let Some(names) = names_rx.captures(&text) {
                    if let Some(g1) = names.get(1) {
                        implemented = str_rx
                            .find_iter(g1.as_str())
                            .map(|m| m.as_str().trim_matches('"').to_string())
                            .collect();
                    } else if let Some(g2) = names.get(2) {
                        implemented = string_list(&text, g2.as_str())?;
                    }
                }
                let entry = registry.entry(slug).or_default();
                for item in implemented {
                    entry.insert(item);
                }
            }
        }
        Ok(registry)
    }

    fn derived_status(provider: &Provider, actions: &[(String, String, String)], registry: &BTreeMap<String, BTreeSet<String>>) -> (String, usize) {
        let empty = BTreeSet::new();
        let implemented_names = registry.get(&provider.slug).unwrap_or(&empty);
        let implemented = actions
            .iter()
            .filter(|(key, _, _)| {
                implemented_names.contains(key)
                    || implemented_names.iter().any(|n| n.ends_with(format!(".{key}").as_str()))
            })
            .count();
        if provider.planned {
            return ("planned".to_string(), implemented);
        }
        let present = registry.contains_key(&provider.slug);
        let adapted = present || provider.llm_available || !provider.module.is_empty();
        if present && !actions.is_empty() && implemented == actions.len() {
            return ("built".to_string(), implemented);
        }
        if adapted {
            return ("partial".to_string(), implemented);
        }
        ("unsupported".to_string(), implemented)
    }

    fn render_provider_section(p: &Provider) -> Vec<String> {
        let profile = &p.auth_profile;
        let mut lines = vec![
            format!("## {} (`{}`)", p.name, p.slug),
            String::new(),
            format!(
                "- Status: **{}** — {}/{} advertised actions implemented",
                p.status, p.implemented, p.action_list.len()
            ),
            format!(
                "- Strategy: {} · Priority: {}",
                strategy_label(&p.strategy),
                py_capitalize(&p.priority)
            ),
            format!("- Auth: {}", auth_label(&profile.method)),
        ];
        if !profile.fields.is_empty() {
            let fields = profile
                .fields
                .iter()
                .map(|(key, secret)| format!("`{key}`{}", if *secret { " (secret)" } else { "" }))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("- Credential fields: {fields}"));
        }
        if !profile.least_privilege.is_empty() {
            lines.push(format!("- Least privilege: {}", cell(&profile.least_privilege)));
        }
        if !p.module.is_empty() {
            lines.push(format!("- Module: `{}`", p.module));
        }
        if !p.docs.is_empty() {
            lines.push(format!("- Official docs: <{}>", p.docs));
        }
        lines.push(format!("- Source: `{}`", p.source));
        if !p.action_list.is_empty() {
            lines.push(String::new());
            lines.push("| Action key | Verb | Risk |".to_string());
            lines.push("|---|---|---|".to_string());
            for (key, verb, risk) in &p.action_list {
                lines.push(format!("| `{key}` | {verb} | {risk} |"));
            }
        } else {
            lines.push("- Actions: none declared".to_string());
        }
        lines.push(String::new());
        lines
    }

    fn render_category_page(category: &str, providers: &[Provider], part: usize, parts: usize) -> String {
        let suffix = if parts > 1 { format!(" (part {part}/{parts})") } else { String::new() };
        let mut lines = vec![
            format!("# Connectors — {}{}", category_title(category), suffix),
            String::new(),
            CONN_BEGIN.to_string(),
            "Generated by `scripts/gen_catalogs.py`; do not edit by hand.".to_string(),
            CONN_END.to_string(),
            String::new(),
            format!("{} provider(s) on this page. Back to the [connector index](./index.md).", providers.len()),
            String::new(),
        ];
        for p in providers {
            lines.extend(render_provider_section(p));
        }
        lines.join("\n")
    }

    fn paginate_category(category: &str, providers: &mut Vec<Provider>) -> BTreeMap<String, String> {
        let mut groups: Vec<Vec<usize>> = vec![Vec::new()];
        let mut used = 0usize;
        for (idx, provider) in providers.iter().enumerate() {
            let section = render_provider_section(provider);
            let cost = section.len();
            if !groups.last().map_or(true, |g| g.is_empty()) && used + cost > MAX_PAGE_LINES {
                groups.push(Vec::new());
                used = 0;
            }
            if let Some(last) = groups.last_mut() {
                last.push(idx);
            }
            used += cost;
        }
        let mut pages = BTreeMap::new();
        let total = groups.len();
        for (gi, group) in groups.iter().enumerate() {
            let index = gi + 1;
            let name = if index == 1 { format!("{category}.md") } else { format!("{category}-{index}.md") };
            for &pi in group {
                if let Some(p) = providers.get_mut(pi) {
                    p.page = name.clone();
                }
            }
            let selected: Vec<Provider> = group
                .iter()
                .filter_map(|&pi| providers.get(pi).cloned())
                .collect();
            pages.insert(name, render_category_page(category, &selected, index, total));
        }
        pages
    }

    fn render_index(rows: &[Provider], _pages: &BTreeMap<String, String>) -> String {
        let mut lines = vec![
            "# Connector Catalog".to_string(),
            String::new(),
            CONN_BEGIN.to_string(),
            "Generated by `scripts/gen_catalogs.py` from the integration catalog seeds".to_string(),
            "and the live adapter registry. Do not edit by hand.".to_string(),
            CONN_END.to_string(),
            String::new(),
            "## How status is derived".to_string(),
            String::new(),
            "The connectors listed here are the providers the Integrations app offers.".to_string(),
            "`Status` is derived, never declared: **built** means an adapter exists and".to_string(),
            "every advertised action is implemented, **partial** means the adapter (or a".to_string(),
            "module/LLM binding) covers only part of the surface, **planned** is an".to_string(),
            "explicit product decision, and **unsupported** has no adapter at all.".to_string(),
            String::new(),
            "Credential field names are listed without values; secrets live in the".to_string(),
            "secrets vault and never enter a prompt, a log or this page.".to_string(),
            String::new(),
            "## Totals by category".to_string(),
            String::new(),
            "| Category | Providers | Built | Partial | Planned | Unsupported |".to_string(),
            "|---|---:|---:|---:|---:|---:|".to_string(),
        ];
        for category in category_order() {
            let selected: Vec<&Provider> = rows.iter().filter(|p| p.category == category).collect();
            if selected.is_empty() {
                continue;
            }
            let count = |status: &str| selected.iter().filter(|p| p.status == status).count();
            let page = selected.first().map_or("", |p| p.page.as_str());
            lines.push(format!(
                "| [{}](./{}) | {} | {} | {} | {} | {} |",
                category_title(category), page, selected.len(),
                count("built"), count("partial"), count("planned"), count("unsupported")
            ));
        }
        let count = |status: &str| rows.iter().filter(|p| p.status == status).count();
        lines.push(format!(
            "| **Total** | **{}** | **{}** | **{}** | **{}** | **{}** |",
            rows.len(), count("built"), count("partial"), count("planned"), count("unsupported")
        ));
        lines.push(String::new());
        lines.push("## All providers".to_string());
        lines.push(String::new());
        lines.push("| Provider | Slug | Category | Auth | Actions | Status | Docs |".to_string());
        lines.push("|---|---|---|---|---:|---|---|".to_string());
        let mut sorted: Vec<&Provider> = rows.iter().collect();
        sorted.sort_by(|a, b| (a.category.as_str(), a.name.to_lowercase()).cmp(&(b.category.as_str(), b.name.to_lowercase())));
        for provider in sorted {
            let docs = if provider.docs.is_empty() { "—".to_string() } else { format!("[docs]({})", provider.docs) };
            let cat_title = category_title(&provider.category);
            let profile = &provider.auth_profile;
            let method = if profile.method.is_empty() { "unknown" } else { profile.method.as_str() };
            lines.push(format!(
                "| [{}](./{}#{}-{}) | `{}` | {} | {} | {} | {} | {} |",
                cell(&provider.name), provider.page, anchor(&provider.name), provider.slug,
                provider.slug, cat_title, auth_label(method), provider.action_list.len(),
                provider.status, docs
            ));
        }
        lines.push(String::new());
        lines.join("\n")
    }

    fn build_connectors() -> R<(Vec<Provider>, BTreeMap<String, String>)> {
        let auth = parse_auth()?;
        let action_sets = parse_actions()?;
        let registry = parse_adapters()?;
        let mut rows: Vec<Provider> = Vec::new();
        for mut provider in parse_providers()? {
            let actions = action_sets.get(&provider.actions).cloned().unwrap_or_default();
            let (status, implemented) = derived_status(&provider, &actions, &registry);
            provider.action_list = actions;
            provider.implemented = implemented;
            provider.status = status;
            provider.auth_profile = auth.get(&provider.auth).cloned().unwrap_or_default();
            rows.push(provider);
        }
        let mut pages: BTreeMap<String, String> = BTreeMap::new();
        for category in category_order() {
            let mut selected: Vec<Provider> = rows.iter().filter(|p| p.category == category).cloned().collect();
            selected.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            if !selected.is_empty() {
                let cat_pages = paginate_category(category, &mut selected);
                for (name, body) in cat_pages {
                    pages.insert(name, body);
                }
                // Write page assignments back to the row list (same slug order).
                for p in selected {
                    if let Some(row) = rows.iter_mut().find(|r| r.slug == p.slug) {
                        row.page = p.page;
                    }
                }
            }
        }
        let index_body = render_index(&rows, &pages);
        pages.insert("index.md".to_string(), index_body);
        Ok((rows, pages))
    }

    fn connector_summary_block(pages: &BTreeMap<String, String>) -> String {
        let mut lines = vec![format!("{CONN_BEGIN}\n"), "   - [Connector Catalog](./06-channels/connectors/index.md)\n".to_string()];
        for category in category_order() {
            let mut names: Vec<&String> = pages.keys().collect();
            names.retain(|name| {
                let first = name.split('-').next().unwrap_or("");
                first.strip_suffix(".md").unwrap_or(first) == category
            });
            names.sort_by_key(|name| {
                let n = name.as_str();
                let stem = n.strip_suffix(".md").unwrap_or(n);
                if let Some((_, rest)) = stem.split_once('-') {
                    rest.parse::<usize>().unwrap_or(1)
                } else {
                    1
                }
            });
            for name in names {
                let mut title = format!("Connectors — {}", category_title(category));
                if name != &format!("{category}.md") {
                    title.push_str(" (continued)");
                }
                lines.push(format!("   - [{title}](./06-channels/connectors/{name})\n"));
            }
        }
        lines.push(format!("{CONN_END}\n"));
        lines.join("")
    }

    fn connector_report() -> R<()> {
        let (rows, _) = build_connectors()?;
        let mut statuses: BTreeMap<String, usize> = BTreeMap::new();
        for p in &rows {
            *statuses.entry(p.status.clone()).or_insert(0) += 1;
        }
        println!("providers: {}", rows.len());
        for category in category_order() {
            let selected = rows.iter().filter(|p| p.category == category).count();
            if selected > 0 {
                println!("  {:<18} {:>3}", category, selected);
            }
        }
        println!(
            "status: {}",
            statuses.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ")
        );
        let mut empty: Vec<String> = rows.iter().filter(|p| p.action_list.is_empty()).map(|p| p.slug.clone()).collect();
        empty.sort();
        let suffix = if empty.is_empty() {
            String::new()
        } else {
            let shown = empty.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
            format!(" ({shown}{})", if empty.len() > 12 { "…" } else { "" })
        };
        println!("providers with zero actions: {}{}", empty.len(), suffix);
        let total: usize = rows.iter().map(|p| p.action_list.len()).sum();
        let unimplemented: usize = rows.iter().map(|p| p.action_list.len().saturating_sub(p.implemented)).sum();
        println!("advertised actions: {total} ({unimplemented} without a live adapter)");
        Ok(())
    }

    // ── skills catalog ──
    #[derive(Clone)]
    struct Skill {
        category: String,
        name: String,
        purpose: String,
        source: String,
        tools: Vec<String>,
    }
    #[derive(Clone)]
    struct LinkedSkill {
        category: String,
        name: String,
        url: String,
        purpose: String,
    }

    fn subdirs(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(dir) else { return out };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.push(p);
            }
        }
        out.sort_by(|a, b| posix(a).cmp(&posix(b)));
        out
    }

    fn description_block(meta: &str) -> String {
        let lines: Vec<&str> = meta.lines().collect();
        let mut start_line = None;
        for (i, line) in lines.iter().enumerate() {
            if line.starts_with("description:") {
                start_line = Some(i);
                break;
            }
        }
        let Some(i) = start_line else { return String::new() };
        let line = lines[i];
        let after = line.strip_prefix("description:").unwrap_or("");
        // Python's `\s*` after the colon consumes whitespace, including newlines.
        let mut chars: Vec<(usize, usize, char)> = Vec::new();
        for (li, l) in lines.iter().enumerate().skip(i) {
            let text = if li == i { after } else { l };
            for (ci, ch) in text.chars().enumerate() {
                chars.push((li, ci, ch));
            }
            if li != lines.len() - 1 {
                chars.push((li, text.chars().count(), '\n'));
            }
        }
        let mut p = 0usize;
        while p < chars.len() && chars[p].2.is_whitespace() {
            p += 1;
        }
        if p < chars.len() && (chars[p].2 == '|' || chars[p].2 == '>') {
            p += 1;
            while p < chars.len() && chars[p].2.is_whitespace() {
                p += 1;
            }
        }
        if p >= chars.len() {
            return String::new();
        }
        let (first_line, first_col, _) = chars[p];
        let first_line_text = lines[first_line];
        let byte_offset: usize = first_line_text.chars().take(first_col).map(|c| c.len_utf8()).sum();
        let mut collected: Vec<String> = vec![first_line_text[byte_offset..].to_string()];
        let mut fail = collected[0].is_empty();
        for line in lines.iter().skip(first_line + 1) {
            if line.starts_with("---") {
                break;
            }
            if line.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                break;
            }
            if line.is_empty() {
                fail = true;
                break;
            }
            collected.push((*line).to_string());
        }
        if fail {
            return String::new();
        }
        let mut parts: Vec<String> = Vec::new();
        for l in &collected {
            for sub in l.lines() {
                parts.push(sub.trim().to_string());
            }
        }
        parts.join(" ").trim().to_string()
    }

    fn parse_skills() -> R<Vec<Skill>> {
        let mut skills = Vec::new();
        let name_rx = re(r"(?m)^name:\s*(.+)$")?;
        let source_rx = re(r"(?m)^source:\s*(.+)$")?;
        let tools_rx = re(r"(?m)^allowed-tools:\s*\n((?:\s+-\s*.+\n?)+)")?;
        let item_rx = re(r"-\s*(.+)")?;
        let front_rx = re(r"(?s)^---\n(.*?)\n---")?;
        for category in subdirs(&skills_dir()) {
            for skill_dir in subdirs(&category) {
                let path = skill_dir.join("SKILL.md");
                if !path.is_file() {
                    continue;
                }
                let text = read_replace(&path)?;
                let meta = front_rx.captures(&text).map_or(String::new(), |c| c.get(1).map_or("", |m| m.as_str()).to_string());
                let name = name_rx.captures(&meta).map_or_else(
                    || skill_dir.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string(),
                    |c| c.get(1).map_or("", |m| m.as_str()).trim().to_string(),
                );
                let source = source_rx.captures(&meta).map_or_else(
                    || "not declared".to_string(),
                    |c| c.get(1).map_or("not declared", |m| m.as_str()).trim().to_string(),
                );
                let tools = tools_rx
                    .captures(&meta)
                    .map(|c| {
                        c.get(1).map_or("", |m| m.as_str())
                            .lines()
                            .filter_map(|l| item_rx.captures(l))
                            .map(|x| x.get(1).map_or("", |m| m.as_str()).to_string())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let summary = description_block(&meta);
                let purpose = if summary.is_empty() {
                    String::new()
                } else {
                    let first = summary.split(". ").next().unwrap_or("");
                    format!("{}.", first.trim_end_matches('.'))
                };
                let cat_name = category.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                skills.push(Skill {
                    category: cat_name,
                    name,
                    purpose,
                    source,
                    tools,
                });
            }
        }
        Ok(skills)
    }

    fn parse_linked_only() -> R<Vec<LinkedSkill>> {
        let text = read_replace(&skills_dir().join("README.md"))?;
        let rx = re(r"(?m)^\|\s*([a-z_]+)\s*\|\s*\[([^\]]+)\]\(([^)]+)\)\s*\|\s*([^|]+)\|")?;
        Ok(rx
            .captures_iter(&text)
            .map(|c| LinkedSkill {
                category: c.get(1).map_or("", |m| m.as_str()).to_string(),
                name: c.get(2).map_or("", |m| m.as_str()).to_string(),
                url: c.get(3).map_or("", |m| m.as_str()).to_string(),
                purpose: c.get(4).map_or("", |m| m.as_str()).trim().to_string(),
            })
            .collect())
    }

    fn skills_category_order() -> Vec<&'static str> {
        vec![
            "automation", "business", "content", "data", "design", "documentation",
            "engineering", "frontend", "integration", "media", "office", "operations",
            "quality", "research", "testing",
        ]
    }

    fn render_skills(skills: &[Skill], linked: &[LinkedSkill]) -> String {
        let mut categories: BTreeMap<String, Vec<Skill>> = BTreeMap::new();
        for s in skills {
            categories.entry(s.category.clone()).or_default().push(s.clone());
        }
        let known = skills_category_order();
        let mut ordered: Vec<String> = known.iter().filter(|c| categories.contains_key(**c)).map(|s| (*s).to_string()).collect();
        let mut rest: Vec<String> = categories.keys().filter(|c| !known.contains(&c.as_str())).cloned().collect();
        rest.sort();
        ordered.extend(rest);
        let mut lines = vec![
            "# Skills Catalog".to_string(),
            String::new(),
            SKILL_BEGIN.to_string(),
            "Generated by `scripts/gen_catalogs.py` from `botskills/**/SKILL.md`; do not".to_string(),
            "edit by hand.".to_string(),
            SKILL_END.to_string(),
            String::new(),
            "A skill is instructions plus optional support files — Markdown and scripts,".to_string(),
            "not compiled code. Installing one copies the package into the bot's Drive".to_string(),
            "bucket and records the install; the prompt advertises each enabled skill as".to_string(),
            "one `name: description` line, so bodies never enter the system prompt.".to_string(),
            String::new(),
            "## Install".to_string(),
            String::new(),
            "- `POST /api/sources/skills` — parse the front matter, hash the document and".to_string(),
            "  store it with `enabled = TRUE`.".to_string(),
            "- `GET /api/marketplace/skills` — browse the public catalog; installing from".to_string(),
            "  the storefront adds the permission consent card first.".to_string(),
            "- `scripts/install-skills.sh --token \"$TOKEN\"` — install every skill in this".to_string(),
            "  repository (`--dry-run` to preview).".to_string(),
            String::new(),
            format!("## Totals — {} skills in this repository, {} linked only", skills.len(), linked.len()),
            String::new(),
            "| Category | Skills |".to_string(),
            "|---|---:|".to_string(),
        ];
        for category in &ordered {
            let count = categories.get(category).map_or(0, |v| v.len());
            lines.push(format!("| [{}](#{}) | {} |", category, anchor(category), count));
        }
        for category in &ordered {
            lines.push(String::new());
            lines.push(format!("## {category}"));
            lines.push(String::new());
            lines.push(format!("Files live at `botskills/{category}/<skill>/SKILL.md`."));
            lines.push(String::new());
            lines.push("| Skill | Purpose | Source | Permissions |".to_string());
            lines.push("|---|---|---|---|".to_string());
            let mut group = categories.get(category).cloned().unwrap_or_default();
            group.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            for s in group {
                let tools = if s.tools.is_empty() {
                    "none declared".to_string()
                } else {
                    s.tools.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ")
                };
                lines.push(format!(
                    "| `{}` | {} | {} | {} |",
                    cell(&s.name), cell(&s.purpose), cell(&s.source), cell(&tools)
                ));
            }
        }
        lines.extend([
            String::new(),
            "## Linked only — not included in this repository".to_string(),
            String::new(),
            "These skills are catalogued by name and link because their upstream is a".to_string(),
            "paid subscription; no files ship here.".to_string(),
            String::new(),
            "| Category | Skill | Note |".to_string(),
            "|---|---|---|".to_string(),
        ]);
        let mut sorted_linked = linked.to_vec();
        sorted_linked.sort_by(|a, b| (a.category.as_str(), a.name.as_str()).cmp(&(b.category.as_str(), b.name.as_str())));
        for e in sorted_linked {
            lines.push(format!("| {} | [{}]({}) | {} |", e.category, cell(&e.name), e.url, cell(&e.purpose)));
        }
        lines.push(String::new());
        lines.join("\n")
    }

    fn build_skills() -> R<(String, Vec<Skill>, Vec<LinkedSkill>)> {
        let skills = parse_skills()?;
        let linked = parse_linked_only()?;
        Ok((render_skills(&skills, &linked), skills, linked))
    }

    fn skills_summary_block() -> String {
        format!("{SKILL_BEGIN}\n   - [Skills Catalog](./13-ai-os/skills-catalog.md)\n{SKILL_END}\n")
    }

    fn skills_report() -> R<()> {
        let (_, skills, linked) = build_skills()?;
        let mut categories: BTreeMap<String, usize> = BTreeMap::new();
        for s in &skills {
            *categories.entry(s.category.clone()).or_insert(0) += 1;
        }
        println!("skills: {} in-repo, {} linked only", skills.len(), linked.len());
        println!("  {}", categories.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", "));
        let declared = skills.iter().filter(|s| !s.tools.is_empty()).count();
        println!("skills declaring allowed-tools: {declared}/{}", skills.len());
        for e in &linked {
            println!("  linked only: {}/{}", e.category, e.name);
        }
        Ok(())
    }

    fn catalog_build_files() -> R<BTreeMap<PathBuf, String>> {
        let (_, connector_pages) = build_connectors()?;
        let (skills_body, _, _) = build_skills()?;
        let mut files: BTreeMap<PathBuf, String> = BTreeMap::new();
        for (name, body) in &connector_pages {
            files.insert(conn_dir().join(name.as_str()), insert_toc(body));
        }
        files.insert(skills_page(), insert_toc(&skills_body));
        let summary_text = read_replace(&summary_path())?;
        let mut summary = update_summary(
            &summary_text,
            &connector_summary_block(&connector_pages),
            CONN_BEGIN, CONN_END,
            "   - [Service Catalog](./06-channels/catalog.md)",
        );
        summary = update_summary(
            &summary,
            &skills_summary_block(),
            SKILL_BEGIN, SKILL_END,
            "   - [Skills Marketplace](./13-ai-os/marketplace.md)",
        );
        files.insert(summary_path(), summary);
        Ok(files)
    }

    pub fn gen_catalogs(args: &[String]) -> i32 {
        let mut report = false;
        let mut check = false;
        for a in args {
            match a.as_str() {
                "--report" => report = true,
                "--check" => check = true,
                _ => return arg_error("gen_catalogs", &format!("unrecognized argument {a}")),
            }
        }
        if report {
            if let Err(e) = connector_report().and_then(|_| skills_report()) {
                eprintln!("{e}");
                return 1;
            }
            return 0;
        }
        let files = match catalog_build_files() {
            Ok(f) => f,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        let mut stale: Vec<&PathBuf> = files
            .iter()
            .filter(|(p, body)| !p.is_file() || read_replace(p.as_path()).map_or(true, |c| c.as_str() != body.as_str()))
            .map(|(p, _)| p)
            .collect();
        if check {
            for p in &stale {
                println!("stale: {}", p.display());
            }
            if !stale.is_empty() {
                println!("gen_catalogs: run python3 scripts/gen_catalogs.py to regenerate");
                return 1;
            }
            println!("gen_catalogs: {} pages up to date", files.len());
            return 0;
        }
        for p in stale.iter() {
            if let Some(body) = files.get(*p) {
                if let Err(e) = write_file(p.as_path(), body) {
                    eprintln!("{e}");
                    return 1;
                }
            }
        }
        if let Ok(rd) = fs::read_dir(conn_dir()) {
            let mut orphans: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("md")).collect();
            orphans.sort_by(|a, b| posix(a).cmp(&posix(b)));
            for orphan in orphans {
                if !files.contains_key(&orphan) {
                    let _ = fs::remove_file(&orphan);
                    println!("removed stale page: {}", orphan.display());
                }
            }
        }
        let over: Vec<&PathBuf> = files
            .iter()
            .filter(|(p, b)| *p != &summary_path() && b.matches('\n').count() > 450)
            .map(|(p, _)| p)
            .collect();
        let stale_len = stale.len();
        stale.clear();
        println!("wrote {} of {} files", stale_len, files.len());
        for p in over {
            println!("WARNING: {} exceeds 450 lines", p.display());
        }
        0
    }

    pub fn gen_connector_catalog(args: &[String]) -> i32 {
        let mut report = false;
        let mut check = false;
        for a in args {
            match a.as_str() {
                "--report" => report = true,
                "--check" => check = true,
                _ => return arg_error("gen_connector_catalog", &format!("unrecognized argument {a}")),
            }
        }
        if report {
            if let Err(e) = connector_report() {
                eprintln!("{e}");
                return 1;
            }
            return 0;
        }
        let pages = match build_connectors() {
            Ok((_, p)) => p,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        let mut stale = Vec::new();
        for (name, body) in &pages {
            let path = conn_dir().join(name);
            let body = insert_toc(body);
            if !path.is_file() || read_replace(&path).map_or(true, |c| c != body.as_str()) {
                stale.push(path);
            }
        }
        if check {
            for p in &stale {
                println!("stale: {}", p.display());
            }
            if !stale.is_empty() {
                println!("gen_connector_catalog: run python3 scripts/gen_catalogs.py");
                return 1;
            }
            println!("gen_connector_catalog: {} pages up to date", pages.len());
            return 0;
        }
        println!("gen_connector_catalog: use scripts/gen_catalogs.py to write the pages");
        0
    }

    pub fn gen_skills_catalog(args: &[String]) -> i32 {
        let mut report = false;
        let mut check = false;
        for a in args {
            match a.as_str() {
                "--report" => report = true,
                "--check" => check = true,
                _ => return arg_error("gen_skills_catalog", &format!("unrecognized argument {a}")),
            }
        }
        if report {
            if let Err(e) = skills_report() {
                eprintln!("{e}");
                return 1;
            }
            return 0;
        }
        let (body, _, _) = match build_skills() {
            Ok(v) => v,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        let body = insert_toc(&body);
        let page = skills_page();
        let stale = !page.is_file() || read_replace(&page).map_or(true, |c| c != body.as_str());
        if check {
            if stale {
                println!("stale: {}", page.display());
                println!("gen_skills_catalog: run python3 scripts/gen_catalogs.py");
                return 1;
            }
            println!("gen_skills_catalog: page up to date");
            return 0;
        }
        println!("gen_skills_catalog: use scripts/gen_catalogs.py to write the page");
        0
    }
}

fn py_capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out = String::new();
            for ch in first.to_uppercase() {
                out.push(ch);
            }
            for ch in chars.flat_map(|c| c.to_lowercase()) {
                out.push(ch);
            }
            out
        }
    }
}

fn arg_error(cmd: &str, msg: &str) -> i32 {
    eprintln!("{cmd}: {msg}");
    2
}

mod schema {
    use super::*;

    const GEN_NOTE: &str = "<!-- generated by scripts/gen_schema_reference.py — do not edit by hand -->";

    #[derive(Clone, Default)]
    struct MigColumn {
        name: String,
        sql_type: Option<String>,
        nullable: Option<bool>,
        default: Option<String>,
        pk: bool,
        unique: bool,
        references: Option<(String, String)>,
    }

    #[derive(Clone, Default)]
    struct MigTable {
        migration: String,
        columns: BTreeMap<String, MigColumn>,
        indexes: Vec<String>,
        constraints: Vec<String>,
        comment: String,
    }

    #[derive(Clone, Default)]
    struct Column {
        name: String,
        rust_type: String,
        sql_type: String,
        nullable: bool,
        default: String,
        pk: bool,
        unique: bool,
        references: Option<(String, String)>,
        in_migration: bool,
    }

    #[derive(Clone, Default)]
    struct Table {
        name: String,
        columns: Vec<Column>,
        pk: Vec<String>,
        source: String,
        feature: String,
        module: String,
        migration: String,
        comment: String,
        indexes: Vec<String>,
        constraints: Vec<String>,
        missing_in_migrations: Vec<String>,
        extra_in_migrations: Vec<String>,
    }

    #[derive(Clone, Default)]
    struct Edge {
        from: String,
        to: String,
        column: String,
        sql: bool,
    }

    struct Inventory {
        tables: BTreeMap<String, Table>,
        edges: Vec<Edge>,
        groups: usize,
        migrations: BTreeMap<String, MigTable>,
    }

    fn schema_dir() -> PathBuf { root().join("botschema/src") }
    fn migrations_dir() -> PathBuf { root().join("botserver/migrations") }
    fn book_ref() -> PathBuf { root().join("botbook/src/12-ecosystem-reference") }
    fn out_dir() -> PathBuf { book_ref().join("schema") }

    fn strip_sql_comments(sql: &str) -> String {
        let chars: Vec<char> = sql.chars().collect();
        let mut out = String::new();
        let mut i = 0usize;
        let mut quote: Option<char> = None;
        while i < chars.len() {
            let ch = chars[i];
            if let Some(q) = quote {
                out.push(ch);
                if ch == q {
                    quote = None;
                }
                i += 1;
            } else if ch == '\'' || ch == '"' {
                quote = Some(ch);
                out.push(ch);
                i += 1;
            } else if ch == '-' && chars.get(i + 1) == Some(&'-') {
                let mut j = i;
                while j < chars.len() && chars[j] != '\n' {
                    j += 1;
                }
                i = j;
            } else if ch == '/' && chars.get(i + 1) == Some(&'*') {
                let mut j = i + 2;
                while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '/') {
                    j += 1;
                }
                i = if j + 1 < chars.len() { j + 2 } else { chars.len() };
            } else {
                out.push(ch);
                i += 1;
            }
        }
        out
    }

    fn sql_type_for(rust_type: &str) -> String {
        let text: String = rust_type.chars().filter(|c| !c.is_whitespace()).collect();
        if text.starts_with("Nullable<") && text.ends_with('>') {
            return sql_type_for(&text[9..text.len() - 1]);
        }
        if text.starts_with("Array<") && text.ends_with('>') {
            return format!("{}[]", sql_type_for(&text[6..text.len() - 1]));
        }
        let mapped = match text.as_str() {
            "Uuid" => "uuid", "Text" => "text", "Varchar" => "varchar", "Bool" => "boolean",
            "Timestamptz" => "timestamptz", "Timestamp" => "timestamp", "Date" => "date",
            "Time" => "time", "Int2" => "smallint", "Int4" => "integer", "Int8" => "bigint",
            "Float4" => "real", "Float8" => "double precision", "Numeric" => "numeric",
            "Decimal" => "numeric", "Jsonb" => "jsonb", "Json" => "json", "Bytea" => "bytea",
            "Inet" => "inet", "Citext" => "citext", "Money" => "money", "Float" => "double precision",
            "Double" => "double precision", "BigInt" => "bigint", "SmallInt" => "smallint",
            _ => return text.to_lowercase(),
        };
        mapped.to_string()
    }

    fn strip_rust_comments(text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut i = 0usize;
        let n = chars.len();
        while i < n {
            let ch = chars[i];
            if ch == '"' {
                let mut j = i + 1;
                while j < n {
                    if chars[j] == '\\' {
                        j += 2;
                        continue;
                    }
                    if chars[j] == '"' {
                        break;
                    }
                    j += 1;
                }
                let end = (j + 1).min(n);
                for c in &chars[i..end] {
                    out.push(*c);
                }
                i = (j + 1).min(n);
            } else if ch == '/' && chars.get(i + 1) == Some(&'/') {
                let mut j = i;
                while j < n && chars[j] != '\n' {
                    j += 1;
                }
                i = j;
            } else if ch == '/' && chars.get(i + 1) == Some(&'*') {
                let mut j = i + 2;
                while j + 1 < n && !(chars[j] == '*' && chars[j + 1] == '/') {
                    j += 1;
                }
                i = if j + 1 < n { j + 2 } else { n };
            } else {
                out.push(ch);
                i += 1;
            }
        }
        out
    }

    fn match_block_chars(chars: &[char], start: usize, open_ch: char, close_ch: char) -> usize {
        let mut depth = 0i32;
        let mut i = start;
        while i < chars.len() {
            if chars[i] == open_ch {
                depth += 1;
            } else if chars[i] == close_ch {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            i += 1;
        }
        chars.len().saturating_sub(1)
    }

    fn match_block(text: &str, start: usize) -> usize {
        let chars: Vec<char> = text.chars().collect();
        let char_start = text[..start.min(text.len())].chars().count();
        let end_char = match_block_chars(&chars, char_start, '{', '}');
        chars.iter().take(end_char).map(|c| c.len_utf8()).sum()
    }

    fn match_block_end_bytes(text: &str, start: usize) -> usize {
        let chars: Vec<char> = text.chars().collect();
        let char_start = text[..start.min(text.len())].chars().count();
        let end_char = match_block_chars(&chars, char_start, '{', '}');
        chars.iter().take(end_char).map(|c| c.len_utf8()).sum()
    }

    fn module_features() -> R<BTreeMap<String, String>> {
        let lib = read_replace(&schema_dir().join("lib.rs"))?;
        let mut gates = BTreeMap::new();
        let mut pending: Option<String> = None;
        for line in lib.lines() {
            let s = line.trim();
            if s.starts_with("#[cfg(") {
                pending = Some(s.to_string());
            } else if s.starts_with("pub mod ") {
                let module = s[8..].trim_end_matches(';').trim().to_string();
                gates.insert(module, pending.take().unwrap_or_default());
            } else if !s.is_empty() && !s.starts_with("pub use") && !s.starts_with("//") {
                pending = None;
            }
        }
        Ok(gates)
    }

    fn feature_of(path: &Path, gates: &BTreeMap<String, String>) -> String {
        let rel = path.strip_prefix(schema_dir()).unwrap_or(path);
        let first = rel.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
        let module = first.strip_suffix(".rs").unwrap_or(&first);
        gates.get(module).cloned().unwrap_or_default()
    }

    fn rust_files() -> Vec<PathBuf> {
        walk(&schema_dir()).into_iter().filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs")).collect()
    }

    fn parse_tables(path: &Path, repo: &Path) -> R<Vec<Table>> {
        let raw = read_replace(path)?;
        let text = strip_rust_comments(&raw);
        let table_rx = re(r"\btable!\s*\{")?;
        let header_rx = re(r"(?s)^\s*([A-Za-z_][A-Za-z0-9_]*)\s*(?:\(([^)]*)\))?\s*\{")?;
        let arrow_rx = re(r"([A-Za-z_][A-Za-z0-9_]*)\s*->\s*")?;
        let mut tables = Vec::new();
        for m in table_rx.find_iter(&text) {
            let Some(start_rel) = text[m.start()..].find('{') else { continue };
            let start = m.start() + start_rel;
            let end = match_block_end_bytes(&text, start);
            if end <= start { continue; }
            let body = &text[start + 1..end];
            let Some(header) = header_rx.captures(body) else { continue };
            let name = header.get(1).map_or("", |x| x.as_str()).to_string();
            let pk_cols = header.get(2).map_or("", |x| x.as_str()).to_string();
            let header_end = header.get(0).map_or(0, |x| x.end());
            let inner_start = header_end.saturating_sub(1);
            let inner_end = match_block(body, inner_start);
            let inner = if inner_start <= inner_end && inner_end < body.len() {
                &body[inner_start..=inner_end]
            } else {
                ""
            };
            let mut cols = Vec::new();
            for cm in arrow_rx.captures_iter(inner) {
                let cname = cm.get(1).map_or("", |x| x.as_str()).to_string();
                let Some(full) = cm.get(0) else { continue };
                let type_start = full.end();
                let bytes = inner.as_bytes();
                let mut pos = type_start;
                if pos >= bytes.len() || !(bytes[pos].is_ascii_alphabetic() || bytes[pos] == b'_') {
                    continue;
                }
                let mut found: Option<(usize, String)> = None;
                while pos < bytes.len() {
                    let b = bytes[pos];
                    if !(b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'<' | b'>' | b',' | b' ' | b'\t' | b'\n' | b'\r')) {
                        break;
                    }
                    if b == b',' {
                        let mut q = pos + 1;
                        while q < bytes.len() && (bytes[q] as char).is_whitespace() {
                            q += 1;
                        }
                        if q < bytes.len() && (bytes[q].is_ascii_alphabetic() || bytes[q] == b'_' || bytes[q] == b'#' || bytes[q] == b'}') {
                            let raw_type = &inner[type_start..pos];
                            let rust_type = raw_type.split_whitespace().collect::<Vec<_>>().join(" ");
                            found = Some((pos, rust_type));
                            break;
                        }
                    }
                    pos += 1;
                }
                if let Some((_, rust_type)) = found {
                    if !rust_type.is_empty() {
                        cols.push(Column { name: cname, rust_type, ..Default::default() });
                    }
                }
            }
            let pks: Vec<String> = pk_cols.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let source = rel_posix(path, repo);
            tables.push(Table { name, columns: cols, pk: pks, source, ..Default::default() });
        }
        Ok(tables)
    }

    fn parse_joinables(path: &Path) -> R<Vec<Edge>> {
        let text = strip_rust_comments(&read_replace(path)?);
        let rx = re(r"joinable!\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*->\s*([A-Za-z_][A-Za-z0-9_]*)\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)\s*\)")?;
        Ok(rx.captures_iter(&text).map(|c| Edge {
            from: c.get(1).map_or("", |m| m.as_str()).to_string(),
            to: c.get(2).map_or("", |m| m.as_str()).to_string(),
            column: c.get(3).map_or("", |m| m.as_str()).to_string(),
            sql: false,
        }).collect())
    }

    fn split_top_level(body: &str) -> Vec<String> {
        let mut parts = Vec::new();
        let mut depth = 0i32;
        let mut cur = String::new();
        let mut quote: Option<char> = None;
        for ch in body.chars() {
            if let Some(q) = quote {
                cur.push(ch);
                if ch == q { quote = None; }
                continue;
            }
            if ch == '\'' || ch == '"' {
                quote = Some(ch);
                cur.push(ch);
            } else if ch == '(' {
                depth += 1;
                cur.push(ch);
            } else if ch == ')' {
                depth -= 1;
                cur.push(ch);
            } else if ch == ',' && depth == 0 {
                parts.push(cur.trim().to_string());
                cur.clear();
            } else {
                cur.push(ch);
            }
        }
        if !cur.trim().is_empty() {
            parts.push(cur.trim().to_string());
        }
        parts
    }

    fn parse_column(part: &str) -> Option<MigColumn> {
        let quoted = re(r#"^"([^"]+)"\s+(.*)$"#).ok()?;
        let bare = re(r"^([A-Za-z_][A-Za-z0-9_]*)\s+(.*)$").ok()?;
        let (name, rest) = if let Some(c) = quoted.captures(part) {
            (c.get(1)?.as_str().to_string(), c.get(2)?.as_str().trim().to_string())
        } else if let Some(c) = bare.captures(part) {
            (c.get(1)?.as_str().to_string(), c.get(2)?.as_str().trim().to_string())
        } else {
            return None;
        };
        let upper = rest.to_ascii_uppercase();
        let stops = ["NOT NULL", "NULL", "DEFAULT", "CONSTRAINT", "PRIMARY KEY", "UNIQUE", "REFERENCES", "CHECK", "GENERATED", "COLLATE"];
        let mut cut = rest.len();
        for kw in stops {
            if let Some(idx) = upper.find(kw) {
                if idx < cut { cut = idx; }
            }
        }
        let sql_type = rest[..cut].split_whitespace().collect::<Vec<_>>().join(" ");
        let tail = &rest[cut..];
        let mut default = String::new();
        if let Ok(rx) = re(r"(?is)DEFAULT\s+(.*?)(?:\s+(?:NOT NULL|NULL|CONSTRAINT|PRIMARY KEY|UNIQUE|REFERENCES|CHECK)\b|\z)") {
            if let Some(c) = rx.captures(tail) {
                default = c.get(1).map_or("", |m| m.as_str()).split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
        let tail_upper = tail.to_ascii_uppercase();
        let nullable = !tail_upper.contains("NOT NULL");
        let references = if let Ok(rx) = re(r#"(?i)REFERENCES\s+(?:public\.)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s*\(([^)]+)\)"#) {
            rx.captures(tail).map(|c| (
                c.get(1).map_or("", |m| m.as_str()).to_string(),
                c.get(2).map_or("", |m| m.as_str()).trim().trim_matches('"').to_string(),
            ))
        } else { None };
        Some(MigColumn {
            name,
            sql_type: Some(if sql_type.is_empty() { "unknown".to_string() } else { sql_type }),
            nullable: Some(nullable),
            default: Some(default),
            pk: tail_upper.contains("PRIMARY KEY"),
            unique: tail_upper.contains("UNIQUE"),
            references,
        })
    }

    fn merge_column(entry: &mut MigTable, col: MigColumn) {
        let name = col.name.clone();
        if !entry.columns.contains_key(&name) {
            entry.columns.insert(name, col);
            return;
        }
        if let Some(old) = entry.columns.get_mut(&name) {
            if let Some(v) = col.sql_type {
                if !v.is_empty() { old.sql_type = Some(v); }
            }
            if let Some(v) = col.default {
                if !v.is_empty() { old.default = Some(v); }
            }
            if col.references.is_some() { old.references = col.references; }
            let old_n = old.nullable.unwrap_or(true);
            let new_n = col.nullable.unwrap_or(true);
            old.nullable = Some(old_n && new_n);
            old.pk = old.pk || col.pk;
            old.unique = old.unique || col.unique;
        }
    }

    fn version_key(name: &str) -> (Vec<u64>, String) {
        let rx = re(r"^([\d.]+)").ok();
        let nums = rx
            .and_then(|r| r.captures(name))
            .map(|c| c.get(1).map_or("", |m| m.as_str()))
            .map(|s| s.split('.').filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())).filter_map(|p| p.parse::<u64>().ok()).collect::<Vec<_>>())
            .unwrap_or_default();
        (nums, name.to_string())
    }

    fn parse_migrations() -> R<BTreeMap<String, MigTable>> {
        let mut info: BTreeMap<String, MigTable> = BTreeMap::new();
        let dir = migrations_dir();
        if !dir.is_dir() { return Ok(info); }
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                if e.path().is_dir() { dirs.push(e.path()); }
            }
        }
        dirs.sort_by(|a, b| {
            let na = a.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let nb = b.file_name().and_then(|s| s.to_str()).unwrap_or("");
            version_key(na).cmp(&version_key(nb))
        });
        let create_rx = re(r#"(?is)CREATE TABLE\s+(?:IF NOT EXISTS\s+)?(?:public\.)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s*\((.*?)\)\s*;"#)?;
        let alter_rx = re(r#"(?is)ALTER TABLE\s+(?:IF EXISTS\s+)?(?:ONLY\s+)?(?:public\.)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s+(.*?);"#)?;
        let add_col_rx = re(r"(?is)^ADD COLUMN\s+(?:IF NOT EXISTS\s+)?(.*)\z")?;
        let add_fk_rx = re(r#"(?i)ADD CONSTRAINT\s+\S+\s+FOREIGN KEY\s*\(([^)]+)\)\s*REFERENCES\s+(?:public\.)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s*\(([^)]+)\)"#)?;
        let pk_rx = re(r"(?i)PRIMARY KEY\s*\(([^)]+)\)")?;
        let fk_rx = re(r#"(?i)FOREIGN KEY\s*\(([^)]+)\)\s*REFERENCES\s+(?:public\.)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s*\(([^)]+)\)"#)?;
        let index_rx = re(r#"(?i)CREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:IF NOT EXISTS\s+)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s+ON\s+(?:public\.)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s+(?:USING\s+\w+\s+)?\(([^)]*)\)"#)?;
        let comment_rx = re(r#"(?i)COMMENT ON TABLE\s+(?:public\.)?"?([A-Za-z_][A-Za-z0-9_]*)"?\s+IS\s+'([^']*)'"#)?;
        for mig in dirs {
            let up = mig.join("up.sql");
            if !up.is_file() { continue; }
            let mig_name = mig.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let sql = strip_sql_comments(&read_replace(&up)?);
            for c in create_rx.captures_iter(&sql) {
                let table = c.get(1).map_or("", |m| m.as_str()).to_string();
                let body = c.get(2).map_or("", |m| m.as_str());
                let entry = info.entry(table.clone()).or_default();
                entry.migration = mig_name.clone();
                for part in split_top_level(body) {
                    let up_part = part.to_ascii_uppercase();
                    if up_part.starts_with("CONSTRAINT ") || up_part.starts_with("PRIMARY KEY")
                        || up_part.starts_with("UNIQUE") || up_part.starts_with("CHECK")
                        || up_part.starts_with("FOREIGN KEY")
                    {
                        entry.constraints.push(part.split_whitespace().collect::<Vec<_>>().join(" "));
                        if let Some(pk) = pk_rx.captures(&part) {
                            for col in pk.get(1).map_or("", |m| m.as_str()).split(',') {
                                let col = col.trim().trim_matches('"').to_string();
                                let c = entry.columns.entry(col.clone()).or_insert_with(|| MigColumn { name: col.clone(), ..Default::default() });
                                c.pk = true;
                            }
                        }
                        if let Some(fk) = fk_rx.captures(&part) {
                            let col = fk.get(1).map_or("", |m| m.as_str()).split(',').next().unwrap_or("").trim().trim_matches('"').to_string();
                            let c = entry.columns.entry(col.clone()).or_insert_with(|| MigColumn { name: col.clone(), ..Default::default() });
                            c.references = Some((
                                fk.get(2).map_or("", |m| m.as_str()).to_string(),
                                fk.get(3).map_or("", |m| m.as_str()).split(',').next().unwrap_or("").trim().trim_matches('"').to_string(),
                            ));
                        }
                        continue;
                    }
                    if let Some(col) = parse_column(&part) {
                        merge_column(entry, col);
                    }
                }
            }
            for c in alter_rx.captures_iter(&sql) {
                let table = c.get(1).map_or("", |m| m.as_str()).to_string();
                let body = c.get(2).map_or("", |m| m.as_str()).to_string();
                let entry = info.entry(table.clone()).or_default();
                entry.migration = mig_name.clone();
                if let Some(am) = add_col_rx.captures(body.trim()) {
                    if let Some(col) = parse_column(am.get(1).map_or("", |m| m.as_str()).trim()) {
                        merge_column(entry, col);
                    }
                }
                if let Some(fm) = add_fk_rx.captures(&body) {
                    let col = fm.get(1).map_or("", |m| m.as_str()).split(',').next().unwrap_or("").trim().trim_matches('"').to_string();
                    let c = entry.columns.entry(col.clone()).or_insert_with(|| MigColumn { name: col.clone(), ..Default::default() });
                    c.references = Some((
                        fm.get(2).map_or("", |m| m.as_str()).to_string(),
                        fm.get(3).map_or("", |m| m.as_str()).split(',').next().unwrap_or("").trim().trim_matches('"').to_string(),
                    ));
                }
                let constraint_text = format!("ALTER TABLE {table} {body}");
                entry.constraints.push(constraint_text.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            for c in index_rx.captures_iter(&sql) {
                let table = c.get(2).map_or("", |m| m.as_str()).to_string();
                if let Some(entry) = info.get_mut(&table) {
                    entry.indexes.push(format!("{}({})", c.get(1).map_or("", |m| m.as_str()), c.get(3).map_or("", |m| m.as_str()).split(',').map(|s| s.trim()).collect::<Vec<_>>().join(", ")));
                } else {
                    info.insert(table, MigTable {
                        migration: mig_name.clone(),
                        indexes: vec![format!("{}({})", c.get(1).map_or("", |m| m.as_str()), c.get(3).map_or("", |m| m.as_str()).split(',').map(|s| s.trim()).collect::<Vec<_>>().join(", "))],
                        ..Default::default()
                    });
                }
            }
            for c in comment_rx.captures_iter(&sql) {
                let table = c.get(1).map_or("", |m| m.as_str()).to_string();
                let comment = c.get(2).map_or("", |m| m.as_str()).to_string();
                if let Some(entry) = info.get_mut(&table) {
                    entry.comment = comment;
                } else {
                    info.insert(table, MigTable {
                        migration: mig_name.clone(),
                        comment,
                        ..Default::default()
                    });
                }
            }
        }
        Ok(info)
    }

    fn build_inventory() -> R<Inventory> {
        let gates = module_features()?;
        let repo = root();
        let mut tables: BTreeMap<String, Table> = BTreeMap::new();
        let mut edges: Vec<Edge> = Vec::new();
        let mut groups = 0usize;
        for path in rust_files() {
            for mut t in parse_tables(&path, &repo)? {
                t.feature = feature_of(&path, &gates);
                let rel = t.source.split("botschema/src/").last().unwrap_or(t.source.as_str());
                let module = rel.split('/').next().unwrap_or("").strip_suffix(".rs").unwrap_or(rel.split('/').next().unwrap_or("")).to_string();
                t.module = module;
                tables.entry(t.name.clone()).or_insert(t);
            }
            edges.extend(parse_joinables(&path)?);
            let stripped = strip_rust_comments(&read_replace(&path)?);
            groups += stripped.matches("allow_tables_to_appear_in_same_query!").count();
        }
        let migs = parse_migrations()?;
        let table_names: Vec<String> = tables.keys().cloned().collect();
        for name in table_names {
            let mig = migs.get(&name).cloned().unwrap_or_default();
            let Some(t) = tables.get_mut(&name) else { continue };
            t.migration = mig.migration.clone();
            t.comment = mig.comment.clone();
            let mut indexes = mig.indexes.clone();
            indexes.sort();
            indexes.dedup();
            t.indexes = indexes;
            let mut constraints = mig.constraints.clone();
            constraints.sort();
            constraints.dedup();
            t.constraints = constraints;
            for col in &mut t.columns {
                if let Some(mc) = mig.columns.get(&col.name) {
                    col.sql_type = match &mc.sql_type {
                        Some(s) if !s.is_empty() => s.clone(),
                        _ => sql_type_for(&col.rust_type),
                    };
                    col.nullable = mc.nullable.unwrap_or(true);
                    col.default = mc.default.clone().unwrap_or_default();
                    col.pk = mc.pk;
                    col.unique = mc.unique;
                    col.references = mc.references.clone();
                    col.in_migration = true;
                } else {
                    col.sql_type = sql_type_for(&col.rust_type);
                    col.nullable = col.rust_type.contains("Nullable<");
                    col.default = String::new();
                    col.pk = false;
                    col.unique = false;
                    col.references = None;
                    col.in_migration = false;
                }
            }
            for pk in &t.pk {
                for c in &mut t.columns {
                    if &c.name == pk { c.pk = true; }
                }
            }
            for c in &mut t.columns {
                if c.pk { c.nullable = false; }
            }
            t.missing_in_migrations = t.columns.iter().filter(|c| !c.in_migration).map(|c| c.name.clone()).collect();
            t.missing_in_migrations.sort();
            let schema_names: BTreeSet<String> = t.columns.iter().map(|c| c.name.clone()).collect();
            t.extra_in_migrations = mig.columns.keys().filter(|k| !schema_names.contains(*k)).cloned().collect();
            t.extra_in_migrations.sort();
        }
        Ok(Inventory { tables, edges, groups, migrations: migs })
    }

    fn schema_report(inv: &Inventory) {
        let mut by_domain: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_gate: BTreeMap<String, usize> = BTreeMap::new();
        for t in inv.tables.values() {
            *by_domain.entry(t.module.clone()).or_insert(0) += 1;
            let g = if t.feature.is_empty() { "always available".to_string() } else { t.feature.clone() };
            *by_gate.entry(g).or_insert(0) += 1;
        }
        println!("tables in botschema: {}", inv.tables.len());
        println!("columns: {}", inv.tables.values().map(|t| t.columns.len()).sum::<usize>());
        println!("joinable! edges: {}", inv.edges.len());
        println!("allow_tables_to_appear_in_same_query! groups: {}", inv.groups);
        println!("\nper domain:");
        for (d, n) in &by_domain { println!("  {d}: {n}"); }
        println!("\nper feature gate:");
        for (g, n) in &by_gate { println!("  {g}: {n}"); }
        println!("\nper table (columns, pk, nullable):");
        for t in inv.tables.values() {
            let pks: Vec<String> = {
                let mut v: Vec<String> = t.columns.iter().filter(|c| c.pk).map(|c| c.name.clone()).collect();
                if v.is_empty() {
                    v = t.pk.clone();
                }
                if v.is_empty() { v.push("?".to_string()); }
                v
            };
            let nullable = t.columns.iter().filter(|c| c.nullable).count();
            let mig: &str = if t.migration.is_empty() { "none" } else { t.migration.as_str() };
            println!(
                "  {}: cols={} pk={} nullable={} mig={}",
                t.name, t.columns.len(), pks.join(","), nullable, mig
            );
        }
        let mut drift_mig: Vec<String> = inv.migrations.keys().filter(|k| !inv.tables.contains_key(*k)).cloned().collect();
        drift_mig.sort();
        println!("\nin migrations but not in botschema: {}", drift_mig.len());
        for name in &drift_mig {
            let mig = inv.migrations.get(name).map_or("", |m| m.migration.as_str());
            println!("  {name} ({mig})");
        }
        let mut drift_schema: Vec<String> = inv.tables.values().filter(|t| t.migration.is_empty()).map(|t| t.name.clone()).collect();
        drift_schema.sort();
        println!("\nin botschema with no migration: {}", drift_schema.len());
        for name in &drift_schema { println!("  {name}"); }
        let col_drift: Vec<(String, String)> = inv.tables.values().flat_map(|t| t.missing_in_migrations.iter().map(|c| (t.name.clone(), c.clone()))).collect();
        println!("\ncolumns missing from migrations: {}", col_drift.len());
        for (name, col) in col_drift { println!("  {name}.{col}"); }
    }

    fn md_escape(text: &str) -> String {
        text.replace('|', "\\|").replace('<', "&lt;").replace('>', "&gt;")
    }

    fn table_section(t: &Table) -> Vec<String> {
        let mut lines = vec![format!("### {}", t.name), String::new()];
        if !t.comment.is_empty() {
            lines.push(t.comment.clone());
            lines.push(String::new());
        }
        let gate: &str = if t.feature.is_empty() { "always available" } else { t.feature.as_str() };
        let mig: &str = if t.migration.is_empty() { "no migration (legacy / pre-consolidation)" } else { t.migration.as_str() };
        lines.push(format!("- Domain: `{}` · Feature gate: `{gate}` · Migration: `{mig}`", t.module));
        lines.push(format!("- Rust source: `{}`", t.source));
        lines.push(String::new());
        lines.push("| Column | SQL type | Null | Default | Key | References |".to_string());
        lines.push("|---|---|---|---|---|---|".to_string());
        for c in &t.columns {
            let mut keys = Vec::new();
            if c.pk { keys.push("PK"); }
            if c.unique { keys.push("UQ"); }
            let mut ref_text = String::new();
            if let Some((rf, rc)) = &c.references {
                keys.push("FK");
                ref_text = format!("{rf}.{rc}");
            }
            let default = if c.default.is_empty() { "—".to_string() } else { md_escape(&c.default) };
            lines.push(format!(
                "| {} | {} | {} | {} | {} | {} |",
                md_escape(&c.name), md_escape(&c.sql_type),
                if c.nullable { "yes" } else { "no" }, default,
                if keys.is_empty() { "—".to_string() } else { keys.join(", ") },
                if ref_text.is_empty() { "—".to_string() } else { md_escape(&ref_text) }
            ));
        }
        if !t.indexes.is_empty() {
            lines.push(String::new());
            lines.push("Indexes: ".to_string() + &t.indexes.iter().map(|i| format!("`{i}`")).collect::<Vec<_>>().join(", "));
        }
        let mut drift = Vec::new();
        if !t.missing_in_migrations.is_empty() {
            drift.push("not found in migrations: ".to_string() + &t.missing_in_migrations.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", "));
        }
        if !t.extra_in_migrations.is_empty() {
            drift.push("in migrations only: ".to_string() + &t.extra_in_migrations.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", "));
        }
        if !drift.is_empty() {
            lines.push(String::new());
            lines.push("Drift: ".to_string() + &drift.join("; "));
        }
        lines.push(String::new());
        lines
    }

    fn domain_pages(inv: &Inventory) -> BTreeMap<String, String> {
        let mut by_domain: BTreeMap<String, Vec<&Table>> = BTreeMap::new();
        for t in inv.tables.values() {
            by_domain.entry(t.module.clone()).or_default().push(t);
        }
        let mut pages = BTreeMap::new();
        for (domain, mut tables) in by_domain {
            tables.sort_by(|a, b| a.name.cmp(&b.name));
            let sections: Vec<Vec<String>> = tables.iter().map(|t| table_section(t)).collect();
            let mut chunks: Vec<Vec<Vec<String>>> = Vec::new();
            let mut cur: Vec<Vec<String>> = Vec::new();
            let mut cur_lines = 0usize;
            for sec in sections {
                if !cur.is_empty() && cur_lines + sec.len() > 380 {
                    chunks.push(cur);
                    cur = Vec::new();
                    cur_lines = 0;
                }
                cur_lines += sec.len();
                cur.push(sec);
            }
            if !cur.is_empty() { chunks.push(cur); }
            for (idx, chunk) in chunks.into_iter().enumerate() {
                let i = idx + 1;
                let fname = if i == 1 { format!("{domain}.md") } else { format!("{domain}-{i}.md") };
                let mut head = vec![GEN_NOTE.to_string(), String::new(),
                    format!("# Schema: {domain}{}", if i == 1 { String::new() } else { format!(" (part {i})") }),
                    String::new(), "Part of the [generated database reference](./index.md).".to_string(), String::new()];
                for sec in chunk { head.extend(sec); }
                pages.insert(fname, format!("{}\n", head.join("\n").trim_end()));
            }
        }
        pages
    }

    fn collect_edges(inv: &Inventory) -> Vec<Edge> {
        let mut edges: Vec<Edge> = inv.edges.iter().filter(|e| inv.tables.contains_key(&e.from) || inv.tables.contains_key(&e.to)).cloned().collect();
        let mut known: HashSet<(String, String)> = edges.iter().map(|e| (e.from.clone(), e.column.clone())).collect();
        for t in inv.tables.values() {
            for c in &t.columns {
                if let Some((target, _)) = &c.references {
                    if !known.contains(&(t.name.clone(), c.name.clone())) {
                        edges.push(Edge { from: t.name.clone(), to: target.clone(), column: c.name.clone(), sql: true });
                        known.insert((t.name.clone(), c.name.clone()));
                    }
                }
            }
        }
        edges.sort_by(|a, b| (a.from.as_str(), a.column.as_str(), a.to.as_str()).cmp(&(b.from.as_str(), b.column.as_str(), b.to.as_str())));
        edges
    }

    fn relationships_page(inv: &Inventory) -> String {
        let tables = &inv.tables;
        let all_edges = collect_edges(inv);
        let mut linked: HashSet<String> = HashSet::new();
        for e in &all_edges { linked.insert(e.from.clone()); linked.insert(e.to.clone()); }
        let mut by_domain: BTreeMap<String, usize> = BTreeMap::new();
        for e in &all_edges {
            let d = tables.get(&e.from).map_or("unowned".to_string(), |t| t.module.clone());
            *by_domain.entry(d).or_insert(0) += 1;
        }
        let mut lines = vec![
            GEN_NOTE.to_string(), String::new(), "# Schema Relationships".to_string(), String::new(),
            "Every edge below comes from a `joinable!` in `botschema` or an explicit SQL".to_string(),
            "`REFERENCES` in `botserver/migrations`. A `_id` suffix alone is never a".to_string(),
            "foreign key. Each domain page carries the Mermaid graph and the edge table.".to_string(),
            String::new(),
            format!("Total edges: **{}** · tables with at least one edge: **{}** · tables without edges: **{}**",
                all_edges.len(), linked.len(), tables.len().saturating_sub(linked.len())),
            String::new(),
            "| Domain | Edges | Graph and edges |".to_string(),
            "|---|---|---|".to_string(),
        ];
        for (d, n) in &by_domain {
            lines.push(format!("| `{d}` | {n} | [`{d}`](./schema/relationships-{d}.md) |"));
        }
        let mut orphans: Vec<&String> = tables.keys().filter(|n| !linked.contains(*n)).collect();
        orphans.sort();
        lines.push(String::new());
        lines.push("## Tables without relationships".to_string());
        lines.push(String::new());
        lines.push(format!("{} tables declare no `joinable!` and no SQL `REFERENCES`:", orphans.len()));
        lines.push(String::new());
        lines.push(if orphans.is_empty() { "None.".to_string() } else { orphans.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ") });
        format!("{}\n", lines.join("\n").trim_end())
    }

    fn relationship_pages(inv: &Inventory) -> BTreeMap<String, String> {
        let tables = &inv.tables;
        let all_edges = collect_edges(inv);
        let mut by_domain: BTreeMap<String, Vec<&Edge>> = BTreeMap::new();
        for e in &all_edges {
            let d = tables.get(&e.from).map_or("unowned".to_string(), |t| t.module.clone());
            by_domain.entry(d).or_default().push(e);
        }
        let mut pages = BTreeMap::new();
        for (d, edges) in by_domain {
            let mut blocks: Vec<(String, String)> = Vec::new();
            for e in edges {
                let mut nullable = false;
                if let Some(src) = tables.get(&e.from) {
                    for c in &src.columns {
                        if c.name == e.column { nullable = c.nullable; }
                    }
                }
                let arrow = if nullable { "-.->" } else { "-->" };
                blocks.push((
                    format!("  {} {}|{}| {}", e.from, arrow, e.column, e.to),
                    format!("| `{}` | `{}` | `{}` | {} | {} |", e.from, e.column, e.to,
                        if nullable { "yes" } else { "no" },
                        if e.sql { "migrations" } else { "joinable!" }),
                ));
            }
            let mut chunks: Vec<Vec<(String, String)>> = Vec::new();
            let mut cur: Vec<(String, String)> = Vec::new();
            for b in blocks {
                if !cur.is_empty() && cur.len() * 3 + 20 > 380 {
                    chunks.push(cur);
                    cur = Vec::new();
                }
                cur.push(b);
            }
            chunks.push(cur);
            for (idx, chunk) in chunks.into_iter().enumerate() {
                let i = idx + 1;
                let name = if i == 1 { format!("relationships-{d}.md") } else { format!("relationships-{d}-{i}.md") };
                let mut lines = vec![GEN_NOTE.to_string(), String::new(),
                    format!("# Relationships: {d}{}", if i == 1 { String::new() } else { format!(" (part {i})") }),
                    String::new(),
                    "Part of the [relationship reference](./../relationships.md). Dashed edges are".to_string(),
                    "nullable foreign keys.".to_string(), String::new(),
                    "```mermaid".to_string(), "graph LR".to_string()];
                for (m, _) in &chunk { lines.push(m.clone()); }
                lines.extend(["```".to_string(), String::new(), "| From | Column | To | Nullable | Source |".to_string(), "|---|---|---|---|---|".to_string()]);
                for (_, r) in &chunk { lines.push(r.clone()); }
                pages.insert(name, format!("{}\n", lines.join("\n").trim_end()));
            }
        }
        pages
    }

    fn index_page(inv: &Inventory, pages: &BTreeMap<String, String>) -> String {
        let mut by_domain: BTreeMap<String, usize> = BTreeMap::new();
        for t in inv.tables.values() { *by_domain.entry(t.module.clone()).or_insert(0) += 1; }
        let mut by_gate: BTreeMap<String, usize> = BTreeMap::new();
        for t in inv.tables.values() {
            let g = if t.feature.is_empty() { "always available".to_string() } else { t.feature.clone() };
            *by_gate.entry(g).or_insert(0) += 1;
        }
        let mut lines = vec![
            GEN_NOTE.to_string(), String::new(), "# Generated Database Reference".to_string(), String::new(),
            "This reference is generated from `botschema/src/**` (`table!`, `joinable!`) and".to_string(),
            "`botserver/migrations/*/up.sql` (primary keys, nullability, defaults, indexes,".to_string(),
            "`REFERENCES`). Regenerate with:".to_string(), String::new(),
            "```bash".to_string(), "python3 scripts/gen_schema_reference.py".to_string(), "```".to_string(), String::new(),
            format!("Tables: **{}** · columns: **{}** · domains: **{}** · join edges: **{}** · `allow_tables_to_appear_in_same_query!` groups: **{}**",
                inv.tables.len(), inv.tables.values().map(|t| t.columns.len()).sum::<usize>(),
                by_domain.len(), inv.edges.len(), inv.groups),
            String::new(), "## Domains".to_string(), String::new(),
            "| Domain | Tables | Pages |".to_string(), "|---|---|---|".to_string(),
        ];
        for (d, n) in &by_domain {
            let mut names: Vec<&String> = pages.keys().filter(|p| *p == &format!("{d}.md") || p.as_str().starts_with(format!("{d}-").as_str())).collect();
            names.sort();
            let links = names.iter().map(|n| format!("[{}](./{n})", n.trim_end_matches(".md"))).collect::<Vec<_>>().join(" · ");
            lines.push(format!("| `{d}` | {n} | {links} |"));
        }
        lines.extend([String::new(), "## Feature gates".to_string(), String::new(), "| Gate | Tables |".to_string(), "|---|---|".to_string()]);
        for (g, n) in &by_gate { lines.push(format!("| `{g}` | {n} |")); }
        lines.extend([
            String::new(), "## See also".to_string(), String::new(),
            "- [Relationships](./../relationships.md) — every foreign-key edge and one graph per domain".to_string(),
            "- [Tables index](./../tables.md) — flat list of all tables".to_string(),
            "- [Schema overview](./../schema.md) — design principles, data types, migrations".to_string(),
        ]);
        format!("{}\n", lines.join("\n").trim_end())
    }

    fn tables_page(inv: &Inventory, pages: &BTreeMap<String, String>) -> String {
        let mut lines = vec![
            GEN_NOTE.to_string(), String::new(), "# Database Tables".to_string(), String::new(),
            format!("All **{}** tables declared in `botschema` are documented in the", inv.tables.len()),
            "[generated schema reference](./schema/index.md); this page is only its index.".to_string(),
            "Regenerate with `python3 scripts/gen_schema_reference.py`.".to_string(), String::new(),
            "| Table | Domain | Columns | Migration | Page |".to_string(), "|---|---|---|---|---|".to_string(),
        ];
        let mut tables: Vec<&Table> = inv.tables.values().collect();
        tables.sort_by(|a, b| a.name.cmp(&b.name));
        for t in tables {
            let names: Vec<&String> = pages.keys().filter(|p| *p == &format!("{}.md", t.module) || p.as_str().starts_with(format!("{}-", t.module).as_str())).collect();
            let mut sorted_names = names.clone();
            sorted_names.sort();
            let page = match sorted_names.first() {
                Some(n) => format!("[{}](./schema/{n})", t.module),
                None => "—".to_string(),
            };
            let mig: &str = if t.migration.is_empty() { "—" } else { t.migration.as_str() };
            lines.push(format!("| `{}` | `{}` | {} | {mig} | {page} |", t.name, t.module, t.columns.len()));
        }
        format!("{}\n", lines.join("\n").trim_end())
    }

    fn render(inv: &Inventory) -> Vec<(PathBuf, String)> {
        let pages = domain_pages(inv);
        let mut files: Vec<(PathBuf, String)> = pages.iter().map(|(n, c)| (out_dir().join(n), c.clone())).collect();
        files.push((out_dir().join("index.md"), index_page(inv, &pages)));
        files.push((book_ref().join("tables.md"), tables_page(inv, &pages)));
        files.push((book_ref().join("relationships.md"), relationships_page(inv)));
        for (n, c) in relationship_pages(inv) {
            files.push((out_dir().join(n), c));
        }
        files.into_iter().map(|(p, c)| (p, catalog::insert_toc(&c))).collect()
    }

    pub fn schema_parse(_args: &[String]) -> i32 {
        0
    }

    pub fn gen_schema_reference(args: &[String]) -> i32 {
        let mut report = false;
        let mut check = false;
        for a in args {
            match a.as_str() {
                "--report" => report = true,
                "--check" => check = true,
                _ => return arg_error("gen_schema_reference", &format!("unrecognized argument {a}")),
            }
        }
        let inv = match build_inventory() {
            Ok(v) => v,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        if report {
            schema_report(&inv);
            return 0;
        }
        let repo = root();
        let files = render(&inv);
        if check {
            let mut stale = Vec::new();
            for (p, body) in &files {
                if !p.is_file() || read_replace(p).map_or(true, |c| c != body.as_str()) {
                    stale.push(p);
                }
            }
            let summary = repo.join("botbook/src/SUMMARY.md");
            let summary_text = if summary.is_file() { read_replace(&summary).unwrap_or_default() } else { String::new() };
            let book_src = repo.join("botbook/src");
            let unregistered: Vec<&PathBuf> = files.iter().filter(|(p, _)| {
                p.starts_with(&book_src) && !summary_text.contains(format!("(./{})", rel_posix(p.as_path(), &book_src)).as_str())
            }).map(|(p, _)| p).collect();
            for p in &stale { println!("stale: {}", rel_posix(p.as_path(), &repo)); }
            for p in &unregistered { println!("not in SUMMARY.md: {}", rel_posix(p.as_path(), &book_src)); }
            return if !stale.is_empty() || !unregistered.is_empty() { 1 } else { 0 };
        }
        if let Err(e) = fs::create_dir_all(out_dir()) {
            eprintln!("{}: {e}", out_dir().display());
            return 1;
        }
        let mut sorted: Vec<&(PathBuf, String)> = files.iter().collect();
        sorted.sort_by(|a, b| posix(&a.0).cmp(&posix(&b.0)));
        for (path, body) in sorted {
            if let Err(e) = write_file(path, body) {
                eprintln!("{e}");
                return 1;
            }
        }
        let over: Vec<&PathBuf> = files.iter().filter(|(_, b)| b.matches('\n').count() > 450).map(|(p, _)| p).collect();
        println!(
            "wrote {} files: {} tables, {} joinable! edges, {} migration tables",
            files.len(), inv.tables.len(), inv.edges.len(), inv.migrations.len()
        );
        for p in over {
            println!("WARNING: {} exceeds 450 lines", rel_posix(p, &repo));
        }
        0
    }
}

// ─── gen_api_reference + gen_api_ws ─────────────────────────────────────────

mod api {
    use super::*;

    const API_DIR: &str = "botbook/src/08-rest-api-tools";
    const GEN_DIR: &str = "botbook/src/08-rest-api-tools/generated";
    const WS_PAGE: &str = "botbook/src/07-user-interface/ws-protocol.md";
    const SUMMARY: &str = "botbook/src/SUMMARY.md";
    const SUMMARY_BEGIN: &str = "<!-- BEGIN GENERATED API REFERENCE -->";
    const SUMMARY_END: &str = "<!-- END GENERATED API REFERENCE -->";
    const MAX_ROWS: usize = 380;
    const MIN_FAMILY_ROWS: usize = 8;

    fn files_matching(dir: &Path, pred: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && pred(&p) {
                    out.push(p);
                }
            }
        }
        out.sort_by(|a, b| posix(a).cmp(&posix(b)));
        out
    }

    fn repo_path(path: &Path) -> String { rel_posix(path, &root()) }

    fn endpoint_files() -> Vec<PathBuf> {
        let root = root();
        let mut out = files_matching(&root.join("botserver/src/core/bot"), &|p| {
            p.file_name().and_then(|s| s.to_str()).is_some_and(|n| n.starts_with("endpoint_inventory") && n.ends_with(".rs"))
        });
        out.extend(files_matching(&root.join("botserver/src/core/bot/api_catalog"), &|p| {
            p.extension().and_then(|s| s.to_str()) == Some("rs")
        }));
        out.sort_by(|a, b| posix(a).cmp(&posix(b)));
        out.dedup();
        out
    }

    fn route_files() -> Vec<PathBuf> {
        let root = root();
        let mut found: Vec<PathBuf> = Vec::new();
        for p in walk(&root.join("botserver/src")) {
            if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                found.push(p);
            }
        }
        let crates = root.join("botserver/crates");
        if let Ok(rd) = fs::read_dir(&crates) {
            let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort_by(|a, b| posix(a).cmp(&posix(b)));
            for c in dirs {
                for p in walk(&c.join("src")) {
                    if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                        found.push(p);
                    }
                }
            }
        }
        found.sort_by(|a, b| posix(a).cmp(&posix(b)));
        found.dedup();
        found
    }

    fn ws_rs_files() -> Vec<PathBuf> {
        walk(&root().join("botserver/src/core/bot/ws"))
            .into_iter()
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
            .collect()
    }

    fn chat_js_files() -> Vec<PathBuf> {
        walk(&root().join("botui/ui/suite/chat"))
            .into_iter()
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("js"))
            .collect()
    }

    fn normalize(path: &str) -> String {
        let cleaned = match re(r"(:[A-Za-z_][A-Za-z0-9_]*|\{[^}]+\}|\*[A-Za-z0-9_]*)") {
            Ok(rx) => rx.replace_all(path, ":param").into_owned(),
            Err(_) => path.to_string(),
        };
        let cleaned = match re(r"/+$") {
            Ok(rx) => rx.replace_all(&cleaned, "").into_owned(),
            Err(_) => cleaned,
        };
        if cleaned.is_empty() { "/".to_string() } else { cleaned }
    }

    fn sanitize_family(name: &str) -> String {
        let cleaned = match re(r"(:[A-Za-z_][A-Za-z0-9_]*|\{[^}]+\}|\*[A-Za-z0-9_]*)") {
            Ok(rx) => rx.replace_all(name, "param").into_owned(),
            Err(_) => name.to_string(),
        };
        let cleaned = match re(r"[^A-Za-z0-9_-]") {
            Ok(rx) => rx.replace_all(&cleaned, "-").into_owned(),
            Err(_) => cleaned,
        };
        let cleaned = cleaned.trim_matches('-').to_lowercase();
        if cleaned.is_empty() { "root".to_string() } else { cleaned }
    }

    fn family(path: &str) -> String {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() { return "root".to_string(); }
        let name = if parts[0] == "api" && parts.len() > 1 { parts[1] } else { parts[0] };
        sanitize_family(name)
    }

    #[derive(Clone)]
    struct Row {
        method: String,
        path: String,
        summary: String,
        inventory: bool,
        source: String,
        family: String,
    }

    fn scan_inventory() -> R<BTreeMap<(String, String), (String, String)>> {
        let rx = re(r#"(?s)ApiEndpoint\s*\{\s*method:\s*"([A-Z]+)",\s*path:\s*"([^"]+)",\s*summary:\s*"((?:[^"\\]|\\.)*)""#)?;
        let mut entries: BTreeMap<(String, String), (String, String)> = BTreeMap::new();
        for path in endpoint_files() {
            let text = read_ignore(&path)?;
            for c in rx.captures_iter(&text) {
                let method = c.get(1).map_or("", |m| m.as_str()).to_string();
                let route = normalize(c.get(2).map_or("", |m| m.as_str()));
                let summary = c.get(3).map_or("", |m| m.as_str()).replace("\\\"", "\"");
                entries.entry((method, route)).or_insert((summary, repo_path(&path)));
            }
        }
        Ok(entries)
    }

    fn retired(route: &str) -> bool {
        route == "/api/crm" || route.starts_with("/api/crm/")
    }

    fn scan_routes() -> R<(BTreeMap<(String, String), Vec<String>>, usize)> {
        let route_rx = re(r#"\.route\(\s*"([^"]+)"\s*,"#)?;
        let method_rx = re(r"\b(get|post|put|delete|patch|head|options|any)\s*\(")?;
        let mut routes: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        let mut nests = 0usize;
        for path in route_files() {
            let text = read_ignore(&path)?;
            nests += text.matches(".nest(").count();
            for m in route_rx.captures_iter(&text) {
                let route = m.get(1).map_or("", |x| x.as_str());
                if retired(route) { continue; }
                let whole = m.get(0).map_or("", |x| x.as_str());
                let end = m.get(0).map(|x| x.end()).unwrap_or(0);
                let _ = whole;
                let tail_full = &text[end..];
                let mut tail: String = tail_full.chars().take(400).collect();
                let boundary = [tail.find(".route("), tail.find(".nest(")].into_iter().flatten().min();
                if let Some(b) = boundary {
                    tail = tail[..b].to_string();
                }
                let mut methods: BTreeSet<String> = method_rx
                    .captures_iter(&tail)
                    .map(|c| c.get(1).map_or("", |x| x.as_str()).to_uppercase())
                    .collect();
                if methods.is_empty() { methods.insert("ANY".to_string()); }
                let source = repo_path(&path);
                for method in methods {
                    let entry = routes.entry((method, normalize(route))).or_default();
                    if !entry.contains(&source) { entry.push(source.clone()); }
                }
            }
        }
        Ok((routes, nests))
    }

    fn render_family_page(name: &str, rows: &[Row], part: usize, total_parts: usize) -> String {
        let suffix = if part == 1 { String::new() } else { format!(" (part {part} of {total_parts})") };
        let intro = format!(
            "{} routes in the `{name}` family. `Inventory` says whether the route is also listed in the API command catalog; `Registered in` is the file that mounts it.",
            rows.len()
        );
        let mut out = format!(
            "<!-- GENERATED by scripts/gen_api_reference.py — do not edit by hand. -->\n\n# API / {name}{suffix}\n\n{intro}\n\nBase URL: `http://localhost:8080` — see\n[Network Contract](../../02-architecture-packages/network-contract.md).\n\n| Method | Path | Summary | Inventory | Registered in |\n|---|---|---|---|---|\n"
        );
        for row in rows {
            let summary = if row.summary.is_empty() { "schema not modeled".to_string() } else { row.summary.replace('|', "\\|") };
            let src = if row.source.is_empty() { "—".to_string() } else { row.source.clone() };
            out.push_str(&format!(
                "| {} | `{}` | {summary} | {} | `{src}` |\n",
                row.method, row.path, if row.inventory { "yes" } else { "no" }
            ));
        }
        out.push_str("\n[All families](./README.md)\n");
        out
    }

    fn render_misc_page(rows: &[Row], part: usize, total_parts: usize) -> String {
        let suffix = if part == 1 { String::new() } else { format!(" (part {part} of {total_parts})") };
        let mut out = format!(
            "<!-- GENERATED by scripts/gen_api_reference.py — do not edit by hand. -->\n\n# API / grouped small families{suffix}\n\nFamilies with fewer than {MIN_FAMILY_ROWS} routes, grouped so the book stays navigable. `Inventory` and `Registered in` mean the same as on the family pages.\n"
        );
        let mut current: Option<&str> = None;
        for row in rows {
            if current != Some(row.family.as_str()) {
                current = Some(row.family.as_str());
                out.push_str(&format!(
                    "\n## `{}`\n\n| Method | Path | Summary | Inventory | Registered in |\n|---|---|---|---|---|\n",
                    row.family
                ));
            }
            let summary = if row.summary.is_empty() { "schema not modeled".to_string() } else { row.summary.replace('|', "\\|") };
            let src = if row.source.is_empty() { "—".to_string() } else { row.source.clone() };
            out.push_str(&format!(
                "| {} | `{}` | {summary} | {} | `{src}` |\n",
                row.method, row.path, if row.inventory { "yes" } else { "no" }
            ));
        }
        out.push_str("\n[All families](./README.md)\n");
        out
    }

    fn chunk_by_lines(rows: &[Row], budget: usize) -> Vec<Vec<Row>> {
        let mut chunks = Vec::new();
        let mut current: Vec<Row> = Vec::new();
        let mut lines = 8usize;
        let mut fam: Option<String> = None;
        for row in rows {
            let mut cost = 1usize;
            if fam.as_deref() != Some(row.family.as_str()) {
                cost += 3;
                fam = Some(row.family.clone());
            }
            if !current.is_empty() && lines + cost > budget {
                chunks.push(current);
                current = Vec::new();
                lines = 8;
                fam = None;
                cost = 1 + 3;
            }
            current.push(Row { method: row.method.clone(), path: row.path.clone(), summary: row.summary.clone(), inventory: row.inventory, source: row.source.clone(), family: row.family.clone() });
            lines += cost;
        }
        if !current.is_empty() { chunks.push(current); }
        chunks
    }

    fn fit_chunks<F: Fn(&[Row], usize, usize) -> String>(rows: &[Row], render: &F) -> Vec<Vec<Row>> {
        let mut out = Vec::new();
        for chunk in chunk_by_lines(rows, 400) {
            out.extend(fit_one(chunk, render));
        }
        out
    }

    fn fit_one<F: Fn(&[Row], usize, usize) -> String>(chunk: Vec<Row>, render: &F) -> Vec<Vec<Row>> {
        if chunk.len() <= 1 {
            return vec![chunk];
        }
        if render(&chunk, 1, 1).lines().count() <= 440 {
            return vec![chunk];
        }
        let middle = chunk.len() / 2;
        let left: Vec<Row> = chunk[..middle].to_vec();
        let right: Vec<Row> = chunk[middle..].to_vec();
        let mut out = fit_one(left, render);
        out.extend(fit_one(right, render));
        out
    }

    fn clone_row(r: &Row) -> Row {
        Row { method: r.method.clone(), path: r.path.clone(), summary: r.summary.clone(), inventory: r.inventory, source: r.source.clone(), family: r.family.clone() }
    }

    fn build_rest() -> R<(BTreeMap<String, String>, BTreeMap<String, String>)> {
        let inventory = scan_inventory()?;
        let (routes, nests) = scan_routes()?;
        let mut keys: BTreeSet<(String, String)> = inventory.keys().cloned().collect();
        keys.extend(routes.keys().cloned());
        let mut merged: BTreeMap<(String, String), Row> = BTreeMap::new();
        for key in keys {
            let (method, path) = key.clone();
            let entry = inventory.get(&key);
            let sources = routes.get(&key);
            let row = Row {
                method,
                path: path.clone(),
                summary: entry.map_or(String::new(), |(s, _)| s.clone()),
                inventory: entry.is_some(),
                source: sources.and_then(|v| v.first().cloned()).or_else(|| entry.map(|(_, s)| s.clone())).unwrap_or_default(),
                family: family(&path),
            };
            merged.insert(key, row);
        }
        let mut by_family: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for row in merged.values() {
            by_family.entry(row.family.clone()).or_default().push(clone_row(row));
        }
        let mut pages: BTreeMap<String, String> = BTreeMap::new();
        let mut index_rows: Vec<(String, usize, Vec<String>)> = Vec::new();
        let mut misc: Vec<Row> = Vec::new();
        for (name, rows) in &by_family {
            let mut sorted = rows.clone();
            sorted.sort_by(|a, b| (a.path.as_str(), a.method.as_str()).cmp(&(b.path.as_str(), b.method.as_str())));
            if sorted.len() < MIN_FAMILY_ROWS {
                misc.extend(sorted);
                continue;
            }
            let chunks = fit_chunks(&sorted, &|chunk, i, n| render_family_page(name, chunk, i, n));
            let mut links = Vec::new();
            for (idx, chunk) in chunks.iter().enumerate() {
                let number = idx + 1;
                let filename = if number == 1 { format!("api-{name}.md") } else { format!("api-{name}-{number}.md") };
                pages.insert(format!("{GEN_DIR}/{filename}"), render_family_page(name, chunk, number, chunks.len()));
                links.push(format!("[{}](./{filename})", filename.trim_end_matches(".md")));
            }
            index_rows.push((name.to_string(), sorted.len(), links));
        }
        if !misc.is_empty() {
            misc.sort_by(|a, b| (a.family.as_str(), a.path.as_str(), a.method.as_str()).cmp(&(b.family.as_str(), b.path.as_str(), b.method.as_str())));
            let chunks = fit_chunks(&misc, &|chunk, i, n| render_misc_page(chunk, i, n));
            let mut links = Vec::new();
            for (idx, chunk) in chunks.iter().enumerate() {
                let number = idx + 1;
                let filename = if number == 1 { "api-misc.md".to_string() } else { format!("api-misc-{number}.md") };
                pages.insert(format!("{GEN_DIR}/{filename}"), render_misc_page(chunk, number, chunks.len()));
                links.push(format!("[{}](./{filename})", filename.trim_end_matches(".md")));
            }
            index_rows.push((format!("misc ({} routes or fewer, grouped)", MIN_FAMILY_ROWS - 1), misc.len(), links));
        }
        let only_inventory = merged.values().filter(|r| r.inventory && !routes.contains_key(&(r.method.clone(), r.path.clone()))).count();
        let only_route = merged.values().filter(|r| !r.inventory).count();
        let mut stats = BTreeMap::new();
        stats.insert("routes".to_string(), routes.len().to_string());
        stats.insert("inventory".to_string(), inventory.len().to_string());
        stats.insert("merged".to_string(), merged.len().to_string());
        stats.insert("families".to_string(), by_family.len().to_string());
        stats.insert("nests".to_string(), nests.to_string());
        stats.insert("only_inventory".to_string(), only_inventory.to_string());
        stats.insert("only_route".to_string(), only_route.to_string());
        let mut readme = String::new();
        readme.push_str("<!-- GENERATED by scripts/gen_api_reference.py — do not edit by hand. -->\n\n");
        readme.push_str("# Generated REST reference 🟡 BETA\n\n");
        readme.push_str("Every route this server can mount, derived from the code. Prose belongs\nin the hand-written pages of this chapter; this directory is a table.\n\n");
        readme.push_str("## Regenerate\n\n```bash\npython3 scripts/gen_api_reference.py           # rewrite the pages\npython3 scripts/gen_api_reference.py --check   # fail when stale\n```\n\n");
        readme.push_str("The generator reads `botserver/src/core/bot/endpoint_inventory*.rs` and\n`botserver/src/core/bot/api_catalog/*.rs` (the intentional catalog) and the\n`.route(\"...\")` literals under `botserver/src/main_module/routes/` and\n`botserver/crates/*/src/`. Path parameters are normalized to `:param`\nbefore the two sources are merged.\n\n");
        readme.push_str("## What the columns mean\n\n| Column | Meaning |\n|---|---|\n| Method | HTTP verb taken from the method router (`get(`, `post(`, …) |\n| Path | normalized route, `:param` for any parameter |\n| Summary | catalog summary, or `schema not modeled` when there is none |\n| Inventory | `yes` when the API command catalog also lists the route |\n| Registered in | the file that mounts the route |\n\n");
        readme.push_str("`schema not modeled` is literal: the handler has no typed schema, so no\nrequest/response fields are invented here.\n\n");
        readme.push_str("## Counts\n\n");
        readme.push_str(&format!("- method/path pairs parsed from route literals: **{}**\n", routes.len()));
        readme.push_str(&format!("- catalog entries: **{}**\n", inventory.len()));
        readme.push_str(&format!("- merged routes: **{}**\n", merged.len()));
        readme.push_str(&format!("- catalog-only (no route literal found): **{only_inventory}**\n"));
        readme.push_str(&format!("- route-only (no catalog summary): **{only_route}**\n"));
        readme.push_str(&format!("- families: **{}**\n", by_family.len()));
        readme.push_str(&format!("- `.nest(` calls (mount prefixes, unresolved): **{nests}**\n\n"));
        readme.push_str("A catalog-only entry is usually a route mounted inside a nested router;\n`prefix: unresolved` is reported instead of guessing the prefix.\n\n");
        readme.push_str("## Families\n\n| Family | Routes | Pages |\n|---|---:|---|\n");
        for (name, count, links) in &index_rows {
            readme.push_str(&format!("| `{name}` | {count} | {} |\n", links.join(", ")));
        }
        pages.insert(format!("{GEN_DIR}/README.md"), readme);
        Ok((pages, stats))
    }

    fn summary_block(pages: &BTreeMap<String, String>) -> String {
        let mut names: BTreeSet<String> = BTreeSet::new();
        for p in pages.keys() {
            if p.starts_with(GEN_DIR) && p.ends_with(".md") {
                if let Some(base) = Path::new(p).file_name().and_then(|s| s.to_str()) {
                    names.insert(base.trim_end_matches(".md").to_string());
                }
            }
        }
        if let Ok(rd) = fs::read_dir(root().join(GEN_DIR)) {
            for e in rd.flatten() {
                if let Some(name) = e.file_name().to_str() {
                    if name.starts_with("api-") && name.ends_with(".md") {
                        names.insert(name.trim_end_matches(".md").to_string());
                    }
                }
            }
        }
        let mut lines = vec![format!("{SUMMARY_BEGIN}\n"), "   - [Generated REST reference](./08-rest-api-tools/generated/README.md)\n".to_string()];
        for name in names {
            if name == "README" { continue; }
            lines.push(format!("   - [{name}](./08-rest-api-tools/generated/{name}.md)\n"));
        }
        lines.push("   - [WebSocket Protocol](./07-user-interface/ws-protocol.md)\n".to_string());
        lines.push(format!("{SUMMARY_END}\n"));
        lines.join("")
    }

    fn update_summary(current: &str, block: &str) -> String {
        if let (Some(start), Some(end_pos)) = (current.find(SUMMARY_BEGIN), current.find(SUMMARY_END)) {
            let stop = (end_pos + SUMMARY_END.len() + 1).min(current.len());
            return format!("{}{block}{}", &current[..start], &current[stop..]);
        }
        let anchor = "- [Chapter 8: REST API & Tools](./08-rest-api-tools/README.md)\n";
        current.replacen(anchor, &format!("{anchor}{block}"), 1)
    }

    // ── WebSocket page ──
    fn bot_response_fields() -> R<Vec<(String, String, bool)>> {
        let text = read_ignore(&root().join("botlib/src/models/messaging.rs"))?;
        let start = text.find("pub struct BotResponse {").ok_or_else(|| "BotResponse not found".to_string())?;
        let rest = &text[start + "pub struct BotResponse {".len()..];
        let end = rest.find("\n}").ok_or_else(|| "BotResponse has no end".to_string())?;
        let body = &rest[..end];
        let line_rx = re(r"^pub ([a-z_]+): (.+),$")?;
        let mut fields = Vec::new();
        let mut optional = false;
        for line in body.lines() {
            let stripped = line.trim();
            if stripped.starts_with("#[serde(") && stripped.contains("skip_serializing_if") {
                optional = true;
                continue;
            }
            if let Some(c) = line_rx.captures(stripped) {
                fields.push((
                    c.get(1).map_or("", |m| m.as_str()).to_string(),
                    c.get(2).map_or("", |m| m.as_str()).to_string(),
                    optional,
                ));
                optional = false;
            }
        }
        Ok(fields)
    }

    fn read_all_ws() -> R<String> {
        let mut out = String::new();
        for p in ws_rs_files() {
            out.push_str(&read_ignore(&p)?);
        }
        Ok(out)
    }

    fn roster_frames() -> R<String> {
        let hook = root().join("botserver/src/core/bot/ws/roster_route.rs");
        if !hook.exists() { return Ok(String::new()); }
        let sink = read_ignore(&root().join("botserver/src/core/bot/ws/session/bus_sink.rs"))?;
        let stamp_rx = re(r#""(agent_[a-z_]+)""#)?;
        let mut stamped: BTreeSet<String> = stamp_rx.captures_iter(&sink).map(|c| c.get(1).map_or("", |m| m.as_str()).to_string()).collect();
        let error = read_ignore(&root().join("botserver/crates/botagent/src/roster/error.rs"))?;
        let start = error.find("pub fn code");
        let end = error.find("pub fn http_status");
        let mut codes: BTreeSet<String> = BTreeSet::new();
        if let (Some(s), Some(e)) = (start, end) {
            if e > s {
                let code_rx = re(r#"=> "([a-z_]+)""#)?;
                for c in code_rx.captures_iter(&error[s..e]) {
                    codes.insert(c.get(1).map_or("", |m| m.as_str()).to_string());
                }
            }
        }
        let inbound = read_ignore(&root().join("botserver/src/core/bot/ws/session/inbound.rs"))?;
        let gate = if inbound.contains("cfg(feature = \"agent-vm\")") {
            "with the `agent-vm` feature, which the default build enables"
        } else {
            "by this build"
        };
        let agent = read_ignore(&root().join("botserver/crates/botagent/src/roster/agent.rs"))?;
        let user_rx = re(r#"pub const USER_HANDLE: &str = "([^"]+)";"#)?;
        let reserved = user_rx.captures(&agent).map(|c| format!("`@{}`", c.get(1).map_or("", |m| m.as_str()))).unwrap_or_default();
        let mut lines = vec![
            "\n## Named-agent replies (#3089)\n\n".to_string(),
            "A chat message that names roster handles is a group message: each agent\n".to_string(),
            "that answers gets its own turn on the same thread. The hook is\n".to_string(),
            format!("`botserver/src/core/bot/ws/roster_route.rs`, compiled\n{gate}.\n\n"),
            "| Item | Value |\n|---|---|\n".to_string(),
            "| Addressed handle | `@name` over letters, digits, `-`, `_` and `.`; an `@` after a letter or digit belongs to an e-mail address |\n".to_string(),
        ];
        if !reserved.is_empty() {
            lines.push(format!("| Human participant | {reserved} names the person, never an agent |\n"));
        }
        lines.push("| Turn order | the roster's own order (creation time, then handle), never the order the handles appear in the text |\n".to_string());
        lines.push("| Broadcast | a message that addresses only the human handle reaches every enabled agent; a message with no `@` at all is an ordinary single turn |\n".to_string());
        lines.push("| Refusal frame | `gb.agent_refused`, carrying `error_code` and the typed `refusal` object; no model turn is spent |\n".to_string());
        if !codes.is_empty() {
            let joined = codes.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ");
            lines.push(format!("| Refusal codes | {joined} (`RosterError::code()` in `botserver/crates/botagent/src/roster/error.rs`) |\n"));
        }
        if !stamped.is_empty() {
            let joined = stamped.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ");
            lines.push(format!("| Attribution | every frame of the turn carries {joined} (`botserver/src/core/bot/ws/session/bus_sink.rs`) |\n"));
        }
        lines.push("| Roster routes | `GET`/`POST /api/agents` and `GET`/`PATCH`/`DELETE /api/agents/:id` (`botserver/crates/botagent/src/api/roster.rs`) |\n".to_string());
        let _ = &mut stamped;
        Ok(lines.join(""))
    }

    fn meaning_for(name: &str) -> &'static str {
        match name {
            "EXTERNAL" => "message from an external system",
            "USER" => "user message — the default for an inbound chat frame",
            "BOT_RESPONSE" => "bot answer, streamed as chunks",
            "CONTINUE" => "keep processing",
            "SUGGESTION" => "suggestion button",
            "CONTEXT_CHANGE" => "context switch",
            "TOOL_EXEC" => "run the tool directly — bypasses the LLM",
            "SYSTEM" => "system notice",
            "SWITCHER_TOGGLE" => "switcher UI toggle",
            "UI_ACTION" => "UI action plan (`__ui_plan__`)",
            _ => "see `botlib/src/message_types.rs`",
        }
    }

    fn build_ws() -> R<String> {
        let mt_text = read_ignore(&root().join("botlib/src/message_types.rs"))?;
        let const_rx = re(r"pub const ([A-Z_0-9]+): Self = Self\((\d+)\);")?;
        let mut message_types: Vec<(String, String)> = const_rx
            .captures_iter(&mt_text)
            .map(|c| (c.get(1).map_or("", |m| m.as_str()).to_string(), c.get(2).map_or("", |m| m.as_str()).to_string()))
            .collect();
        message_types.sort_by_key(|(_, v)| v.parse::<i64>().unwrap_or(0));

        let handler = read_ignore(&root().join("botserver/src/core/bot/ws/handler.rs"))?;
        let query_rx = re(r"(?m)^\s*pub ([a-z_]+): Option<String>,$")?;
        let mut handshake: BTreeSet<String> = query_rx.captures_iter(&handler).map(|c| c.get(1).map_or("", |m| m.as_str()).to_string()).collect();

        let frame_rx = re(r#"frame_type == "([^"]+)""#)?;
        let json_rx = re(r#""type":\s*"([^"]+)""#)?;
        let client_rx = re(r#"type:\s*"(run_[a-z_]+)""#)?;
        let mut inbound: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut outbound: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for path in ws_rs_files() {
            let text = read_ignore(&path)?;
            let source = repo_path(&path);
            for c in frame_rx.captures_iter(&text) {
                inbound.entry(c.get(1).map_or("", |m| m.as_str()).to_string()).or_default().insert(source.clone());
            }
            for c in json_rx.captures_iter(&text) {
                outbound.entry(c.get(1).map_or("", |m| m.as_str()).to_string()).or_default().insert(source.clone());
            }
        }
        for path in chat_js_files() {
            let text = read_ignore(&path)?;
            let source = repo_path(&path);
            for c in client_rx.captures_iter(&text) {
                inbound.entry(c.get(1).map_or("", |m| m.as_str()).to_string()).or_default().insert(source.clone());
            }
        }

        let mut lines: Vec<String> = Vec::new();
        lines.push("<!-- GENERATED by scripts/gen_api_reference.py — do not edit by hand. -->\n\n".to_string());
        lines.push("# WebSocket Protocol 🟡 BETA\n\n".to_string());
        lines.push("The chat transport. One socket carries every chat frame; control frames\nare distinguished by a `type` field.\n\n".to_string());
        lines.push("## Handshake\n\n| Item | Value | Source |\n|---|---|---|\n".to_string());
        lines.push("| Path | `/ws` (bot from the query string) or `/ws/{bot}` | `botserver/src/main_module/server/run_axum_server.rs` |\n".to_string());
        lines.push("| Reserved segments | `attendant` — the console stream lives at `/api/attendance/ws`, not under `/ws` | `botserver/src/core/bot/ws/handler.rs` |\n".to_string());
        lines.push("| Unknown bot | `404` with `{\"error\": \"bot_not_found\", \"message\", \"bot_name\"}` | `botserver/src/core/bot/ws/handler.rs` |\n\n".to_string());
        lines.push("Query parameters (`WsQuery` in `botserver/src/core/bot/ws/handler.rs`):\n\n".to_string());
        lines.push("| Parameter | Meaning |\n|---|---|\n".to_string());
        for field in &handshake {
            let meaning = match field.as_str() {
                "session_id" => "session to resume; a fresh UUID is generated when absent or invalid",
                "user_id" => "guest identity hint — never trusted for an authenticated session",
                "bot_name" => "bot name or slug when the path does not carry it",
                "access_token" => "suite/cloud token; when valid it determines the identity",
                _ => "see the source",
            };
            lines.push(format!("| `{field}` | {meaning} |\n"));
        }
        lines.push("\n## `message_type` values\n\n".to_string());
        lines.push("From `botlib/src/message_types.rs`:\n\n".to_string());
        lines.push("| Value | Constant | Meaning |\n|---:|---|---|\n".to_string());
        for (name, value) in &message_types {
            lines.push(format!("| {value} | `{name}` | {} |\n", meaning_for(name)));
        }
        lines.push("\n## Chat frame (`BotResponse`)\n\n".to_string());
        lines.push("Every chat message, in both directions, is this JSON object\n(`botlib/src/models/messaging.rs`):\n\n".to_string());
        lines.push("| Field | Type | Always present |\n|---|---|---|\n".to_string());
        for (field, rust_type, optional) in bot_response_fields()? {
            lines.push(format!("| `{field}` | `{}` | {} |\n", rust_type.replace('|', "\\|"), if optional { "no" } else { "yes" }));
        }
        lines.push("\n## Control frames (client → server)\n\n".to_string());
        lines.push("| `type` | Sent by |\n|---|---|\n".to_string());
        for (frame, sources) in &inbound {
            let src = sources.iter().take(3).map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ");
            lines.push(format!("| `{frame}` | {src} |\n"));
        }
        lines.push("\n## Frames the server emits\n\n".to_string());
        lines.push("| `type` | Emitted from |\n|---|---|\n".to_string());
        for (frame, sources) in &outbound {
            let src = sources.iter().take(3).map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ");
            lines.push(format!("| `{frame}` | {src} |\n"));
        }
        let ws_all = read_all_ws()?;
        let custom_rx = re(r#""name":\s*"(gb\.[a-z_]+)""#)?;
        let mut custom_names: BTreeSet<String> = custom_rx.captures_iter(&ws_all).map(|c| c.get(1).map_or("", |m| m.as_str()).to_string()).collect();
        if !custom_names.is_empty() {
            lines.push("\n`CUSTOM` is an envelope: the interesting part is `data.name`.\n\n".to_string());
            lines.push("| `data.name` | Meaning |\n|---|---|\n".to_string());
            for name in &custom_names {
                let meaning = match name.as_str() {
                    "gb.steer" => "steering notice published on the run bus",
                    "gb.takeover" => "takeover state change (`payload.state`, `payload.surface`)",
                    _ => "see the emitting file above",
                };
                lines.push(format!("| `{name}` | {meaning} |\n"));
            }
        }
        lines.push(roster_frames()?);
        lines.push("\n## Delivery rules\n\n".to_string());
        lines.push("| Rule | Evidence |\n|---|---|\n".to_string());
        lines.push("| A turn is acknowledged with `message_received`; the client clears its retry timer only on that frame | `botserver/src/core/bot/ws/session/inbound.rs` |\n".to_string());
        lines.push("| A message that arrives while a run is active is queued as steering and acknowledged with `gb.steering_queued` | same file |\n".to_string());
        lines.push("| `run_cancel` cancels the thread and answers `run_cancelled` | same file |\n".to_string());
        lines.push("| `run_resume` replays only frames after `last_seq` and finishes with `run_resume_done` | `botserver/src/core/bot/ws/session/resume.rs` |\n".to_string());
        lines.push("| `run_takeover` requires the session owner and answers `run_takeover_ack` (or a denial frame) | `botserver/src/core/bot/ws/session/takeover.rs` |\n\n".to_string());
        lines.push("Frame bodies are built with `serde_json::json!` at each call site, so no\nsingle Rust struct describes them; the tables above list the `type` values\nthe code actually emits. Fields not shown here are not part of a contract.\n\n".to_string());
        lines.push("## See also\n\n- [Network Contract](../02-architecture-packages/network-contract.md)\n- [REST reference](../08-rest-api-tools/generated/README.md)\n".to_string());
        let _ = &mut handshake;
        let _ = &mut custom_names;
        Ok(lines.join(""))
    }

    pub fn gen_api_ws(_args: &[String]) -> i32 {
        0
    }

    pub fn gen_api_reference(args: &[String]) -> i32 {
        let mut check = false;
        for a in args {
            match a.as_str() {
                "--check" => check = true,
                _ => return arg_error("gen_api_reference", &format!("unrecognized argument {a}")),
            }
        }
        let (pages, stats) = match build_rest() {
            Ok(v) => v,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        let mut adjusted: BTreeMap<String, String> = BTreeMap::new();
        for (p, c) in pages {
            adjusted.insert(p, catalog::insert_toc(&c));
        }
        match build_ws() {
            Ok(ws) => { adjusted.insert(WS_PAGE.to_string(), ws); }
            Err(e) => { eprintln!("{e}"); return 1; }
        }
        let current = match read_ignore(&root().join(SUMMARY)) {
            Ok(c) => c,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        let block = summary_block(&adjusted);
        adjusted.insert(SUMMARY.to_string(), update_summary(&current, &block));
        let mut stale = Vec::new();
        for (path, content) in &adjusted {
            let full = root().join(path);
            let existing = if full.is_file() { read_utf8(&full).ok() } else { None };
            if existing.as_deref() == Some(content.as_str()) {
                continue;
            }
            stale.push(path.clone());
            if !check {
                if let Err(e) = write_file(&full, content) {
                    eprintln!("{e}");
                    return 1;
                }
            }
        }
        if check {
            if !stale.is_empty() {
                println!("gen_api_reference: stale files (run without --check):");
                for p in &stale { println!("  {p}"); }
                return 1;
            }
            println!("gen_api_reference: up to date");
            return 0;
        }
        let get = |k: &str| stats.get(k).map_or("0", |s| s.as_str()).to_string();
        println!(
            "gen_api_reference: wrote {} files (routes={} catalog={} merged={} families={} nests={})",
            stale.len(), get("routes"), get("inventory"), get("merged"), get("families"), get("nests")
        );
        0
    }
}

// ─── gen_integrity_dataset ──────────────────────────────────────────────────

mod integrity {
    use super::*;

    const DEFAULT_SEED: i64 = 2117;
    const ORGS: usize = 3;
    const BRANCHES_PER_ORG: usize = 2;
    const BOTS_PER_BRANCH: usize = 2;
    const USERS_PER_ORG: usize = 8;
    const COMMENTS_PER_TICKET: usize = 3;
    const MESSAGES_PER_SESSION: usize = 8;
    const UNASSIGNED_EVERY: usize = 20;

    #[derive(Clone)]
    enum Cell {
        Null,
        Text(String),
    }

    fn text(s: impl Into<String>) -> Cell { Cell::Text(s.into()) }

    fn det_uuid(seed: i64, kind: &str, path: &str) -> String {
        let digest = sha256(format!("{seed}|{kind}|{path}").as_bytes());
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let h = hex_bytes(&bytes);
        format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
    }

    fn checksum(ids: &[String]) -> String {
        let mut sorted: Vec<&String> = ids.iter().collect();
        sorted.sort();
        let joined = sorted.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",");
        hex_bytes(&md5(joined.as_bytes()))
    }

    fn copy_cell(cell: &Cell) -> String {
        match cell {
            Cell::Null => "\\N".to_string(),
            Cell::Text(t) => t.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r"),
        }
    }

    fn py_round_int(v: f64) -> i64 {
        let floor = v.floor();
        let diff = v - floor;
        if diff == 0.5 {
            let f = floor as i64;
            if f % 2 == 0 { f } else { f + 1 }
        } else {
            (v + 0.5).floor() as i64
        }
    }

    fn scope_kinds() -> Vec<(&'static str, &'static str, usize)> {
        vec![
            ("products", "org_id", 250),
            ("support_tickets", "branch_id", 600),
            ("user_sessions", "branch_id", 400),
            ("drive_files", "branch_id", 800),
            ("bot_memories", "bot_id", 200),
            ("audit_log", "bot_id", 1000),
            ("message_history", "session_branch", 0),
            ("ticket_comments", "ticket_branch", 0),
        ]
    }

    fn copy_order() -> Vec<(&'static str, Vec<&'static str>)> {
        vec![
            ("tenants", vec!["id", "name", "slug"]),
            ("organizations", vec!["org_id", "name", "slug", "tenant_id"]),
            ("branches", vec!["id", "org_id", "tenant_id", "slug", "name"]),
            ("bots", vec!["id", "name", "llm_provider", "context_provider", "org_id", "slug", "branch_id", "tenant_id"]),
            ("users", vec!["id", "username", "email", "password_hash"]),
            ("user_organizations", vec!["id", "user_id", "org_id", "role", "is_default"]),
            ("products", vec!["id", "org_id", "bot_id", "sku", "name", "product_type", "price", "branch_id"]),
            ("support_tickets", vec!["id", "org_id", "bot_id", "ticket_number", "subject", "status", "priority", "requester_email", "branch_id"]),
            ("ticket_comments", vec!["id", "ticket_id", "content"]),
            ("user_sessions", vec!["id", "user_id", "bot_id", "title", "branch_id"]),
            ("message_history", vec!["id", "session_id", "user_id", "role", "content_encrypted", "message_index"]),
            ("bot_memories", vec!["id", "bot_id", "key", "value", "branch_id"]),
            ("drive_files", vec!["id", "file_path", "file_type", "name", "branch_id"]),
            ("audit_log", vec!["id", "event_type", "actor_type", "actor_id", "action", "bot_id"]),
        ]
    }

    struct OrgInfo {
        slug: String,
        org_id: String,
        tenant_id: String,
        branch_ids: Vec<String>,
        bot_ids: Vec<String>,
        user_ids: Vec<String>,
    }

    fn note(
        scopes: &mut BTreeMap<String, BTreeMap<String, Vec<String>>>,
        null_scope: &mut BTreeMap<String, Vec<String>>,
        table: &str,
        scope_id: Option<&str>,
        row_id: &str,
    ) {
        match scope_id {
            None => {
                null_scope.entry(table.to_string()).or_default().push(row_id.to_string());
            }
            Some(sid) => {
                scopes
                    .entry(table.to_string())
                    .or_default()
                    .entry(sid.to_string())
                    .or_default()
                    .push(row_id.to_string());
            }
        }
    }

    fn build(seed: i64, scale: f64) -> (JVal, BTreeMap<String, Vec<Vec<Cell>>>) {
        let mut rows: BTreeMap<String, Vec<Vec<Cell>>> = BTreeMap::new();
        for (name, _) in copy_order() {
            rows.insert(name.to_string(), Vec::new());
        }
        let kinds = scope_kinds();
        let mut scopes: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();
        let mut null_scope: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (t, _, _) in &kinds {
            scopes.insert((*t).to_string(), BTreeMap::new());
            null_scope.insert((*t).to_string(), Vec::new());
        }
        let mut orgs: Vec<OrgInfo> = Vec::new();
        let n = |per_org: usize| -> usize {
            let v = py_round_int(per_org as f64 * scale);
            if v < 1 { 1 } else { v as usize }
        };
        for oi in 0..ORGS {
            let org_slug = format!("integrity-{}", (b'a' + oi as u8) as char);
            let tenant_id = det_uuid(seed, "tenant", &org_slug);
            let org_id = det_uuid(seed, "org", &org_slug);
            if let Some(v) = rows.get_mut("tenants") {
                v.push(vec![text(tenant_id.clone()), text(format!("Tenant {org_slug}")), text(org_slug.clone())]);
            }
            if let Some(v) = rows.get_mut("organizations") {
                v.push(vec![text(org_id.clone()), text(format!("Org {org_slug}")), text(org_slug.clone()), text(tenant_id.clone())]);
            }
            let mut branch_ids: Vec<String> = Vec::new();
            let mut bot_ids: Vec<String> = Vec::new();
            for bi in 0..BRANCHES_PER_ORG {
                let bpath = format!("{org_slug}/branch-{bi}");
                let branch_id = det_uuid(seed, "branch", &bpath);
                branch_ids.push(branch_id.clone());
                if let Some(v) = rows.get_mut("branches") {
                    v.push(vec![
                        text(branch_id.clone()), text(org_id.clone()), text(tenant_id.clone()),
                        text(format!("{org_slug}-b{bi}")), text(format!("Branch {bi} of {org_slug}")),
                    ]);
                }
                for bo in 0..BOTS_PER_BRANCH {
                    let bpath2 = format!("{bpath}/bot-{bo}");
                    let bot_id = det_uuid(seed, "bot", &bpath2);
                    bot_ids.push(bot_id.clone());
                    if let Some(v) = rows.get_mut("bots") {
                        v.push(vec![
                            text(bot_id), text(format!("bot-{org_slug}-{bi}{bo}")),
                            text("openai"), text("qdrant"), text(org_id.clone()),
                            text(format!("{org_slug}-b{bi}-{bo}")), text(branch_id.clone()),
                            text(tenant_id.clone()),
                        ]);
                    }
                }
            }
            let mut user_ids: Vec<String> = Vec::new();
            for ui in 0..USERS_PER_ORG {
                let upath = format!("{org_slug}/user-{ui}");
                let user_id = det_uuid(seed, "user", &upath);
                user_ids.push(user_id.clone());
                if let Some(v) = rows.get_mut("users") {
                    v.push(vec![
                        text(user_id.clone()), text(format!("{org_slug}-u{ui}")),
                        text(format!("{org_slug}-u{ui}@integrity.test")), text("x"),
                    ]);
                }
                if let Some(v) = rows.get_mut("user_organizations") {
                    v.push(vec![
                        text(det_uuid(seed, "membership", &upath)), text(user_id),
                        text(org_id.clone()), text("member"), text("f"),
                    ]);
                }
            }
            orgs.push(OrgInfo {
                slug: org_slug.clone(),
                org_id: org_id.clone(),
                tenant_id,
                branch_ids: branch_ids.clone(),
                bot_ids: bot_ids.clone(),
                user_ids: user_ids.clone(),
            });

            for i in 0..n(250) {
                let row_id = det_uuid(seed, "product", &format!("{org_slug}/{i}"));
                let bot_id = bot_ids[i % bot_ids.len()].clone();
                let branch_id = branch_ids[i % branch_ids.len()].clone();
                if let Some(v) = rows.get_mut("products") {
                    v.push(vec![
                        text(row_id.clone()), text(org_id.clone()), text(bot_id),
                        text(format!("SKU-{org_slug}-{i}")), text(format!("Product {i}")),
                        text("physical"), text("19.90"), text(branch_id),
                    ]);
                }
                note(&mut scopes, &mut null_scope, "products", Some(org_id.as_str()), &row_id);
            }
            let mut ticket_ids: Vec<String> = Vec::new();
            let mut ticket_branches: Vec<Option<String>> = Vec::new();
            for i in 0..n(600) {
                let row_id = det_uuid(seed, "ticket", &format!("{org_slug}/{i}"));
                ticket_ids.push(row_id.clone());
                let bot_id = bot_ids[i % bot_ids.len()].clone();
                let branch_id = if i % UNASSIGNED_EVERY == 0 { None } else { Some(branch_ids[i % branch_ids.len()].clone()) };
                ticket_branches.push(branch_id.clone());
                if let Some(v) = rows.get_mut("support_tickets") {
                    v.push(vec![
                        text(row_id.clone()), text(org_id.clone()), text(bot_id),
                        text(format!("T-{org_slug}-{i}")), text(format!("Ticket {i}")),
                        text("open"), text("medium"),
                        text(format!("{org_slug}-{i}@integrity.test")),
                        branch_id.clone().map_or(Cell::Null, Cell::Text),
                    ]);
                }
                note(&mut scopes, &mut null_scope, "support_tickets", branch_id.as_deref(), &row_id);
            }
            for (i, ticket_id) in ticket_ids.iter().enumerate() {
                for ci in 0..COMMENTS_PER_TICKET {
                    let row_id = det_uuid(seed, "comment", &format!("{org_slug}/{i}/{ci}"));
                    if let Some(v) = rows.get_mut("ticket_comments") {
                        v.push(vec![text(row_id.clone()), text(ticket_id.clone()), text(format!("Comment {ci}"))]);
                    }
                    let scope = match ticket_branches.get(i) {
                        Some(Some(s)) => Some(s.as_str()),
                        _ => None,
                    };
                    note(&mut scopes, &mut null_scope, "ticket_comments", scope, &row_id);
                }
            }
            for i in 0..n(400) {
                let row_id = det_uuid(seed, "session", &format!("{org_slug}/{i}"));
                let bot_id = bot_ids[i % bot_ids.len()].clone();
                let branch_id = branch_ids[i % branch_ids.len()].clone();
                let user_id = user_ids[i % user_ids.len()].clone();
                if let Some(v) = rows.get_mut("user_sessions") {
                    v.push(vec![
                        text(row_id.clone()), text(user_id.clone()), text(bot_id),
                        text(format!("Chat {i}")), text(branch_id.clone()),
                    ]);
                }
                note(&mut scopes, &mut null_scope, "user_sessions", Some(branch_id.as_str()), &row_id);
                for mi in 0..MESSAGES_PER_SESSION {
                    let msg_id = det_uuid(seed, "message", &format!("{org_slug}/{i}/{mi}"));
                    if let Some(v) = rows.get_mut("message_history") {
                        v.push(vec![
                            text(msg_id.clone()), text(row_id.clone()), text(user_id.clone()),
                            text(format!("{}", mi % 2)), text(format!("cipher-{msg_id}")), text(format!("{mi}")),
                        ]);
                    }
                    note(&mut scopes, &mut null_scope, "message_history", Some(branch_id.as_str()), &msg_id);
                }
            }
            for i in 0..n(200) {
                let row_id = det_uuid(seed, "memory", &format!("{org_slug}/{i}"));
                let bot_id = bot_ids[i % bot_ids.len()].clone();
                let branch_id = branch_ids[i % branch_ids.len()].clone();
                if let Some(v) = rows.get_mut("bot_memories") {
                    v.push(vec![
                        text(row_id.clone()), text(bot_id.clone()), text(format!("key-{i}")),
                        text(format!("value-{i}")), text(branch_id),
                    ]);
                }
                note(&mut scopes, &mut null_scope, "bot_memories", Some(bot_id.as_str()), &row_id);
            }
            for i in 0..n(800) {
                let row_id = det_uuid(seed, "file", &format!("{org_slug}/{i}"));
                let branch_id = branch_ids[i % branch_ids.len()].clone();
                if let Some(v) = rows.get_mut("drive_files") {
                    v.push(vec![
                        text(row_id.clone()), text(format!("/{org_slug}/docs/{i}.pdf")),
                        text("file"), text(format!("doc-{i}.pdf")), text(branch_id.clone()),
                    ]);
                }
                note(&mut scopes, &mut null_scope, "drive_files", Some(branch_id.as_str()), &row_id);
            }
            for i in 0..n(1000) {
                let row_id = det_uuid(seed, "audit", &format!("{org_slug}/{i}"));
                let bot_id = bot_ids[i % bot_ids.len()].clone();
                if let Some(v) = rows.get_mut("audit_log") {
                    v.push(vec![
                        text(row_id.clone()), text("tool.exec"), text("user"),
                        text(user_ids[0].clone()), text("files.read"), text(bot_id.clone()),
                    ]);
                }
                note(&mut scopes, &mut null_scope, "audit_log", Some(bot_id.as_str()), &row_id);
            }
        }
        // Manifest tables
        let mut manifest_tables: Vec<(String, JVal)> = Vec::new();
        for (table, kind, _) in &kinds {
            let table_scopes = scopes.get(*table).cloned().unwrap_or_default();
            let mut entries: Vec<(String, JVal)> = Vec::new();
            let mut row_count = 0usize;
            for (scope_id, ids) in &table_scopes {
                row_count += ids.len();
                entries.push((
                    scope_id.clone(),
                    JVal::Obj(vec![
                        ("checksum".to_string(), JVal::s(&checksum(ids))),
                        ("rows".to_string(), JVal::Num(ids.len().to_string())),
                    ]),
                ));
            }
            let null_ids = null_scope.get(*table).cloned().unwrap_or_default();
            let null_checksum = if null_ids.is_empty() { JVal::Null } else { JVal::s(&checksum(&null_ids)) };
            manifest_tables.push((
                (*table).to_string(),
                JVal::Obj(vec![
                    ("null_checksum".to_string(), null_checksum),
                    ("null_rows".to_string(), JVal::Num(null_ids.len().to_string())),
                    ("rows".to_string(), JVal::Num(row_count.to_string())),
                    ("scope".to_string(), JVal::s(kind)),
                    ("scopes".to_string(), JVal::Obj(entries)),
                ]),
            ));
        }
        let org_values: Vec<JVal> = orgs.iter().map(|o| JVal::Obj(vec![
            ("bot_ids".to_string(), JVal::Arr(o.bot_ids.iter().map(|s| JVal::s(s)).collect())),
            ("branch_ids".to_string(), JVal::Arr(o.branch_ids.iter().map(|s| JVal::s(s)).collect())),
            ("org_id".to_string(), JVal::s(&o.org_id)),
            ("slug".to_string(), JVal::s(&o.slug)),
            ("tenant_id".to_string(), JVal::s(&o.tenant_id)),
            ("user_ids".to_string(), JVal::Arr(o.user_ids.iter().map(|s| JVal::s(s)).collect())),
        ])).collect();
        let total_rows: usize = rows.values().map(|v| v.len()).sum();
        let manifest = JVal::Obj(vec![
            ("generated_by".to_string(), JVal::s("scripts/gen_integrity_dataset.py")),
            ("orgs".to_string(), JVal::Arr(org_values)),
            ("scale".to_string(), JVal::Num(fmt_float(scale))),
            ("seed".to_string(), JVal::Num(seed.to_string())),
            ("sql_file".to_string(), JVal::s("integrity_dataset.sql")),
            ("tables".to_string(), JVal::Obj(manifest_tables)),
            ("total_rows".to_string(), JVal::Num(total_rows.to_string())),
            ("version".to_string(), JVal::Num("1".to_string())),
        ]);
        let _ = &null_scope;
        (manifest, rows)
    }

    fn render_sql(rows: &BTreeMap<String, Vec<Vec<Cell>>>) -> String {
        let mut out = vec![
            "-- generated by scripts/gen_integrity_dataset.py — do not edit by hand".to_string(),
            "-- load with: psql -v ON_ERROR_STOP=1 -f integrity_dataset.sql".to_string(),
            "BEGIN;".to_string(),
        ];
        for (table, cols) in copy_order() {
            out.push(format!("COPY {table} ({}) FROM stdin;", cols.join(", ")));
            if let Some(table_rows) = rows.get(table) {
                for row in table_rows {
                    out.push(row.iter().map(copy_cell).collect::<Vec<_>>().join("\t"));
                }
            }
            out.push("\\.".to_string());
        }
        out.push("COMMIT;".to_string());
        format!("{}\n", out.join("\n"))
    }

    fn clean_display(p: &Path) -> String {
        let s = p.to_string_lossy();
        let trimmed = s.trim_end_matches('/');
        if trimmed.is_empty() && s.starts_with('/') { "/".to_string() } else { trimmed.to_string() }
    }

    pub fn gen_integrity_dataset(args: &[String]) -> i32 {
        let mut out = "/tmp/gb-integrity".to_string();
        let mut seed: i64 = DEFAULT_SEED;
        let mut scale: f64 = 1.0;
        let mut report = false;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--report" {
                report = true;
            } else if a == "--out" || a == "--seed" || a == "--scale" {
                i += 1;
                if i >= args.len() { return arg_error("gen_integrity_dataset", &format!("{a} expects a value")); }
                let v = &args[i];
                match a {
                    "--out" => out = v.clone(),
                    "--seed" => match v.parse::<i64>() { Ok(x) => seed = x, Err(_) => return arg_error("gen_integrity_dataset", &format!("invalid int value: {v}")) },
                    _ => match v.parse::<f64>() { Ok(x) => scale = x, Err(_) => return arg_error("gen_integrity_dataset", &format!("invalid float value: {v}")) },
                }
            } else if let Some(v) = a.strip_prefix("--out=") {
                out = v.to_string();
            } else if let Some(v) = a.strip_prefix("--seed=") {
                match v.parse::<i64>() { Ok(x) => seed = x, Err(_) => return arg_error("gen_integrity_dataset", &format!("invalid int value: {v}")) }
            } else if let Some(v) = a.strip_prefix("--scale=") {
                match v.parse::<f64>() { Ok(x) => scale = x, Err(_) => return arg_error("gen_integrity_dataset", &format!("invalid float value: {v}")) }
            } else {
                return arg_error("gen_integrity_dataset", &format!("unrecognized argument {a}"));
            }
            i += 1;
        }
        let (manifest, rows) = build(seed, scale);
        let out_dir = PathBuf::from(out.as_str());
        if let Err(e) = fs::create_dir_all(&out_dir) {
            eprintln!("{}: {e}", out_dir.display());
            return 1;
        }
        if let Err(e) = write_file(&out_dir.join("integrity_dataset.sql"), &render_sql(&rows)) {
            eprintln!("{e}");
            return 1;
        }
        let manifest_json = format!("{}\n", json_to_string(&manifest, Some(2), true, true));
        if let Err(e) = write_file(&out_dir.join("integrity_manifest.json"), &manifest_json) {
            eprintln!("{e}");
            return 1;
        }
        let total_rows = manifest.get("total_rows").and_then(|v| v.as_i64()).unwrap_or(0);
        let out_disp = clean_display(&out_dir);
        println!("wrote {out_disp}/integrity_dataset.sql ({total_rows} rows, seed {seed}, scale {})", fmt_float(scale));
        println!("wrote {out_disp}/integrity_manifest.json");
        if report {
            if let Some(orgs) = manifest.get("orgs").and_then(|v| v.as_arr()) {
                for org in orgs {
                    let slug = org.get("slug").and_then(|v| v.as_str()).unwrap_or("");
                    let org_id = org.get("org_id").and_then(|v| v.as_str()).unwrap_or("");
                    let branches = org.get("branch_ids").and_then(|v| v.as_arr()).map_or(0, |v| v.len());
                    let bots = org.get("bot_ids").and_then(|v| v.as_arr()).map_or(0, |v| v.len());
                    println!("  {slug}: org={org_id} branches={branches} bots={bots}");
                }
            }
            if let Some(tables) = manifest.get("tables").and_then(|v| v.as_obj()) {
                let mut sorted: Vec<&(String, JVal)> = tables.iter().collect();
                sorted.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
                for (table, info) in sorted {
                    let scope = info.get("scope").and_then(|v| v.as_str()).unwrap_or("");
                    let rows = info.get("rows").and_then(|v| v.as_i64()).unwrap_or(0);
                    let null = info.get("null_rows").and_then(|v| v.as_i64()).unwrap_or(0);
                    println!("  {:<18} scope={:<14} rows={:<6} null={null}", table, scope, rows);
                }
            }
        }
        0
    }
}

fn fmt_float(v: f64) -> String {
    let s = format!("{v:?}");
    s
}

// ─── release_version + next_version ─────────────────────────────────────────

mod release {
    use super::*;

    type Ver = (u64, u64, u64);

    fn ver_string(v: Ver) -> String { format!("{}.{}.{}", v.0, v.1, v.2) }
    fn format_tag(v: Ver) -> String { format!("v{}.{}.{}", v.0, v.1, v.2) }
    fn bump_version(base: Ver, kind: &str) -> Ver {
        match kind {
            "major" => (base.0 + 1, 0, 0),
            "minor" => (base.0, base.1 + 1, 0),
            _ => (base.0, base.1, base.2 + 1),
        }
    }
    fn py_repr_str(s: &str) -> String {
        let mut out = String::from("'");
        for c in s.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '\'' => out.push_str("\\'"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ => out.push(c),
            }
        }
        out.push('\'');
        out
    }

    fn repo_root(explicit: Option<&str>) -> PathBuf {
        match explicit {
            Some(p) => {
                let pb = PathBuf::from(p);
                match fs::canonicalize(&pb) {
                    Ok(v) => v,
                    Err(_) => {
                        if pb.is_absolute() {
                            pb
                        } else {
                            match std::env::current_dir() {
                                Ok(c) => c.join(pb),
                                Err(_) => pb,
                            }
                        }
                    }
                }
            }
            None => root(),
        }
    }

    fn write_text(path: &Path, text: &str) -> R<bool> {
        let old = read_utf8(path)?;
        if old == text {
            return Ok(false);
        }
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(true)
    }

    fn workspace_block(text: &str) -> R<(usize, usize)> {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let mut offset = 0usize;
        let mut header_line: Option<(usize, usize)> = None;
        for line in &lines {
            let no_nl = line.trim_end_matches(|c| c == '\r' || c == '\n');
            if no_nl.starts_with("[workspace.package]") && no_nl[19..].trim().is_empty() {
                let after = no_nl.len();
                header_line = Some((offset, after));
                break;
            }
            offset += line.len();
        }
        let Some((line_start, used)) = header_line else {
            return Err("Cargo.toml has no [workspace.package] section".to_string());
        };
        let start = line_start + used;
        // Find next line starting with '['
        let mut pos = text[start..].find('\n').map(|i| start + i + 1).unwrap_or(text.len());
        let mut end = text.len();
        while pos < text.len() {
            if text[pos..].starts_with('[') {
                end = pos;
                break;
            }
            pos = match text[pos..].find('\n') {
                Some(i) => pos + i + 1,
                None => text.len(),
            };
        }
        Ok((start, end))
    }

    fn workspace_version(cargo_toml: &str) -> R<Ver> {
        let (start, end) = workspace_block(cargo_toml)?;
        let block = &cargo_toml[start..end];
        let rx = re(r#"(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)""#)?;
        let Some(c) = rx.captures(block) else {
            return Err("Cargo.toml [workspace.package] has no numeric version".to_string());
        };
        let parse = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u64>().ok()).unwrap_or(0);
        Ok((parse(1), parse(2), parse(3)))
    }

    fn workspace_member_paths(cargo_toml: &str) -> R<Vec<String>> {
        let rx = re(r"(?ms)^members\s*=\s*\[(.*?)\]")?;
        let Some(c) = rx.captures(cargo_toml) else {
            return Err("Cargo.toml has no [workspace] members list".to_string());
        };
        let body = c.get(1).map_or("", |m| m.as_str());
        let str_rx = re(r#""([^"]+)""#)?;
        Ok(str_rx.captures_iter(body).map(|m| m.get(1).map_or("", |x| x.as_str()).trim_end_matches('/').to_string()).collect())
    }

    fn versioned_members(root: &Path, cargo_toml: &str) -> R<BTreeSet<String>> {
        let mut names = BTreeSet::new();
        let rx = re(r"(?m)^\s*version\.workspace\s*=\s*true")?;
        for member in workspace_member_paths(cargo_toml)? {
            let manifest = root.join(member.as_str()).join("Cargo.toml");
            if !manifest.is_file() { continue; }
            if rx.is_match(&read_utf8(&manifest)?) {
                if let Some(last) = member.split('/').last() {
                    names.insert(last.to_string());
                }
            }
        }
        Ok(names)
    }

    fn git_product_versions(root: &Path) -> Vec<Ver> {
        let out = Command::new("git").args(["tag", "--list", "v*"]).current_dir(root).output();
        let Ok(out) = out else { return Vec::new() };
        if !out.status.success() { return Vec::new(); }
        let rx = match re(r"^v(\d+)\.(\d+)\.(\d+)$") { Ok(r) => r, Err(_) => return Vec::new() };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut versions = Vec::new();
        for line in text.lines() {
            if let Some(c) = rx.captures(line.trim()) {
                let p = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u64>().ok()).unwrap_or(0);
                versions.push((p(1), p(2), p(3)));
            }
        }
        versions
    }

    fn parse_version(raw: &str) -> R<Ver> {
        let mut value = raw.trim().to_string();
        if let Some(rest) = value.strip_prefix('v') {
            value = rest.to_string();
        }
        let rx = re(r"^(\d+)\.(\d+)\.(\d+)$")?;
        let Some(c) = rx.captures(&value) else {
            return Err(format!("not a MAJOR.MINOR.PATCH version: {}", py_repr_str(raw)));
        };
        let p = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u64>().ok()).unwrap_or(0);
        Ok((p(1), p(2), p(3)))
    }

    fn update_cargo_toml(text: &str, new: Ver) -> R<String> {
        let (start, end) = workspace_block(text)?;
        let block = &text[start..end];
        let rx = re(r#"(?m)^(version\s*=\s*")\d+\.\d+\.\d+(")"#)?;
        let Some(c) = rx.captures(block) else {
            return Err("could not update [workspace.package] version".to_string());
        };
        let m = c.get(0).ok_or_else(|| "could not update [workspace.package] version".to_string())?;
        let prefix = c.get(1).map_or("", |x| x.as_str());
        let suffix = c.get(2).map_or("", |x| x.as_str());
        let newblock = format!("{}{}{}{}", &block[..m.start()], prefix, ver_string(new), format!("{suffix}{}", &block[m.end()..]));
        Ok(format!("{}{}{}", &text[..start], newblock, &text[end..]))
    }

    fn update_cargo_lock(text: &str, members: &BTreeSet<String>, new: Ver) -> R<String> {
        let name_rx = re(r#"(?m)^name = "([^"]+)""#)?;
        let version_rx = re(r#"(?m)^version = "([^"]+)""#)?;
        let mut starts = Vec::new();
        let mut offset = 0usize;
        for line in text.split_inclusive('\n') {
            if line == "[[package]]\n" || line == "[[package]]" {
                starts.push(offset);
            }
            offset += line.len();
        }
        let mut out = String::new();
        let mut cursor = 0usize;
        for (idx, start) in starts.iter().enumerate() {
            let end = if idx + 1 < starts.len() { starts[idx + 1] } else { text.len() };
            out.push_str(&text[cursor..*start]);
            let block = &text[*start..end];
            let name = name_rx.captures(block).and_then(|c| c.get(1)).map(|m| m.as_str().to_string());
            let version = version_rx.captures(block).and_then(|c| c.get(1)).map(|m| m.as_str().to_string());
            let processed = match (name.as_deref(), version) {
                (Some(n), Some(v)) if members.contains(n) => {
                    let old = format!("version = \"{v}\"");
                    let replacement = format!("version = \"{}\"", ver_string(new));
                    block.replacen(old.as_str(), replacement.as_str(), 1)
                }
                _ => block.to_string(),
            };
            out.push_str(&processed);
            cursor = end;
        }
        out.push_str(&text[cursor..]);
        Ok(out)
    }

    fn update_first_capture(text: &str, pattern: &str, new: Ver, message: &str) -> R<String> {
        let rx = re(pattern)?;
        let Some(c) = rx.captures(text) else {
            return Err(message.to_string());
        };
        let m = c.get(0).ok_or_else(|| message.to_string())?;
        let g1 = c.get(1).ok_or_else(|| message.to_string())?;
        let g2 = c.get(2).ok_or_else(|| message.to_string())?;
        let mut out = String::new();
        out.push_str(&text[..g1.start()]);
        out.push_str(g1.as_str());
        out.push_str(&ver_string(new));
        out.push_str(g2.as_str());
        out.push_str(&text[m.end()..]);
        Ok(out)
    }

    fn drifted_files(root: &Path, cargo: &str, expected: Ver) -> R<Vec<String>> {
        let mut drift = Vec::new();
        let lock_path = root.join("Cargo.lock");
        if lock_path.exists() {
            let lock = read_utf8(&lock_path)?;
            let members = versioned_members(root, cargo)?;
            if update_cargo_lock(&lock, &members, expected)? != lock {
                drift.push("Cargo.lock".to_string());
            }
        }
        let tauri_path = root.join("botapp/tauri.conf.json");
        if tauri_path.exists() {
            let tauri = read_utf8(&tauri_path)?;
            let updated = update_first_capture(&tauri, r#"("version"\s*:\s*")\d+\.\d+\.\d+(")"#, expected, "could not update botapp/tauri.conf.json version")?;
            if updated != tauri { drift.push("botapp/tauri.conf.json".to_string()); }
        }
        Ok(drift)
    }

    fn command_current(root: &Path) -> i32 {
        let version = match read_utf8(&root.join("Cargo.toml")).and_then(|c| workspace_version(&c)) {
            Ok(v) => v,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        println!("{}", ver_string(version));
        0
    }

    fn command_next(root: &Path, bump: &str) -> i32 {
        let cargo = match read_utf8(&root.join("Cargo.toml")) { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 1; } };
        let workspace = match workspace_version(&cargo) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let tags = git_product_versions(root);
        let latest = tags.into_iter().max();
        if latest.is_none() || Some(workspace) > latest {
            println!("{}", format_tag(workspace));
        } else if let Some(latest) = latest {
            println!("{}", format_tag(bump_version(latest, bump)));
        }
        0
    }

    fn command_check(root: &Path) -> i32 {
        let cargo = match read_utf8(&root.join("Cargo.toml")) { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 1; } };
        let expected = match workspace_version(&cargo) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let drift = match drifted_files(root, &cargo, expected) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if !drift.is_empty() {
            for path in &drift {
                eprintln!("version drift: {path} disagrees with Cargo.toml");
            }
            eprintln!("run: content-tools release_version sync {}", ver_string(expected));
            return 1;
        }
        println!("versions agree: {}", ver_string(expected));
        0
    }

    fn command_sync(root: &Path, version_arg: &str) -> i32 {
        let new = match parse_version(version_arg) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let cargo_path = root.join("Cargo.toml");
        let cargo = match read_utf8(&cargo_path) { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 1; } };
        let old = match workspace_version(&cargo) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if old == new {
            println!("Cargo.toml already at {}", ver_string(new));
        } else {
            let updated = match update_cargo_toml(&cargo, new) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if let Err(e) = write_text(&cargo_path, &updated) { eprintln!("{e}"); return 1; }
        }
        let lock_path = root.join("Cargo.lock");
        if lock_path.exists() {
            let lock = match read_utf8(&lock_path) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            let members = match versioned_members(root, &cargo) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            let updated = match update_cargo_lock(&lock, &members, new) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if let Err(e) = write_text(&lock_path, &updated) { eprintln!("{e}"); return 1; }
        }
        let tauri_path = root.join("botapp/tauri.conf.json");
        if tauri_path.exists() {
            let tauri = match read_utf8(&tauri_path) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            let updated = match update_first_capture(&tauri, r#"("version"\s*:\s*")\d+\.\d+\.\d+(")"#, new, "could not update botapp/tauri.conf.json version") { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if let Err(e) = write_text(&tauri_path, &updated) { eprintln!("{e}"); return 1; }
        }
        println!("{}", format_tag(new));
        0
    }

    fn make_temp(prefix: &str) -> R<PathBuf> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("{prefix}{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).map_err(err)?;
        Ok(dir)
    }

    fn command_selftest() -> i32 {
        let tmp = match make_temp("release-selftest-") { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let result = (|| -> R<()> {
            fs::create_dir_all(tmp.join("botapp")).map_err(err)?;
            write_file(&tmp.join("Cargo.toml"), "[workspace]\nmembers = [\"botapp\"]\n\n[workspace.package]\nversion = \"0.1.0\"\n")?;
            write_file(&tmp.join("Cargo.lock"), "[[package]]\nname = \"botapp\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n")?;
            write_file(&tmp.join("botapp/tauri.conf.json"), "{\n  \"version\": \"0.1.0\"\n}\n")?;
            write_file(&tmp.join("botapp/Cargo.toml"), "[package]\nname = \"botapp\"\nversion.workspace = true\n")?;
            let code = command_sync(&tmp, "v9.8.7");
            if code != 0 {
                return Err("selftest: sync failed".to_string());
            }
            let expected = "9.8.7";
            for path in ["Cargo.toml", "Cargo.lock", "botapp/tauri.conf.json"] {
                let text = read_utf8(&tmp.join(path))?;
                if !text.contains(expected) {
                    return Err(format!("selftest: {path} did not receive {expected}"));
                }
            }
            let lock = read_utf8(&tmp.join("Cargo.lock"))?;
            if !lock.contains("name = \"serde\"\nversion = \"1.0.0\"") {
                return Err("selftest: sync rewrote a non-workspace dependency".to_string());
            }
            if command_check(&tmp) != 0 {
                return Err("selftest: check rejected a synced tree".to_string());
            }
            write_file(&tmp.join("botapp/tauri.conf.json"), "{\n  \"version\": \"9.8.6\"\n}\n")?;
            if command_check(&tmp) == 0 {
                return Err("selftest: check missed version drift".to_string());
            }
            Ok(())
        })();
        let _ = fs::remove_dir_all(&tmp);
        match result {
            Ok(()) => {
                println!("selftest: ok (v9.8.7 -> 9.8.7, drift detected)");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        }
    }

    pub fn release_version(args: &[String]) -> i32 {
        let mut root_arg: Option<String> = None;
        let mut check_flag = false;
        let mut command: Option<String> = None;
        let mut command_args: Vec<String> = Vec::new();
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--root" {
                i += 1;
                if i >= args.len() { return arg_error("release_version", "--root expects a value"); }
                root_arg = Some(args[i].clone());
            } else if let Some(v) = a.strip_prefix("--root=") {
                root_arg = Some(v.to_string());
            } else if a == "--check" {
                check_flag = true;
            } else if command.is_none() && matches!(a, "current" | "next" | "sync" | "check" | "selftest") {
                command = Some(a.to_string());
            } else if command.is_some() {
                command_args.push(a.to_string());
            } else {
                return arg_error("release_version", &format!("unrecognized argument {a}"));
            }
            i += 1;
        }
        let root_dir = repo_root(root_arg.as_deref());
        if check_flag {
            return command_check(&root_dir);
        }
        let Some(cmd) = command else {
            eprintln!("release_version: choose a command: current, next, sync, check, selftest");
            return 2;
        };
        match cmd.as_str() {
            "current" => {
                if !command_args.is_empty() { return arg_error("release_version", "unrecognized arguments"); }
                command_current(&root_dir)
            }
            "next" => {
                let mut bump = "patch".to_string();
                let mut j = 0usize;
                while j < command_args.len() {
                    let a = command_args[j].as_str();
                    if a == "--bump" {
                        j += 1;
                        if j >= command_args.len() { return arg_error("release_version", "--bump expects a value"); }
                        bump = command_args[j].clone();
                    } else if let Some(v) = a.strip_prefix("--bump=") {
                        bump = v.to_string();
                    } else {
                        return arg_error("release_version", &format!("unrecognized argument {a}"));
                    }
                    j += 1;
                }
                if !matches!(bump.as_str(), "patch" | "minor" | "major") {
                    return arg_error("release_version", &format!("argument --bump: invalid choice: {bump}"));
                }
                command_next(&root_dir, &bump)
            }
            "sync" => {
                if command_args.len() != 1 {
                    return arg_error("release_version", "sync requires exactly one version argument");
                }
                command_sync(&root_dir, &command_args[0])
            }
            "check" => {
                if !command_args.is_empty() { return arg_error("release_version", "unrecognized arguments"); }
                command_check(&root_dir)
            }
            "selftest" => command_selftest(),
            _ => 2,
        }
    }

    // ── next_version ──
    #[derive(Clone)]
    struct Tag {
        name: String,
        version: Ver,
        prerelease: Option<String>,
    }

    impl Tag {
        fn sort_key(&self) -> (u64, u64, u64, u8, String) {
            (self.version.0, self.version.1, self.version.2, if self.prerelease.is_none() { 1 } else { 0 }, self.prerelease.clone().unwrap_or_default())
        }
    }

    #[derive(Clone)]
    struct Artifact {
        path: String,
        pattern: String,
        expected: usize,
    }

    fn parse_tag(name: &str) -> Option<Tag> {
        let trimmed = name.trim();
        let rx = Regex::new(r"^v(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z][0-9A-Za-z.-]*))?$").ok()?;
        let c = rx.captures(trimmed)?;
        Some(Tag {
            name: trimmed.to_string(),
            version: (
                c.get(1)?.as_str().parse().ok()?,
                c.get(2)?.as_str().parse().ok()?,
                c.get(3)?.as_str().parse().ok()?,
            ),
            prerelease: c.get(4).map(|m| m.as_str().to_string()),
        })
    }

    fn latest_tag(tags: &[Tag]) -> Option<Tag> {
        tags.iter().max_by_key(|t| t.sort_key()).cloned()
    }

    fn git_cmd(root: &Path, args: &[&str]) -> String {
        let out = Command::new("git").args(args).current_dir(root).stderr(Stdio::null()).output();
        match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
            _ => String::new(),
        }
    }

    fn git_product_tags(root: &Path) -> Vec<Tag> {
        let output = git_cmd(root, &["tag", "--list", "v*"]);
        output.lines().filter_map(parse_tag).collect()
    }

    fn git_log(root: &Path, revision_range: Option<&str>, pretty: &str) -> String {
        let mut args: Vec<String> = vec!["log".to_string()];
        if let Some(r) = revision_range {
            args.push(r.to_string());
        }
        args.push(format!("--pretty={pretty}"));
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        git_cmd(root, &refs)
    }

    fn git_subjects(root: &Path, since: Option<&Tag>) -> Vec<String> {
        let range = since.map(|t| format!("{}..HEAD", t.name));
        git_log(root, range.as_deref(), "%s").lines().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect()
    }

    fn git_bodies(root: &Path, since: Option<&Tag>) -> Vec<String> {
        let range = since.map(|t| format!("{}..HEAD", t.name));
        let text = git_log(root, range.as_deref(), "%B%x00");
        text.split('\u{0}').map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).collect()
    }

    fn bump_kind(subjects: &[String], bodies: &[String]) -> R<String> {
        let conv = re(r"^([A-Za-z]+)(?:\([^()\r\n]*\))?(!)?\s*:")?;
        let breaking = re(r"(?mi)^BREAKING[ -]CHANGE\s*:")?;
        let mut kind = "patch".to_string();
        let rank = |k: &str| match k { "patch" => 0, "minor" => 1, "major" => 2, _ => 0 };
        for subject in subjects {
            let Some(c) = conv.captures(subject) else { continue };
            let commit_type = c.get(1).map_or("", |m| m.as_str()).to_lowercase();
            let bang = c.get(2).is_some();
            if bang { return Ok("major".to_string()); }
            if commit_type == "feat" && rank("minor") > rank(&kind) {
                kind = "minor".to_string();
            }
        }
        if bodies.iter().any(|b| breaking.is_match(b)) {
            return Ok("major".to_string());
        }
        Ok(kind)
    }

    fn compute_next(workspace: Ver, latest: Option<&Tag>, subjects: &[String], bodies: &[String], bump: &str) -> R<(Ver, String)> {
        let Some(latest) = latest else {
            return Ok((workspace, "no product tag yet: keeping the Cargo.toml version".to_string()));
        };
        let kind = if bump == "auto" { bump_kind(subjects, bodies)? } else { bump.to_string() };
        if latest.prerelease.is_some() && subjects.is_empty() {
            return Ok((latest.version, format!("{} has no commits after it: promoting to the final release", latest.name)));
        }
        let version = bump_version(latest.version, &kind);
        let source = if bump == "auto" { "auto-detected" } else { "requested" };
        Ok((version, format!("{kind} bump ({source}) from {}", latest.name)))
    }

    fn artifacts(root: &Path) -> R<Vec<Artifact>> {
        let mut found = vec![
            Artifact { path: "botapp/tauri.conf.json".to_string(), pattern: r#""version"\s*:\s*"(\d+\.\d+\.\d+)""#.to_string(), expected: 1 },
            Artifact { path: "README.md".to_string(), pattern: r"version-(\d+\.\d+\.\d+)-informational".to_string(), expected: 1 },
        ];
        let pkg_rx = re(r#""version"\s*:\s*"\d+\.\d+\.\d+""#)?;
        let pkg_capture = r#""version"\s*:\s*"(\d+\.\d+\.\d+)""#.to_string();
        for candidate in ["package.json", "botapp/package.json"] {
            let path = root.join(candidate);
            if path.is_file() && pkg_rx.is_match(&read_utf8(&path)?) {
                found.push(Artifact { path: candidate.to_string(), pattern: pkg_capture.clone(), expected: 1 });
            }
        }
        let product_rx = re(r"(?m)^version\s*=\s*\d+\.\d+\.\d+\s*$")?;
        let mut products = file_starts_with(&root.join("botserver"), ".product");
        products.sort_by(|a, b| posix(a).cmp(&posix(b)));
        for product in products {
            if product.is_file() && product_rx.is_match(&read_utf8(&product)?) {
                found.push(Artifact {
                    path: rel_posix(&product, root),
                    pattern: r"(?m)^version\s*=\s*(\d+\.\d+\.\d+)\s*$".to_string(),
                    expected: 1,
                });
            }
        }
        Ok(found.into_iter().filter(|a| root.join(a.path.as_str()).is_file()).collect())
    }

    fn file_starts_with(dir: &Path, prefix: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                if let Some(name) = e.file_name().to_str() {
                    if name.starts_with(prefix) { out.push(e.path()); }
                }
            }
        }
        out
    }

    fn artifact_versions(root: &Path, artifact: &Artifact) -> R<Vec<String>> {
        let text = read_utf8(&root.join(artifact.path.as_str()))?;
        let rx = re(&artifact.pattern)?;
        Ok(rx.captures_iter(&text).filter_map(|c| c.get(1).map(|m| m.as_str().to_string())).collect())
    }

    fn check(root: &Path) -> R<Vec<String>> {
        let cargo = read_utf8(&root.join("Cargo.toml"))?;
        let expected_ver = workspace_version(&cargo)?;
        let expected = ver_string(expected_ver);
        let mut problems = Vec::new();
        let lock_path = root.join("Cargo.lock");
        if lock_path.exists() {
            let lock = read_utf8(&lock_path)?;
            let members = versioned_members(root, &cargo)?;
            if update_cargo_lock(&lock, &members, expected_ver)? != lock {
                problems.push(format!("Cargo.lock disagrees with Cargo.toml ({expected})"));
            }
        }
        for artifact in artifacts(root)? {
            let versions = artifact_versions(root, &artifact)?;
            if versions.len() != artifact.expected {
                problems.push(format!(
                    "{}: expected {} version claim(s), found {} (is the pattern still right?)",
                    artifact.path, artifact.expected, versions.len()
                ));
                continue;
            }
            for version in versions {
                if version != expected {
                    problems.push(format!("{} claims {version}, Cargo.toml has {expected}", artifact.path));
                }
            }
        }
        Ok(problems)
    }

    fn replace_capture(text: &str, rx: &Regex, new_version: &str) -> String {
        let mut out = String::new();
        let mut cursor = 0usize;
        for c in rx.captures_iter(text) {
            let Some(m) = c.get(0) else { continue };
            let Some(g1) = c.get(1) else { continue };
            out.push_str(&text[cursor..g1.start()]);
            out.push_str(new_version);
            out.push_str(&text[g1.end()..m.end()]);
            cursor = m.end();
        }
        out.push_str(&text[cursor..]);
        out
    }

    fn sync(root: &Path, version: Ver) -> R<Vec<String>> {
        let mut changed = Vec::new();
        let new = ver_string(version);
        let cargo_path = root.join("Cargo.toml");
        let cargo = read_utf8(&cargo_path)?;
        let updated = update_cargo_toml(&cargo, version)?;
        if write_text(&cargo_path, &updated)? { changed.push("Cargo.toml".to_string()); }
        let lock_path = root.join("Cargo.lock");
        if lock_path.exists() {
            let lock = read_utf8(&lock_path)?;
            let members = versioned_members(root, &cargo)?;
            let updated_lock = update_cargo_lock(&lock, &members, version)?;
            if write_text(&lock_path, &updated_lock)? { changed.push("Cargo.lock".to_string()); }
        }
        for artifact in artifacts(root)? {
            let path = root.join(artifact.path.as_str());
            let text = read_utf8(&path)?;
            let versions = artifact_versions(root, &artifact)?;
            if versions.len() != artifact.expected {
                return Err(format!(
                    "{}: expected {} version claim(s), found {}; update the pattern in content-tools next_version",
                    artifact.path, artifact.expected, versions.len()
                ));
            }
            let rx = re(&artifact.pattern)?;
            let updated = replace_capture(&text, &rx, &new);
            if write_text(&path, &updated)? { changed.push(artifact.path.clone()); }
        }
        Ok(changed)
    }

    fn next_command_next(root: &Path, args: &[String]) -> i32 {
        let mut bump = "auto".to_string();
        let mut since_arg: Option<String> = None;
        let mut write = false;
        let mut check_flag = false;
        let mut self_test = false;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--write" => write = true,
                "--check" => check_flag = true,
                "--self-test" => self_test = true,
                "--bump" | "--since" | "--root" => {
                    i += 1;
                    if i >= args.len() { return arg_error("next_version", &format!("{a} expects a value")); }
                    if a == "--bump" { bump = args[i].clone(); }
                    else if a == "--since" { since_arg = Some(args[i].clone()); }
                }
                _ => {
                    if let Some(v) = a.strip_prefix("--bump=") { bump = v.to_string(); }
                    else if let Some(v) = a.strip_prefix("--since=") { since_arg = Some(v.to_string()); }
                    else if let Some(_v) = a.strip_prefix("--root=") {}
                    else { return arg_error("next_version", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        if !matches!(bump.as_str(), "auto" | "patch" | "minor" | "major") {
            return arg_error("next_version", &format!("argument --bump: invalid choice: {bump}"));
        }
        if self_test {
            return next_self_test();
        }
        if check_flag {
            return next_check(root);
        }
        let cargo = match read_utf8(&root.join("Cargo.toml")) { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 1; } };
        let workspace = match workspace_version(&cargo) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let tags = git_product_tags(root);
        let latest = latest_tag(&tags);
        let since = if let Some(raw) = &since_arg {
            match parse_tag(raw) {
                Some(t) => Some(t),
                None => {
                    eprintln!("--since must be a product tag like v7.0.0 (got {})", py_repr_str(raw));
                    return 1;
                }
            }
        } else {
            latest.clone()
        };
        let subjects = git_subjects(root, since.as_ref());
        let bodies = git_bodies(root, since.as_ref());
        let (version, reason) = match compute_next(workspace, latest.as_ref(), &subjects, &bodies, &bump) {
            Ok(v) => v,
            Err(e) => { eprintln!("{e}"); return 1; }
        };
        if write {
            match sync(root, version) {
                Ok(changed) => {
                    for path in changed { eprintln!("updated {path}"); }
                }
                Err(e) => { eprintln!("{e}"); return 1; }
            }
            match check(root) {
                Ok(problems) => {
                    if !problems.is_empty() {
                        for p in problems { eprintln!("version drift: {p}"); }
                        return 1;
                    }
                }
                Err(e) => { eprintln!("{e}"); return 1; }
            }
        }
        eprintln!("{} commit(s) since {}", subjects.len(), since.as_ref().map_or("the first commit".to_string(), |t| t.name.clone()));
        eprintln!("{reason}");
        println!("{}", format_tag(version));
        0
    }

    fn next_check(root: &Path) -> i32 {
        let problems = match check(root) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 1; } };
        if !problems.is_empty() {
            for p in &problems { eprintln!("version drift: {p}"); }
            eprintln!("run: content-tools next_version --write");
            return 1;
        }
        let cargo = match read_utf8(&root.join("Cargo.toml")) { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 1; } };
        let current = match workspace_version(&cargo) { Ok(v) => ver_string(v), Err(e) => { eprintln!("{e}"); return 1; } };
        let files = match artifacts(root) { Ok(a) => a.len(), Err(e) => { eprintln!("{e}"); return 1; } } + 1 + if root.join("Cargo.lock").exists() { 1 } else { 0 };
        println!("versions agree: {current} ({files} artifact(s))");
        0
    }

    fn next_self_test() -> i32 {
        // Internal checks for the version bump rules.
        let subject = vec!["feat(chat): add".to_string()];
        let fix = vec!["fix(build): bind".to_string()];
        let major = vec!["feat(api)!: drop".to_string()];
        let body = vec!["BREAKING CHANGE: x".to_string()];
        let ok = bump_kind(&subject, &[]).ok().as_deref() == Some("minor")
            && bump_kind(&fix, &[]).ok().as_deref() == Some("patch")
            && bump_kind(&major, &[]).ok().as_deref() == Some("major")
            && bump_kind(&fix, &body).ok().as_deref() == Some("major")
            && parse_tag("v7.1.0-rc.1").is_some()
            && parse_tag("verify-splits").is_none();
        let pre = parse_tag("v7.1.0-rc.1");
        let latest = parse_tag("v7.1.0");
        let order_ok = match (pre.as_ref(), latest.as_ref()) {
            (Some(a), Some(b)) => b.sort_key() > a.sort_key(),
            _ => false,
        };
        let promo_ok = match compute_next((7, 0, 0), pre.as_ref(), &[], &[], "auto") {
            Ok((v, _)) => v == (7, 1, 0),
            Err(_) => false,
        };
        let bump_ok = match compute_next((7, 0, 0), pre.as_ref(), &subject, &[], "auto") {
            Ok((v, _)) => v == (7, 2, 0),
            Err(_) => false,
        };
        let no_tag_ok = match compute_next((7, 0, 0), None, &subject, &[], "auto") {
            Ok((v, _)) => v == (7, 0, 0),
            Err(_) => false,
        };
        if ok && order_ok && promo_ok && bump_ok && no_tag_ok {
            println!("self-test: ok");
            0
        } else {
            eprintln!("self-test: failed");
            1
        }
    }

    pub fn next_version(args: &[String]) -> i32 {
        let mut root_arg: Option<String> = None;
        let mut rest: Vec<String> = Vec::new();
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--root" {
                i += 1;
                if i >= args.len() { return arg_error("next_version", "--root expects a value"); }
                root_arg = Some(args[i].clone());
            } else if let Some(v) = a.strip_prefix("--root=") {
                root_arg = Some(v.to_string());
            } else {
                rest.push(a.to_string());
            }
            i += 1;
        }
        let root_dir = repo_root(root_arg.as_deref());
        next_command_next(&root_dir, &rest)
    }
}

// ─── whats_new ──────────────────────────────────────────────────────────────

mod whats {
    use super::*;

    const HEADER: &str = "# What's New in General Bots\n\n<!-- Generated by scripts/whats_new.py when a release is tagged. Newest release\n     first. Do not edit by hand: `generate --version` replaces that section. -->\n\n";

    fn repo_name() -> String {
        std::env::var("GITHUB_REPOSITORY").unwrap_or_else(|_| "generalbots/generalbots".to_string())
    }

    fn civil_from_days(days: i64) -> (i64, i64, i64) {
        let z = days + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = y + if m <= 2 { 1 } else { 0 };
        (y, m, d)
    }

    fn today_days() -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) / 86400
    }

    fn today() -> String {
        let (y, m, d) = civil_from_days(today_days());
        format!("{y:04}-{m:02}-{d:02}")
    }

    fn days_ago(days: i64) -> String {
        let (y, m, d) = civil_from_days(today_days() - days);
        format!("{y:04}-{m:02}-{d:02}")
    }

    fn warn(message: &str) {
        eprintln!("whats_new: {message}");
    }

    fn git(args: &[&str]) -> String {
        let out = Command::new("git").args(args).current_dir(root()).output();
        match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            _ => String::new(),
        }
    }

    fn product_tags() -> Vec<(String, String)> {
        let raw = git(&["tag", "-l", "v*", "--sort=-v:refname"]);
        let rx = match re(r"^v\d+\.\d+\.\d+$") { Ok(r) => r, Err(_) => return Vec::new() };
        let mut tags = Vec::new();
        for tag in raw.lines() {
            if !rx.is_match(tag) { continue; }
            let mut date = git(&["log", "-1", "--format=%cs", tag]);
            if date.is_empty() { date = today(); }
            tags.push((tag.to_string(), date));
        }
        tags
    }

    fn current_version() -> R<String> {
        let tags = product_tags();
        if let Some((tag, _)) = tags.first() {
            return Ok(tag.trim_start_matches('v').to_string());
        }
        let cargo = read_utf8(&root().join("Cargo.toml"))?;
        let rx = re(r#"(?m)^version\s*=\s*"(\d+\.\d+\.\d+)""#)?;
        if let Some(c) = rx.captures(&cargo) {
            return Ok(c.get(1).map_or("", |m| m.as_str()).to_string());
        }
        Err("cannot determine the current version".to_string())
    }

    fn previous_tag(version: &str) -> Option<(String, String)> {
        for (tag, date) in product_tags() {
            if tag.trim_start_matches('v') != version {
                return Some((tag, date));
            }
        }
        None
    }

    fn normalize_version(raw: &str) -> R<String> {
        let value = raw.trim().trim_start_matches('v').to_string();
        let rx = re(r"^\d+\.\d+\.\d+$")?;
        if !rx.is_match(&value) {
            return Err(format!("not a vMAJOR.MINOR.PATCH version: {raw}"));
        }
        Ok(value)
    }

    fn split_file(text: &str) -> (String, Vec<String>) {
        let Ok(rx) = re(r"(?m)^##\s+v?(\d+\.\d+\.\d+)\b") else { return (text.to_string(), Vec::new()) };
        let matches: Vec<regex::Match<'_>> = rx.find_iter(text).collect();
        if matches.is_empty() {
            return (text.to_string(), Vec::new());
        }
        let header = text[..matches[0].start()].to_string();
        let mut blocks = Vec::new();
        for (i, m) in matches.iter().enumerate() {
            let end = if i + 1 < matches.len() { matches[i + 1].start() } else { text.len() };
            blocks.push(text[m.start()..end].to_string());
        }
        (header, blocks)
    }

    fn join_file(header: &str, blocks: &[String]) -> String {
        let body = blocks.iter().map(|b| format!("{}\n", b.trim())).collect::<Vec<_>>().join("\n");
        let combined = format!("{}\n\n{}", header.trim_end(), body);
        format!("{}\n", combined.trim())
    }

    fn section_pattern(version: &str) -> String {
        let escaped = version.replace('.', "\\.");
        format!(r"^##\s+v?{escaped}\b")
    }

    fn replace_section(text: &str, version: &str, block: &str) -> R<String> {
        let (header, blocks) = split_file(text);
        let pattern = section_pattern(version);
        let rx = re(&pattern)?;
        let mut kept: Vec<String> = vec![block.to_string()];
        for existing in blocks {
            if !rx.is_match(&existing) {
                kept.push(existing);
            }
        }
        Ok(join_file(&header, &kept))
    }

    fn section_body(text: &str, version: &str) -> R<Option<String>> {
        let (_, blocks) = split_file(text);
        let pattern = section_pattern(version);
        let rx = re(&pattern)?;
        for block in blocks {
            if rx.is_match(&block) {
                return Ok(Some(block.trim().to_string()));
            }
        }
        Ok(None)
    }

    fn clean_title(title: &str) -> String {
        let Ok(rx) = re(r"(?i)^(feat|fix|chore|docs|ci|refactor|perf|test|security|build)(\([^)]*\))?:\s*") else {
            return title.trim().to_string();
        };
        let cleaned = rx.replace(title, "").trim().to_string();
        if cleaned.is_empty() { title.trim().to_string() } else { cleaned }
    }

    fn label_names(issue: &JVal) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        if let Some(JVal::Arr(labels)) = issue.get("labels") {
            for label in labels {
                let name = match label {
                    JVal::Obj(_) => label.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    JVal::Str(s) => Some(s.clone()),
                    JVal::Num(n) => Some(n.clone()),
                    _ => None,
                };
                if let Some(n) = name {
                    if !n.is_empty() { names.insert(n.to_lowercase()); }
                }
            }
        }
        names
    }

    fn group_for(labels: &BTreeSet<String>) -> &'static str {
        let groups: [(&str, &[&str]); 4] = [
            ("security", &["security"]),
            ("features", &["enhancement", "feature", "feature-request"]),
            ("fixes", &["bug", "fix"]),
            ("internal", &["ci", "cleanup", "dependencies", "refactor", "chore"]),
        ];
        for (key, names) in groups {
            if names.iter().any(|n| labels.contains(*n)) {
                return key;
            }
        }
        "other"
    }

    fn has_gh() -> bool {
        Command::new("gh").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().map_or(false, |s| s.success())
    }

    fn fetch_issues(since: &str) -> Vec<JVal> {
        let limit = std::env::var("WHATS_NEW_LIMIT").unwrap_or_else(|_| "200".to_string());
        if has_gh() {
            let repo = repo_name();
            let search = format!("closed:>={since}");
            let out = Command::new("gh")
                .args([
                    "issue", "list", "--repo", repo.as_str(), "--state", "closed", "--limit", limit.as_str(),
                    "--search", search.as_str(), "--json", "number,title,labels,closedAt,url",
                ])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    let stdout = String::from_utf8_lossy(&o.stdout);
                    let payload: &str = if stdout.trim().is_empty() { "[]" } else { &stdout };
                    match parse_json(payload) {
                        Ok(v) => {
                            if let Some(arr) = v.as_arr() { return arr.clone(); }
                            warn("gh issue list failed (expected a JSON array); trying the REST API");
                        }
                        Err(e) => warn(&format!("gh issue list failed ({e}); trying the REST API")),
                    }
                }
                Ok(o) => warn(&format!("gh issue list failed (exit status: {}); trying the REST API", o.status)),
                Err(e) => warn(&format!("gh issue list failed ({e}); trying the REST API")),
            }
        }
        let token = std::env::var("GITHUB_TOKEN").ok().filter(|s| !s.is_empty())
            .or_else(|| std::env::var("GH_TOKEN").ok().filter(|s| !s.is_empty()));
        let repo = repo_name();
        let url = format!("https://api.github.com/repos/{repo}/issues?state=closed&since={since}T00:00:00Z&per_page=100");
        let mut cmd = Command::new("curl");
        cmd.args(["-fsSL", "--max-time", "30", "-H", "Accept: application/vnd.github+json"]);
        if let Some(t) = token {
            cmd.arg("-H").arg(format!("Authorization: Bearer {t}"));
        }
        cmd.arg(&url);
        let out = cmd.output();
        let payload = match out {
            Ok(o) if o.status.success() => parse_json(&String::from_utf8_lossy(&o.stdout)),
            Ok(o) => Err(format!("curl exit status {}", o.status)),
            Err(e) => Err(e.to_string()),
        };
        match payload {
            Ok(v) => v.as_arr().map_or_else(|| {
                warn("GitHub API unavailable (expected a JSON array); generating an empty section");
                Vec::new()
            }, |arr| arr.iter().filter(|issue| issue.get("pull_request").is_none()).cloned().collect()),
            Err(e) => {
                warn(&format!("GitHub API unavailable ({e}); generating an empty section"));
                Vec::new()
            }
        }
    }

    fn commit_issue_refs(previous: Option<&(String, String)>) -> BTreeSet<i64> {
        let mut refs = BTreeSet::new();
        let Some((tag, _)) = previous else { return refs };
        let range = format!("{tag}..HEAD");
        let raw = git(&["log", "--format=%s", range.as_str()]);
        let Ok(rx) = re(r"#(\d{2,6})") else { return refs };
        for c in rx.captures_iter(&raw) {
            if let Some(n) = c.get(1).and_then(|m| m.as_str().parse::<i64>().ok()) {
                refs.insert(n);
            }
        }
        refs
    }

    fn commit_subjects(previous: Option<&(String, String)>) -> Vec<String> {
        let Some((tag, _)) = previous else { return Vec::new() };
        let range = format!("{tag}..HEAD");
        let raw = git(&["log", "--format=%s", range.as_str()]);
        raw.lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with("chore(release)"))
            .map(|line| line.trim().to_string())
            .collect()
    }

    fn build_section(version: &str, date: &str, issues: &[JVal], commits: Option<&[String]>) -> String {
        let required = std::env::var("WHATS_NEW_LABEL").unwrap_or_default().trim().to_lowercase();
        let excluded: BTreeSet<&str> = ["duplicate", "invalid", "wontfix", "question", "backlog", "pending test", "epic", "internal"].into_iter().collect();
        let mut grouped: BTreeMap<String, Vec<(i64, String)>> = BTreeMap::new();
        for key in ["security", "features", "fixes", "internal", "other"] {
            grouped.insert(key.to_string(), Vec::new());
        }
        let mut seen = BTreeSet::new();
        for issue in issues {
            let Some(number) = issue.get("number").and_then(|v| v.as_i64()) else { continue };
            if seen.contains(&number) { continue; }
            let labels = label_names(issue);
            if labels.iter().any(|l| excluded.contains(l.as_str())) { continue; }
            if !required.is_empty() && !labels.contains(&required) { continue; }
            let raw_title = issue.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
            let title = clean_title(raw_title);
            if title.is_empty() || title.to_lowercase().starts_with("chore(release)") { continue; }
            seen.insert(number);
            let key = group_for(&labels);
            if let Some(items) = grouped.get_mut(key) {
                items.push((number, title));
            }
        }
        let mut lines = vec![format!("## v{version} — {date}"), String::new()];
        let sections: [(&str, &str); 4] = [("security", "Security"), ("features", "Features"), ("fixes", "Fixes"), ("internal", "Internal")];
        let mut has_items = false;
        for (key, title) in sections {
            let mut items = grouped.get(key).cloned().unwrap_or_default();
            if items.is_empty() { continue; }
            has_items = true;
            items.sort_by_key(|x| x.0);
            lines.push(format!("### {title}"));
            for (number, item_title) in items {
                lines.push(format!("- {item_title} (#{number})"));
            }
            lines.push(String::new());
        }
        let mut other = grouped.get("other").cloned().unwrap_or_default();
        if !other.is_empty() {
            has_items = true;
            other.sort_by_key(|x| x.0);
            lines.push("### Other".to_string());
            for (number, item_title) in other {
                lines.push(format!("- {item_title} (#{number})"));
            }
            lines.push(String::new());
        }
        if !has_items {
            if let Some(commits) = commits {
                if !commits.is_empty() {
                    lines.push("### Changes".to_string());
                    for subject in commits {
                        lines.push(format!("- {subject}"));
                    }
                    lines.push(String::new());
                }
            }
        }
        format!("{}\n", lines.join("\n").trim())
    }

    fn read_news(path: &Path) -> R<String> {
        if path.exists() { read_utf8(path) } else { Ok(HEADER.to_string()) }
    }

    fn command_generate(args: &[String]) -> i32 {
        let mut version_arg: Option<String> = None;
        let mut since_arg: Option<String> = None;
        let mut date_arg: Option<String> = None;
        let mut from_json: Option<String> = None;
        let mut write = false;
        let mut file_arg: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            let need = |i: &mut usize| -> Option<String> {
                *i += 1;
                args.get(*i).cloned()
            };
            match a {
                "--version" => if let Some(v) = need(&mut i) { version_arg = Some(v); } else { return arg_error("whats_new", "--version expects a value"); },
                "--since" => if let Some(v) = need(&mut i) { since_arg = Some(v); } else { return arg_error("whats_new", "--since expects a value"); },
                "--date" => if let Some(v) = need(&mut i) { date_arg = Some(v); } else { return arg_error("whats_new", "--date expects a value"); },
                "--from-json" => if let Some(v) = need(&mut i) { from_json = Some(v); } else { return arg_error("whats_new", "--from-json expects a value"); },
                "--file" => if let Some(v) = need(&mut i) { file_arg = Some(v); } else { return arg_error("whats_new", "--file expects a value"); },
                "--write" => write = true,
                _ => {
                    if let Some(v) = a.strip_prefix("--version=") { version_arg = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--since=") { since_arg = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--date=") { date_arg = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--from-json=") { from_json = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--file=") { file_arg = Some(v.to_string()); }
                    else { return arg_error("whats_new", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        let Some(version_raw) = version_arg else {
            return arg_error("whats_new", "the following arguments are required: --version");
        };
        let version = match normalize_version(&version_raw) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let previous = previous_tag(&version);
        let since = since_arg.filter(|s| !s.is_empty()).unwrap_or_else(|| previous.as_ref().map_or_else(|| days_ago(30), |(_, d)| d.clone()));
        let date = date_arg.unwrap_or_else(today);
        let (issues, commits): (Vec<JVal>, Vec<String>) = if let Some(path) = from_json {
            let text = match read_utf8(Path::new(&path)) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
            let payload = match parse_json(&text) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            (payload.as_arr().cloned().unwrap_or_default(), Vec::new())
        } else {
            let mut issues = fetch_issues(&since);
            let shipped = commit_issue_refs(previous.as_ref());
            if !shipped.is_empty() {
                issues.retain(|issue| issue.get("number").and_then(|v| v.as_i64()).is_some_and(|n| shipped.contains(&n)));
            }
            let commits = if issues.is_empty() { commit_subjects(previous.as_ref()) } else { Vec::new() };
            (issues, commits)
        };
        let block = build_section(&version, &date, &issues, Some(commits.as_slice()));
        let path = file_arg.map(PathBuf::from).unwrap_or_else(|| root().join("NEWS.md"));
        let text = match read_news(&path) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
        let updated = match replace_section(&text, &version, &block) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if write {
            if let Err(e) = write_file(&path, &updated) { eprintln!("{e}"); return 1; }
            println!("wrote {} ({} issues since {since})", path.display(), issues.len());
        } else {
            println!("{block}");
        }
        0
    }

    fn command_render(args: &[String]) -> i32 {
        let mut version_arg: Option<String> = None;
        let mut file_arg: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--version" => {
                    i += 1;
                    if i >= args.len() { return arg_error("whats_new", "--version expects a value"); }
                    version_arg = Some(args[i].clone());
                }
                "--file" => {
                    i += 1;
                    if i >= args.len() { return arg_error("whats_new", "--file expects a value"); }
                    file_arg = Some(args[i].clone());
                }
                _ => {
                    if let Some(v) = a.strip_prefix("--version=") { version_arg = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--file=") { file_arg = Some(v.to_string()); }
                    else { return arg_error("whats_new", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        let Some(version_raw) = version_arg else { return arg_error("whats_new", "the following arguments are required: --version"); };
        let version = match normalize_version(&version_raw) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let path = file_arg.map(PathBuf::from).unwrap_or_else(|| root().join("NEWS.md"));
        let text = match read_news(&path) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
        match section_body(&text, &version) {
            Ok(Some(block)) => { println!("{block}"); 0 }
            Ok(None) => { warn(&format!("no section for v{version} in {}", path.display())); 1 }
            Err(e) => { eprintln!("{e}"); 1 }
        }
    }

    fn command_check(args: &[String]) -> i32 {
        let mut version_arg: Option<String> = None;
        let mut file_arg: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--version" => {
                    i += 1;
                    if i >= args.len() { return arg_error("whats_new", "--version expects a value"); }
                    version_arg = Some(args[i].clone());
                }
                "--file" => {
                    i += 1;
                    if i >= args.len() { return arg_error("whats_new", "--file expects a value"); }
                    file_arg = Some(args[i].clone());
                }
                _ => {
                    if let Some(v) = a.strip_prefix("--version=") { version_arg = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--file=") { file_arg = Some(v.to_string()); }
                    else { return arg_error("whats_new", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        let version = if let Some(raw) = version_arg {
            match normalize_version(&raw) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } }
        } else {
            match current_version() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } }
        };
        let path = file_arg.map(PathBuf::from).unwrap_or_else(|| root().join("NEWS.md"));
        let text = match read_news(&path) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
        match section_body(&text, &version) {
            Ok(Some(_)) => {
                println!("NEWS.md has a section for v{version}");
                0
            }
            Ok(None) => {
                warn(&format!("NEWS.md has no section for v{version}"));
                1
            }
            Err(e) => { eprintln!("{e}"); 1 }
        }
    }

    pub fn whats_new(args: &[String]) -> i32 {
        let mut file_arg: Option<String> = None;
        let mut rest: Vec<String> = Vec::new();
        let mut i = 0usize;
        // Global --file may appear before the subcommand (also accepted anywhere).
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--file" && rest.is_empty() {
                i += 1;
                if i >= args.len() { return arg_error("whats_new", "--file expects a value"); }
                file_arg = Some(args[i].clone());
            } else if let Some(v) = a.strip_prefix("--file=") {
                if rest.is_empty() { file_arg = Some(v.to_string()); }
                else { rest.push(a.to_string()); }
            } else {
                rest.push(a.to_string());
            }
            i += 1;
        }
        if rest.is_empty() {
            eprintln!("whats_new: the following arguments are required: command");
            return 2;
        }
        let cmd = rest.remove(0);
        if cmd != "current" {
            if let Some(file) = file_arg {
                rest.push("--file".to_string());
                rest.push(file);
            }
        }
        match cmd.as_str() {
            "current" => {
                if !rest.is_empty() { return arg_error("whats_new", "unrecognized arguments"); }
                match current_version() {
                    Ok(v) => { println!("{v}"); 0 }
                    Err(e) => { eprintln!("{e}"); 1 }
                }
            }
            "generate" => command_generate(&rest),
            "render" => command_render(&rest),
            "check" => command_check(&rest),
            _ => arg_error("whats_new", &format!("invalid choice: {cmd}")),
        }
    }
}

// ─── gblite_changelog ───────────────────────────────────────────────────────

mod gblite {
    use super::*;

    const LANGS: [&str; 10] = ["pt", "en", "es", "fr", "de", "ja", "zh-cn", "it", "ko", "ru"];
    const TEXT_KEYS: [&str; 4] = ["title", "summary", "headline", "intro"];

    fn today() -> String {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let days = secs / 86400;
        let z = days + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = y + if m <= 2 { 1 } else { 0 };
        format!("{y:04}-{m:02}-{d:02}")
    }

    fn py_str(v: Option<&JVal>) -> String {
        match v {
            None => "None".to_string(),
            Some(JVal::Str(s)) => s.clone(),
            Some(JVal::Null) => "None".to_string(),
            Some(JVal::Bool(b)) => if *b { "True" } else { "False" }.to_string(),
            Some(JVal::Num(n)) => n.clone(),
            Some(other) => py_repr_jval(other),
        }
    }

    fn keys_check(obj: &JVal, required: &[&str], optional: &[&str], place: &str, errors: &mut Vec<String>) -> bool {
        let Some(items) = obj.as_obj() else {
            errors.push(format!("{place}: expected an object"));
            return false;
        };
        let present: BTreeSet<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
        let mut req: Vec<&str> = required.to_vec();
        req.sort();
        for key in req {
            if !present.iter().any(|x| *x == key) {
                errors.push(format!("{place}: missing '{key}'"));
            }
        }
        let mut keys: Vec<&str> = present.into_iter().collect();
        keys.sort();
        for key in keys {
            if !required.contains(&key) && !optional.contains(&key) {
                errors.push(format!("{place}: unknown key '{key}'"));
            }
        }
        true
    }

    fn text_check(value: Option<&JVal>, place: &str, errors: &mut Vec<String>) {
        let Some(value) = value else {
            errors.push(format!("{place}: expected an object with the ten languages"));
            return;
        };
        let Some(items) = value.as_obj() else {
            errors.push(format!("{place}: expected an object with the ten languages"));
            return;
        };
        for lang in LANGS {
            let ok = value.get(lang).and_then(|v| v.as_str()).is_some_and(|s| !s.trim().is_empty());
            if !ok {
                errors.push(format!("{place}.{lang}: missing or empty"));
            }
        }
        let mut extra: Vec<&str> = items
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| !LANGS.contains(k))
            .collect();
        extra.sort();
        if !extra.is_empty() {
            errors.push(format!("{place}: unknown languages {}", extra.join(", ")));
        }
    }

    fn list_check<'a>(value: Option<&'a JVal>, place: &str, errors: &mut Vec<String>) -> Vec<&'a JVal> {
        match value.and_then(|v| v.as_arr()) {
            Some(arr) if !arr.is_empty() => arr.iter().collect(),
            _ => {
                errors.push(format!("{place}: expected a non-empty list"));
                Vec::new()
            }
        }
    }

    fn valid_date(date: &str) -> bool {
        let parts: Vec<&str> = date.split('-').collect();
        if parts.len() != 3 { return false; }
        let (Ok(y), Ok(m), Ok(d)) = (parts[0].parse::<i64>(), parts[1].parse::<i64>(), parts[2].parse::<i64>()) else {
            return false;
        };
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || d < 1 { return false; }
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let dim = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => if leap { 29 } else { 28 },
            _ => 0,
        };
        d <= dim
    }

    fn check_entry(entry: &JVal, need_date: bool) -> R<Vec<String>> {
        let mut errors = Vec::new();
        let mut required = vec!["version", "sections", "title", "summary", "headline", "intro"];
        if need_date { required.push("date"); }
        if !keys_check(entry, &required, &["date"], "entry", &mut errors) {
            return Ok(errors);
        }
        let semver = re(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")?;
        let date_re = re(r"^\d{4}-\d{2}-\d{2}$")?;
        let version = entry.get("version");
        let version_ok = version.and_then(|v| v.as_str()).is_some_and(|s| semver.is_match(s));
        if !version_ok {
            errors.push(format!("version: '{}' is not X.Y.Z", py_str(version)));
        }
        if let Some(date_val) = entry.get("date") {
            let date_str = date_val.as_str();
            if date_str.is_none() || !date_re.is_match(date_str.unwrap_or("")) {
                errors.push(format!("date: '{}' is not YYYY-MM-DD", py_str(Some(date_val))));
            } else if !valid_date(date_str.unwrap_or("")) {
                errors.push(format!("date: '{}' is not a real date", py_str(Some(date_val))));
            }
        }
        for key in TEXT_KEYS {
            if entry.get(key).is_some() {
                text_check(entry.get(key), key, &mut errors);
            }
        }
        let sections = list_check(entry.get("sections"), "sections", &mut errors);
        for (si, sec) in sections.iter().enumerate() {
            let sw = format!("sections[{si}]");
            if !keys_check(*sec, &["title", "groups"], &["counted"], &sw, &mut errors) {
                continue;
            }
            text_check(sec.get("title"), &format!("{sw}.title"), &mut errors);
            if let Some(counted) = sec.get("counted") {
                if counted.as_bool().is_none() {
                    errors.push(format!("{sw}.counted: must be true or false"));
                }
            }
            let groups = list_check(sec.get("groups"), &format!("{sw}.groups"), &mut errors);
            for (gi, group) in groups.iter().enumerate() {
                let gw = format!("{sw}.groups[{gi}]");
                if !keys_check(*group, &["items"], &["title"], &gw, &mut errors) {
                    continue;
                }
                if group.get("title").is_some() {
                    text_check(group.get("title"), &format!("{gw}.title"), &mut errors);
                }
                let items = list_check(group.get("items"), &format!("{gw}.items"), &mut errors);
                for (ii, item) in items.iter().enumerate() {
                    let iw = format!("{gw}.items[{ii}]");
                    if !keys_check(*item, &["t"], &["b"], &iw, &mut errors) {
                        continue;
                    }
                    text_check(item.get("t"), &format!("{iw}.t"), &mut errors);
                    if item.get("b").is_some() {
                        text_check(item.get("b"), &format!("{iw}.b"), &mut errors);
                    }
                }
            }
        }
        Ok(errors)
    }

    fn load(path: &str) -> R<JVal> {
        let text = read_utf8(Path::new(path))?;
        parse_json(&text)
    }

    fn dump(data: &JVal, path: &str) -> R<()> {
        let body = format!("{}\n", json_to_string(data, Some(2), false, false));
        write_file(Path::new(path), &body)
    }

    fn version_key(version: &str) -> R<Vec<i64>> {
        version.split('.').map(|p| p.parse::<i64>().map_err(|_| format!("invalid version {version}"))).collect()
    }

    fn cmd_check(args: &[String]) -> i32 {
        let mut file: Option<String> = None;
        let mut version: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--version" {
                i += 1;
                if i >= args.len() { return arg_error("gblite_changelog", "--version expects a value"); }
                version = Some(args[i].clone());
            } else if let Some(v) = a.strip_prefix("--version=") {
                version = Some(v.to_string());
            } else if a.starts_with("--") {
                return arg_error("gblite_changelog", &format!("unrecognized argument {a}"));
            } else if file.is_none() {
                file = Some(a.to_string());
            } else {
                return arg_error("gblite_changelog", "unrecognized arguments");
            }
            i += 1;
        }
        let Some(file) = file else { return arg_error("gblite_changelog", "the following arguments are required: file"); };
        let entry = match load(&file) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let mut errors = match check_entry(&entry, false) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if let Some(expected) = &version {
            if entry.as_obj().is_some() && entry.get("version").and_then(|v| v.as_str()) != Some(expected.as_str()) {
                errors.push(format!("version: file says '{}', expected '{expected}'", py_str(entry.get("version"))));
            }
        }
        if !errors.is_empty() {
            println!("{file}: {} problem(s)", errors.len());
            for err in errors { println!("  - {err}"); }
            return 1;
        }
        let sections = entry.get("sections").and_then(|v| v.as_arr()).cloned().unwrap_or_default();
        let mut items = 0usize;
        for sec in &sections {
            if let Some(groups) = sec.get("groups").and_then(|v| v.as_arr()) {
                for g in groups {
                    items += g.get("items").and_then(|v| v.as_arr()).map_or(0, |a| a.len());
                }
            }
        }
        println!(
            "{file}: OK, version {}, {} section(s), {items} item(s)",
            entry.get("version").and_then(|v| v.as_str()).unwrap_or(""),
            sections.len()
        );
        0
    }

    fn cmd_insert(args: &[String]) -> i32 {
        let mut pos: Vec<String> = Vec::new();
        let mut date_arg: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--date" {
                i += 1;
                if i >= args.len() { return arg_error("gblite_changelog", "--date expects a value"); }
                date_arg = Some(args[i].clone());
            } else if let Some(v) = a.strip_prefix("--date=") {
                date_arg = Some(v.to_string());
            } else if a.starts_with("--") {
                return arg_error("gblite_changelog", &format!("unrecognized argument {a}"));
            } else {
                pos.push(a.to_string());
            }
            i += 1;
        }
        if pos.len() != 2 { return arg_error("gblite_changelog", "insert requires file and changelog"); }
        let (file, changelog_path) = (&pos[0], &pos[1]);
        let entry = match load(file) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let errors = match check_entry(&entry, false) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if !errors.is_empty() {
            eprintln!("{file}: not valid, run 'check' for details");
            return 1;
        }
        let changelog = match load(changelog_path) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let Some(mut arr) = changelog.as_arr().cloned() else {
            eprintln!("{changelog_path}: expected a JSON array");
            return 1;
        };
        let version = entry.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let old = arr.iter().find(|e| e.as_obj().is_some() && e.get("version").and_then(|v| v.as_str()) == Some(version.as_str())).cloned();
        let entry_new = if entry.get("date").is_none() {
            let date = old.as_ref().and_then(|o| o.get("date")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string())
                .or_else(|| date_arg.clone().filter(|s| !s.is_empty()))
                .unwrap_or_else(today);
            let mut pairs = vec![
                ("version".to_string(), JVal::Str(version.clone())),
                ("date".to_string(), JVal::Str(date)),
            ];
            if let Some(items) = entry.as_obj() {
                for (k, v) in items {
                    if k != "version" {
                        pairs.push((k.clone(), v.clone()));
                    }
                }
            }
            JVal::Obj(pairs)
        } else {
            entry.clone()
        };
        if let Some(old_e) = &old {
            if json_eq(old_e, &entry_new) {
                println!("unchanged");
                return 0;
            }
        }
        arr.retain(|e| !(e.as_obj().is_some() && e.get("version").and_then(|v| v.as_str()) == Some(version.as_str())));
        arr.push(entry_new);
        let mut keyed: Vec<(Vec<i64>, JVal)> = Vec::new();
        for item in arr {
            let ver = item.get("version").and_then(|v| v.as_str()).unwrap_or("");
            match version_key(ver) {
                Ok(k) => keyed.push((k, item)),
                Err(e) => { eprintln!("{e}"); return 1; }
            }
        }
        keyed.sort_by(|a, b| b.0.cmp(&a.0));
        let rest = JVal::Arr(keyed.into_iter().map(|(_, v)| v).collect());
        if let Err(e) = dump(&rest, changelog_path) { eprintln!("{e}"); return 1; }
        println!("{} {version}", if old.is_some() { "replaced" } else { "added" });
        0
    }

    fn cmd_site_version(args: &[String]) -> i32 {
        let mut pos: Vec<String> = Vec::new();
        let mut date_arg: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--date" {
                i += 1;
                if i >= args.len() { return arg_error("gblite_changelog", "--date expects a value"); }
                date_arg = Some(args[i].clone());
            } else if let Some(v) = a.strip_prefix("--date=") {
                date_arg = Some(v.to_string());
            } else if a.starts_with("--") {
                return arg_error("gblite_changelog", &format!("unrecognized argument {a}"));
            } else {
                pos.push(a.to_string());
            }
            i += 1;
        }
        if pos.len() != 2 { return arg_error("gblite_changelog", "site-version requires VERSION_MD and X.Y.Z"); }
        let version_md = &pos[0];
        let version = &pos[1];
        let mut text = match read_utf8(Path::new(version_md)) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
        let rx = match re(r"\*\*Current version: (\d+)\.(\d+)\.(\d+)\*\* \(([^)]*)\)") { Ok(r) => r, Err(e) => { eprintln!("{e}"); return 1; } };
        let Some(c) = rx.captures(&text) else {
            eprintln!("{version_md}: no '**Current version: X.Y.Z** (date)' line");
            return 1;
        };
        let m = match c.get(0) { Some(m) => m, None => return 1 };
        let parse = |i: usize| c.get(i).and_then(|x| x.as_str().parse::<u64>().ok()).unwrap_or(0);
        let (major, minor, patch) = (parse(1), parse(2), parse(3));
        let site = format!("{major}.{minor}.{}", patch + 1);
        let date = date_arg.filter(|s| !s.is_empty()).unwrap_or_else(today);
        let mut updated = String::new();
        updated.push_str(&text[..m.start()]);
        updated.push_str(&format!("**Current version: {site}** ({date})"));
        updated.push_str(&text[m.end()..]);
        text = updated;
        let block = format!(
            "## {site} — {date}\n\n### Changed\n- The homepage \"Novidades\" card and changelog dialog now show General Bots Lite {version} (`changelog/gblite.json`, added from `release-notes/gblite/{version}.json` in generalbots/generalbots when that version was published).\n\n---\n\n"
        );
        let Some(first) = text.find("\n## ") else {
            eprintln!("{version_md}: no version entry to insert before");
            return 1;
        };
        let out = format!("{}{block}{}", &text[..first + 1], &text[first + 1..]);
        if let Err(e) = write_file(Path::new(version_md), &out) { eprintln!("{e}"); return 1; }
        println!("{site}");
        0
    }

    fn text_lang(entry: &JVal, key: &str, lang: &str) -> R<String> {
        entry.get(key).and_then(|v| v.get(lang)).and_then(|v| v.as_str()).map(|s| s.to_string())
            .ok_or_else(|| format!("missing {key}.{lang}"))
    }

    fn markdown(entry: &JVal, lang: &str) -> R<String> {
        let mut out: Vec<String> = vec![
            format!("### {}", text_lang(entry, "headline", lang)?),
            String::new(),
            text_lang(entry, "intro", lang)?,
            String::new(),
        ];
        if let Some(sections) = entry.get("sections").and_then(|v| v.as_arr()) {
            for sec in sections {
                out.push(format!("#### {}", text_lang(sec, "title", lang)?));
                out.push(String::new());
                if let Some(groups) = sec.get("groups").and_then(|v| v.as_arr()) {
                    for group in groups {
                        if group.get("title").is_some() {
                            out.push(format!("**{}**", text_lang(group, "title", lang)?));
                            out.push(String::new());
                        }
                        if let Some(items) = group.get("items").and_then(|v| v.as_arr()) {
                            for item in items {
                                let lead = if item.get("b").is_some() {
                                    format!("**{}** ", text_lang(item, "b", lang)?)
                                } else {
                                    String::new()
                                };
                                out.push(format!("- {lead}{}", text_lang(item, "t", lang)?));
                            }
                        }
                        out.push(String::new());
                    }
                }
            }
        }
        Ok(out.join("\n"))
    }

    fn cmd_markdown(args: &[String]) -> i32 {
        let mut file: Option<String> = None;
        let mut langs = "pt,en".to_string();
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--langs" {
                i += 1;
                if i >= args.len() { return arg_error("gblite_changelog", "--langs expects a value"); }
                langs = args[i].clone();
            } else if let Some(v) = a.strip_prefix("--langs=") {
                langs = v.to_string();
            } else if a.starts_with("--") {
                return arg_error("gblite_changelog", &format!("unrecognized argument {a}"));
            } else if file.is_none() {
                file = Some(a.to_string());
            } else {
                return arg_error("gblite_changelog", "unrecognized arguments");
            }
            i += 1;
        }
        let Some(file) = file else { return arg_error("gblite_changelog", "the following arguments are required: file"); };
        let entry = match load(&file) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if !matches!(check_entry(&entry, false), Ok(v) if v.is_empty()) {
            eprintln!("{file}: not valid, run 'check' for details");
            return 1;
        }
        let selected: Vec<&str> = langs.split(',').filter(|l| !l.is_empty()).collect();
        let mut blocks = Vec::new();
        for lang in selected {
            match markdown(&entry, lang) {
                Ok(b) => blocks.push(b),
                Err(e) => { eprintln!("{e}"); return 1; }
            }
        }
        let payload = blocks.join("\n---\n\n");
        let _ = io::stdout().write_all(payload.as_bytes());
        0
    }

    fn cmd_pr_body(args: &[String]) -> i32 {
        let mut file: Option<String> = None;
        let mut release_url: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "--release-url" {
                i += 1;
                if i >= args.len() { return arg_error("gblite_changelog", "--release-url expects a value"); }
                release_url = Some(args[i].clone());
            } else if let Some(v) = a.strip_prefix("--release-url=") {
                release_url = Some(v.to_string());
            } else if a.starts_with("--") {
                return arg_error("gblite_changelog", &format!("unrecognized argument {a}"));
            } else if file.is_none() {
                file = Some(a.to_string());
            } else {
                return arg_error("gblite_changelog", "unrecognized arguments");
            }
            i += 1;
        }
        let Some(file) = file else { return arg_error("gblite_changelog", "the following arguments are required: file"); };
        let entry = match load(&file) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if !matches!(check_entry(&entry, false), Ok(v) if v.is_empty()) {
            eprintln!("{file}: not valid, run 'check' for details");
            return 1;
        }
        let v = match entry.get("version").and_then(|x| x.as_str()) { Some(v) => v.to_string(), None => return 1 };
        let mut lines = vec![
            format!("Adds General Bots Lite {v} to `changelog/gblite.json`, so the homepage \"Novidades\" card and the changelog dialog show it in all ten languages. Merging deploys the site."),
            String::new(),
            format!("- Card: **{}** / **{}**", text_lang(&entry, "title", "pt").unwrap_or_default(), text_lang(&entry, "title", "en").unwrap_or_default()),
            format!("- Dialog: {} / {}", text_lang(&entry, "headline", "pt").unwrap_or_default(), text_lang(&entry, "headline", "en").unwrap_or_default()),
            "- Sections:".to_string(),
        ];
        if let Some(sections) = entry.get("sections").and_then(|x| x.as_arr()) {
            for sec in sections {
                let mut n = 0usize;
                if let Some(groups) = sec.get("groups").and_then(|x| x.as_arr()) {
                    for g in groups {
                        n += g.get("items").and_then(|x| x.as_arr()).map_or(0, |a| a.len());
                    }
                }
                lines.push(format!(
                    "  - {} / {}: {n} item(s)",
                    text_lang(sec, "title", "pt").unwrap_or_default(),
                    text_lang(sec, "title", "en").unwrap_or_default()
                ));
            }
        }
        lines.push("- `VERSION.md`: patch bump with an entry for this change.".to_string());
        lines.push(String::new());
        lines.push(format!("Source: `release-notes/gblite/{v}.json` in generalbots/generalbots."));
        if let Some(url) = release_url {
            lines.push(format!("Release: {url}"));
        }
        lines.push(String::new());
        lines.push("Not changed here: the other version labels on the page (hero badge, footer, download card). Check them before merging if they should move to this version.".to_string());
        println!("{}", lines.join("\n"));
        0
    }

    pub fn gblite_changelog(args: &[String]) -> i32 {
        let Some(cmd) = args.first() else {
            eprintln!("gblite_changelog: the following arguments are required: command");
            return 2;
        };
        let rest = &args[1..];
        match cmd.as_str() {
            "check" => cmd_check(rest),
            "insert" => cmd_insert(rest),
            "site-version" => cmd_site_version(rest),
            "markdown" => cmd_markdown(rest),
            "pr-body" => cmd_pr_body(rest),
            _ => arg_error("gblite_changelog", &format!("invalid choice: {cmd}")),
        }
    }
}

// ─── bulletin_mirror ────────────────────────────────────────────────────────

mod bulletin {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    const SCHEMA: i64 = 1;
    const MAX_METADATA: usize = 4 * 1024 * 1024;
    const MAX_FILE: usize = 64 * 1024 * 1024;
    const TIMEOUT: i64 = 20;
    const USER_AGENT: &str = "generalbots-bulletin-verifier/1.0";

    fn repr_str(s: &str) -> String {
        let mut out = String::from("'");
        for c in s.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '\'' => out.push_str("\\'"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ => out.push(c),
            }
        }
        out.push('\'');
        out
    }

    fn digest(data: &[u8]) -> String {
        hex_bytes(&sha256(data))
    }

    fn safe_relpath(name: &str) -> R<String> {
        if name.is_empty() || name.contains('\0') || name.contains('\\') {
            return Err(format!("unsafe path: {}", repr_str(name)));
        }
        let path = Path::new(name);
        if path.is_absolute() || name.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
            return Err(format!("unsafe path: {}", repr_str(name)));
        }
        if name.ends_with('/') {
            return Err(format!("not a regular file: {}", repr_str(name)));
        }
        Ok(name.to_string())
    }

    fn collect_tree_entries(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            out.push(p.clone());
            if let Ok(meta) = fs::symlink_metadata(&p) {
                if meta.is_dir() && !meta.file_type().is_symlink() {
                    collect_tree_entries(&p, out);
                }
            }
        }
    }

    fn read_tree(root_dir: &Path) -> R<Vec<(String, Vec<u8>, u32)>> {
        let mut entries = Vec::new();
        collect_tree_entries(root_dir, &mut entries);
        entries.sort_by(|a, b| posix(a).cmp(&posix(b)));
        let mut files = Vec::new();
        for path in entries {
            let meta = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                return Err(format!("symlink in bulletin tree: {name}"));
            }
            if !meta.is_file() { continue; }
            let rel = safe_relpath(&rel_posix(&path, root_dir))?;
            let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if data.len() > MAX_FILE {
                return Err(format!("file too large: {rel}"));
            }
            #[cfg(unix)]
            let mode = if meta.permissions().mode() & 0o111 != 0 { 0o755 } else { 0o644 };
            #[cfg(not(unix))]
            let mode = 0o644;
            files.push((rel, data, mode));
        }
        if files.is_empty() {
            return Err("bulletin tree is empty".to_string());
        }
        Ok(files)
    }

    fn canonical_sums(parsed: &BTreeMap<String, String>) -> Vec<u8> {
        let mut out = Vec::new();
        for (rel, d) in parsed {
            out.extend_from_slice(d.as_bytes());
            out.extend_from_slice(b"  ");
            out.extend_from_slice(rel.as_bytes());
            out.push(b'\n');
        }
        out
    }

    fn sums_bytes(files: &[(String, Vec<u8>, u32)]) -> Vec<u8> {
        let mut parsed = BTreeMap::new();
        for (rel, data, _) in files {
            parsed.insert(rel.clone(), digest(data));
        }
        canonical_sums(&parsed)
    }

    fn parse_sums(raw: &[u8]) -> R<BTreeMap<String, String>> {
        let text = std::str::from_utf8(raw).map_err(|_| "SHA256SUMS is not UTF-8".to_string())?;
        let sha_re = re(r"^[0-9a-f]{64}$")?;
        let mut result = BTreeMap::new();
        for line in text.lines() {
            if line.is_empty() { continue; }
            let Some((d, rel_raw)) = line.split_once("  ") else {
                return Err(format!("malformed SHA256SUMS line: {}", repr_str(line)));
            };
            if !sha_re.is_match(d) {
                return Err(format!("malformed SHA256SUMS line: {}", repr_str(line)));
            }
            let rel = safe_relpath(rel_raw)?;
            if result.contains_key(&rel) {
                return Err(format!("duplicate SHA256SUMS entry: {rel}"));
            }
            result.insert(rel, d.to_string());
        }
        if result.is_empty() {
            return Err("SHA256SUMS is empty".to_string());
        }
        Ok(result)
    }

    fn put_octal(field: &mut [u8], value: u64) {
        let width = field.len().saturating_sub(1);
        let s = format!("{value:0width$o}");
        let bytes = s.as_bytes();
        for (i, b) in field.iter_mut().enumerate() {
            if i < width {
                if i + bytes.len() >= width {
                    *b = bytes[i + bytes.len() - width];
                } else {
                    *b = b'0';
                }
            } else {
                *b = 0;
            }
        }
    }

    fn make_tar(files: &[(String, Vec<u8>, u32)]) -> R<Vec<u8>> {
        let mut out: Vec<u8> = Vec::new();
        for (rel, data, mode) in files {
            let mut header = [0u8; 512];
            let rel_bytes = rel.as_bytes();
            if rel_bytes.len() <= 100 {
                header[..rel_bytes.len()].copy_from_slice(rel_bytes);
            } else {
                let mut split: Option<(usize, usize)> = None;
                for (idx, b) in rel_bytes.iter().enumerate() {
                    if *b == b'/' && idx <= 155 && rel_bytes.len() - idx - 1 <= 100 {
                        split = Some((idx, idx + 1));
                    }
                }
                let Some((pidx, nidx)) = split else {
                    return Err(format!("tar name too long: {rel}"));
                };
                let name = &rel_bytes[nidx..];
                header[..name.len()].copy_from_slice(name);
                let prefix = &rel_bytes[..pidx];
                header[345..345 + prefix.len()].copy_from_slice(prefix);
            }
            put_octal(&mut header[100..108], u64::from(*mode));
            put_octal(&mut header[108..116], 0);
            put_octal(&mut header[116..124], 0);
            put_octal(&mut header[124..136], data.len() as u64);
            put_octal(&mut header[136..148], 0);
            for b in &mut header[148..156] { *b = b' '; }
            header[156] = b'0';
            header[257..263].copy_from_slice(b"ustar\0");
            header[263..265].copy_from_slice(b"00");
            put_octal(&mut header[329..337], 0);
            put_octal(&mut header[337..345], 0);
            let sum: u32 = header.iter().map(|b| u32::from(*b)).sum();
            let chk = format!("{sum:06o}\0 ");
            header[148..156].copy_from_slice(chk.as_bytes());
            out.extend_from_slice(&header);
            out.extend_from_slice(data);
            let pad = (512 - (data.len() % 512)) % 512;
            out.extend(std::iter::repeat(0u8).take(pad));
        }
        out.extend(std::iter::repeat(0u8).take(1024));
        Ok(out)
    }

    fn gzip_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0x03];
        if data.is_empty() {
            out.extend_from_slice(&[0x01, 0x00, 0x00, 0xff, 0xff]);
        } else {
            let mut pos = 0usize;
            while pos < data.len() {
                let chunk_len = (data.len() - pos).min(65535);
                let last = pos + chunk_len == data.len();
                out.push(if last { 0x01 } else { 0x00 });
                let len = chunk_len as u16;
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(&(!len).to_le_bytes());
                out.extend_from_slice(&data[pos..pos + chunk_len]);
                pos += chunk_len;
            }
        }
        let crc = crc32(data);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out
    }

    fn gunzip_stored(bundle: &[u8]) -> R<Vec<u8>> {
        if bundle.len() < 18 || bundle[0] != 0x1f || bundle[1] != 0x8b || bundle[2] != 0x08 {
            return Err("not a gzip stream".to_string());
        }
        let flags = bundle[3];
        let mut pos = 10usize;
        if flags & 0x04 != 0 {
            if pos + 2 > bundle.len() { return Err("truncated gzip header".to_string()); }
            let xlen = u16::from_le_bytes([bundle[pos], bundle[pos + 1]]) as usize;
            pos += 2 + xlen;
        }
        if flags & 0x08 != 0 {
            while pos < bundle.len() && bundle[pos] != 0 { pos += 1; }
            pos += 1;
        }
        if flags & 0x10 != 0 {
            while pos < bundle.len() && bundle[pos] != 0 { pos += 1; }
            pos += 1;
        }
        if flags & 0x02 != 0 { pos += 2; }
        if pos >= bundle.len() { return Err("truncated gzip stream".to_string()); }
        let mut out = Vec::new();
        loop {
            if pos >= bundle.len() { return Err("truncated gzip deflate stream".to_string()); }
            let header = bundle[pos];
            let bfinal = header & 1 != 0;
            let btype = (header >> 1) & 3;
            if btype != 0 {
                return Err("unsupported gzip compression (only stored blocks)".to_string());
            }
            pos += 1;
            if pos + 4 > bundle.len() { return Err("truncated stored block".to_string()); }
            let len = u16::from_le_bytes([bundle[pos], bundle[pos + 1]]) as usize;
            let nlen = u16::from_le_bytes([bundle[pos + 2], bundle[pos + 3]]);
            pos += 4;
            if (len as u16) ^ nlen != 0xffff {
                return Err("invalid stored block length".to_string());
            }
            if pos + len > bundle.len() { return Err("truncated stored block data".to_string()); }
            out.extend_from_slice(&bundle[pos..pos + len]);
            pos += len;
            if bfinal { break; }
        }
        if pos + 8 > bundle.len() { return Err("truncated gzip trailer".to_string()); }
        let crc = u32::from_le_bytes([bundle[pos], bundle[pos + 1], bundle[pos + 2], bundle[pos + 3]]);
        let isize = u32::from_le_bytes([bundle[pos + 4], bundle[pos + 5], bundle[pos + 6], bundle[pos + 7]]);
        if crc != crc32(&out) { return Err("gzip crc mismatch".to_string()); }
        if isize != out.len() as u32 { return Err("gzip size mismatch".to_string()); }
        Ok(out)
    }

    fn manifest_field<'a>(manifest: &'a JVal, field: &str) -> Option<&'a JVal> {
        manifest.get(field)
    }

    fn write_bundle(source: &Path, revision: &str, out: &Path) -> R<JVal> {
        let rev_re = re(r"^[0-9a-f]{40}$")?;
        if !rev_re.is_match(revision) {
            return Err("--revision must be a 40-character lowercase commit SHA".to_string());
        }
        if !source.is_dir() {
            return Err(format!("source directory not found: {}", source.display()));
        }
        let files = read_tree(source)?;
        let sums = sums_bytes(&files);
        let tree = digest(&sums);
        let name = format!("bulletin-{}.tar.gz", &tree[..16.min(tree.len())]);
        let tar = make_tar(&files)?;
        let bundle = gzip_stored(&tar);
        fs::create_dir_all(out).map_err(err)?;
        fs::write(out.join("SHA256SUMS"), &sums).map_err(err)?;
        fs::write(out.join(name.as_str()), &bundle).map_err(err)?;
        let manifest = JVal::Obj(vec![
            ("bundle".to_string(), JVal::s(&name)),
            ("bundle_sha256".to_string(), JVal::s(&digest(&bundle))),
            ("file_count".to_string(), JVal::Num(files.len().to_string())),
            ("revision".to_string(), JVal::s(revision)),
            ("schema".to_string(), JVal::Num(SCHEMA.to_string())),
            ("total_bytes".to_string(), JVal::Num(files.iter().map(|(_, d, _)| d.len()).sum::<usize>().to_string())),
            ("tree_digest".to_string(), JVal::s(&tree)),
        ]);
        let body = format!("{}\n", json_to_string(&manifest, Some(2), true, true));
        fs::write(out.join("manifest.json"), body).map_err(err)?;
        Ok(manifest)
    }

    fn load_manifest(folder: &Path) -> R<JVal> {
        let text = fs::read_to_string(folder.join("manifest.json"))
            .map_err(|e| format!("cannot read manifest.json in {}: {e}", folder.display()))?;
        let manifest = parse_json(&text).map_err(|e| format!("cannot read manifest.json in {}: {e}", folder.display()))?;
        if manifest.as_obj().is_none() || manifest.get("schema").and_then(|v| v.as_i64()) != Some(SCHEMA) {
            return Err(format!("unsupported manifest schema in {}", folder.display()));
        }
        for field in ["revision", "tree_digest", "bundle", "bundle_sha256"] {
            let ok = manifest.get(field).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty());
            if !ok {
                return Err(format!("manifest in {} has no {field}", folder.display()));
            }
        }
        let rev_re = re(r"^[0-9a-f]{40}$")?;
        let sha_re = re(r"^[0-9a-f]{64}$")?;
        let rev = manifest.get("revision").and_then(|v| v.as_str()).unwrap_or("");
        if !rev_re.is_match(rev) {
            return Err(format!("manifest in {} has a non-immutable revision", folder.display()));
        }
        let tree = manifest.get("tree_digest").and_then(|v| v.as_str()).unwrap_or("");
        let bsha = manifest.get("bundle_sha256").and_then(|v| v.as_str()).unwrap_or("");
        if !sha_re.is_match(tree) || !sha_re.is_match(bsha) {
            return Err(format!("manifest in {} has a malformed digest", folder.display()));
        }
        Ok(manifest)
    }

    fn extract_verified(folder: &Path, manifest: &JVal, dest: &Path) -> R<Vec<(String, Vec<u8>, u32)>> {
        let bundle_name = manifest.get("bundle").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let p = Path::new(&bundle_name);
        if p.file_name().and_then(|s| s.to_str()) != Some(bundle_name.as_str()) || !bundle_name.ends_with(".tar.gz") {
            return Err(format!("unsafe bundle name: {}", repr_str(&bundle_name)));
        }
        let bundle = fs::read(folder.join(bundle_name.as_str()))
            .map_err(|e| format!("cannot read bundle {bundle_name}: {e}"))?;
        let expected_sha = manifest.get("bundle_sha256").and_then(|v| v.as_str()).unwrap_or("");
        if digest(&bundle) != expected_sha {
            return Err(format!("bundle digest mismatch: {bundle_name}"));
        }
        fs::create_dir_all(dest).map_err(err)?;
        let tar = gunzip_stored(&bundle).map_err(|e| format!("invalid bundle tar: {e}"))?;
        let mut pos = 0usize;
        let mut files: Vec<(String, Vec<u8>, u32)> = Vec::new();
        while pos + 512 <= tar.len() {
            let header = &tar[pos..pos + 512];
            if header.iter().all(|b| *b == 0) {
                break;
            }
            let name_raw = &header[..100];
            let name_end = name_raw.iter().position(|b| *b == 0).unwrap_or(100);
            let mut name = String::from_utf8_lossy(&name_raw[..name_end]).into_owned();
            let prefix_raw = &header[345..500];
            let prefix_end = prefix_raw.iter().position(|b| *b == 0).unwrap_or(155);
            if prefix_end > 0 {
                name = format!("{}/{}", String::from_utf8_lossy(&prefix_raw[..prefix_end]), name);
            }
            let typeflag = header[156];
            if typeflag != b'0' && typeflag != 0 {
                return Err(format!("non-regular member in bundle: {name}"));
            }
            let rel = safe_relpath(&name)?;
            let parse_octal = |slice: &[u8]| -> u64 {
                let text: String = slice.iter().take_while(|b| **b != 0).map(|b| *b as char).collect();
                u64::from_str_radix(text.trim(), 8).unwrap_or(0)
            };
            let size = parse_octal(&header[124..136]) as usize;
            let mode_num = parse_octal(&header[100..108]) as u32;
            if pos + 512 + size > tar.len() {
                return Err("invalid bundle tar: truncated member".to_string());
            }
            let data = tar[pos + 512..pos + 512 + size].to_vec();
            let out_path = dest.join(rel.as_str());
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(err)?;
            }
            fs::write(&out_path, &data).map_err(err)?;
            files.push((rel, data, if mode_num & 0o111 != 0 { 0o755 } else { 0o644 }));
            let padded = ((size + 511) / 512) * 512;
            pos += 512 + padded;
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(files)
    }

    fn make_temp(prefix: &str) -> R<PathBuf> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("{prefix}{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).map_err(err)?;
        Ok(dir)
    }

    fn verify_bundle(folder: &Path) -> R<JVal> {
        let manifest = load_manifest(folder)?;
        let published = fs::read(folder.join("SHA256SUMS"))
            .map_err(|e| format!("cannot read SHA256SUMS in {}: {e}", folder.display()))?;
        let parsed = parse_sums(&published)?;
        if published != canonical_sums(&parsed) {
            return Err("SHA256SUMS is not canonical (order/format changed)".to_string());
        }
        if digest(&published) != manifest.get("tree_digest").and_then(|v| v.as_str()).unwrap_or("") {
            return Err("SHA256SUMS does not match the signed tree digest".to_string());
        }
        let temp = make_temp("bulletin-verify-")?;
        let result = (|| -> R<JVal> {
            let files = extract_verified(folder, &manifest, &temp)?;
            if sums_bytes(&files) != published {
                return Err("extracted tree does not match SHA256SUMS".to_string());
            }
            let file_count = manifest.get("file_count").and_then(|v| v.as_i64()).unwrap_or(-1);
            let total_bytes = manifest.get("total_bytes").and_then(|v| v.as_i64()).unwrap_or(-1);
            if files.len() as i64 != file_count || files.iter().map(|(_, d, _)| d.len() as i64).sum::<i64>() != total_bytes {
                return Err("extracted tree counts do not match manifest".to_string());
            }
            Ok(manifest.clone())
        })();
        let _ = fs::remove_dir_all(&temp);
        result
    }

    fn fetch(url: &str, limit: usize, timeout: i64) -> R<Vec<u8>> {
        let parsed = url::Url::parse(url).map_err(|_| format!("mirror URL must be HTTPS: {url}"))?;
        if parsed.scheme() != "https" || parsed.host_str().is_none() {
            return Err(format!("mirror URL must be HTTPS: {url}"));
        }
        let timeout_s = timeout.to_string();
        let mut cmd = Command::new("curl");
        cmd.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-time", timeout_s.as_str()]);
        cmd.arg("-H").arg(format!("User-Agent: {USER_AGENT}"));
        cmd.arg(url);
        let output = cmd
            .output()
            .map_err(|e| format!("cannot fetch {url}: {e}"))?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("cannot fetch {url}: {detail}"));
        }
        if output.stdout.len() > limit {
            return Err(format!("response from {url} exceeds {limit} bytes"));
        }
        Ok(output.stdout)
    }

    fn mirror_state(source: &str, timeout: i64) -> R<(String, Vec<u8>, JVal)> {
        let (sums, manifest_raw): (Vec<u8>, Vec<u8>) = if source.starts_with("https://") {
            let base = format!("{}/", source.trim_end_matches('/'));
            (fetch(&format!("{base}SHA256SUMS"), MAX_METADATA, timeout)?, fetch(&format!("{base}manifest.json"), MAX_METADATA, timeout)?)
        } else {
            let folder = Path::new(source);
            let sums = fs::read(folder.join("SHA256SUMS")).map_err(|e| format!("cannot read mirror directory {}: {e}", folder.display()))?;
            let manifest = fs::read(folder.join("manifest.json")).map_err(|e| format!("cannot read mirror directory {}: {e}", folder.display()))?;
            (sums, manifest)
        };
        let manifest = parse_json(&String::from_utf8_lossy(&manifest_raw)).map_err(|e| format!("invalid manifest.json at {source}: {e}"))?;
        if manifest.as_obj().is_none() || manifest.get("schema").and_then(|v| v.as_i64()) != Some(SCHEMA) {
            return Err(format!("unsupported manifest schema at {source}"));
        }
        let parsed = parse_sums(&sums)?;
        if canonical_sums(&parsed) != sums || digest(&sums) != manifest.get("tree_digest").and_then(|v| v.as_str()).unwrap_or("") {
            return Err(format!("SHA256SUMS does not match tree digest at {source}"));
        }
        Ok((source.to_string(), sums, manifest))
    }

    fn check_mirrors(sources: &[String], timeout: i64, expected: Option<&str>) -> R<JVal> {
        if sources.len() < 2 {
            return Err("at least two independent surfaces are required".to_string());
        }
        let unique: BTreeSet<&String> = sources.iter().collect();
        if unique.len() != sources.len() {
            return Err("mirror surfaces must be distinct URLs/paths".to_string());
        }
        let mut states = Vec::new();
        for src in sources {
            states.push(mirror_state(src, timeout)?);
        }
        let (ref_label, ref_sums, ref_manifest) = &states[0];
        for (label, sums, manifest) in states.iter().skip(1) {
            let ref_rev = ref_manifest.get("revision").and_then(|v| v.as_str());
            let other_rev = manifest.get("revision").and_then(|v| v.as_str());
            if other_rev != ref_rev {
                return Err(format!("revision drift: {ref_label}={} vs {label}={}", ref_rev.unwrap_or("None"), other_rev.unwrap_or("None")));
            }
            if manifest.get("tree_digest") != ref_manifest.get("tree_digest") || sums != ref_sums {
                return Err(format!("content drift between {ref_label} and {label}"));
            }
        }
        let revision = ref_manifest.get("revision").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if let Some(exp) = expected {
            if !exp.is_empty() && revision != exp {
                return Err(format!("published revision {revision} != expected {exp}"));
            }
        }
        let rev_re = re(r"^[0-9a-f]{40}$")?;
        if !rev_re.is_match(&revision) {
            return Err(format!("published revision is not an immutable commit SHA: {revision}"));
        }
        Ok(JVal::Obj(vec![
            ("revision".to_string(), JVal::s(&revision)),
            ("surfaces".to_string(), JVal::Num(states.len().to_string())),
            ("tree_digest".to_string(), JVal::s(ref_manifest.get("tree_digest").and_then(|v| v.as_str()).unwrap_or(""))),
        ]))
    }

    fn self_test() -> i32 {
        let tmp = match make_temp("bulletin-selftest-") { Ok(p) => p, Err(e) => { eprintln!("error: {e}"); return 1; } };
        let result = (|| -> R<()> {
            let revision = "a".repeat(40);
            let mut sources = Vec::new();
            for index in [1, 2] {
                let src = tmp.join(format!("site{index}"));
                write_file(&src.join("security/index.html"), "<h1>Bulletin</h1>\n")?;
                write_file(&src.join(".well-known/security.txt"), "Contact: mailto:security@example.org\n")?;
                sources.push(src);
            }
            let out1 = tmp.join("mirror1");
            let out2 = tmp.join("mirror2");
            let first = write_bundle(&sources[0], &revision, &out1)?;
            let second = write_bundle(&sources[1], &revision, &out2)?;
            if !json_eq(&first, &second) || !json_eq(&verify_bundle(&out1)?, &verify_bundle(&out2)?) {
                return Err("self-test: builds are not deterministic".to_string());
            }
            let agreed = check_mirrors(&[out1.to_string_lossy().into_owned(), out2.to_string_lossy().into_owned()], TIMEOUT, Some(revision.as_str()))?;
            if agreed.get("tree_digest") != first.get("tree_digest") {
                return Err("self-test: mirror agreement reported the wrong digest".to_string());
            }
            let tampered = tmp.join("tampered");
            fs::create_dir_all(&tampered).map_err(err)?;
            if let Ok(rd) = fs::read_dir(&out1) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_file() {
                        let data = fs::read(&p).map_err(err)?;
                        fs::write(tampered.join(e.file_name()), data).map_err(err)?;
                    }
                }
            }
            let sums_path = tampered.join("SHA256SUMS");
            let original = read_utf8(&sums_path)?;
            let mutated = if original.contains('a') { original.replacen('a', "b", 1) } else {
                let mut m = original.clone();
                if let Some(ch) = m.chars().next() {
                    let replacement = if ch == '0' { '1' } else { '0' };
                    m = m.replacen(ch, &replacement.to_string(), 1);
                }
                m
            };
            write_file(&sums_path, &mutated)?;
            match verify_bundle(&tampered) {
                Err(_) => {}
                Ok(_) => return Err("self-test: tampered SHA256SUMS was accepted".to_string()),
            }
            let manifest2_path = out2.join("manifest.json");
            let manifest2 = read_utf8(&manifest2_path)?;
            let mut parsed = parse_json(&manifest2)?;
            if let JVal::Obj(items) = &mut parsed {
                if let Some(pos) = items.iter().position(|(k, _)| k == "revision") {
                    items[pos].1 = JVal::Str("b".repeat(40));
                } else {
                    items.push(("revision".to_string(), JVal::Str("b".repeat(40))));
                }
            }
            write_file(&manifest2_path, &json_to_string(&parsed, None, true, true))?;
            match check_mirrors(&[out1.to_string_lossy().into_owned(), out2.to_string_lossy().into_owned()], TIMEOUT, None) {
                Err(_) => {}
                Ok(_) => return Err("self-test: revision drift was accepted".to_string()),
            }
            Ok(())
        })();
        let _ = fs::remove_dir_all(&tmp);
        match result {
            Ok(()) => {
                println!("bulletin_mirror self-test: ok (deterministic, tamper-evident, drift detected)");
                0
            }
            Err(e) => {
                eprintln!("error: {e}");
                1
            }
        }
    }

    pub fn bulletin_mirror(args: &[String]) -> i32 {
        let mut self_test_flag = false;
        let mut command: Option<String> = None;
        let mut rest: Vec<String> = Vec::new();
        for a in args {
            if *a == "--self-test" {
                self_test_flag = true;
            } else if command.is_none() && matches!(a.as_str(), "build" | "verify" | "check-mirrors") {
                command = Some(a.clone());
            } else {
                rest.push(a.clone());
            }
        }
        if self_test_flag {
            return self_test();
        }
        let Some(cmd) = command else {
            eprintln!("usage: content-tools bulletin_mirror [--self-test] {{build,verify,check-mirrors}} ...");
            return 2;
        };
        let result: R<i32> = (|| {
            match cmd.as_str() {
                "build" => {
                    let mut source: Option<String> = None;
                    let mut revision: Option<String> = None;
                    let mut out: Option<String> = None;
                    let mut i = 0usize;
                    while i < rest.len() {
                        let a = rest[i].as_str();
                        let take = |i: &mut usize| -> Option<String> { *i += 1; rest.get(*i).cloned() };
                        if a == "--source" { source = take(&mut i); }
                        else if a == "--revision" { revision = take(&mut i); }
                        else if a == "--out" { out = take(&mut i); }
                        else if let Some(v) = a.strip_prefix("--source=") { source = Some(v.to_string()); }
                        else if let Some(v) = a.strip_prefix("--revision=") { revision = Some(v.to_string()); }
                        else if let Some(v) = a.strip_prefix("--out=") { out = Some(v.to_string()); }
                        else { return Err(format!("__arg__unrecognized argument {a}")); }
                        i += 1;
                    }
                    let (Some(source), Some(revision), Some(out)) = (source, revision, out) else {
                        return Err("__arg__the following arguments are required: --source, --revision, --out".to_string());
                    };
                    let result = write_bundle(Path::new(&source), &revision, Path::new(&out))?;
                    println!("{}", json_to_string(&result, None, true, true));
                    Ok(0)
                }
                "verify" => {
                    let mut bundle: Option<String> = None;
                    let mut i = 0usize;
                    while i < rest.len() {
                        let a = rest[i].as_str();
                        if a == "--bundle" {
                            i += 1;
                            bundle = rest.get(i).cloned();
                        } else if let Some(v) = a.strip_prefix("--bundle=") {
                            bundle = Some(v.to_string());
                        } else {
                            return Err(format!("__arg__unrecognized argument {a}"));
                        }
                        i += 1;
                    }
                    let Some(bundle) = bundle else { return Err("__arg__the following arguments are required: --bundle".to_string()); };
                    let result = verify_bundle(Path::new(&bundle))?;
                    println!(
                        "verified tree {} at revision {}",
                        result.get("tree_digest").and_then(|v| v.as_str()).unwrap_or(""),
                        result.get("revision").and_then(|v| v.as_str()).unwrap_or("")
                    );
                    Ok(0)
                }
                "check-mirrors" => {
                    let mut urls: Vec<String> = Vec::new();
                    let mut dirs: Vec<String> = Vec::new();
                    let mut expected: Option<String> = None;
                    let mut timeout: i64 = TIMEOUT;
                    let mut i = 0usize;
                    while i < rest.len() {
                        let a = rest[i].as_str();
                        match a {
                            "--url" => { i += 1; if let Some(v) = rest.get(i) { urls.push(v.clone()); } else { return Err("__arg__--url expects a value".to_string()); } }
                            "--dir" => { i += 1; if let Some(v) = rest.get(i) { dirs.push(v.clone()); } else { return Err("__arg__--dir expects a value".to_string()); } }
                            "--expected-revision" => { i += 1; expected = rest.get(i).cloned(); }
                            "--timeout" => {
                                i += 1;
                                let Some(v) = rest.get(i) else { return Err("__arg__--timeout expects a value".to_string()); };
                                timeout = v.parse::<i64>().map_err(|_| "__arg__invalid int value for --timeout".to_string())?;
                            }
                            _ => {
                                if let Some(v) = a.strip_prefix("--url=") { urls.push(v.to_string()); }
                                else if let Some(v) = a.strip_prefix("--dir=") { dirs.push(v.to_string()); }
                                else if let Some(v) = a.strip_prefix("--expected-revision=") { expected = Some(v.to_string()); }
                                else if let Some(v) = a.strip_prefix("--timeout=") { timeout = v.parse::<i64>().map_err(|_| "__arg__invalid int value for --timeout".to_string())?; }
                                else { return Err(format!("__arg__unrecognized argument {a}")); }
                            }
                        }
                        i += 1;
                    }
                    let mut sources = urls;
                    sources.extend(dirs);
                    let result = check_mirrors(&sources, timeout, expected.as_deref())?;
                    println!("{}", json_to_string(&result, None, true, true));
                    Ok(0)
                }
                _ => Ok(2),
            }
        })();
        match result {
            Ok(code) => code,
            Err(e) => {
                if let Some(msg) = e.strip_prefix("__arg__") {
                    eprintln!("bulletin_mirror: {msg}");
                    return 2;
                }
                eprintln!("error: {e}");
                1
            }
        }
    }
}

// ─── BASIC reference + bindings (gen_basic_reference and helpers) ───────────

mod basic {
    use super::*;

    const STATUS_NOTE: [(&str, &str); 4] = [
        ("registered", "`register_custom_syntax` / `register_fn` exists"),
        ("alias-of-rewrite", "rewritten by `convert_multiword_keywords.rs`"),
        ("directive", "consumed by the compiler preprocessor, not a runtime syntax"),
        ("documented-only", "named by `get_all_keywords()` with no registration"),
    ];
    const MAX_LINES: usize = 380;

    #[derive(Clone, Default)]
    struct Keyword {
        name: String,
        signature: String,
        parts: Vec<String>,
        crate_name: String,
        category: String,
        source: String,
        line: usize,
        purpose: String,
        docs: String,
        block: bool,
        status: String,
    }

    #[derive(Clone, Default)]
    struct FunctionEntry {
        name: String,
        aliases: Vec<String>,
        sources: Vec<String>,
        purpose: String,
        category: String,
        docs: String,
        status: String,
    }

    #[derive(Clone, Default)]
    struct Alias {
        name: String,
        function: String,
        min: usize,
        max: usize,
        args: Vec<String>,
    }

    #[derive(Clone, Default)]
    struct Directive {
        name: String,
        source: String,
    }

    #[derive(Clone, Default)]
    struct Unavailable {
        name: String,
        alternative: String,
    }

    #[derive(Clone, Default)]
    struct Claim {
        name: String,
        page: String,
    }

    #[derive(Clone, Default)]
    struct Inventory {
        keywords: Vec<Keyword>,
        functions: Vec<FunctionEntry>,
        aliases: Vec<Alias>,
        directives: Vec<Directive>,
        builtins: Vec<String>,
        doc_claims: Vec<Claim>,
        advertised: Vec<String>,
        documented_only: Vec<String>,
        unavailable: Vec<Unavailable>,
        reactivated: Vec<String>,
        advertised_unavailable: Vec<String>,
        template_usage: BTreeMap<String, usize>,
    }

    fn repo() -> PathBuf { root() }
    fn botserver() -> PathBuf { root().join("botserver") }
    fn crates_dir() -> PathBuf { botserver().join("crates") }
    fn local_keywords() -> PathBuf { botserver().join("src/basic/keywords") }
    fn keywords_mod() -> PathBuf { local_keywords().join("mod.rs") }
    fn aliases_path() -> PathBuf { crates_dir().join("botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs") }
    fn unsupported_path() -> PathBuf { crates_dir().join("botbasic_compiler/src/unsupported_syntax.rs") }
    fn docs_dir() -> PathBuf { root().join("botbook/src/04-basic-scripting") }
    fn templates_dir() -> PathBuf { root().join("bottemplates") }
    fn cargoserver() -> PathBuf { botserver().join("Cargo.toml") }
    fn rust_bindings_path() -> PathBuf { local_keywords().join("basic_bindings.rs") }
    fn rust_fixtures_path() -> PathBuf { local_keywords().join("basic_binding_fixtures.json") }
    fn out_dir() -> PathBuf { docs_dir().join("generated") }

    fn placeholder(s: &str) -> bool {
        if s.len() < 3 || !s.starts_with('$') || !s.ends_with('$') { return false; }
        let inner = &s[1..s.len() - 1];
        !inner.is_empty() && inner.chars().all(|c| c.is_ascii_lowercase() || c == '_')
    }

    fn category_rules() -> Vec<(&'static str, &'static str)> {
        vec![
            ("http_operations", "http"), ("graphql", "http"), ("web_data", "http"),
            ("/http", "http"), ("api_tool", "http"), ("rest", "http"),
            ("file_ops", "files"), ("document_text", "files"), ("drive", "files"),
            ("pdf", "files"), ("office", "files"), ("shortcut", "files"),
            ("use_kb", "kb"), ("think_kb", "kb"), ("clear_kb", "kb"),
            ("kb_statistics", "kb"), ("knowledge", "kb"), ("episodic_memory", "kb"),
            ("enhanced_memory", "kb"), ("remember", "kb"), ("/search", "kb"),
            ("save_from_unstructured", "kb"),
            ("multimodal", "media"), ("video", "media"), ("qrcode", "media"),
            ("face_api", "media"), ("speech", "media"), ("image", "media"),
            ("social", "social"), ("sms", "social"), ("send_mail", "social"),
            ("send_template", "social"), ("universal_messaging", "social"),
            ("messaging", "social"),
            ("agent_reflection", "agent"), ("orchestration", "agent"),
            ("workflow", "agent"), ("mcp", "agent"), ("delegate", "agent"),
            ("human_approval", "agent"), ("model_routing", "agent"),
            ("llm", "agent"), ("chatbot", "agent"),
            ("banking", "industry"), ("kyc", "industry"), ("inventory", "industry"),
            ("m365", "industry"), ("products", "industry"), ("xrm", "industry"),
            ("lead_scoring", "industry"), ("attendant", "industry"),
            ("for_next", "control"), ("switch_case", "control"),
            ("procedures", "control"), ("errors", "control"), ("wait", "control"),
            ("dag", "control"),
            ("talk", "dialog"), ("hear", "dialog"), ("print", "dialog"),
            ("set_context", "dialog"), ("set_user", "dialog"),
        ]
    }

    fn crate_category(crate_name: &str) -> &'static str {
        match crate_name {
            "core" => "language", "data" => "data", "comms" => "messaging",
            "system" => "system", "ai" => "ai", "types" => "types",
            "compiler" => "compiler", _ => "system",
        }
    }

    fn categorize(path: &Path) -> String {
        let posix_path = posix(path);
        for (fragment, category) in category_rules() {
            if posix_path.contains(fragment) {
                return category.to_string();
            }
        }
        for comp in path.components() {
            let part = comp.as_os_str().to_string_lossy();
            if part.starts_with("botbasic_") {
                return crate_category(part.strip_prefix("botbasic_").unwrap_or("")).to_string();
            }
        }
        if posix_path.contains("botserver/src/basic") { "botserver".to_string() } else { "system".to_string() }
    }

    fn source_files() -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut crate_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = fs::read_dir(crates_dir()) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() && e.file_name().to_string_lossy().starts_with("botbasic_") {
                    crate_dirs.push(p);
                }
            }
        }
        crate_dirs.sort_by(|a, b| posix(a).cmp(&posix(b)));
        for crate_dir in crate_dirs {
            for path in walk(&crate_dir.join("src")) {
                if path.extension().and_then(|s| s.to_str()) != Some("rs") { continue; }
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name.ends_with("_tests.rs") || name == "tests.rs" { continue; }
                files.push(path);
            }
        }
        for path in walk(&local_keywords()) {
            if path.extension().and_then(|s| s.to_str()) != Some("rs") { continue; }
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.ends_with("_tests.rs") { continue; }
            files.push(path);
        }
        files
    }

    fn module_doc(text: &str) -> String {
        let mut lines: Vec<String> = Vec::new();
        for line in text.lines() {
            let stripped = line.trim();
            if let Some(rest) = stripped.strip_prefix("//!") {
                lines.push(rest.trim().to_string());
            } else if !stripped.is_empty() && !lines.is_empty() {
                break;
            } else if !stripped.is_empty() && lines.is_empty() && !stripped.starts_with("#!") {
                break;
            }
        }
        lines.join(" ")
    }

    fn enclosing_doc(lines: &[&str], idx: usize) -> String {
        let decl = match re(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+\w+") { Ok(r) => r, Err(_) => return String::new() };
        let mut i = idx.min(lines.len().saturating_sub(1)) as isize;
        while i >= 0 {
            if decl.is_match(lines[i as usize]) {
                let mut docs: Vec<String> = Vec::new();
                let mut j = i - 1;
                while j >= 0 {
                    let stripped = lines[j as usize].trim();
                    if stripped.starts_with("///") || stripped.starts_with("#[") {
                        if let Some(rest) = stripped.strip_prefix("///") {
                            docs.insert(0, rest.trim().to_string());
                        }
                        j -= 1;
                    } else {
                        break;
                    }
                }
                return docs.join(" ");
            }
            i -= 1;
        }
        String::new()
    }

    fn first_sentence(text: &str) -> String {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() { return String::new(); }
        if let Ok(rx) = re(r"[a-z0-9)]\.\s") {
            if let Some(m) = rx.find(&text) {
                return text[..m.start() + 2].trim().to_string();
            }
        }
        text
    }

    fn array_strings(text: &str, start: usize) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let byte_to_char = text[..start.min(text.len())].chars().count();
        let Some(open_rel) = chars[byte_to_char..].iter().position(|c| *c == '[') else { return Vec::new() };
        let open_idx = byte_to_char + open_rel;
        let mut depth = 0i32;
        let mut i = open_idx;
        let mut items = Vec::new();
        while i < chars.len() {
            let ch = chars[i];
            if ch == '"' {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '"' {
                    j += if chars[j] == '\\' { 2 } else { 1 };
                }
                if depth == 1 {
                    items.push(chars[i + 1..j.min(chars.len())].iter().collect::<String>());
                }
                i = j + 1;
                continue;
            }
            if ch == '[' {
                depth += 1;
            } else if ch == ']' {
                depth -= 1;
                if depth == 0 { break; }
            }
            i += 1;
        }
        items
    }

    fn form_name(parts: &[String]) -> (String, String) {
        let mut literals = Vec::new();
        let mut signature = Vec::new();
        for part in parts {
            if placeholder(part) {
                signature.push(part.clone());
                continue;
            }
            let words: Vec<&str> = part.split_whitespace().collect();
            for w in &words {
                if w.chars().any(|c| c.is_ascii_alphanumeric()) {
                    literals.push(w.to_uppercase());
                }
            }
            for w in words { signature.push(w.to_string()); }
        }
        let name = literals.join(" ");
        let sig = signature.join(" ");
        (name, if sig.is_empty() { literals.join(" ") } else { sig })
    }

    fn slug(name: &str) -> String {
        let Ok(rx) = re(r"[^a-z0-9]+") else { return name.to_lowercase() };
        rx.replace_all(&name.to_lowercase(), "-").trim_matches('-').to_string()
    }

    fn doc_page(name: &str, existing: &BTreeSet<String>) -> String {
        let candidate = format!("keyword-{}.md", slug(name));
        if existing.contains(&candidate) { format!("../{candidate}") } else { String::new() }
    }

    fn existing_docs() -> BTreeSet<String> {
        list_dir_files(&docs_dir(), ".md").into_iter().filter_map(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string())).filter(|n| n.starts_with("keyword-")).collect()
    }

    fn parse_registrations() -> R<Vec<Keyword>> {
        let existing = existing_docs();
        let syn_rx = re(r"register_custom_syntax(?:_with_state_raw)?\s*\(")?;
        let body_rx = re(r#"register_body_request\(\s*engine\s*,\s*"(?P<kw>[A-Z]+)"\s*,"#)?;
        let mut found = Vec::new();
        for path in source_files() {
            let text = read_replace(&path)?;
            let lines_owned: Vec<String> = text.lines().map(|s| s.to_string()).collect();
            let lines: Vec<&str> = lines_owned.iter().map(|s| s.as_str()).collect();
            let mod_doc = module_doc(&text);
            let source = rel_posix(&path, &repo());
            let cat = categorize(&path);
            let crate_name = path.components().filter_map(|c| c.as_os_str().to_str().map(|s| s.to_string())).find(|p| p.starts_with("botbasic_")).map(|p| p.strip_prefix("botbasic_").unwrap_or("").to_string()).unwrap_or_else(|| "botserver".to_string());
            for m in syn_rx.find_iter(&text) {
                let parts = array_strings(&text, m.end());
                if parts.is_empty() { continue; }
                let (name, signature) = form_name(&parts);
                if name.is_empty() { continue; }
                let idx = text[..m.start()].matches('\n').count();
                let purpose = first_sentence(&if !enclosing_doc(&lines, idx).is_empty() { enclosing_doc(&lines, idx) } else { mod_doc.clone() });
                let block = parts.iter().any(|p| p == "$block$");
                found.push(Keyword {
                    docs: doc_page(&name, &existing),
                    name, signature, parts, crate_name: crate_name.clone(), category: cat.clone(),
                    source: source.clone(), line: idx + 1, purpose, block, status: String::new(),
                });
            }
            for c in body_rx.captures_iter(&text) {
                let kw = c.name("kw").map_or("", |m| m.as_str()).to_string();
                let parts = vec![kw, "$expr$".to_string(), ",".to_string(), "$expr$".to_string()];
                let (name, signature) = form_name(&parts);
                let m = c.get(0).ok_or_else(|| "body request match".to_string())?;
                let idx = text[..m.start()].matches('\n').count();
                let purpose = first_sentence(&if !enclosing_doc(&lines, idx).is_empty() { enclosing_doc(&lines, idx) } else { mod_doc.clone() });
                found.push(Keyword {
                    docs: doc_page(&name, &existing),
                    name, signature, parts, crate_name: crate_name.clone(), category: cat.clone(),
                    source: source.clone(), line: idx + 1, purpose, block: false, status: String::new(),
                });
            }
        }
        Ok(found)
    }

    fn parse_functions() -> R<Vec<FunctionEntry>> {
        let existing = existing_docs();
        let fn_rx = re(r#"register_fn\(\s*"([^"]+)""#)?;
        let mut grouped: BTreeMap<String, FunctionEntry> = BTreeMap::new();
        let mut alias_sets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut source_sets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for path in source_files() {
            let text = read_replace(&path)?;
            let lines_owned: Vec<String> = text.lines().map(|s| s.to_string()).collect();
            let lines: Vec<&str> = lines_owned.iter().map(|s| s.as_str()).collect();
            let mod_doc = module_doc(&text);
            let source = rel_posix(&path, &repo());
            let cat = categorize(&path);
            for m in fn_rx.captures_iter(&text) {
                let raw = m.get(1).map_or("", |x| x.as_str()).to_string();
                let canonical = raw.to_uppercase();
                let mm = m.get(0).ok_or_else(|| "fn match".to_string())?;
                let idx = text[..mm.start()].matches('\n').count();
                grouped.entry(canonical.clone()).or_insert_with(|| FunctionEntry {
                    name: canonical.clone(), aliases: Vec::new(), sources: Vec::new(), purpose: String::new(),
                    category: cat.clone(), docs: doc_page(&raw, &existing), status: String::new(),
                });
                if raw != canonical {
                    alias_sets.entry(canonical.clone()).or_default().insert(raw);
                }
                source_sets.entry(canonical.clone()).or_default().insert(source.clone());
                let entry = grouped.get_mut(&canonical).ok_or_else(|| "function entry".to_string())?;
                if entry.purpose.is_empty() {
                    let doc = enclosing_doc(&lines, idx);
                    entry.purpose = first_sentence(&if !doc.is_empty() { doc } else { mod_doc.clone() });
                }
            }
        }
        let mut out = Vec::new();
        for name in grouped.keys().cloned().collect::<Vec<_>>() {
            let mut entry = grouped.remove(&name).ok_or_else(|| "grouped".to_string())?;
            entry.aliases = alias_sets.get(&name).map(|s| s.iter().cloned().collect()).unwrap_or_default();
            entry.sources = source_sets.get(&name).map(|s| s.iter().cloned().collect()).unwrap_or_default();
            out.push(entry);
        }
        Ok(out)
    }

    fn parse_aliases() -> R<Vec<Alias>> {
        let path = aliases_path();
        if !path.is_file() { return Ok(Vec::new()); }
        let text = read_replace(&path)?;
        let rx = re(r##"\(r#"(?P<pat>[^"]+)"#\s*,\s*(?P<min>\d+)\s*,\s*(?P<max>\d+)\s*,\s*vec!\[(?P<args>[^\]]*)\]"##)?;
        let word_check = re(r"^[A-Za-z ]+$")?;
        let split_rx = re(r"\\s\+")?;
        let mut out = Vec::new();
        for c in rx.captures_iter(&text) {
            let pat = c.name("pat").map_or("", |m| m.as_str());
            let words: Vec<String> = split_rx.split(pat).map(|s| s.to_string()).filter(|s| !s.is_empty()).collect();
            if words.is_empty() || !word_check.is_match(&words.join(" ")) { continue; }
            let name = words.iter().map(|w| w.to_uppercase()).collect::<Vec<_>>().join(" ");
            let args: Vec<String> = c.name("args").map_or("", |m| m.as_str()).split(',').map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty()).collect();
            let target = name.to_lowercase().replace(' ', "_");
            out.push(Alias {
                name,
                function: target,
                min: c.name("min").and_then(|m| m.as_str().parse().ok()).unwrap_or(0),
                max: c.name("max").and_then(|m| m.as_str().parse().ok()).unwrap_or(0),
                args,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn parse_builtins() -> R<Vec<String>> {
        let path = crates_dir().join("botbasic_compiler/src/syntax_transforms/convert_while_wend_syntax.rs");
        if !path.is_file() { return Ok(Vec::new()); }
        let text = read_replace(&path)?;
        let rx = re(r"(?s)rhai_builtins\s*=\s*\[(.*?)\];")?;
        let Some(c) = rx.captures(&text) else { return Ok(Vec::new()); };
        let body = c.get(1).map_or("", |m| m.as_str());
        let str_rx = re(r#""([^"]+)""#)?;
        let set: BTreeSet<String> = str_rx.captures_iter(body).map(|m| m.get(1).map_or("", |x| x.as_str()).to_string()).collect();
        Ok(set.into_iter().collect())
    }

    fn maximal_prefix(parts: &[String]) -> String {
        let mut literal = Vec::new();
        for part in parts {
            if placeholder(part) { break; }
            for w in part.split_whitespace().filter(|w| !w.is_empty()) {
                literal.push(w.to_uppercase());
            }
        }
        literal.join(" ")
    }

    fn signature_matches(signature: &str, words: &[String]) -> bool {
        let tokens: Vec<String> = signature.split_whitespace().map(|s| s.to_string()).collect();
        fn walk(i: usize, j: usize, tokens: &[String], words: &[String], memo: &mut HashMap<(usize, usize), bool>) -> bool {
            if let Some(v) = memo.get(&(i, j)) { return *v; }
            let result = if i == tokens.len() {
                j == words.len()
            } else if placeholder(&tokens[i]) {
                ((j + 1)..=words.len()).any(|k| walk(i + 1, k, tokens, words, memo))
            } else {
                j < words.len() && tokens[i].to_uppercase() == words[j].to_uppercase() && walk(i + 1, j + 1, tokens, words, memo)
            };
            memo.insert((i, j), result);
            result
        }
        let mut memo = HashMap::new();
        walk(0, 0, &tokens, words, &mut memo)
    }

    fn function_body(text: &str, signature_rx: &Regex) -> String {
        let Some(m) = signature_rx.find(text) else { return String::new(); };
        let Some(brace) = text[m.end()..].find('{') else { return String::new(); };
        let body_start = m.end() + brace + 1;
        let end = text[body_start..].find("\n}").map(|i| body_start + i).unwrap_or(text.len());
        text[body_start..end].to_string()
    }

    fn parse_advertised() -> R<Vec<String>> {
        let path = keywords_mod();
        if !path.is_file() { return Ok(Vec::new()); }
        let text = read_replace(&path)?;
        let sig = re(r"fn get_all_keywords\(\)")?;
        let body = function_body(&text, &sig);
        let rx = re(r#""([^"]+)"\.to_string\(\)"#)?;
        let set: BTreeSet<String> = rx.captures_iter(&body).map(|c| c.get(1).map_or("", |m| m.as_str()).split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        Ok(set.into_iter().collect())
    }

    fn parse_unavailable() -> R<Vec<Unavailable>> {
        let mod_path = keywords_mod();
        let mut pairs: Vec<(String, String)> = Vec::new();
        let pair_rx = re(r#"(?s)\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,?\s*\)"#)?;
        if mod_path.is_file() {
            let text = read_replace(&mod_path)?;
            let sig = re(r"fn get_unavailable_keywords\(\)")?;
            let body = function_body(&text, &sig);
            for c in pair_rx.captures_iter(&body) {
                pairs.push((c.get(1).map_or("", |m| m.as_str()).to_string(), c.get(2).map_or("", |m| m.as_str()).to_string()));
            }
        }
        let unsupported = unsupported_path();
        if unsupported.is_file() {
            let text = read_replace(&unsupported)?;
            let rx = re(r"(?s)UNAVAILABLE_STATEMENTS[^=]*=\s*&\[(.*?)\n\];")?;
            if let Some(c) = rx.captures(&text) {
                for p in pair_rx.captures_iter(c.get(1).map_or("", |m| m.as_str())) {
                    pairs.push((p.get(1).map_or("", |m| m.as_str()).to_string(), p.get(2).map_or("", |m| m.as_str()).to_string()));
                }
            }
        }
        let clean = |value: &str| -> String {
            let rx = re(r"\\\s+").ok();
            let cleaned = match rx {
                Some(r) => r.replace_all(value, " ").into_owned(),
                None => value.to_string(),
            };
            cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let mut unique: BTreeMap<String, String> = BTreeMap::new();
        for (name, alt) in pairs {
            let n = clean(&name);
            let a = clean(&alt);
            unique.entry(n).or_insert(a);
        }
        Ok(unique.into_iter().map(|(name, alternative)| Unavailable { name, alternative }).collect())
    }

    // basic_statements
    fn is_ident(ch: char) -> bool { ch.is_ascii_alphanumeric() || ch == '_' }

    fn comment_line(line: &str) -> bool {
        let stripped = line.trim_start();
        let upper = stripped.to_uppercase();
        if upper.starts_with('\'') || upper.starts_with("//") { return true; }
        if upper.starts_with("REM") {
            let next = upper.chars().nth(3);
            return match next {
                None => true,
                Some(c) => !is_ident(c),
            };
        }
        false
    }

    fn masked(line: &str) -> String {
        let mut chars: Vec<char> = line.chars().collect();
        let mut in_string = false;
        let mut i = 0usize;
        while i < chars.len() {
            let ch = chars[i];
            if ch == '"' {
                in_string = !in_string;
                chars[i] = ' ';
            } else if in_string {
                chars[i] = ' ';
            } else if ch == '\'' {
                for c in &mut chars[i..] { *c = ' '; }
                break;
            } else if ch == '/' && chars.get(i + 1) == Some(&'/') {
                for c in &mut chars[i..] { *c = ' '; }
                break;
            }
            i += 1;
        }
        chars.into_iter().collect()
    }

    fn first_non_space(chars: &[char]) -> Option<usize> {
        chars.iter().position(|c| !c.is_whitespace())
    }

    fn word_boundary_chars(chars: &[char], offset: usize, length: usize) -> bool {
        let before = if offset > 0 { chars.get(offset - 1).copied() } else { None };
        let after = chars.get(offset + length).copied();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    }

    fn statements(line: &str) -> Vec<String> {
        if comment_line(line) { return Vec::new(); }
        let code = masked(line);
        let code_chars: Vec<char> = code.chars().collect();
        let mut starts: Vec<usize> = Vec::new();
        if let Some(first) = first_non_space(&code_chars) {
            starts.push(first);
        }
        let upper: Vec<char> = code.to_uppercase().chars().collect();
        for token in ["THEN", "ELSE"] {
            let token_chars: Vec<char> = token.chars().collect();
            let tlen = token_chars.len();
            let mut idx = 0usize;
            while idx + tlen <= upper.len() {
                if upper[idx..idx + tlen] == token_chars[..] && word_boundary_chars(&upper, idx, tlen) {
                    let offset = idx;
                    let after_start = offset + tlen;
                    if after_start <= code_chars.len() {
                        if let Some(start) = first_non_space(&code_chars[after_start..]) {
                            starts.push(after_start + start);
                        }
                    }
                }
                idx += 1;
            }
        }
        starts.sort();
        starts.dedup();
        starts.into_iter().filter(|s| *s <= code_chars.len()).map(|s| code_chars[s..].iter().collect::<String>()).collect()
    }

    fn starts_with_phrase_chars(statement: &[char], phrase: &[char]) -> bool {
        if statement.len() < phrase.len() { return false; }
        for i in 0..phrase.len() {
            if statement[i].to_ascii_uppercase() != phrase[i].to_ascii_uppercase() { return false; }
        }
        let rest = statement.get(phrase.len()).copied();
        !rest.is_some_and(is_ident)
    }

    fn matches_statement(statement: &str, phrase: &str) -> bool {
        let stmt_chars: Vec<char> = statement.chars().collect();
        let phrase_chars: Vec<char> = phrase.chars().collect();
        if phrase == "BROADCAST TO BOTS" {
            if !starts_with_phrase_chars(&stmt_chars, &"BROADCAST".chars().collect::<Vec<_>>()) { return false; }
            let upper: String = statement.to_uppercase();
            let trimmed = upper.trim_end_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n' | ';' | ')'));
            if let Some(offset) = trimmed.rfind("TO BOTS") {
                let chars: Vec<char> = trimmed.chars().collect();
                let char_offset = trimmed[..offset].chars().count();
                let before = if char_offset > 0 { chars.get(char_offset - 1).copied() } else { None };
                let after = chars.get(char_offset + 7).copied();
                return !before.is_some_and(is_ident) && !after.is_some_and(is_ident);
            }
            return false;
        }
        starts_with_phrase_chars(&stmt_chars, &phrase_chars)
    }

    fn uses_statement(source: &str, name: &str) -> bool {
        let phrase = name.split_whitespace().map(|w| w.to_uppercase()).collect::<Vec<_>>().join(" ");
        for line in source.lines() {
            for statement in statements(line) {
                if matches_statement(&statement, &phrase) { return true; }
            }
        }
        false
    }

    fn template_usage(names: &BTreeSet<String>) -> R<BTreeMap<String, usize>> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let templates = templates_dir();
        if !templates.is_dir() { return Ok(counts); }
        let mut files = walk(&templates);
        files.retain(|p| p.extension().and_then(|s| s.to_str()) == Some("bas"));
        for path in files {
            let source = read_replace(&path)?;
            for name in names {
                if uses_statement(&source, name) {
                    *counts.entry(name.to_string()).or_insert(0) += 1;
                }
            }
        }
        Ok(counts)
    }

    fn directive_names(basic_errors: &Path) -> R<BTreeMap<String, String>> {
        let text = read_replace(basic_errors)?;
        let rx = re(r"(?s)pub fn name\(&self\).*?match self \{(.*?)\n        \}")?;
        let Some(c) = rx.captures(&text) else { return Ok(BTreeMap::new()); };
        let pair_rx = re(r#"Directive::(\w+)\s*=>\s*"([^"]+)""#)?;
        let mut names = BTreeMap::new();
        for p in pair_rx.captures_iter(c.get(1).map_or("", |m| m.as_str())) {
            names.insert(p.get(1).map_or("", |m| m.as_str()).to_string(), p.get(2).map_or("", |m| m.as_str()).to_string());
        }
        Ok(names)
    }

    fn parse_directives(compiler_src: &Path, repo: &Path) -> R<Vec<Directive>> {
        let errors = compiler_src.join("basic_errors.rs");
        let preprocess = compiler_src.join("preprocess_basic.rs");
        if !errors.is_file() || !preprocess.is_file() { return Ok(Vec::new()); }
        let names = directive_names(&errors)?;
        let handled_text = read_replace(&preprocess)?;
        let rx = re(r"Directive::(\w+)")?;
        let handled: BTreeSet<String> = rx.captures_iter(&handled_text).map(|c| c.get(1).map_or("", |m| m.as_str()).to_string()).collect();
        let source = rel_posix(&preprocess, repo);
        let mut out = Vec::new();
        for variant in handled {
            if let Some(name) = names.get(&variant) {
                out.push(Directive { name: name.clone(), source: source.clone() });
            }
        }
        Ok(out)
    }

    fn build_inventory() -> R<Inventory> {
        let wired = |entry_name: &str| -> bool {
            let name = entry_name.replace('_', " ").to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
            name != "CREATE SITE"
        };
        let registrations = parse_registrations()?;
        let mut keywords: Vec<Keyword> = registrations.into_iter().filter(|k| wired(&k.name)).collect();
        let mut functions: Vec<FunctionEntry> = parse_functions()?.into_iter().filter(|f| wired(&f.name)).collect();
        let aliases: Vec<Alias> = parse_aliases()?.into_iter().filter(|a| wired(&a.name)).collect();
        let mut implemented: BTreeSet<String> = BTreeSet::new();
        let add = |set: &mut BTreeSet<String>, name: &str| {
            let forms = [name.to_string(), name.replace('_', " "), name.replace(' ', "_")];
            for form in forms {
                let norm = form.to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
                set.insert(norm);
            }
        };
        for k in &keywords {
            add(&mut implemented, &k.name);
            add(&mut implemented, &maximal_prefix(&k.parts));
        }
        for f in &functions {
            add(&mut implemented, &f.name);
            for alias in &f.aliases { add(&mut implemented, alias); }
        }
        for a in &aliases {
            add(&mut implemented, &a.name);
            add(&mut implemented, &a.function);
        }
        let mut signatures: Vec<String> = keywords.iter().map(|k| k.signature.clone()).collect();
        signatures.extend(functions.iter().map(|f| f.name.replace('_', " ")));
        let advertised = parse_advertised()?;
        let mut missing: Vec<String> = Vec::new();
        for name in &advertised {
            let normalized = name.replace('_', " ").to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
            if implemented.contains(&normalized) { continue; }
            let words: Vec<String> = normalized.split_whitespace().map(|s| s.to_string()).collect();
            if signatures.iter().any(|sig| signature_matches(sig, &words)) { continue; }
            missing.push(name.to_string());
        }
        let unavailable = parse_unavailable()?;
        let mut usage_names: BTreeSet<String> = missing.iter().cloned().collect();
        for u in &unavailable { usage_names.insert(u.name.clone()); }
        let usage = template_usage(&usage_names)?;
        for k in &mut keywords { k.status = "registered".to_string(); }
        let alias_targets: BTreeSet<String> = aliases.iter().map(|a| a.function.to_lowercase()).collect();
        for f in &mut functions {
            f.status = if alias_targets.contains(&f.name.to_lowercase()) { "alias-of-rewrite".to_string() } else { "registered".to_string() };
        }
        let compiler_src = crates_dir().join("botbasic_compiler/src");
        let directives = parse_directives(&compiler_src, &repo())?;
        let existing = existing_docs();
        for directive in &directives {
            add(&mut implemented, &directive.name);
            let docs = doc_page(&directive.name, &existing);
            keywords.push(Keyword {
                name: directive.name.clone(),
                signature: directive.name.clone(),
                parts: vec![directive.name.clone()],
                crate_name: "botbasic_compiler".to_string(),
                category: "control".to_string(),
                source: directive.source.clone(),
                line: 0,
                purpose: "Compiler directive: consumed by `preprocess_basic.rs` before evaluation, not a runtime syntax.".to_string(),
                docs,
                block: false,
                status: "directive".to_string(),
            });
        }
        missing = missing.into_iter().filter(|a| {
            let normalized = a.replace('_', " ").to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
            !implemented.contains(&normalized)
        }).collect();
        let mut reactivated = Vec::new();
        for entry in &unavailable {
            let normalized = entry.name.replace('_', " ").to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
            let words: Vec<String> = normalized.split_whitespace().map(|s| s.to_string()).collect();
            if implemented.contains(&normalized) || signatures.iter().any(|sig| signature_matches(sig, &words)) {
                reactivated.push(entry.name.clone());
            }
        }
        let mut advertised_unavailable = Vec::new();
        for entry in &unavailable {
            let en = entry.name.replace('_', " ").to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ");
            if advertised.iter().any(|name| name.replace('_', " ").to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ") == en) {
                advertised_unavailable.push(entry.name.clone());
            }
        }
        let mut titles: BTreeMap<String, String> = BTreeMap::new();
        for page in list_dir_files(&docs_dir(), ".md").into_iter().filter(|p| p.file_name().and_then(|s| s.to_str()).is_some_and(|n| n.starts_with("keyword-"))) {
            let body = read_replace(&page)?;
            if body.to_lowercase().contains("not registered") { continue; }
            for line in body.lines() {
                if let Some(rest) = line.strip_prefix("# ") {
                    let rx = re(r"\s*[🟢🟡🔴].*$").ok();
                    let title = match rx { Some(r) => r.replace(rest, "").into_owned(), None => rest.to_string() };
                    let page_name = page.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                    titles.entry(title.trim().to_uppercase()).or_insert(page_name);
                    break;
                }
            }
        }
        let builtins = parse_builtins()?;
        let builtin_set: BTreeSet<String> = builtins.iter().map(|b| b.to_uppercase()).collect();
        missing = missing.into_iter().filter(|a| !builtin_set.contains(&a.to_uppercase())).collect();
        let claims: Vec<Claim> = missing.iter().filter_map(|n| titles.get(&n.to_uppercase()).map(|page| Claim { name: n.clone(), page: page.clone() })).collect();
        let mut unique: BTreeMap<(String, String, String), Keyword> = BTreeMap::new();
        for k in keywords {
            unique.entry((k.name.clone(), k.signature.clone(), k.source.clone())).or_insert(k);
        }
        let mut keyword_list: Vec<Keyword> = unique.into_values().collect();
        keyword_list.sort_by(|a, b| (a.category.as_str(), a.name.as_str(), a.line).cmp(&(b.category.as_str(), b.name.as_str(), b.line)));
        Ok(Inventory {
            keywords: keyword_list, functions, aliases, directives, builtins, doc_claims: claims,
            advertised, documented_only: missing, unavailable, reactivated, advertised_unavailable,
            template_usage: usage,
        })
    }

    // ── bindings ──
    #[derive(Clone, Default)]
    struct Binding {
        kind: String,
        parts: Vec<String>,
        arity: usize,
        target: String,
        feature: Option<String>,
        owner: String,
        fixture: String,
        source: String,
    }

    #[derive(Clone, Default)]
    struct Verdict {
        status: String,
        binding: Option<Binding>,
        reason: String,
    }

    #[derive(Clone, Default)]
    struct Row {
        name: String,
        normalized: String,
        bindings: Vec<Binding>,
        profiles: BTreeMap<String, Verdict>,
        unavailable: Option<Unavailable>,
        prefix_only: String,
        extra_word: String,
    }

    #[derive(Clone, Default)]
    struct FunctionMeta {
        names: Vec<String>,
        arity: usize,
        arity_text: String,
        source: String,
        line: usize,
        owner: String,
    }

    #[derive(Clone, Default)]
    struct Bindings {
        rows: Vec<Row>,
        profiles: BTreeMap<String, BTreeSet<String>>,
        functions: BTreeMap<String, FunctionMeta>,
        aliases: BTreeMap<String, Alias>,
        rewrites: BTreeMap<String, String>,
    }

    fn normalize_basic(value: &str) -> String {
        value.replace('_', " ").to_uppercase().split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn words_split(value: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        for ch in value.chars() {
            if ch.is_whitespace() {
                if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
            } else if matches!(ch, '(' | ')' | ',' | '=' | ':' | ';') {
                if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
                out.push(ch.to_string());
            } else {
                cur.push(ch);
            }
        }
        if !cur.is_empty() { out.push(cur); }
        out.into_iter().filter(|w| !w.trim().is_empty()).collect()
    }

    fn fixture(parts: &[String]) -> String {
        let mut out = Vec::new();
        for part in parts {
            let value = match part.as_str() {
                "$expr$" => "1",
                "$ident$" => "probe",
                "$string$" => "\"probe\"",
                "$int$" => "1",
                "$bool$" => "true",
                "$block$" => "let __binding_probe = 1;",
                other => other,
            };
            out.push(value.to_string());
        }
        out.join(" ")
    }

    fn function_arity(params: &str) -> usize {
        let params = params.trim();
        if params.is_empty() { return 0; }
        let mut depth = 0i32;
        let mut count = 1usize;
        for ch in params.chars() {
            if matches!(ch, '(' | '<' | '[') { depth += 1; }
            else if matches!(ch, ')' | '>' | ']') { depth -= 1; }
            else if ch == ',' && depth == 0 { count += 1; }
        }
        count
    }

    fn enclosing_fn(lines: &[&str], index: usize) -> String {
        let decl = match re(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)") { Ok(r) => r, Err(_) => return String::new() };
        let max = index.min(lines.len().saturating_sub(1));
        for line in lines[..=max].iter().rev() {
            if let Some(c) = decl.captures(line) {
                return c.get(1).map_or("", |m| m.as_str()).to_string();
            }
        }
        String::new()
    }

    fn function_meta() -> R<BTreeMap<String, FunctionMeta>> {
        let fn_rx = re(r#"register_fn\(\s*"([^"]+)"\s*,\s*(?:move\s+)?\|([^|]*)\|"#)?;
        let mut found: BTreeMap<String, FunctionMeta> = BTreeMap::new();
        let mut names_sets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut arity_sets: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        for path in source_files() {
            let text = read_replace(&path)?;
            let lines_owned: Vec<String> = text.lines().map(|s| s.to_string()).collect();
            let lines: Vec<&str> = lines_owned.iter().map(|s| s.as_str()).collect();
            let source = rel_posix(&path, &repo());
            for c in fn_rx.captures_iter(&text) {
                let name = c.get(1).map_or("", |m| m.as_str()).to_string();
                let m = c.get(0).ok_or_else(|| "fn meta match".to_string())?;
                let index = text[..m.start()].matches('\n').count();
                let key = normalize_basic(&name);
                found.entry(key.clone()).or_insert_with(|| FunctionMeta {
                    source: source.clone(),
                    line: index + 1,
                    owner: enclosing_fn(&lines, index),
                    ..Default::default()
                });
                names_sets.entry(key.clone()).or_default().insert(name);
                arity_sets.entry(key).or_default().insert(function_arity(c.get(2).map_or("", |m| m.as_str())));
            }
        }
        for (key, entry) in found.iter_mut() {
            entry.names = names_sets.get(key).map(|s| s.iter().cloned().collect()).unwrap_or_default();
            let arities = arity_sets.get(key).cloned().unwrap_or_default();
            entry.arity = arities.iter().min().copied().unwrap_or(0);
            entry.arity_text = if arities.len() == 1 {
                entry.arity.to_string()
            } else {
                arities.iter().map(|a| a.to_string()).collect::<Vec<_>>().join("-")
            };
        }
        Ok(found)
    }

    fn module_gates() -> R<BTreeMap<String, Option<String>>> {
        let text = read_replace(&keywords_mod())?;
        let cfg_rx = re(r"^\s*#\[cfg\((.*)\)\]\s*$")?;
        let mod_rx = re(r"^\s*pub\s+(?:use\s+[A-Za-z0-9_:]*::keywords::|mod\s+)([A-Za-z_][A-Za-z0-9_]*)")?;
        let mut gates: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut pending: Option<String> = None;
        for line in text.lines() {
            let stripped = line.trim();
            if stripped.is_empty() || stripped.starts_with("//") { continue; }
            if let Some(c) = cfg_rx.captures(line) {
                pending = Some(c.get(1).map_or("", |m| m.as_str()).split_whitespace().collect::<Vec<_>>().join(" "));
                continue;
            }
            if let Some(c) = mod_rx.captures(line) {
                let name = c.get(1).map_or("", |m| m.as_str()).to_string();
                gates.entry(name).or_insert(pending.clone());
                pending = None;
            } else if !stripped.starts_with('#') {
                pending = None;
            }
        }
        Ok(gates)
    }

    fn source_module(path: &Path) -> String {
        let parts: Vec<String> = path.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        let Some(index) = parts.iter().position(|p| p == "keywords") else {
            return path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        };
        let rest = &parts[index + 1..];
        if let Some(first) = rest.first() {
            if let Some(stem) = first.strip_suffix(".rs") {
                return stem.to_string();
            }
            return first.clone();
        }
        path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string()
    }

    fn module_gate(path: &Path, gates: &BTreeMap<String, Option<String>>) -> Option<String> {
        let module = source_module(path);
        gates.get(&module).cloned().flatten()
    }

    fn feature_sets() -> R<BTreeMap<String, BTreeSet<String>>> {
        let text = read_replace(&cargoserver())?;
        let data: toml::Value = toml::from_str(&text).map_err(err)?;
        let features = match data.get("features").and_then(|v| v.as_table()) {
            Some(t) => t,
            None => return Ok(BTreeMap::new()),
        };
        let expand = |selected: Vec<&str>| -> BTreeSet<String> {
            let mut active = BTreeSet::new();
            let mut pending: Vec<String> = selected.into_iter().map(|s| s.to_string()).collect();
            while let Some(name) = pending.pop() {
                if active.contains(&name) { continue; }
                active.insert(name.clone());
                if let Some(arr) = features.get(name.as_str()).and_then(|v| v.as_array()) {
                    for value in arr {
                        if let Some(s) = value.as_str() {
                            if !s.contains('/') && !s.starts_with("dep:") {
                                pending.push(s.to_string());
                            }
                        }
                    }
                }
            }
            active
        };
        let defaults: Vec<&str> = features.get("default").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
        let mut profiles = BTreeMap::new();
        profiles.insert("default".to_string(), expand(defaults));
        profiles.insert("chat-drive".to_string(), expand(vec!["chat-drive"]));
        profiles.insert("gblite".to_string(), expand(vec!["gblite"]));
        profiles.insert("desktop-local".to_string(), expand(vec!["desktop-local"]));
        profiles.insert("none".to_string(), expand(Vec::new()));
        Ok(profiles)
    }

    fn split_args(expression: &str) -> Vec<String> {
        let mut parts = Vec::new();
        let mut depth = 0i32;
        let mut start = 0usize;
        for (idx, ch) in expression.char_indices() {
            if ch == '(' { depth += 1; }
            else if ch == ')' { depth -= 1; }
            else if ch == ',' && depth == 0 {
                parts.push(expression[start..idx].trim().to_string());
                start = idx + 1;
            }
        }
        let tail = expression[start..].trim().to_string();
        if !tail.is_empty() { parts.push(tail); }
        parts
    }

    fn feature_enabled(expression: Option<&str>, active: &BTreeSet<String>) -> bool {
        let Some(expr) = expression else { return true; };
        if expr.is_empty() { return true; }
        if expr.starts_with("all(") && expr.ends_with(')') {
            return split_args(&expr[4..expr.len() - 1]).iter().all(|p| feature_enabled(Some(p.as_str()), active));
        }
        if expr.starts_with("any(") && expr.ends_with(')') {
            return split_args(&expr[4..expr.len() - 1]).iter().any(|p| feature_enabled(Some(p.as_str()), active));
        }
        if expr.starts_with("not(") && expr.ends_with(')') {
            return !feature_enabled(Some(&expr[4..expr.len() - 1]), active);
        }
        if let Ok(rx) = re(r#"feature\s*=\s*"([^"]+)""#) {
            if let Some(c) = rx.captures(expr) {
                return c.get(1).is_some_and(|m| active.contains(m.as_str()));
            }
        }
        false
    }

    fn preprocess_aliases() -> R<BTreeMap<String, String>> {
        let text = read_replace(&crates_dir().join("botbasic_compiler/src/preprocess_basic.rs"))?;
        let rx = re(r#"\.replace\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*\)"#)?;
        let mut out = BTreeMap::new();
        for c in rx.captures_iter(&text) {
            let a = c.get(1).map_or("", |m| m.as_str());
            if a.trim().is_empty() { continue; }
            let b = c.get(2).map_or("", |m| m.as_str());
            out.insert(normalize_basic(a), b.to_uppercase().split_whitespace().collect::<Vec<_>>().join(" "));
        }
        Ok(out)
    }

    fn match_parts(parts: &[String], source: &str) -> bool {
        let tokens: Vec<String> = words_split(source).into_iter().map(|s| s.to_uppercase()).filter(|s| !s.trim().is_empty()).collect();
        let mut expected: Vec<String> = Vec::new();
        for part in parts {
            if placeholder(part) {
                expected.push(part.clone());
            } else {
                for token in words_split(part) {
                    if !token.trim().is_empty() {
                        expected.push(token.to_uppercase());
                    }
                }
            }
        }
        fn walk(i: usize, j: usize, expected: &[String], tokens: &[String], memo: &mut HashMap<(usize, usize), bool>) -> bool {
            if let Some(v) = memo.get(&(i, j)) { return *v; }
            let answer = if i == expected.len() {
                j == tokens.len()
            } else if expected[i] == "$block$" {
                (j..=tokens.len()).any(|k| walk(i + 1, k, expected, tokens, memo))
            } else if expected[i].starts_with('$') {
                ((j + 1)..=tokens.len()).any(|k| walk(i + 1, k, expected, tokens, memo))
            } else {
                j < tokens.len() && expected[i] == tokens[j] && walk(i + 1, j + 1, expected, tokens, memo)
            };
            memo.insert((i, j), answer);
            answer
        }
        let mut memo = HashMap::new();
        walk(0, 0, &expected, &tokens, &mut memo)
    }

    fn arg_fixture(count: usize) -> String {
        if count == 0 { return String::new(); }
        vec!["\"probe\""; count].join(", ")
    }

    fn load_bindings() -> R<Bindings> {
        let inv = build_inventory()?;
        let gates = module_gates()?;
        let functions = function_meta()?;
        let aliases: BTreeMap<String, Alias> = inv.aliases.iter().map(|a| (normalize_basic(&a.name), a.clone())).collect();
        let rewrites = preprocess_aliases()?;
        let directives: BTreeMap<String, Directive> = inv.directives.iter().map(|d| (normalize_basic(&d.name), d.clone())).collect();
        let builtins: BTreeMap<String, String> = inv.builtins.iter().map(|b| (normalize_basic(b), b.clone())).collect();
        let unavailable: BTreeMap<String, Unavailable> = inv.unavailable.iter().map(|u| (normalize_basic(&u.name), u.clone())).collect();
        let profiles = feature_sets()?;
        let syntax: Vec<Keyword> = inv.keywords.iter().filter(|k| k.status != "directive").cloned().collect();
        let mut syntax_by_prefix: BTreeMap<String, Vec<Keyword>> = BTreeMap::new();
        for k in &syntax {
            syntax_by_prefix.entry(maximal_prefix(&k.parts)).or_default().push(k.clone());
        }
        let longer_prefix = |name: &str| -> String {
            for prefix in syntax_by_prefix.keys() {
                if prefix.starts_with(format!("{name} ").as_str()) { return prefix.to_string(); }
            }
            String::new()
        };
        let shorter_prefix = |name: &str| -> String {
            for prefix in syntax_by_prefix.keys() {
                if name.starts_with(format!("{prefix} ").as_str()) && !prefix.is_empty() { return prefix.to_string(); }
            }
            String::new()
        };
        let mut rows: Vec<Row> = Vec::new();
        for advertised in &inv.advertised {
            let name = normalize_basic(advertised);
            let mut bindings: Vec<Binding> = Vec::new();
            if let Some(entries) = syntax_by_prefix.get(&name) {
                for entry in entries {
                    bindings.push(Binding {
                        kind: "syntax".to_string(),
                        parts: entry.parts.clone(),
                        arity: entry.parts.iter().filter(|p| placeholder(p)).count(),
                        target: entry.name.clone(),
                        feature: module_gate(Path::new(&entry.source), &gates),
                        owner: format!("{}:{}", entry.source, entry.line),
                        fixture: fixture(&entry.parts),
                        source: entry.source.clone(),
                    });
                }
            }
            if let Some(alias) = aliases.get(&name) {
                bindings.push(Binding {
                    kind: "alias".to_string(), parts: Vec::new(), arity: alias.min,
                    target: alias.function.clone(), feature: None,
                    owner: "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs".to_string(),
                    fixture: format!("{advertised} {}", arg_fixture(alias.min)).trim().to_string(),
                    source: "convert_multiword_keywords.rs".to_string(),
                });
            } else if let Some(target) = rewrites.get(&name) {
                let target_entries = syntax_by_prefix.get(target);
                let parts = target_entries.and_then(|v| v.first()).map(|e| e.parts.clone()).unwrap_or_default();
                let fixture_val = if parts.is_empty() { advertised.clone() } else { fixture(&parts).replacen(target.as_str(), advertised.as_str(), 1) };
                bindings.push(Binding {
                    kind: "preprocess-alias".to_string(), parts: parts.clone(),
                    arity: parts.iter().filter(|p| placeholder(p)).count(),
                    target: target.clone(), feature: None,
                    owner: "botserver/crates/botbasic_compiler/src/preprocess_basic.rs".to_string(),
                    fixture: fixture_val, source: "preprocess_basic.rs".to_string(),
                });
            }
            if let Some(fm) = functions.get(&name) {
                let target_name = fm.names.first().cloned().unwrap_or_default();
                bindings.push(Binding {
                    kind: "function".to_string(), parts: Vec::new(), arity: fm.arity,
                    target: target_name.clone(), feature: module_gate(Path::new(&fm.source), &gates),
                    owner: format!("{}:{}", fm.source, fm.line),
                    fixture: format!("{target_name}({})", arg_fixture(fm.arity)),
                    source: fm.source.clone(),
                });
            }
            if let Some(d) = directives.get(&name) {
                bindings.push(Binding {
                    kind: "directive".to_string(), parts: Vec::new(), arity: 1,
                    target: name.clone(), feature: None, owner: d.source.clone(),
                    fixture: format!("{advertised} \"probe\""), source: d.source.clone(),
                });
            }
            if let Some(b) = builtins.get(&name) {
                bindings.push(Binding {
                    kind: "builtin".to_string(), parts: Vec::new(), arity: 0,
                    target: b.clone(), feature: None, owner: "Rhai".to_string(),
                    fixture: b.clone(), source: "convert_while_wend_syntax.rs".to_string(),
                });
            }
            let mut row = Row {
                name: advertised.clone(),
                normalized: name.clone(),
                bindings,
                profiles: BTreeMap::new(),
                unavailable: unavailable.get(&name).cloned(),
                prefix_only: longer_prefix(&name),
                extra_word: shorter_prefix(&name),
            };
            let verdicts: Vec<(String, Verdict)> = profiles.iter().map(|(profile, active)| (profile.to_string(), classify(&row, active))).collect();
            for (profile, verdict) in verdicts {
                row.profiles.insert(profile, verdict);
            }
            rows.push(row);
        }
        Ok(Bindings { rows, profiles, functions, aliases, rewrites })
    }

    fn classify(row: &Row, active: &BTreeSet<String>) -> Verdict {
        if let Some(unavail) = &row.unavailable {
            return Verdict { status: "unsupported-syntax".to_string(), binding: None, reason: unavail.alternative.clone() };
        }
        if row.bindings.is_empty() {
            if !row.prefix_only.is_empty() {
                return Verdict { status: "prefix-only".to_string(), binding: None, reason: format!("only the longer form \"{}\" is registered", row.prefix_only) };
            }
            if !row.extra_word.is_empty() {
                return Verdict { status: "extra-word".to_string(), binding: None, reason: format!("advertised name is longer than \"{}\"", row.extra_word) };
            }
            return Verdict { status: "missing-binding".to_string(), binding: None, reason: String::new() };
        }
        let enabled: Vec<&Binding> = row.bindings.iter().filter(|b| feature_enabled(b.feature.as_deref(), active)).collect();
        if enabled.is_empty() {
            let binding = row.bindings.first().cloned();
            let reason = match binding.as_ref() {
                Some(b) => format!("feature {}", b.feature.clone().unwrap_or_else(|| "None".to_string())),
                None => String::new(),
            };
            return Verdict { status: "disabled-feature".to_string(), binding, reason };
        }
        let binding = (*enabled[0]).clone();
        if matches!(binding.kind.as_str(), "directive" | "builtin" | "preprocess-alias") {
            let status = if binding.kind != "builtin" { "compile-time-directive" } else { "engine-builtin" };
            return Verdict { status: status.to_string(), binding: Some(binding), reason: String::new() };
        }
        if binding.kind == "alias" {
            return Verdict { status: "verified".to_string(), binding: Some(binding), reason: String::new() };
        }
        if binding.kind == "syntax" && !match_parts(&binding.parts, &binding.fixture) {
            return Verdict {
                status: "argument-count".to_string(),
                reason: format!("fixture \"{}\" does not match the syntax array", binding.fixture),
                binding: Some(binding),
            };
        }
        if binding.target.is_empty() {
            return Verdict { status: "missing-binding".to_string(), binding: Some(binding), reason: "no target".to_string() };
        }
        Verdict { status: "verified".to_string(), binding: Some(binding), reason: String::new() }
    }

    fn failing(row: &Row, profile: &str) -> bool {
        let status = row.profiles.get(profile).map_or("", |v| v.status.as_str());
        !matches!(status, "verified" | "disabled-feature" | "compile-time-directive" | "engine-builtin")
    }

    // ── rendering ──
    fn cell_basic(text: &str) -> String {
        if text.is_empty() { "—".to_string() } else { text.replace('|', "\\|") }
    }
    fn docs_cell(entry: &str) -> String {
        if entry.is_empty() { "—".to_string() } else { format!("[page]({entry})") }
    }
    fn source_cell(sources: &[String]) -> String {
        if sources.is_empty() { return "``".to_string(); }
        let first = &sources[0];
        let more = if sources.len() > 1 { format!(" (+{})", sources.len() - 1) } else { String::new() };
        format!("`{first}`{more}")
    }
    fn keyword_rows(keywords: &[Keyword]) -> Vec<String> {
        let mut rows = vec![
            "| Keyword | Signature | Status | Source | Docs | Purpose |".to_string(),
            "|---|---|---|---|---|---|".to_string(),
        ];
        for k in keywords {
            let sources = vec![k.source.clone()];
            rows.push(format!(
                "| `{}` | `{}` | {} | {} | {} | {} |",
                k.name, cell_basic(&k.signature), k.status, source_cell(&sources), docs_cell(&k.docs), cell_basic(&k.purpose)
            ));
        }
        rows
    }
    fn function_rows(functions: &[FunctionEntry]) -> Vec<String> {
        let mut rows = vec![
            "| Function | Aliases | Status | Source | Docs | Purpose |".to_string(),
            "|---|---|---|---|---|---|".to_string(),
        ];
        for f in functions {
            let aliases = if f.aliases.is_empty() { "—".to_string() } else { f.aliases.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", ") };
            rows.push(format!(
                "| `{}` | {} | {} | {} | {} | {} |",
                f.name, aliases, f.status, source_cell(&f.sources), docs_cell(&f.docs), cell_basic(&f.purpose)
            ));
        }
        rows
    }
    fn chunk_lines(rows: &[String], header: &[String]) -> Vec<Vec<String>> {
        let mut chunks = Vec::new();
        let mut current: Vec<String> = Vec::new();
        for row in rows {
            if !current.is_empty() && current.len() + header.len() + 12 > MAX_LINES {
                chunks.push(std::mem::take(&mut current));
            }
            current.push(row.clone());
        }
        if !current.is_empty() { chunks.push(current); }
        chunks
    }
    fn category_pages(inv: &Inventory) -> BTreeMap<String, String> {
        let mut by_cat: BTreeMap<String, Vec<Keyword>> = BTreeMap::new();
        let mut fn_by_cat: BTreeMap<String, Vec<FunctionEntry>> = BTreeMap::new();
        for k in &inv.keywords { by_cat.entry(k.category.clone()).or_default().push(k.clone()); }
        for f in &inv.functions { fn_by_cat.entry(f.category.clone()).or_default().push(f.clone()); }
        let mut sorted_cats: Vec<String> = by_cat.keys().chain(fn_by_cat.keys()).cloned().collect();
        sorted_cats.sort();
        sorted_cats.dedup();
        let mut pages = BTreeMap::new();
        for category in sorted_cats {
            let kw = keyword_rows(by_cat.get(&category).map_or(&[], |v| v.as_slice()));
            let fns = function_rows(fn_by_cat.get(&category).map_or(&[], |v| v.as_slice()));
            let head = vec![
                GEN_NOTE_BASIC.to_string(), String::new(), format!("# BASIC keywords: {category}"), String::new(),
                "Part of the [generated BASIC reference](./index.md). Status and purpose come from the registration in the source file, never from a hand-written list.".to_string(), String::new(),
            ];
            let mut body = vec!["## Keywords".to_string(), String::new()];
            body.extend(kw.clone());
            body.push(String::new());
            body.push("## Functions".to_string());
            body.push(String::new());
            body.extend(fns.clone());
            body.push(String::new());
            let parts = chunk_lines(&body, &head);
            let total = parts.len();
            for (idx, part) in parts.into_iter().enumerate() {
                let i = idx + 1;
                let name = if i == 1 { format!("{category}.md") } else { format!("{category}-{i}.md") };
                let title = if i == 1 { format!("# BASIC keywords: {category}") } else { format!("# BASIC keywords: {category} (part {i})") };
                let page_head = vec![
                    GEN_NOTE_BASIC.to_string(), String::new(), title, String::new(),
                    "Part of the [generated BASIC reference](./index.md). Status and purpose come from the registration in the source file, never from a hand-written list.".to_string(), String::new(),
                ];
                let _ = total;
                let mut all = page_head;
                all.extend(part);
                let content = format!("{}\n", all.join("\n").trim_end());
                pages.insert(name, content);
            }
        }
        pages
    }
    const GEN_NOTE_BASIC: &str = "<!-- generated by scripts/gen_basic_reference.py — do not edit by hand -->";

    fn binding_rows(bindings: &Bindings, profile: &str) -> Vec<String> {
        let mut rows = vec![
            "| Advertised | Binding | Arity | Feature | Owner | Fixture | Status |".to_string(),
            "|---|---|---|---|---|---|---|".to_string(),
        ];
        for row in &bindings.rows {
            let Some(verdict) = row.profiles.get(profile) else { continue };
            let binding = verdict.binding.as_ref();
            let kind = binding.map_or("—", |b| b.kind.as_str());
            let arity = binding.map_or("—".to_string(), |b| b.arity.to_string());
            let feature = match binding.and_then(|b| b.feature.as_deref()) {
                Some(f) if !f.is_empty() => f.to_string(),
                _ => "core".to_string(),
            };
            let owner = binding.map_or("—", |b| b.owner.as_str());
            let fixture_text = binding.map_or("—", |b| b.fixture.as_str());
            let reason = if verdict.reason.is_empty() { String::new() } else { format!(" ({})", verdict.reason) };
            rows.push(format!(
                "| `{}` | {kind} | {arity} | `{feature}` | `{owner}` | `{}` | {}{reason} |",
                row.name, cell_basic(fixture_text), verdict.status
            ));
        }
        rows
    }

    fn rust_str(text: &str) -> String {
        if text.contains('"') { format!("r#\"{text}\"#") } else { format!("\"{text}\"") }
    }

    fn rust_bindings(bindings: &Bindings) -> String {
        let mut entries: Vec<(String, String)> = Vec::new();
        for row in &bindings.rows {
            let Some(verdict) = row.profiles.get("default") else { continue };
            let Some(binding) = &verdict.binding else { continue };
            if matches!(verdict.status.as_str(), "missing-binding" | "prefix-only" | "extra-word" | "argument-count" | "unsupported-syntax") {
                continue;
            }
            let expression = binding.feature.clone().unwrap_or_default();
            entries.push((row.name.clone(), expression));
        }
        entries.sort();
        let mut lines = vec![
            "//! Generated by `scripts/gen_basic_reference.py` — do not edit by hand.".to_string(),
            "//!".to_string(),
            "//! Every advertised spelling that has a parser/dispatch binding in the".to_string(),
            "//! default profile, with the Cargo feature that compiles it. The adapter".to_string(),
            "//! test in `binding_tests.rs` compiles the matching fixture.".to_string(),
            String::new(),
            "pub const BINDINGS: &[(&str, Option<&str>)] = &[".to_string(),
        ];
        for (name, expression) in &entries {
            let value = if expression.is_empty() { "None".to_string() } else { format!("Some({})", rust_str(expression)) };
            lines.push(format!("    (\"{name}\", {value}),"));
        }
        lines.extend([
            "];".to_string(), String::new(),
            "/// Is the Cargo feature expression compiled into this build?".to_string(),
            "#[must_use]".to_string(),
            "pub fn feature_enabled(feature: Option<&str>) -> bool {".to_string(),
            "    match feature {".to_string(),
            "        None => true,".to_string(),
        ]);
        let mut expressions: BTreeSet<String> = entries.iter().filter(|(_, e)| !e.is_empty()).map(|(_, e)| e.clone()).collect();
        for expression in std::mem::take(&mut expressions) {
            lines.push(format!("        Some({}) => cfg!({expression}),", rust_str(&expression)));
        }
        lines.extend([
            "        Some(_) => false,".to_string(),
            "    }".to_string(),
            "}".to_string(),
            String::new(),
            "/// Active catalog names for the running build profile.".to_string(),
            "#[must_use]".to_string(),
            "pub fn active() -> Vec<&'static str> {".to_string(),
            "    let mut names: Vec<&'static str> = BINDINGS".to_string(),
            "        .iter()".to_string(),
            "        .filter(|(_, feature)| feature_enabled(*feature))".to_string(),
            "        .map(|(name, _)| *name)".to_string(),
            "        .collect();".to_string(),
            "    names.sort_unstable();".to_string(),
            "    names.dedup();".to_string(),
            "    names".to_string(),
            "}".to_string(),
            String::new(),
            "/// Catalog names independent of the current Cargo feature set.".to_string(),
            "#[must_use]".to_string(),
            "pub fn all_names() -> Vec<&'static str> {".to_string(),
            "    BINDINGS.iter().map(|(name, _)| *name).collect()".to_string(),
            "}".to_string(),
            String::new(),
        ]);
        lines.join("\n")
    }

    fn rust_fixtures(bindings: &Bindings) -> String {
        let mut records: Vec<JVal> = Vec::new();
        for row in &bindings.rows {
            let Some(verdict) = row.profiles.get("default") else { continue };
            let Some(binding) = &verdict.binding else { continue };
            if !matches!(binding.kind.as_str(), "syntax" | "alias" | "function" | "preprocess-alias") { continue; }
            records.push(JVal::Obj(vec![
                ("name".to_string(), JVal::Str(row.name.clone())),
                ("kind".to_string(), JVal::Str(binding.kind.clone())),
                ("parts".to_string(), JVal::Arr(binding.parts.iter().map(|p| JVal::Str(p.clone())).collect())),
                ("target".to_string(), JVal::Str(binding.target.clone())),
                ("arity".to_string(), JVal::Num(binding.arity.to_string())),
                ("fixture".to_string(), JVal::Str(binding.fixture.clone())),
            ]));
        }
        json_to_string(&JVal::Arr(records), Some(0), false, false)
    }

    fn index_page(inv: &Inventory, pages: &BTreeMap<String, String>, bindings: &Bindings) -> String {
        let keywords = &inv.keywords;
        let functions = &inv.functions;
        let syntax: Vec<&Keyword> = keywords.iter().filter(|k| k.status != "directive").collect();
        let distinct_forms: BTreeSet<&str> = syntax.iter().map(|k| k.name.as_str()).collect();
        let mut counts: BTreeMap<String, [usize; 2]> = BTreeMap::new();
        for k in keywords { counts.entry(k.category.clone()).or_insert([0, 0])[0] += 1; }
        for f in functions { counts.entry(f.category.clone()).or_insert([0, 0])[1] += 1; }
        let mut lines = vec![
            GEN_NOTE_BASIC.to_string(), String::new(), "# Generated BASIC Reference".to_string(), String::new(),
            "Built from the registrations in `botserver/crates/botbasic_*/src/**` and".to_string(),
            "`botserver/src/basic/keywords/**`, plus the compiler's directive table and".to_string(),
            "rewrite aliases. Regenerate with:".to_string(), String::new(),
            "```bash".to_string(),
            "python3 scripts/gen_basic_reference.py            # write the pages".to_string(),
            "python3 scripts/gen_basic_reference.py --check     # fail on drift".to_string(),
            "python3 scripts/gen_basic_reference.py --report    # inventory only".to_string(),
            "```".to_string(), String::new(),
            format!(
                "Composite keyword registrations: **{}** ({} distinct forms) · functions: **{}** · rewrite aliases: **{}** · compiler directives: **{}**",
                syntax.len(), distinct_forms.len(), functions.len(), inv.aliases.len(), inv.directives.len()
            ),
            String::new(), "## Status legend".to_string(), String::new(),
            "| Status | Meaning |".to_string(), "|---|---|".to_string(),
        ];
        for (status, note) in STATUS_NOTE {
            lines.push(format!("| `{status}` | {note} |"));
        }
        lines.extend([String::new(), "## Categories".to_string(), String::new(), "| Category | Keywords | Functions | Page |".to_string(), "|---|---|---|---|".to_string()]);
        for (category, count) in &counts {
            let mut names: Vec<&String> = pages.keys().filter(|p| *p == &format!("{category}.md") || p.as_str().starts_with(format!("{category}-").as_str())).collect();
            names.sort();
            let links = names.iter().map(|n| format!("[{}](./{n})", n.trim_end_matches(".md"))).collect::<Vec<_>>().join(" · ");
            lines.push(format!("| `{category}` | {} | {} | {links} |", count[0], count[1]));
        }
        let documented = keywords.iter().filter(|k| !k.purpose.is_empty()).count();
        let documented_fns = functions.iter().filter(|f| !f.purpose.is_empty()).count();
        lines.extend([
            String::new(), "## Engine-provided keywords".to_string(), String::new(),
            format!("These are Rhai builtins (`convert_while_wend_syntax.rs`), so no registration\nexists and none is needed: {}.", inv.builtins.iter().map(|b| format!("`{b}`")).collect::<Vec<_>>().join(", ")),
            String::new(), "## Purpose coverage".to_string(), String::new(),
            "The purpose column is filled from a `//!` module comment or the `///` doc".to_string(),
            format!("comment of the owning function. Today it covers **{documented}/{}**", keywords.len()),
            format!("keywords and **{documented_fns}/{}** functions; `—` means the", functions.len()),
            "source carries no doc comment, not that the keyword is undocumented here.".to_string(),
            String::new(), "## Advertised but not registered".to_string(), String::new(),
            "`get_all_keywords()` (`botserver/src/basic/keywords/mod.rs`) lists names that".to_string(),
            "have no `register_custom_syntax`, `register_fn`, directive or rewrite behind".to_string(),
            "them. A name in that list is not proof of implementation; this table is the".to_string(),
            "drift report, not a feature list.".to_string(), String::new(),
        ]);
        if !inv.documented_only.is_empty() {
            lines.push("| Name | `.bas` files with a statement |".to_string());
            lines.push("|---|---|".to_string());
            for name in &inv.documented_only {
                let usage = inv.template_usage.get(name).copied().unwrap_or(0);
                lines.push(format!("| `{name}` | {usage} |"));
            }
        } else {
            lines.push("None: every advertised name has a registration.".to_string());
        }
        lines.extend([
            String::new(), "## Verified bindings (default build)".to_string(), String::new(),
            "Every advertised spelling, the registration that owns it, the exact".to_string(),
            "arity, the Cargo feature that compiles it and the fixture the Rust".to_string(),
            "adapter test compiles and executes. `verified` means parser acceptance".to_string(),
            "plus a dispatch target; `compile-time-directive` is consumed by".to_string(),
            "`preprocess_basic.rs` and never reaches Rhai; `engine-builtin` comes".to_string(),
            "from Rhai itself. Run `python3 scripts/check_basic_bindings.py` to".to_string(),
            "fail on a missing binding, a wrong argument count or a prefix-only".to_string(),
            "match (a name that only starts a longer registration).".to_string(), String::new(),
        ]);
        lines.extend(binding_rows(bindings, "default"));
        lines.extend([
            String::new(), "## Unavailable (not registered)".to_string(), String::new(),
            "`get_unavailable_keywords()` lists verbs that were removed from the catalog".to_string(),
            "because no `register_custom_syntax`, `register_fn`, directive or rewrite".to_string(),
            "executes them. The governance and multi-bot phrases are rejected by the".to_string(),
            "compiler with `E-BAS-0002` before any effect; the rest have no dispatch.".to_string(),
            "The alternative column names the surface to use instead, or says there is".to_string(),
            "no BASIC form.".to_string(), String::new(),
        ]);
        if !inv.unavailable.is_empty() {
            lines.push("| Verb | Alternative | `.bas` files with a statement |".to_string());
            lines.push("|---|---|---|".to_string());
            for entry in &inv.unavailable {
                let usage = inv.template_usage.get(&entry.name).copied().unwrap_or(0);
                let alt: &str = if entry.alternative.is_empty() { "—" } else { entry.alternative.as_str() };
                lines.push(format!("| `{}` | {alt} | {usage} |", entry.name));
            }
        } else {
            lines.push("None: every previously unavailable verb is registered.".to_string());
        }
        lines.extend([
            String::new(), "## See also".to_string(), String::new(),
            "- [Keyword overview](./../keywords.md)".to_string(),
            "- [Grammar summary](./grammar-summary.md)".to_string(),
            "- [Hand-written keyword pages](./../keywords.md)".to_string(),
        ]);
        format!("{}\n", lines.join("\n").trim_end())
    }

    fn grammar_page(inv: &Inventory) -> String {
        let keywords: Vec<&Keyword> = inv.keywords.iter().filter(|k| k.status != "directive").collect();
        let mut blocks: Vec<&Keyword> = keywords.iter().copied().filter(|k| k.block).collect();
        blocks.sort_by(|a, b| a.signature.cmp(&b.signature));
        let mut first_tokens: BTreeMap<String, Vec<&Keyword>> = BTreeMap::new();
        for k in &keywords {
            let token = k.name.split_whitespace().next().unwrap_or("").to_string();
            first_tokens.entry(token).or_default().push(*k);
        }
        let collisions: BTreeMap<String, Vec<&Keyword>> = first_tokens.iter().filter(|(_, v)| v.len() > 1).map(|(t, v)| {
            let mut sorted = v.clone();
            sorted.sort_by(|a, b| a.signature.cmp(&b.signature));
            (t.clone(), sorted)
        }).collect();
        let mut lines = vec![
            GEN_NOTE_BASIC.to_string(), String::new(), "# BASIC Grammar Summary (derived)".to_string(), String::new(),
            "Everything on this page is derived from the registered syntax arrays and the".to_string(),
            "compiler's own tables. Where the parser has no registration to point at, the".to_string(),
            "fact is absent rather than guessed. The normative statement grammar lives in".to_string(),
            "`botserver/crates/botbasic_compiler/src/syntax_transforms/`.".to_string(), String::new(),
            "## Block constructs".to_string(), String::new(),
            "A `$block$` placeholder is a statement sequence terminated by the trailing".to_string(),
            "literal tokens of the same registration.".to_string(), String::new(),
            "| Form | Source |".to_string(), "|---|---|".to_string(),
        ];
        for k in &blocks {
            lines.push(format!("| `{}` | `{}:{}` |", k.signature, k.source, k.line));
        }
        lines.extend([
            String::new(), "## Statements grouped by first token".to_string(), String::new(),
            "Rhai keys custom syntax by the first token, so this grouping is also the".to_string(),
            "runtime dispatch unit. `$expr$`, `$ident$`, `$string$`, `$int$`, `$bool$`".to_string(),
            "and `$block$` are the only argument forms the registrations use.".to_string(), String::new(),
            "| First token | Registered forms |".to_string(), "|---|---|".to_string(),
        ]);
        for (token, entries) in &first_tokens {
            let forms: BTreeSet<String> = entries.iter().map(|k| k.signature.clone()).collect();
            let joined = forms.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join("<br>");
            lines.push(format!("| `{token}` | {joined} |"));
        }
        lines.extend([
            String::new(), "## First-token collisions".to_string(), String::new(),
            "Two registrations sharing a first token overwrite each other in the engine's".to_string(),
            "syntax map: only the last one registered is reachable at runtime. The".to_string(),
            "compiler rewrites the affected forms to function calls; the forms below are".to_string(),
            "the ones that must be checked against `convert_multiword_keywords.rs`.".to_string(), String::new(),
            "| First token | Forms |".to_string(), "|---|---|".to_string(),
        ]);
        for (token, entries) in &collisions {
            let joined = entries.iter().map(|k| format!("`{}`", k.signature)).collect::<Vec<_>>().join("<br>");
            lines.push(format!("| `{token}` | {joined} |"));
        }
        lines.extend([
            String::new(), "## Compiler directives".to_string(), String::new(),
            "Directives are consumed by `preprocess_basic.rs`, not by the Rhai engine, and".to_string(),
            "are validated for conflicts in `basic_errors.rs`. Only variants the".to_string(),
            "preprocessor actually handles are listed; the enum's help strings are not".to_string(),
            "runtime syntax.".to_string(), String::new(),
            "| Directive | Source |".to_string(), "|---|---|".to_string(),
        ]);
        for d in &inv.directives {
            lines.push(format!("| `{}` | `{}` |", d.name, d.source));
        }
        lines.extend([
            String::new(), "## Rewrite aliases".to_string(), String::new(),
            "`convert_multiword_keywords.rs` rewrites these forms into plain function calls".to_string(),
            "before evaluation, which is why a form can be usable without a runtime syntax.".to_string(), String::new(),
            "| Written form | Rewritten to | Arguments |".to_string(), "|---|---|---|".to_string(),
        ]);
        for a in &inv.aliases {
            let args = if a.args.is_empty() { "—".to_string() } else { a.args.join(", ") };
            lines.push(format!("| `{}` | `{}(…)` | {args} |", a.name, a.function));
        }
        format!("{}\n", lines.join("\n").trim_end())
    }

    fn render(inv: &Inventory, bindings: &Bindings) -> Vec<(PathBuf, String)> {
        let pages = category_pages(inv);
        let mut files: Vec<(PathBuf, String)> = pages.iter().map(|(n, b)| (out_dir().join(n), b.clone())).collect();
        files.push((out_dir().join("index.md"), index_page(inv, &pages, bindings)));
        files.push((out_dir().join("grammar-summary.md"), grammar_page(inv)));
        files.into_iter().map(|(p, b)| (p, catalog::insert_toc(&b))).collect()
    }

    fn basic_report(inv: &Inventory) {
        let syntax: Vec<&Keyword> = inv.keywords.iter().filter(|k| k.status != "directive").collect();
        let distinct: BTreeSet<&str> = syntax.iter().map(|k| k.name.as_str()).collect();
        println!("composite keyword registrations: {}", syntax.len());
        println!("distinct keyword forms: {}", distinct.len());
        println!("registered functions (case-grouped): {}", inv.functions.len());
        println!("function aliases (lowercase forms): {}", inv.functions.iter().map(|f| f.aliases.len()).sum::<usize>());
        println!("rewrite aliases in convert_multiword_keywords.rs: {}", inv.aliases.len());
        println!("compiler directives: {}", inv.directives.len());
        println!("Rhai engine keywords: {}", inv.builtins.len());
        println!("documented pages that claim an unregistered name: {}", inv.doc_claims.len());
        for claim in &inv.doc_claims {
            println!("  {} -> botbook/src/04-basic-scripting/{}", claim.name, claim.page);
        }
        println!("names advertised by get_all_keywords(): {}", inv.advertised.len());
        println!("advertised but NOT registered: {}", inv.documented_only.len());
        for name in &inv.documented_only {
            let usage = inv.template_usage.get(name).copied().unwrap_or(0);
            println!("  {name} (statement in {usage} .bas files)");
        }
        println!("removed from the catalog as unavailable: {}", inv.unavailable.len());
        for entry in &inv.unavailable {
            let alt: &str = if entry.alternative.is_empty() { "no BASIC alternative" } else { entry.alternative.as_str() };
            println!("  {} -> {alt}", entry.name);
        }
        if !inv.reactivated.is_empty() {
            println!("ERROR: unavailable names that are now registered: {}", inv.reactivated.join(", "));
        }
        if !inv.advertised_unavailable.is_empty() {
            println!("ERROR: names both advertised and unavailable: {}", inv.advertised_unavailable.join(", "));
        }
        let mut by_category: BTreeMap<String, usize> = BTreeMap::new();
        for k in &inv.keywords { *by_category.entry(k.category.clone()).or_insert(0) += 1; }
        println!("\ncomposite keywords per category:");
        for (c, n) in &by_category { println!("  {c}: {n}"); }
        let mut by_crate: BTreeMap<String, usize> = BTreeMap::new();
        for k in &inv.keywords { *by_crate.entry(k.crate_name.clone()).or_insert(0) += 1; }
        println!("\ncomposite keywords per crate:");
        for (c, n) in &by_crate { println!("  {c}: {n}"); }
        let mut first_tokens: BTreeMap<String, usize> = BTreeMap::new();
        for k in &inv.keywords {
            let first = k.name.split_whitespace().next().unwrap_or("").to_string();
            *first_tokens.entry(first).or_insert(0) += 1;
        }
        let collisions: Vec<(&String, &usize)> = first_tokens.iter().filter(|(_, n)| **n > 1).collect();
        println!("\nfirst tokens shared by more than one registration: {}", collisions.len());
        println!("  (Rhai keys custom syntax by first token; only the last registration wins)");
        for (token, n) in collisions { println!("  {token}: {n}"); }
        println!("\nblock constructs ($block$): {}", inv.keywords.iter().filter(|k| k.block).count());
        println!("keywords with a doc page: {}", inv.keywords.iter().filter(|k| !k.docs.is_empty()).count());
    }

    pub fn gen_basic_reference(args: &[String]) -> i32 {
        let mut report = false;
        let mut check = false;
        for a in args {
            match a.as_str() {
                "--report" => report = true,
                "--check" => check = true,
                _ => return arg_error("gen_basic_reference", &format!("unrecognized argument {a}")),
            }
        }
        let inv = match build_inventory() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        let bindings = match load_bindings() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if report {
            basic_report(&inv);
            let mut statuses: BTreeMap<String, usize> = BTreeMap::new();
            for row in &bindings.rows {
                if let Some(verdict) = row.profiles.get("default") {
                    *statuses.entry(verdict.status.clone()).or_insert(0) += 1;
                }
            }
            println!("\nadvertised bindings (default profile):");
            for (status, count) in statuses { println!("  {status}: {count}"); }
            return 0;
        }
        let files = render(&inv, &bindings);
        let extra = vec![
            (rust_bindings_path(), rust_bindings(&bindings)),
            (rust_fixtures_path(), rust_fixtures(&bindings)),
        ];
        let repo_root = repo();
        if check {
            let stale: Vec<&PathBuf> = files.iter().filter(|(p, b)| !p.is_file() || read_replace(p.as_path()).map_or(true, |c| c.as_str() != b.as_str())).map(|(p, _)| p).collect();
            let summary = repo_root.join("botbook/src/SUMMARY.md");
            let summary_text = if summary.is_file() { read_replace(&summary).unwrap_or_default() } else { String::new() };
            let book_src = repo_root.join("botbook/src");
            let unregistered: Vec<&PathBuf> = files.iter().filter(|(p, _)| p.starts_with(&book_src) && !summary_text.contains(format!("(./{})", rel_posix(p.as_path(), &book_src)).as_str())).map(|(p, _)| p).collect();
            let mut sources: BTreeSet<String> = BTreeSet::new();
            for k in &inv.keywords { sources.insert(k.source.clone()); }
            for d in &inv.directives { sources.insert(d.source.clone()); }
            for f in &inv.functions { for s in &f.sources { sources.insert(s.clone()); } }
            let missing_sources: Vec<String> = sources.into_iter().filter(|s| !repo_root.join(s).is_file()).collect();
            for p in &stale { println!("stale: {}", rel_posix(p.as_path(), &repo_root)); }
            for p in &unregistered { println!("not in SUMMARY.md: {}", rel_posix(p.as_path(), &book_src)); }
            for s in &missing_sources { println!("source does not exist: {s}"); }
            for (path, body) in &extra {
                if !path.is_file() || read_replace(path).map_or(true, |c| c != body.as_str()) {
                    println!("stale: {}", rel_posix(path, &repo_root));
                }
            }
            for claim in &inv.doc_claims {
                println!("documented but not registered: {} (botbook/src/04-basic-scripting/{})", claim.name, claim.page);
            }
            for name in &inv.reactivated {
                println!("registered but still listed unavailable: {name} (move it into get_all_keywords and delete the entry)");
            }
            for name in &inv.advertised_unavailable {
                println!("advertised and listed unavailable: {name} (a name cannot be both)");
            }
            let any_failing = bindings.rows.iter().any(|row| failing(row, "default"));
            for row in &bindings.rows {
                if failing(row, "default") {
                    if let Some(verdict) = row.profiles.get("default") {
                        println!("advertised form has no verified binding: {} ({})", row.name, verdict.status);
                    }
                }
            }
            return if !stale.is_empty() || !unregistered.is_empty() || !missing_sources.is_empty()
                || !inv.doc_claims.is_empty() || !inv.reactivated.is_empty()
                || !inv.advertised_unavailable.is_empty() || any_failing { 1 } else { 0 };
        }
        if let Err(e) = fs::create_dir_all(out_dir()) { eprintln!("{}: {e}", out_dir().display()); return 1; }
        let mut all = files;
        all.extend(extra);
        let mut sorted: Vec<&(PathBuf, String)> = all.iter().collect();
        sorted.sort_by(|a, b| posix(&a.0).cmp(&posix(&b.0)));
        for (path, body) in sorted {
            if let Err(e) = write_file(path, body) { eprintln!("{e}"); return 1; }
        }
        let over: Vec<&PathBuf> = all.iter().filter(|(_, b)| b.matches('\n').count() > 450).map(|(p, _)| p).collect();
        let syntax = inv.keywords.iter().filter(|k| k.status != "directive").count();
        println!(
            "wrote {} files: {} keyword registrations, {} directives, {} functions, {} aliases, {} advertised-but-unregistered",
            all.len(), syntax, inv.directives.len(), inv.functions.len(), inv.aliases.len(), inv.documented_only.len()
        );
        for p in over { println!("WARNING: {} exceeds 450 lines", rel_posix(p, &repo_root)); }
        0
    }
}

// ─── i18n scan, lint, report, extract, pseudo, migrate ─────────────────────

mod i18n {
    use super::*;
    use std::sync::OnceLock;

    const APPS: [&str; 3] = ["suite", "cloud", "login"];
    const SKIP_DIRS_LINT: [&str; 2] = ["vendor", "wizard"];
    const SKIP_DIRS_SCAN: [&str; 10] = [
        "vendor", "wizard", "embedded", "minimal", "public", "themes",
        "shared", "dist", "node_modules", "tests",
    ];
    const SKIP_TAGS: [&str; 10] = [
        "script", "style", "pre", "code", "kbd", "samp", "svg", "math", "title", "textarea",
    ];
    const I18N_ATTRS: [&str; 8] = [
        "data-i18n", "data-i18n-html", "data-i18n-placeholder", "data-i18n-title",
        "data-i18n-aria-label", "data-i18n-value", "data-i18n-label", "data-i18n-document-title",
    ];

    fn locales_dir() -> PathBuf { root().join("botlib/locales") }
    fn ui_root() -> PathBuf { root().join("botui/ui") }

    const FRAGMENT_PT_TOKENS: &[&str] = &[
        "Salvar", "Cancelar", "Excluir", "Arquivo", "Planilha", "Responder",
        "Carregando", "Erro ao", "Erro", "Nenhuma", "Nenhum", "Atualizar",
        "Adicionar", "Remover", "Editar", "Fechar", "Abrir", "Enviar",
        "Voltar", "Pesquisar", "Imprimir", "Exportar", "Importar",
        "Compartilhar", "Renomear", "Inserir", "Substituir", "Localizar",
        "Selecionar", "Criar", "Baixar", "Carregar", "Concluir", "Continuar",
        "Confirmar", "Desfazer", "Refazer", "Mostrar", "Ocultar", "Documento",
        "Título", "Conteúdo", "Reunião", "Transcrição", "Participante",
        "Confirmado", "Recusado", "Aprovado", "Atualizado",
        "Pré-visualização", "Escolher", "Notas", "Apresentação",
        "Apresentações", "Padrão", "Vídeo", "Gráfico", "Tabela", "Imagem",
        "Texto", "Forma", "Gerar", "Aplicar", "Pausa", "Entrada", "Saída",
        "Motivo", "Anexo", "Você",
    ];

    fn starts_with_chars(chars: &[char], at: usize, needle: &str) -> bool {
        let mut index = at;
        for ch in needle.chars() {
            if chars.get(index) != Some(&ch) { return false; }
            index += 1;
        }
        true
    }

    fn strip_source_comments(text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0usize;
        while i < chars.len() {
            if starts_with_chars(&chars, i, "<!--") {
                i += 4;
                while i < chars.len() {
                    if starts_with_chars(&chars, i, "-->") {
                        i += 3;
                        break;
                    }
                    if chars[i] == '\n' || chars[i] == '\r' { out.push(chars[i]); }
                    i += 1;
                }
                continue;
            }
            if chars[i] == '/' && chars.get(i + 1) == Some(&'*')
                && (i == 0 || chars[i - 1].is_whitespace())
            {
                i += 2;
                while i < chars.len() {
                    if starts_with_chars(&chars, i, "*/") {
                        i += 2;
                        break;
                    }
                    if chars[i] == '\n' || chars[i] == '\r' { out.push(chars[i]); }
                    i += 1;
                }
                continue;
            }
            if chars[i] == '/' && chars.get(i + 1) == Some(&'/')
                && (i == 0 || chars[i - 1] != ':')
            {
                i += 2;
                while i < chars.len() && chars[i] != '\n' { i += 1; }
                continue;
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    }

    fn is_fragment_excluded(path: &Path) -> bool {
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name == "tests.rs" || name == "i18n.rs" || name.ends_with("_tests.rs") {
            return true;
        }
        path.components().any(|part| {
            matches!(part.as_os_str().to_str(), Some("vendor" | "tests" | "fixtures"))
        })
    }

    fn fragment_files(repo: &Path) -> Vec<PathBuf> {
        let crates = repo.join("botserver/crates");
        let mut files = Vec::new();
        let Ok(entries) = fs::read_dir(&crates) else { return files; };
        for entry in entries.flatten() {
            let dir = entry.path().join("src/ui_fragments");
            if !dir.is_dir() { continue; }
            for path in walk(&dir) {
                if !matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("rs") | Some("html")
                ) {
                    continue;
                }
                if is_fragment_excluded(&path) { continue; }
                files.push(path);
            }
        }
        files.sort_by(|a, b| posix(a).cmp(&posix(b)));
        files
    }

    fn fragment_pt_regex() -> R<Regex> {
        let alternation = FRAGMENT_PT_TOKENS
            .iter()
            .map(|word| regex::escape(*word))
            .collect::<Vec<_>>()
            .join("|");
        re(&format!(r"\b(?:{alternation})\b"))
    }

    fn allowlist() -> &'static HashSet<String> {
        static SET: OnceLock<HashSet<String>> = OnceLock::new();
        SET.get_or_init(|| {
            [
                "General Bots", "General Bots Cloud", "General Bots Desktop",
                "General Bots 6", "General Bots Suite", "BotBook",
                "BotServer", "BotUI", "GitHub",
                "GitLab", "Google", "Google Drive",
                "Google Calendar", "Microsoft", "Microsoft 365",
                "Microsoft Teams", "OpenAI", "Anthropic",
                "DeepSeek", "Qwen", "Gemma",
                "Llama", "Mistral", "Groq",
                "WhatsApp", "Telegram", "Slack",
                "Discord", "Zoom", "Stripe",
                "PayPal", "PIX", "NFe",
                "NFSe", "SPED", "Zitadel",
                "OtterIO", "OC", "Vault", "PostgreSQL",
                "Valkey", "Redis", "Qdrant",
                "LiveKit", "Stalwart", "Forgejo",
                "Incus", "Caddy", "CoreDNS",
                "Docker", "Kubernetes", "Tauri",
                "HTMX", "BASIC", "CSV",
                "PDF", "JSON", "API",
                "URL", "SLA", "SMTP",
                "IMAP", "DNS", "SSL",
                "TLS", "SSO", "MFA",
                "TOTP", "QR", "LDAP",
                "OAuth", "JWT", "UUID",
                "SQL", "CSS", "HTML",
                "XML", "YAML", "ISO",
                "SOC 2", "SOC 2 Type II", "ISO 27001",
                "GDPR", "LGPD", "HIPAA",
                "PCI DSS", "English", "Deutsch",
                "Español", "Français", "Português",
                "Italiano", "Acme Corporation", "Rio de Janeiro",
                "New York", "São Paulo", "Sarah Johnson",
                "Mike Chen", "Emily Davis", "software_development",
                "Localhost", "Ok", "OK",
                "PT-BR", "en", "pt-BR",
                "es", "fr", "de",
                "it", "ru", "ja", "ko", "zh-CN",
            ]
            .iter()
            .map(|s| s.to_lowercase())
            .collect()
        })
    }

    fn allowed_patterns() -> &'static Vec<Regex> {
        static SET: OnceLock<Vec<Regex>> = OnceLock::new();
        SET.get_or_init(|| {
            [
                r"^v?\d+(?:[.\-/]\d+)*$",
                r"^[\w.+-]+@[\w.-]+\.\w+$",
                r"^(?:https?://|www\.)\S*$",
                r"^(?:ISO|IEC|RFC|IEEE)\s?\d+(?:[-:]\d+)*$",
                r"^(?:v?\d+(?:\.\d+)*\s?(?:MB|GB|TB|KB|ms|s|min|h|px|%)?)$",
            ]
            .iter()
            .filter_map(|p| Regex::new(p).ok())
            .collect()
        })
    }

    fn translated_words() -> &'static HashSet<&'static str> {
        static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
        SET.get_or_init(|| {
            [
                "carregando", "cancelar", "salvar", "atualizar", "emitir", "relatórios",
                "relatorios", "configurações", "configuracoes", "gestão", "gestao",
                "pendentes", "emitidas", "senha", "usuário", "usuario", "página", "pagina",
                "próximo", "proximo", "selecione", "nenhum", "nenhuma", "disponível",
                "disponivel", "indisponível", "indisponivel", "serviço", "servico", "mês",
                "hoje", "ontem", "início", "inicio", "bem-vindo", "pesquisar", "excluir",
                "adicionar", "remover", "editar", "criar", "fechar", "abrir", "enviar",
                "voltar", "cargando", "guardar", "actualizar", "eliminar", "añadir",
                "cerrar", "buscar", "ningún", "ningun", "seleccionar", "contraseña",
                "contraseina", "ayer", "mes", "dia", "dias", "ano", "anos", "todos",
                "todas", "novo", "nova", "nuevo", "nueva", "título", "titulo", "total",
                "valor", "cliente", "clientes", "pedidos", "estoque", "estoque-",
                "funcionário", "funcionarios", "empresa", "empresas", "usuários",
                "agendar", "alertas", "recentes", "alta", "baixa", "solicitar",
                "equipe", "chave", "fiscal", "brasileiro", "hora", "nome", "telefone",
                "gerar", "cnpj", "cpf", "cep", "boleto", "saldo", "filial", "movimentação",
                "movimentacao", "estoque", "estoque-minimo", "cadastro", "painel",
            ]
            .into_iter()
            .collect()
        })
    }

    fn html_unescape(text: &str) -> String {
        let mut out = String::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if chars[i] == '&' {
                if let Some(rel) = chars[i + 1..].iter().position(|c| *c == ';') {
                    if rel > 0 && rel <= 32 {
                        let entity: String = chars[i + 1..i + 1 + rel].iter().collect();
                        let replacement = if let Some(rest) = entity.strip_prefix('#') {
                            let code = if let Some(hex) = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X')) {
                                u32::from_str_radix(hex, 16).ok()
                            } else {
                                rest.parse::<u32>().ok()
                            };
                            code.and_then(char::from_u32)
                        } else {
                            match entity.as_str() {
                                "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'),
                                "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some('\u{a0}'),
                                "hellip" => Some('…'), "mdash" => Some('—'), "ndash" => Some('–'),
                                "rsquo" => Some('’'), "lsquo" => Some('‘'), "ldquo" => Some('“'),
                                "rdquo" => Some('”'), "copy" => Some('©'), "reg" => Some('®'),
                                "trade" => Some('™'), "times" => Some('×'), "middot" => Some('·'),
                                "bull" => Some('•'), "laquo" => Some('«'), "raquo" => Some('»'),
                                _ => None,
                            }
                        };
                        if let Some(ch) = replacement {
                            out.push(ch);
                            i = i + 1 + rel + 1;
                            continue;
                        }
                    }
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    }

    fn normalize(text: &str) -> String {
        html_unescape(text).split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn is_allowlisted(text: &str) -> bool {
        let allowed = allowlist();
        let lower = text.to_lowercase();
        if allowed.contains(&lower) { return true; }
        if let Ok(rx) = re(r"[^\w\s]") {
            let stripped = rx.replace_all(text, "").trim().to_string();
            if !stripped.is_empty() && allowed.contains(&stripped.to_lowercase()) { return true; }
        }
        allowed_patterns().iter().any(|p| p.is_match(text))
    }

    fn already_translated(text: &str) -> bool {
        if text.chars().any(|c| "áàâãäçéêíóôõúüñÁÀÂÃÄÇÉÊÍÓÔÕÚÜÑßøåæœÁÉÍÓÚ".contains(c)) {
            return true;
        }
        if let Ok(rx) = re(r"[A-Za-zÀ-ÿ-]+") {
            let words = translated_words();
            let lowered = text.to_lowercase();
            for m in rx.find_iter(&lowered) {
                if words.contains(m.as_str()) { return true; }
            }
        }
        false
    }

    fn looks_english(text: &str) -> bool {
        if text.is_empty() || is_allowlisted(text) || already_translated(text) { return false; }
        if text.chars().next().is_some_and(|c| c.is_numeric()) { return false; }
        if let Ok(rx) = re(r"[{}%$\\<>]|=>|\bvar\b|\bfunction\b|\breturn\b|\bnull\b") {
            if rx.is_match(text) { return false; }
        }
        let words: Vec<String> = match re(r"[A-Za-z]{2,}") {
            Ok(rx) => rx.find_iter(text).map(|m| m.as_str().to_string()).collect(),
            Err(_) => Vec::new(),
        };
        if words.is_empty() { return false; }
        if words.len() == 1 && words[0].len() < 4 { return false; }
        true
    }

    #[derive(Clone, Default)]
    struct Literal {
        path: String,
        line: usize,
        text: String,
        tag: String,
        insert_at: Option<usize>,
        simple: bool,
    }

    fn line_of(text: &str, offset: usize) -> usize {
        text[..offset.min(text.len())].matches('\n').count() + 1
    }

    #[derive(Clone)]
    struct StackEl {
        tag: String,
        blocked: bool,
        insert_at: usize,
        kids: usize,
        texts: usize,
        literals: Vec<usize>,
    }

    fn scan_html(text: &str, path: &str) -> Vec<Literal> {
        let block_rx = match re(r"(?is)<script\b[^>]*>.*?</script\s*>|<style\b[^>]*>.*?</style\s*>|<!--.*?-->") { Ok(r) => r, Err(_) => return Vec::new() };
        let mut masked = text.as_bytes().to_vec();
        for m in block_rx.find_iter(text) {
            for b in &mut masked[m.start()..m.end()] { *b = b' '; }
        }
        let masked_str = match String::from_utf8(masked) { Ok(s) => s, Err(_) => text.to_string() };
        let mut literals: Vec<Literal> = Vec::new();
        let inline_rx = match re(r"(?is)<script\b[^>]*>(.*?)</script\s*>") { Ok(r) => r, Err(_) => return literals };
        for m in inline_rx.captures_iter(text) {
            let whole = match m.get(0) { Some(w) => w, None => continue };
            let opening: String = text[whole.start()..].chars().take(200).collect();
            let first_tag = opening.split('>').next().unwrap_or("");
            if first_tag.contains("src=") { continue; }
            let base_line = text[..whole.start()].matches('\n').count();
            let body = m.get(1).map_or("", |x| x.as_str());
            for mut literal in scan_js(body, path) {
                literal.line += base_line;
                literals.push(literal);
            }
        }
        let tag_rx = match re(r#"(?s)<(/?)([a-zA-Z][\w:.-]*)((?:[^<>"']|"[^"]*"|'[^']*')*)>"#) { Ok(r) => r, Err(_) => return literals };
        let mut stack: Vec<StackEl> = Vec::new();
        let mut cursor = 0usize;
        for m in tag_rx.captures_iter(&masked_str) {
            let whole = match m.get(0) { Some(w) => w, None => continue };
            let segment = &text[cursor.min(text.len())..whole.start().min(text.len())];
            if !segment.trim().is_empty() {
                if let Some(top) = stack.last() {
                    if !top.blocked {
                        let normalized = normalize(segment);
                        if looks_english(&normalized) {
                            let literal = Literal {
                                path: path.to_string(), line: line_of(text, cursor), text: normalized,
                                tag: top.tag.clone(), insert_at: Some(top.insert_at), simple: true,
                            };
                            let idx = literals.len();
                            literals.push(literal);
                            if let Some(top_mut) = stack.last_mut() {
                                top_mut.literals.push(idx);
                                top_mut.texts += 1;
                            }
                        }
                    }
                }
            }
            cursor = whole.end();
            let closing = m.get(1).map_or("", |x| x.as_str()) == "/";
            let tag = m.get(2).map_or("", |x| x.as_str()).to_lowercase();
            let attrs = m.get(3).map_or("", |x| x.as_str());
            if closing {
                if let Some(open) = stack.pop() {
                    if open.kids > 0 || open.texts > 1 {
                        for idx in open.literals {
                            if let Some(lit) = literals.get_mut(idx) { lit.simple = false; }
                        }
                    }
                }
                continue;
            }
            if ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"].contains(&tag.as_str()) {
                if let Some(top) = stack.last_mut() { top.kids += 1; }
                continue;
            }
            let attrs_lower = attrs.to_lowercase();
            let blocked = SKIP_TAGS.contains(&tag.as_str())
                || stack.last().is_some_and(|t| t.blocked)
                || I18N_ATTRS.iter().any(|attr| attrs_lower.contains(*attr));
            if let Some(top) = stack.last_mut() { top.kids += 1; }
            stack.push(StackEl {
                tag,
                blocked,
                insert_at: whole.end().saturating_sub(1),
                kids: 0,
                texts: 0,
                literals: Vec::new(),
            });
        }
        literals
    }

    fn remove_i18n_elements(value: &str) -> String {
        let open_rx = match re(r#"(?is)<([a-zA-Z][\w:-]*)\b[^>]*\bdata-i18n(?:-[a-z-]+)?\s*=[^>]*>"#) { Ok(r) => r, Err(_) => return value.to_string() };
        let mut result = String::new();
        let mut rest = value.to_string();
        loop {
            let Some(c) = open_rx.captures(&rest) else {
                result.push_str(&rest);
                break;
            };
            let whole = match c.get(0) { Some(w) => w, None => break };
            let tag = c.get(1).map_or("", |m| m.as_str()).to_lowercase();
            result.push_str(&rest[..whole.start()]);
            let after = rest[whole.end()..].to_string();
            let close_rx = re(&format!(r"(?i)</{}\s*>", regex::escape(&tag))).ok();
            let found = close_rx.and_then(|rx| rx.find(&after).map(|m| m.end()));
            match found {
                Some(ce) => {
                    rest = after[ce..].to_string();
                }
                None => {
                    result.push_str(whole.as_str());
                    rest = after;
                }
            }
        }
        result
    }

    fn html_string_text(value: &str) -> Vec<String> {
        if !value.contains('<') { return Vec::new(); }
        let cleaned = remove_i18n_elements(value);
        let strip_rx = match re(r"<[^>]*>") { Ok(r) => r, Err(_) => return Vec::new() };
        let mut found = Vec::new();
        for segment in strip_rx.split(&cleaned) {
            let candidate = normalize(segment);
            if looks_english(&candidate) { found.push(candidate); }
        }
        found
    }

    fn js_scan_pattern(text: &str, prefix: &str, path: &str, out: &mut Vec<Literal>) {
        let pattern = format!(r#"{prefix}(?:"((?:\\.|[^"\\\n]){{2,}}?)"|'((?:\\.|[^'\\\n]){{2,}}?)'|`((?:\\.|[^`\\\n]){{2,}}?)`)"#);
        let rx = match Regex::new(&pattern) { Ok(r) => r, Err(_) => return };
        for c in rx.captures_iter(text) {
            let whole = match c.get(0) { Some(w) => w, None => continue };
            let content = c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)).map_or("", |m| m.as_str());
            let literal = normalize(content);
            if literal.contains("${") { continue; }
            let line = line_of(text, whole.start());
            if looks_english(&literal) {
                out.push(Literal { path: path.to_string(), line, text: literal, tag: "js".to_string(), insert_at: None, simple: true });
                continue;
            }
            for hidden in html_string_text(&literal) {
                out.push(Literal { path: path.to_string(), line, text: hidden, tag: "js".to_string(), insert_at: None, simple: true });
            }
        }
    }

    fn toast_pattern(text: &str, path: &str, out: &mut Vec<Literal>) {
        let pattern = r#"(?:\b(?:notify|toast|showToast|showError|showMessage)\(\s*)(?:"((?:\\.|[^"\\\n]){2,}?)"|'((?:\\.|[^'\\\n]){2,}?)'|`((?:\\.|[^`\\\n]){2,}?)`)"#;
        let rx = match Regex::new(pattern) { Ok(r) => r, Err(_) => return };
        let key_rx = match re(r"^[a-z0-9]+(?:-[a-z0-9]+)+$") { Ok(r) => r, Err(_) => return };
        for c in rx.captures_iter(text) {
            let whole = match c.get(0) { Some(w) => w, None => continue };
            let content = c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)).map_or("", |m| m.as_str());
            let literal = normalize(content);
            if literal.contains("${") { continue; }
            let tail: String = text[whole.end()..].chars().take(8).collect();
            let tail = tail.trim_start();
            if key_rx.is_match(&literal) && tail.starts_with(',') { continue; }
            let line = line_of(text, whole.start());
            if looks_english(&literal) {
                out.push(Literal { path: path.to_string(), line, text: literal, tag: "js".to_string(), insert_at: None, simple: true });
                continue;
            }
            for hidden in html_string_text(&literal) {
                out.push(Literal { path: path.to_string(), line, text: hidden, tag: "js".to_string(), insert_at: None, simple: true });
            }
        }
    }

    fn scan_js(text: &str, path: &str) -> Vec<Literal> {
        let mut out = Vec::new();
        js_scan_pattern(text, r"(?:\.(?:textContent|innerText|innerHTML|placeholder|title)\s*=\s*)", path, &mut out);
        js_scan_pattern(text, r#"(?:setAttribute\(\s*["'](?:title|placeholder|aria-label)["']\s*,\s*)"#, path, &mut out);
        js_scan_pattern(text, r"(?:\b(?:alert|confirm)\(\s*)", path, &mut out);
        toast_pattern(text, path, &mut out);
        out
    }

    fn skip_dirs_scan() -> HashSet<&'static str> {
        SKIP_DIRS_SCAN.into_iter().collect()
    }

    fn ui_files_in(repo: &Path, app: &str) -> Vec<PathBuf> {
        let base = repo.join("botui/ui").join(app);
        if !base.exists() { return Vec::new(); }
        let skip = skip_dirs_scan();
        let mut files: Vec<PathBuf> = walk(&base)
            .into_iter()
            .filter(|p| matches!(p.extension().and_then(|s| s.to_str()), Some("html") | Some("js")))
            .collect();
        files.sort_by(|a, b| posix(a).cmp(&posix(b)));
        files.retain(|p| {
            let rel = p.strip_prefix(&base).unwrap_or(p);
            let comps: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            let parent_comps = if comps.is_empty() { &comps[..] } else { &comps[..comps.len() - 1] };
            !parent_comps.iter().any(|c| skip.contains(c.as_str()))
        });
        files
    }

    fn scan_file_in(path: &Path, repo: &Path) -> Vec<Literal> {
        let Ok(text) = read_utf8(path) else { return Vec::new() };
        let relative = if path.is_absolute() { rel_posix(path, repo) } else { posix(path) };
        if path.extension().and_then(|s| s.to_str()) == Some("html") {
            scan_html(&text, &relative)
        } else {
            scan_js(&text, &relative)
        }
    }

    fn scan_app_in(repo: &Path, app: &str) -> Vec<Literal> {
        let mut found = Vec::new();
        for path in ui_files_in(repo, app) {
            found.extend(scan_file_in(&path, repo));
        }
        found
    }

    // ── catalog parsing / lint ──
    #[derive(Clone)]
    struct FtlDef {
        value: String,
        path: String,
        line: usize,
    }

    type Catalog = BTreeMap<String, BTreeMap<String, Vec<FtlDef>>>;

    fn braces_balanced(value: &str) -> bool {
        let mut depth = 0i32;
        let mut quoted = false;
        for ch in value.chars() {
            if ch == '"' {
                quoted = !quoted;
            } else if ch == '{' && !quoted {
                depth += 1;
            } else if ch == '}' && !quoted {
                depth -= 1;
                if depth < 0 { return false; }
            }
        }
        depth == 0
    }

    fn plural_has_other(value: &str) -> bool {
        if !value.contains("->") { return true; }
        value.contains("*[other]")
    }

    fn parse_ftl(path: &Path, repo: &Path) -> R<Vec<FtlDef>> {
        let text = read_utf8(path)?;
        let key_rx = re(r"^([A-Za-z0-9_.-]+)\s*=\s*(.*)$")?;
        let rel = rel_posix(path, repo);
        let mut entries: Vec<FtlDef> = Vec::new();
        let mut last: Option<usize> = None;
        for (idx, line) in text.lines().enumerate() {
            let lineno = idx + 1;
            if line.trim().is_empty() || line.trim_start().starts_with('#') { continue; }
            if let Some(c) = key_rx.captures(line) {
                entries.push(FtlDef {
                    value: c.get(2).map_or("", |m| m.as_str()).trim().to_string(),
                    path: rel.clone(),
                    line: lineno,
                });
                last = Some(entries.len() - 1);
            } else if let Some(li) = last {
                if line.starts_with(|c| c == ' ' || c == '\t') || !braces_balanced(&entries[li].value) {
                    if let Some(entry) = entries.get_mut(li) {
                        entry.value.push('\n');
                        entry.value.push_str(line.trim());
                    }
                }
            }
        }
        Ok(entries)
    }

    fn load_catalog() -> R<Catalog> { load_catalog_in(&root()) }

    fn load_catalog_in(repo: &Path) -> R<Catalog> {
        let mut catalog: Catalog = BTreeMap::new();
        let locales = repo.join("botlib/locales");
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = fs::read_dir(&locales) {
            for e in rd.flatten() {
                if e.path().is_dir() { dirs.push(e.path()); }
            }
        }
        dirs.sort_by(|a, b| posix(a).cmp(&posix(b)));
        for locale_dir in dirs {
            let locale = locale_dir.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let mut entries: BTreeMap<String, Vec<FtlDef>> = BTreeMap::new();
            for ftl in list_dir_files(&locale_dir, ".ftl") {
                let text = read_utf8(&ftl)?;
                let key_rx = re(r"^([A-Za-z0-9_.-]+)\s*=\s*(.*)$")?;
                let rel = rel_posix(&ftl, repo);
                let mut defs: Vec<(String, FtlDef)> = Vec::new();
                for (idx, line) in text.lines().enumerate() {
                    let lineno = idx + 1;
                    if line.trim().is_empty() || line.trim_start().starts_with('#') { continue; }
                    if let Some(c) = key_rx.captures(line) {
                        defs.push((
                            c.get(1).map_or("", |m| m.as_str()).to_string(),
                            FtlDef { value: c.get(2).map_or("", |m| m.as_str()).trim().to_string(), path: rel.clone(), line: lineno },
                        ));
                    } else if let Some((_, entry)) = defs.last_mut() {
                        if line.starts_with(|c| c == ' ' || c == '\t') || !braces_balanced(&entry.value) {
                            entry.value.push('\n');
                            entry.value.push_str(line.trim());
                        }
                    }
                }
                for (key, def) in defs {
                    entries.entry(key).or_default().push(def);
                }
            }
            catalog.insert(locale, entries);
        }
        Ok(catalog)
    }

    fn key_regex() -> R<Regex> {
        re(r"^[a-z0-9]+(-[a-z0-9]+)*$")
    }

    fn used_keys() -> R<BTreeMap<String, Vec<String>>> { used_keys_in(&root()) }

    fn used_keys_in(repo: &Path) -> R<BTreeMap<String, Vec<String>>> {
        let mut used: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let key_rx = key_regex()?;
        let data_rx = re(r#"data-i18n(?:-[a-z-]+)?="([^"]+)"#)?;
        let call_rx = re(r#"\b(?:t|tOr|i18n\.t)\(\s*['"]([a-z0-9][a-z0-9.-]*)['"]"#)?;
        let fragment_data_rx = re(r#"data-i18n(?:-[a-z-]+)?\s*=\s*(?:\\?["'])([a-z0-9][a-z0-9.-]*)(?:\\?["'])"#)?;
        let fragment_call_rx = re(r#"\b(?:i18n_span|form_field_keyed|i18n::get)\s*\(\s*["']([a-z0-9][a-z0-9.-]*)["']"#)?;
        let fragment_keyed_rx = re(r#"\b(?:error_box_keyed|err_fragment_keyed)\(\s*[^,\n]+,\s*["']([a-z0-9][a-z0-9.-]*)["']"#)?;
        let fragment_message_rx = re(r#"\berror_box_message_keyed\(\s*[^,\n]+,\s*["']([a-z0-9][a-z0-9.-]*)["']\s*,\s*["'][^"']*["']\s*,\s*["']([a-z0-9][a-z0-9.-]*)["']"#)?;
        let base = repo.join("botui/ui");
        let skip: HashSet<&str> = SKIP_DIRS_LINT.into_iter().collect();
        if base.exists() {
            let mut files: Vec<PathBuf> = walk(&base).into_iter().filter(|p| matches!(p.extension().and_then(|s| s.to_str()), Some("html") | Some("js"))).collect();
            files.sort_by(|a, b| posix(a).cmp(&posix(b)));
            for path in files {
                let relative = path.strip_prefix(&base).unwrap_or(&path);
                let comps: Vec<String> = relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
                if comps.len() > 1 && comps[..comps.len() - 1].iter().any(|c| skip.contains(c.as_str())) {
                    continue;
                }
                let Ok(text) = read_utf8(&path) else { continue };
                let rel_to_root = rel_posix(&path, repo);
                for c in data_rx.captures_iter(&text) {
                    let key = c.get(1).map_or("", |m| m.as_str());
                    if key_rx.is_match(key) {
                        used.entry(key.to_string()).or_default().push(rel_to_root.clone());
                    }
                }
                for c in call_rx.captures_iter(&text) {
                    let key = c.get(1).map_or("", |m| m.as_str());
                    if key_rx.is_match(key) {
                        used.entry(key.to_string()).or_default().push(rel_to_root.clone());
                    }
                }
            }
        }
        for path in fragment_files(repo) {
            let Ok(text) = read_utf8(&path) else { continue };
            let text = strip_source_comments(&text);
            let rel_to_root = rel_posix(&path, repo);
            for c in fragment_data_rx.captures_iter(&text) {
                let key = c.get(1).map_or("", |m| m.as_str());
                if key_rx.is_match(key) {
                    used.entry(key.to_string()).or_default().push(rel_to_root.clone());
                }
            }
            for c in fragment_call_rx.captures_iter(&text) {
                let key = c.get(1).map_or("", |m| m.as_str());
                if key_rx.is_match(key) {
                    used.entry(key.to_string()).or_default().push(rel_to_root.clone());
                }
            }
            for c in fragment_keyed_rx.captures_iter(&text) {
                let key = c.get(1).map_or("", |m| m.as_str());
                if key_rx.is_match(key) {
                    used.entry(key.to_string()).or_default().push(rel_to_root.clone());
                }
            }
            for c in fragment_message_rx.captures_iter(&text) {
                for index in [1usize, 2usize] {
                    if let Some(m) = c.get(index) {
                        let key = m.as_str();
                        if key_rx.is_match(key) {
                            used.entry(key.to_string()).or_default().push(rel_to_root.clone());
                        }
                    }
                }
            }
        }
        Ok(used)
    }

    fn placeholders(value: &str) -> Vec<String> {
        let Ok(rx) = re(r"\{\s*\$([A-Za-z0-9_]+)\s*\}") else { return Vec::new() };
        let set: BTreeSet<String> = rx.captures_iter(value).map(|c| c.get(1).map_or("", |m| m.as_str()).to_string()).collect();
        set.into_iter().collect()
    }

    fn app_scope(relative: &str) -> String {
        let mut parts: Vec<&str> = relative.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 && parts[0] == "botui" && parts[1] == "ui" {
            parts = parts[2..].to_vec();
        }
        if parts.first() == Some(&"suite") && parts.len() > 1 {
            return format!("suite/{}", parts[1]);
        }
        parts.first().map_or(".".to_string(), |p| (*p).to_string())
    }

    fn app_local_keys_in(repo: &Path, scope: &str, cache: &mut HashMap<String, BTreeSet<String>>) -> R<BTreeSet<String>> {
        if let Some(keys) = cache.get(scope) { return Ok(keys.clone()); }
        let mut keys = BTreeSet::new();
        let base = repo.join("botui/ui").join(scope);
        if base.exists() {
            let dict_rx = re(r#"(?:["']([A-Za-z0-9_.-]+)["']|\b([A-Za-z_][A-Za-z0-9_.-]*))\s*:\s*["'`]"#)?;
            let mut files: Vec<PathBuf> = walk(&base).into_iter().filter(|p| matches!(p.extension().and_then(|s| s.to_str()), Some("html") | Some("js"))).collect();
            files.sort_by(|a, b| posix(a).cmp(&posix(b)));
            for path in files {
                if path.components().any(|c| c.as_os_str().to_string_lossy() == "vendor") { continue; }
                let Ok(text) = read_utf8(&path) else { continue };
                for c in dict_rx.captures_iter(&text) {
                    if let Some(m) = c.get(1).or_else(|| c.get(2)) {
                        keys.insert(m.as_str().to_string());
                    }
                }
            }
        }
        cache.insert(scope.to_string(), keys.clone());
        Ok(keys)
    }

    #[derive(Clone)]
    struct Violation {
        kind: String,
        key: String,
        location: String,
        detail: String,
    }

    fn py_tuple(items: &[String]) -> String {
        if items.is_empty() { return "()".to_string(); }
        let joined = items.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", ");
        if items.len() == 1 { format!("({joined},)") } else { format!("({joined})") }
    }

    fn fragment_pt_findings(repo: &Path) -> R<Vec<(String, String, String)>> {
        let pt_rx = fragment_pt_regex()?;
        let mut found = Vec::new();
        for path in fragment_files(repo) {
            let Ok(text) = read_utf8(&path) else { continue };
            let stripped = strip_source_comments(&text);
            let rel = rel_posix(&path, repo);
            for (index, line) in stripped.lines().enumerate() {
                if let Some(matched) = pt_rx.find(line) {
                    let excerpt: String = line.trim().chars().take(120).collect();
                    found.push((
                        rel.clone(),
                        matched.as_str().to_string(),
                        format!("line {}: {excerpt}", index + 1),
                    ));
                }
            }
        }
        Ok(found)
    }

    fn lint() -> R<Vec<Violation>> { lint_in(&root()) }

    fn lint_in(repo: &Path) -> R<Vec<Violation>> {
        let catalog = load_catalog_in(repo)?;
        let key_rx = key_regex()?;
        let mut violations: Vec<Violation> = Vec::new();
        let mut add = |kind: &str, key: &str, location: &str, detail: &str| {
            violations.push(Violation { kind: kind.to_string(), key: key.to_string(), location: location.to_string(), detail: detail.to_string() });
        };
        for (locale, entries) in &catalog {
            for (key, definitions) in entries {
                let Some(first) = definitions.first() else { continue };
                if !key_rx.is_match(key) { add("BAD_KEY", key, &first.path, locale); }
                if key.starts_with("auto-") { add("AUTO_KEY", key, &first.path, locale); }
                if definitions.len() > 1 {
                    let values: BTreeSet<&str> = definitions.iter().map(|d| d.value.as_str()).collect();
                    let kind = if values.len() > 1 { "CONFLICT" } else { "DUPLICATE" };
                    let where_str = definitions.iter().map(|d| format!("{}:{}", d.path, d.line)).collect::<Vec<_>>().join(", ");
                    add(kind, key, &where_str, locale);
                }
                if !braces_balanced(&first.value) { add("UNBALANCED", key, &format!("{}:{}", first.path, first.line), locale); }
                if !plural_has_other(&first.value) { add("PLURAL_NO_OTHER", key, &format!("{}:{}", first.path, first.line), locale); }
            }
        }
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
        for app in APPS {
            for literal in scan_app_in(repo, app) {
                let fingerprint_key = (literal.text.clone(), literal.path.clone());
                if seen.contains(&fingerprint_key) { continue; }
                seen.insert(fingerprint_key);
                add("HARDCODED", &literal.text, &literal.path, &format!("{app} {}", literal.tag));
            }
        }
        for (location, key, detail) in fragment_pt_findings(repo)? {
            add("HARDCODED_PT", &key, &location, &detail);
        }
        let empty: BTreeMap<String, Vec<FtlDef>> = BTreeMap::new();
        let english = catalog.get("en").unwrap_or(&empty);
        let mut cache = HashMap::new();
        let used = used_keys_in(repo)?;
        for (key, paths) in &used {
            if english.contains_key(key) { continue; }
            let mut silenced = false;
            for path in paths {
                let scope = app_scope(path);
                if app_local_keys_in(repo, &scope, &mut cache)?.contains(key) { silenced = true; break; }
            }
            if silenced { continue; }
            let mut sorted = paths.clone();
            sorted.sort();
            let uniq: BTreeSet<&String> = paths.iter().collect();
            add("MISSING", key, sorted.first().map_or("", |s| s.as_str()), &format!("used in {} file(s)", uniq.len()));
        }
        for (key, defs) in english {
            let Some(first) = defs.first() else { continue };
            let reference = placeholders(&first.value);
            for (locale, entries) in &catalog {
                if locale == "en" { continue; }
                let Some(defs2) = entries.get(key) else { continue };
                let Some(def) = defs2.first() else { continue };
                let current = placeholders(&def.value);
                if current != reference {
                    add("PLACEHOLDER_MISMATCH", key, &format!("{}:{}", def.path, def.line), &format!("{locale}: {} != en {}", py_tuple(&current), py_tuple(&reference)));
                }
            }
        }
        violations.sort_by(|a, b| (a.kind.as_str(), a.key.as_str(), a.location.as_str()).cmp(&(b.kind.as_str(), b.key.as_str(), b.location.as_str())));
        Ok(violations)
    }

    fn fingerprint(v: &Violation) -> String {
        format!("{}|{}|{}", v.kind, v.key, v.location)
    }

    pub fn i18n_lint(args: &[String]) -> i32 {
        let mut check = false;
        let mut json_flag = false;
        let mut self_test_flag = false;
        let mut baseline_arg: Option<String> = None;
        let mut write_baseline: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--check" => check = true,
                "--json" => json_flag = true,
                "--self-test" => self_test_flag = true,
                "--baseline" => {
                    i += 1;
                    if i >= args.len() { return arg_error("i18n_lint", "--baseline expects a value"); }
                    baseline_arg = Some(args[i].clone());
                }
                "--write-baseline" => {
                    i += 1;
                    if i >= args.len() { return arg_error("i18n_lint", "--write-baseline expects a value"); }
                    write_baseline = Some(args[i].clone());
                }
                _ => {
                    if let Some(v) = a.strip_prefix("--baseline=") { baseline_arg = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--write-baseline=") { write_baseline = Some(v.to_string()); }
                    else { return arg_error("i18n_lint", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        if self_test_flag {
            // Equivalent to gate_selftests i18n-lint: baseline is non-empty and
            // an empty baseline reports new violations, while the real one is clean.
            let baseline = baseline_arg.clone().unwrap_or_else(|| root().join(".github/i18n-baseline.json").to_string_lossy().into_owned());
            let violations = match lint() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 2; } };
            let real = match read_utf8(Path::new(&baseline)) { Ok(t) => parse_json(&t).ok(), Err(_) => None };
            let recorded = real.and_then(|v| v.get("fingerprints").and_then(|f| f.as_arr()).map(|a| a.len())).unwrap_or(0);
            if recorded == 0 {
                eprintln!("self-test: the committed baseline is empty; the gate cannot be proven");
                return 1;
            }
            if violations.is_empty() {
                eprintln!("self-test: expected new violations with an empty baseline");
                return 1;
            }
            return 0;
        }
        let violations = match lint() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
        if let Some(path) = write_baseline {
            let mut fps: Vec<String> = violations.iter().map(fingerprint).collect();
            fps.sort();
            let payload = JVal::Obj(vec![
                ("comment".to_string(), JVal::s("Current i18n violations. The list may only shrink; fix and regenerate.")),
                ("fingerprints".to_string(), JVal::Arr(fps.into_iter().map(JVal::Str).collect())),
            ]);
            if let Err(e) = write_file(Path::new(&path), &format!("{}\n", json_to_string(&payload, Some(1), true, false))) {
                eprintln!("{e}");
                return 1;
            }
            println!("wrote {} fingerprints to {path}", violations.len());
            return 0;
        }
        let baseline_path = baseline_arg.map(PathBuf::from).unwrap_or_else(|| root().join(".github/i18n-baseline.json"));
        let mut baseline: BTreeSet<String> = BTreeSet::new();
        if baseline_path.exists() {
            if let Ok(text) = read_utf8(&baseline_path) {
                if let Ok(v) = parse_json(&text) {
                    if let Some(arr) = v.get("fingerprints").and_then(|f| f.as_arr()) {
                        for item in arr {
                            if let Some(s) = item.as_str() { baseline.insert(s.to_string()); }
                        }
                    }
                }
            }
        }
        let new: Vec<&Violation> = violations.iter().filter(|v| !baseline.contains(&fingerprint(v))).collect();
        let current_fps: BTreeSet<String> = violations.iter().map(fingerprint).collect();
        let fixed: Vec<String> = baseline.difference(&current_fps).cloned().collect();
        if json_flag {
            let new_vals: Vec<JVal> = new.iter().map(|v| violation_json(v)).collect();
            let fixed_vals: Vec<JVal> = fixed.iter().map(|s| JVal::s(s)).collect();
            let payload = JVal::Obj(vec![
                ("violations".to_string(), JVal::Arr(violations.iter().map(|v| violation_json(v)).collect())),
                ("new".to_string(), JVal::Arr(new_vals)),
                ("fixed".to_string(), JVal::Arr(fixed_vals)),
            ]);
            println!("{}", json_to_string(&payload, Some(1), true, false));
        } else {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for v in &violations { *counts.entry(v.kind.clone()).or_insert(0) += 1; }
            for (kind, count) in counts { println!("{kind}: {count}"); }
            for v in new.iter().take(200) {
                println!("NEW {} {} @ {} {}", v.kind, v.key, v.location, v.detail);
            }
            if new.len() > 200 {
                println!("... {} more new violations", new.len() - 200);
            }
            if !fixed.is_empty() {
                println!("fixed since baseline: {} (regenerate the baseline)", fixed.len());
            }
        }
        if check && !new.is_empty() {
            eprintln!("i18n gate: {} new violation(s)", new.len());
            return 1;
        }
        0
    }

    fn violation_json(v: &Violation) -> JVal {
        JVal::Obj(vec![
            ("kind".to_string(), JVal::s(&v.kind)),
            ("key".to_string(), JVal::s(&v.key)),
            ("location".to_string(), JVal::s(&v.location)),
            ("detail".to_string(), JVal::s(&v.detail)),
        ])
    }

    // ── extract ──
    pub fn i18n_extract(args: &[String]) -> i32 {
        let mut locale: Option<String> = None;
        let mut format = "json".to_string();
        let mut output: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--locale" | "--format" | "--output" => {
                    i += 1;
                    if i >= args.len() { return arg_error("i18n_extract", &format!("{a} expects a value")); }
                    match a {
                        "--locale" => locale = Some(args[i].clone()),
                        "--format" => format = args[i].clone(),
                        _ => output = Some(args[i].clone()),
                    }
                }
                _ => {
                    if let Some(v) = a.strip_prefix("--locale=") { locale = Some(v.to_string()); }
                    else if let Some(v) = a.strip_prefix("--format=") { format = v.to_string(); }
                    else if let Some(v) = a.strip_prefix("--output=") { output = Some(v.to_string()); }
                    else { return arg_error("i18n_extract", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        let Some(locale) = locale else { return arg_error("i18n_extract", "the following arguments are required: --locale"); };
        if !matches!(format.as_str(), "json" | "csv") {
            return arg_error("i18n_extract", &format!("argument --format: invalid choice: {format}"));
        }
        let catalog = match load_catalog() { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 1; } };
        let empty: BTreeMap<String, Vec<FtlDef>> = BTreeMap::new();
        let english = catalog.get("en").unwrap_or(&empty);
        let target = catalog.get(&locale).unwrap_or(&empty);
        let mut rows: Vec<JVal> = Vec::new();
        for (key, defs) in english {
            let Some(source_def) = defs.first() else { continue };
            let source = source_def.value.clone();
            let current = target.get(key).and_then(|d| d.first());
            let status = match current {
                None => "missing",
                Some(c) => if placeholders(&c.value) != placeholders(&source) { "placeholder-mismatch" } else { continue },
            };
            let current_value = current.map_or(String::new(), |c| c.value.clone());
            let ph = placeholders(&source).join(", ");
            rows.push(JVal::Obj(vec![
                ("key".to_string(), JVal::s(key)),
                ("status".to_string(), JVal::s(status)),
                ("source".to_string(), JVal::s(&source)),
                ("placeholders".to_string(), JVal::s(&ph)),
                ("plural".to_string(), JVal::s(if source.contains("->") { "yes" } else { "no" })),
                ("current".to_string(), JVal::s(&current_value)),
            ]));
        }
        let payload = if format == "csv" {
            let fields = ["key", "status", "source", "placeholders", "plural", "current"];
            let mut out = String::new();
            let header = fields.join(",");
            out.push_str(&header);
            out.push_str("\r\n");
            for row in &rows {
                let mut cells = Vec::new();
                for f in fields {
                    let value = row.get(f).and_then(|v| v.as_str()).unwrap_or("");
                    let needs_quote = value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r');
                    if needs_quote {
                        cells.push(format!("\"{}\"", value.replace('"', "\"\"")));
                    } else {
                        cells.push(value.to_string());
                    }
                }
                out.push_str(&cells.join(","));
                out.push_str("\r\n");
            }
            out
        } else {
            let payload = JVal::Obj(vec![
                ("locale".to_string(), JVal::s(&locale)),
                ("rows".to_string(), JVal::Arr(rows.clone())),
            ]);
            format!("{}\n", json_to_string(&payload, Some(1), false, false))
        };
        if let Some(out_path) = output {
            if let Err(e) = write_file(Path::new(&out_path), &payload) { eprintln!("{e}"); return 1; }
            println!("wrote {} row(s) for {locale} to {out_path}", rows.len());
        } else {
            let _ = io::stdout().write_all(payload.as_bytes());
        }
        0
    }

    // ── report ──
    pub fn i18n_report(args: &[String]) -> i32 {
        let mut json_flag = false;
        let mut app_filter: Option<String> = None;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--json" => json_flag = true,
                "--app" => {
                    i += 1;
                    if i >= args.len() { return arg_error("i18n_report", "--app expects a value"); }
                    app_filter = Some(args[i].clone());
                }
                _ => {
                    if let Some(v) = a.strip_prefix("--app=") { app_filter = Some(v.to_string()); }
                    else { return arg_error("i18n_report", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        let catalog = match load_catalog() { Ok(c) => c, Err(e) => { eprintln!("{e}"); return 1; } };
        let empty: BTreeMap<String, Vec<FtlDef>> = BTreeMap::new();
        let english = catalog.get("en").unwrap_or(&empty);
        let mut locales: Vec<JVal> = Vec::new();
        for (locale, entries) in &catalog {
            let missing = english.keys().filter(|k| !entries.contains_key(*k)).count();
            let duplicates = entries.values().filter(|d| d.len() > 1).count();
            let plurals = entries.values().filter(|d| d.first().is_some_and(|x| x.value.contains("->"))).count();
            locales.push(JVal::Obj(vec![
                ("locale".to_string(), JVal::s(locale)),
                ("keys".to_string(), JVal::Num(entries.len().to_string())),
                ("missing_vs_en".to_string(), JVal::Num(missing.to_string())),
                ("duplicates".to_string(), JVal::Num(duplicates.to_string())),
                ("plural_blocks".to_string(), JVal::Num(plurals.to_string())),
            ]));
        }
        let used = match used_keys() { Ok(u) => u, Err(e) => { eprintln!("{e}"); return 1; } };
        let mut per_app: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for (key, paths) in &used {
            let app = paths.first().map_or("shell".to_string(), |p| {
                if let Some(idx) = p.find("botui/ui/suite/") {
                    let rest = &p[idx + "botui/ui/suite/".len()..];
                    return rest.split('/').next().unwrap_or("").to_string();
                }
                if p.contains("botui/ui/login") { return "login".to_string(); }
                if p.contains("botui/ui/cloud") { return "cloud".to_string(); }
                if p.contains("botui/ui/wizard") { return "wizard".to_string(); }
                "shell".to_string()
            });
            let entry = per_app.entry(app).or_insert((0, 0));
            entry.0 += 1;
            if !english.contains_key(key) { entry.1 += 1; }
        }
        let mut apps: Vec<(String, usize, usize)> = per_app.into_iter().map(|(a, (u, m))| (a, u, m)).collect();
        if let Some(filter) = app_filter { apps.retain(|(a, _, _)| a == &filter); }
        if json_flag {
            let payload = JVal::Obj(vec![
                ("locales".to_string(), JVal::Arr(locales)),
                ("apps".to_string(), JVal::Arr(apps.iter().map(|(a, u, m)| JVal::Obj(vec![
                    ("app".to_string(), JVal::s(a)),
                    ("used".to_string(), JVal::Num(u.to_string())),
                    ("missing".to_string(), JVal::Num(m.to_string())),
                ])).collect())),
            ]);
            println!("{}", json_to_string(&payload, Some(1), true, false));
            return 0;
        }
        println!("Locale coverage");
        println!("{:<8} {:>6} {:>8} {:>6} {:>8}", "locale", "keys", "missing", "dupes", "plurals");
        for row in &locales {
            println!(
                "{:<8} {:>6} {:>8} {:>6} {:>8}",
                row.get("locale").and_then(|v| v.as_str()).unwrap_or(""),
                row.get("keys").and_then(|v| v.as_i64()).unwrap_or(0),
                row.get("missing_vs_en").and_then(|v| v.as_i64()).unwrap_or(0),
                row.get("duplicates").and_then(|v| v.as_i64()).unwrap_or(0),
                row.get("plural_blocks").and_then(|v| v.as_i64()).unwrap_or(0),
            );
        }
        println!("\nApp coverage (keys requested by the UI)");
        println!("{:<20} {:>6} {:>8}", "app", "used", "missing");
        for (app, used_n, missing) in &apps {
            println!("{:<20} {:>6} {:>8}", app, used_n, missing);
        }
        0
    }

    // ── pseudo ──
    fn elongate(text: &str) -> String {
        let place = match re(r"\{[^{}]*\}") { Ok(r) => r, Err(_) => return text.to_string() };
        let mut parts = String::new();
        let mut last = 0usize;
        for m in place.find_iter(text) {
            parts.push_str(&text[last..m.start()].chars().map(|ch| if "aeiouAEIOU".contains(ch) { let mut s = String::new(); s.push(ch); s.push(ch); s } else { ch.to_string() }).collect::<String>());
            parts.push_str(m.as_str());
            last = m.end();
        }
        parts.push_str(&text[last..].chars().map(|ch| if "aeiouAEIOU".contains(ch) { let mut s = String::new(); s.push(ch); s.push(ch); s } else { ch.to_string() }).collect::<String>());
        parts
    }

    fn pseudo_value(value: &str) -> String {
        let stripped = value.trim();
        if stripped.is_empty() { return value.to_string(); }
        if stripped.contains("->") {
            return value.lines().collect::<Vec<_>>().join("\n");
        }
        format!("⟦{}⟧", elongate(value))
    }

    fn transform_source(source: &str) -> String {
        let rx = match re(r"^([A-Za-z0-9_.-]+)\s*=\s*(.*)$") { Ok(r) => r, Err(_) => return source.to_string() };
        let mut out = Vec::new();
        for line in source.lines() {
            if let Some(c) = rx.captures(line) {
                let key = c.get(1).map_or("", |m| m.as_str());
                let value = c.get(2).map_or("", |m| m.as_str());
                if value.contains("->") {
                    out.push(format!("{key} = {value}"));
                } else {
                    out.push(format!("{key} = {}", pseudo_value(value)));
                }
            } else {
                out.push(line.to_string());
            }
        }
        format!("{}\n", out.join("\n"))
    }

    fn transform_multiline(source: &str) -> String {
        let mut out = Vec::new();
        let mut in_block = false;
        for line in source.lines() {
            let stripped = line.trim();
            if stripped.ends_with("->") {
                in_block = true;
                out.push(line.to_string());
                continue;
            }
            if in_block && stripped == "}" {
                in_block = false;
                out.push(line.to_string());
                continue;
            }
            if in_block && (stripped.starts_with('[') || stripped.starts_with("*[")) {
                if let Some(pos) = line.find(']') {
                    let label = &line[..pos];
                    let body = &line[pos + 1..];
                    if !body.trim().is_empty() {
                        out.push(format!("{label}]{}", pseudo_value(body)));
                    } else {
                        out.push(line.to_string());
                    }
                } else {
                    out.push(line.to_string());
                }
                continue;
            }
            out.push(line.to_string());
        }
        format!("{}\n", out.join("\n"))
    }

    fn pseudo_generate(out_dir: &Path) -> i32 {
        let en_dir = locales_dir().join("en");
        if !en_dir.is_dir() {
            eprintln!("missing catalogue: {}", en_dir.display());
            return 1;
        }
        if let Err(e) = fs::create_dir_all(out_dir) { eprintln!("{}: {e}", out_dir.display()); return 1; }
        let files = list_dir_files(&en_dir, ".ftl");
        if files.is_empty() {
            eprintln!("no .ftl files in {}", en_dir.display());
            return 1;
        }
        let key_rx = match re(r"(?m)^([A-Za-z0-9_.-]+)\s*=\s*(.*)$") { Ok(r) => r, Err(_) => return 1 };
        let mut total_keys = 0usize;
        for source in &files {
            let text = match read_utf8(source) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
            total_keys += key_rx.find_iter(&text).count();
            let transformed = transform_multiline(&transform_source(&text));
            let name = source.file_name().and_then(|s| s.to_str()).unwrap_or("out.ftl");
            if let Err(e) = write_file(&out_dir.join(name), &transformed) { eprintln!("{e}"); return 1; }
        }
        println!("pseudo-locale written to {} ({} files, {total_keys} keys)", out_dir.display(), files.len());
        0
    }

    fn make_temp(prefix: &str) -> R<PathBuf> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("{prefix}{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).map_err(err)?;
        Ok(dir)
    }

    pub fn i18n_pseudo(args: &[String]) -> i32 {
        let mut out_arg: Option<String> = None;
        let mut check = false;
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--check" => check = true,
                "--out" => {
                    i += 1;
                    if i >= args.len() { return arg_error("i18n_pseudo", "--out expects a value"); }
                    out_arg = Some(args[i].clone());
                }
                _ => {
                    if let Some(v) = a.strip_prefix("--out=") { out_arg = Some(v.to_string()); }
                    else { return arg_error("i18n_pseudo", &format!("unrecognized argument {a}")); }
                }
            }
            i += 1;
        }
        let out = out_arg.map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp/gb-i18n-pseudo"));
        if check {
            let tmp = match make_temp("i18n-pseudo-") { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
            let pseudo = tmp.join("pseudo");
            let code = pseudo_generate(&pseudo);
            let result = if code != 0 { code } else {
                let produced = list_dir_files(&pseudo, ".ftl");
                if produced.is_empty() {
                    eprintln!("pseudo-locale check: no files produced");
                    1
                } else if produced.iter().any(|p| read_utf8(p).map_or(false, |t| !t.contains('⟦'))) {
                    eprintln!("pseudo-locale check: a file has no transformed values");
                    1
                } else {
                    println!("pseudo-locale check: OK");
                    0
                }
            };
            let _ = fs::remove_dir_all(&tmp);
            return result;
        }
        pseudo_generate(&out)
    }

    // ── migrate auto keys ──
    const UI_ATTR_RE: &str = r#"data-i18n(?:-placeholder|-title|-aria-label|-document-title)?="([^"]+)""#;
    const UI_CALL_RE: &str = r#"(?:\bgbT|\btOr|\bt)\(\s*['"]([^'"]+)['"]"#;

    fn migrate_key_regex() -> R<Regex> { re(r"^([A-Za-z0-9][^=]*?) = (.*)$") }

    fn locale_files_migrate() -> Vec<PathBuf> {
        let locales = locales_dir();
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&locales) {
            let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort_by(|a, b| posix(a).cmp(&posix(b)));
            for d in dirs {
                for p in list_dir_files(&d, ".ftl") {
                    out.push(p);
                }
            }
        }
        out.sort_by(|a, b| posix(a).cmp(&posix(b)));
        out
    }

    fn ui_files_migrate() -> Vec<PathBuf> {
        let mut out = Vec::new();
        for p in walk(&ui_root()) {
            let ext = p.extension().and_then(|s| s.to_str());
            if matches!(ext, Some("html") | Some("js")) && !p.components().any(|c| c.as_os_str().to_string_lossy() == "vendor") {
                out.push(p);
            }
        }
        out.sort_by(|a, b| posix(a).cmp(&posix(b)));
        out
    }

    fn ui_references() -> R<BTreeMap<String, BTreeSet<String>>> {
        let attr_rx = re(UI_ATTR_RE)?;
        let call_rx = re(UI_CALL_RE)?;
        let mut refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for path in ui_files_migrate() {
            let text = read_ignore(&path)?;
            let rel = rel_posix(&path, &root());
            for c in attr_rx.captures_iter(&text) {
                refs.entry(c.get(1).map_or("", |m| m.as_str()).to_string()).or_default().insert(rel.clone());
            }
            for c in call_rx.captures_iter(&text) {
                refs.entry(c.get(1).map_or("", |m| m.as_str()).to_string()).or_default().insert(rel.clone());
            }
        }
        Ok(refs)
    }

    fn catalog_keys_migrate(locale: &str) -> R<BTreeSet<String>> {
        let rx = migrate_key_regex()?;
        let mut keys = BTreeSet::new();
        for path in list_dir_files(&locales_dir().join(locale), ".ftl") {
            let text = read_utf8(&path)?;
            for line in text.lines() {
                if let Some(c) = rx.captures(line) {
                    keys.insert(c.get(1).map_or("", |m| m.as_str()).trim().to_string());
                }
            }
        }
        Ok(keys)
    }

    fn rewrite_key(path: &Path, old: &str, new: &str) -> R<bool> {
        let rx = migrate_key_regex()?;
        let text = read_utf8(path)?;
        let mut lines: Vec<String> = text.split_inclusive('\n').map(|s| s.to_string()).collect();
        if !text.ends_with('\n') && lines.is_empty() && !text.is_empty() { lines.push(text.clone()); }
        let mut changed = false;
        for line in &mut lines {
            let no_nl = line.strip_suffix('\n').unwrap_or(line);
            if let Some(c) = rx.captures(no_nl) {
                if c.get(1).map_or("", |m| m.as_str()).trim() == old {
                    *line = line.replacen(format!("{old} =").as_str(), format!("{new} =").as_str(), 1);
                    changed = true;
                }
            }
        }
        if changed { write_file(path, &lines.join(""))?; }
        Ok(changed)
    }

    fn drop_key(path: &Path, key: &str) -> R<bool> {
        let rx = migrate_key_regex()?;
        let text = read_utf8(path)?;
        let lines: Vec<&str> = if text.is_empty() { Vec::new() } else { text.split_inclusive('\n').collect() };
        let mut out = String::new();
        let mut dropped = false;
        let mut skip = false;
        for line in lines {
            if skip {
                if line.starts_with(' ') || line.starts_with('\t') { continue; }
                skip = false;
            }
            let no_nl = line.strip_suffix('\n').unwrap_or(line);
            if let Some(c) = rx.captures(no_nl) {
                if c.get(1).map_or("", |m| m.as_str()).trim() == key {
                    dropped = true;
                    skip = true;
                    continue;
                }
            }
            out.push_str(line);
        }
        if dropped { write_file(path, &out)?; }
        Ok(dropped)
    }

    fn rename_references(files: &[PathBuf], old: &str, new: &str) -> R<Vec<String>> {
        let mut touched = Vec::new();
        let dq_old = format!("\"{old}\"");
        let sq_old = format!("'{old}'");
        let dq_new = format!("\"{new}\"");
        let sq_new = format!("'{new}'");
        for path in files {
            let text = read_ignore(path)?;
            if !text.contains(&dq_old) && !text.contains(&sq_old) { continue; }
            let updated = text.replace(&dq_old, &dq_new).replace(&sq_old, &sq_new);
            write_file(path, &updated)?;
            touched.push(rel_posix(path, &root()));
        }
        Ok(touched)
    }

    pub fn i18n_migrate_auto_keys(args: &[String]) -> i32 {
        let mut dry_run = false;
        for a in args {
            if a == "--dry-run" { dry_run = true; }
            else { return arg_error("i18n_migrate_auto_keys", &format!("unrecognized argument {a}")); }
        }
        let mut keys: BTreeSet<String> = BTreeSet::new();
        let locales = locales_dir();
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = fs::read_dir(&locales) {
            for e in rd.flatten() { if e.path().is_dir() { dirs.push(e.path()); } }
        }
        dirs.sort_by(|a, b| posix(a).cmp(&posix(b)));
        for d in dirs {
            let locale = d.file_name().and_then(|s| s.to_str()).unwrap_or("");
            match catalog_keys_migrate(locale) {
                Ok(k) => keys.extend(k),
                Err(e) => { eprintln!("{e}"); return 1; }
            }
        }
        let auto_keys: BTreeSet<String> = keys.into_iter().filter(|k| k.starts_with("auto-")).collect();
        if auto_keys.is_empty() {
            println!("nothing to migrate: no auto- keys left");
            return 0;
        }
        let refs = match ui_references() { Ok(r) => r, Err(e) => { eprintln!("{e}"); return 1; } };
        let referenced: BTreeSet<String> = auto_keys.iter().filter(|k| refs.contains_key(*k)).cloned().collect();
        let orphaned: BTreeSet<String> = auto_keys.iter().filter(|k| !refs.contains_key(*k)).cloned().collect();
        let renames: BTreeMap<String, String> = [("auto-rotate-2", "chat-projector-rotate")].into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let unmapped: BTreeSet<String> = referenced.iter().filter(|k| !renames.contains_key(*k)).cloned().collect();
        println!("auto- keys across all locales: {}", auto_keys.len());
        println!("  referenced by the UI: {}", referenced.len());
        println!("  orphaned (delete):    {}", orphaned.len());
        if !unmapped.is_empty() {
            for key in &unmapped {
                let paths: Vec<String> = refs.get(key).map(|s| s.iter().cloned().collect()).unwrap_or_default();
                let list = format!("[{}]", paths.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "));
                println!("  UNMAPPED, add it to RENAMES: {key} -> {list}");
            }
            return 1;
        }
        let files = locale_files_migrate();
        if dry_run {
            for (old, new) in &renames {
                if auto_keys.contains(old) {
                    println!("  rename {old} -> {new} in {} catalogs", files.len());
                }
            }
            println!("  delete {} orphaned keys from {} catalogs", orphaned.len(), files.len());
            return 0;
        }
        let sources = ui_files_migrate();
        for (old, new) in &renames {
            if !auto_keys.contains(old) { continue; }
            let touched = match rename_references(&sources, old, new) { Ok(t) => t, Err(e) => { eprintln!("{e}"); return 1; } };
            let mut renamed = 0usize;
            for path in &files {
                match rewrite_key(path, old, new) {
                    Ok(true) => renamed += 1,
                    Ok(false) => {}
                    Err(e) => { eprintln!("{e}"); return 1; }
                }
            }
            println!("  {old} -> {new}: {} UI files, {renamed} catalogs", touched.len());
        }
        let mut removed = 0usize;
        for path in &files {
            for key in &orphaned {
                match drop_key(path, key) {
                    Ok(true) => removed += 1,
                    Ok(false) => {}
                    Err(e) => { eprintln!("{e}"); return 1; }
                }
            }
        }
        println!("  deleted {removed} definitions");
        for path in &files {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with("ui-auto-") {
                let empty = read_utf8(path).map_or(false, |t| t.trim().is_empty());
                if empty {
                    let _ = fs::remove_file(path);
                    println!("  removed empty {}", rel_posix(path, &root()));
                }
            }
        }
        0
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn write_fixture(repo: &Path, rel: &str, text: &str) {
            let path = repo.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create fixture directory");
            }
            fs::write(&path, text).expect("write fixture file");
        }

    #[test]
    fn fragment_walker_reads_keys_and_skips_comments_and_tests() {
        let repo = make_temp("i18n-fragment-walker-").expect("temp dir");
        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/panels.rs",
            r##"// data-i18n="demo-commented"
pub fn panel() -> String { r#"<span data-i18n="demo-title">Title</span>"#.to_string() }
pub fn escaped() -> String { "<span data-i18n=\"demo-escaped\">Escaped</span>".to_string() }
pub fn helper() { let _ = i18n_span("demo-helper", "Helper"); }
"##,
        );
        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/shells_tests.rs",
            r##"pub fn test() { let _ = r#"<span data-i18n="demo-test-only">Test</span>"#; }
"##,
        );
        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/tests/fixture.rs",
            r##"pub fn fixture() { let _ = r#"<span data-i18n="demo-fixture-only">Fixture</span>"#; }
"##,
        );
        let used = used_keys_in(&repo).expect("used keys");
        assert!(used.contains_key("demo-title"), "static data-i18n key");
        assert!(used.contains_key("demo-escaped"), "escaped Rust string data-i18n key");
        assert!(used.contains_key("demo-helper"), "Rust helper key");
        assert!(!used.contains_key("demo-commented"), "comment key ignored");
        assert!(!used.contains_key("demo-test-only"), "test file ignored");
        assert!(!used.contains_key("demo-fixture-only"), "fixture file ignored");
        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn missing_key_and_portuguese_fail_while_clean_fragment_passes() {
        let repo = make_temp("i18n-fragment-lint-").expect("temp dir");
        write_fixture(
            &repo,
            "botlib/locales/en/demo.ftl",
            "demo-title = Title\ndemo-escaped = Escaped\ndemo-helper = Helper\n",
        );
        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/panel.rs",
            r##"// Salvar and data-i18n="demo-commented"
pub fn panel() -> String { r#"<span data-i18n="demo-title">Title</span>"#.to_string() }
pub fn escaped() -> String { "<span data-i18n=\"demo-escaped\">Escaped</span>".to_string() }
pub fn helper() { let _ = i18n_span("demo-helper", "Helper"); }
"##,
        );
        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/shells_tests.rs",
            r##"pub fn test() { let _ = r#"<span data-i18n="demo-test-only">Salvar</span>"#; }
"##,
        );
        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/i18n.rs",
            r##"const PT: &[(&str, &str)] = &[("demo.pt", "Salvar")];
"##,
        );
        let clean = lint_in(&repo).expect("clean lint");
        assert!(
            clean.is_empty(),
            "clean fixture must pass without violations, got {}",
            clean.len()
        );

        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/panel.rs",
            r##"pub fn panel() -> String { r#"<span data-i18n="demo-missing">Missing</span>"#.to_string() }
"##,
        );
        let missing = lint_in(&repo).expect("lint missing key");
        assert!(
            missing.iter().any(|v| {
                v.kind == "MISSING"
                    && v.key == "demo-missing"
                    && v.location.ends_with("ui_fragments/panel.rs")
            }),
            "missing data-i18n key must fail"
        );

        write_fixture(
            &repo,
            "botserver/crates/botdemo/src/ui_fragments/panel.rs",
            r##"pub fn panel() -> String { r#"<button>Salvar</button>"#.to_string() }
"##,
        );
        let hardcoded = lint_in(&repo).expect("lint hardcoded PT");
        assert!(
            hardcoded.iter().any(|v| {
                v.kind == "HARDCODED_PT"
                    && v.key == "Salvar"
                    && v.location.ends_with("ui_fragments/panel.rs")
            }),
            "hardcoded Portuguese fragment string must fail"
        );
        let _ = fs::remove_dir_all(&repo);
        }
    }

    pub fn i18n_scan(_args: &[String]) -> i32 { 0 }
}

// <<APPEND>>

fn noop(_args: &[String]) -> i32 { 0 }

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: content-tools <command> [args...]");
        return ExitCode::from(2);
    }
    let command = args[0].replace('-', "_");
    let rest = &args[1..];
    let code = match command.as_str() {
        "gen_api_reference" => api::gen_api_reference(rest),
        "gen_api_ws" => api::gen_api_ws(rest),
        "gen_basic_reference" => basic::gen_basic_reference(rest),
        "gen_catalogs" => catalog::gen_catalogs(rest),
        "gen_connector_catalog" => catalog::gen_connector_catalog(rest),
        "gen_integrity_dataset" => integrity::gen_integrity_dataset(rest),
        "gen_schema_reference" => schema::gen_schema_reference(rest),
        "gen_skills_catalog" => catalog::gen_skills_catalog(rest),
        "catalog_common" => noop(rest),
        "schema_parse" => schema::schema_parse(rest),
        "next_version" => release::next_version(rest),
        "release_version" => release::release_version(rest),
        "whats_new" => whats::whats_new(rest),
        "gblite_changelog" => gblite::gblite_changelog(rest),
        "bulletin_mirror" => bulletin::bulletin_mirror(rest),
        "i18n_extract" => i18n::i18n_extract(rest),
        "i18n_lint" => i18n::i18n_lint(rest),
        "i18n_migrate_auto_keys" => i18n::i18n_migrate_auto_keys(rest),
        "i18n_pseudo" => i18n::i18n_pseudo(rest),
        "i18n_report" => i18n::i18n_report(rest),
        "i18n_scan" => i18n::i18n_scan(rest),
        other => {
            eprintln!("content-tools: unknown command {other}");
            2
        }
    };
    ExitCode::from(code as u8)
}










