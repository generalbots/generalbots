//! Port of webtest-office-fidelity/02_zip.js (stored-ZIP + XML helpers).

use regex::Regex;
use std::collections::BTreeMap;

pub const LOCAL_SIG: u32 = 0x0403_4b50;
pub const CENTRAL_SIG: u32 = 0x0201_4b50;
pub const EOCD_SIG: u32 = 0x0605_4b50;

pub fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    let lo = match bytes.get(offset) {
        Some(value) => *value as u16,
        None => 0,
    };
    let hi = match bytes.get(offset + 1) {
        Some(value) => *value as u16,
        None => 0,
    };
    lo | (hi << 8)
}

pub fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    let b0 = match bytes.get(offset) {
        Some(value) => *value as u32,
        None => 0,
    };
    let b1 = match bytes.get(offset + 1) {
        Some(value) => *value as u32,
        None => 0,
    };
    let b2 = match bytes.get(offset + 2) {
        Some(value) => *value as u32,
        None => 0,
    };
    let b3 = match bytes.get(offset + 3) {
        Some(value) => *value as u32,
        None => 0,
    };
    b0 | (b1 << 8) | (b2 << 16) | (b3 << 24)
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = 0xedb8_8320u32 & (0u32.wrapping_sub(crc & 1));
            crc = (crc >> 1) ^ mask;
        }
    }
    crc ^ 0xffff_ffff
}

pub fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text.to_string(),
    }
}

pub fn decode_entities(text: &str) -> String {
    let numbered = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    let rx = match Regex::new(r"&#(\d+);") {
        Ok(rx) => rx,
        Err(_) => return numbered.replace("&amp;", "&"),
    };
    let expanded = rx.replace_all(&numbered, |caps: &regex::Captures<'_>| {
        let code = caps
            .get(1)
            .and_then(|m| m.as_str().parse::<u32>().ok());
        match code.and_then(char::from_u32) {
            Some(ch) => ch.to_string(),
            None => String::new(),
        }
    });
    expanded.replace("&amp;", "&")
}

pub fn normalize_text(text: &str) -> String {
    decode_entities(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: usize,
    pub max_total: usize,
    pub max_name: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 512,
            max_total: 16 * 1024 * 1024,
            max_name: 4096,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    pub files: BTreeMap<String, Vec<u8>>,
    pub names: Vec<String>,
    pub entries: usize,
    pub central_offset: usize,
    pub local_scan: bool,
}

fn slice(bytes: &[u8], start: usize, end: usize) -> &[u8] {
    match bytes.get(start..end) {
        Some(part) => part,
        None => &[],
    }
}

pub fn read_stored_zip(bytes: &[u8], limits: &Limits) -> Result<Archive, String> {
    if bytes.len() < 22 {
        return Err("not-a-zip:too-short".to_string());
    }
    if u32_at(bytes, 0) != LOCAL_SIG {
        return Err("not-a-zip:bad-local-signature".to_string());
    }
    let search_start = bytes.len().saturating_sub(65557);
    let mut eocd: Option<usize> = None;
    let mut i = bytes.len() - 22;
    loop {
        if u32_at(bytes, i) == EOCD_SIG {
            eocd = Some(i);
            break;
        }
        if i == search_start {
            break;
        }
        i -= 1;
    }
    let eocd = match eocd {
        Some(at) => at,
        None => return Err("bad-zip:no-eocd".to_string()),
    };
    let total = u16_at(bytes, eocd + 8) as usize;
    if total > limits.max_entries {
        return Err(format!("limit:too-many-entries:{total}"));
    }
    let central_size = u32_at(bytes, eocd + 12) as usize;
    let central_offset = u32_at(bytes, eocd + 16) as usize;
    if central_offset
        .checked_add(central_size)
        .map_or(true, |end| end > bytes.len())
    {
        return Err("bad-zip:central-out-of-range".to_string());
    }

    let mut files = BTreeMap::new();
    let mut names = Vec::new();
    let mut total_bytes = 0usize;
    let mut cursor = central_offset;
    for entry in 0..total {
        if u32_at(bytes, cursor) != CENTRAL_SIG {
            return Err(format!("bad-zip:central-signature@{entry}"));
        }
        let method = u16_at(bytes, cursor + 10);
        if method != 0 {
            return Err(format!("bad-zip:unsupported-compression:{method}"));
        }
        let expected_crc = u32_at(bytes, cursor + 16);
        let compressed = u32_at(bytes, cursor + 20) as usize;
        let uncompressed = u32_at(bytes, cursor + 24) as usize;
        let name_length = u16_at(bytes, cursor + 28) as usize;
        let extra_length = u16_at(bytes, cursor + 30) as usize;
        let comment_length = u16_at(bytes, cursor + 32) as usize;
        let local_offset = u32_at(bytes, cursor + 42) as usize;
        if name_length > limits.max_name {
            return Err("limit:name-too-long".to_string());
        }
        if compressed != uncompressed {
            return Err("bad-zip:size-mismatch".to_string());
        }
        total_bytes = total_bytes.saturating_add(uncompressed);
        if total_bytes > limits.max_total {
            return Err("limit:too-much-data".to_string());
        }
        if local_offset + 30 > bytes.len() {
            return Err("bad-zip:local-out-of-range".to_string());
        }
        if cursor + 46 + name_length > bytes.len() {
            return Err("bad-zip:central-overrun".to_string());
        }
        let name = decode(slice(bytes, cursor + 46, cursor + 46 + name_length));
        if name.starts_with('/') || name.contains("..") {
            return Err(format!("bad-zip:unsafe-name:{name}"));
        }
        if u32_at(bytes, local_offset) != LOCAL_SIG {
            return Err(format!("bad-zip:local-signature:{name}"));
        }
        let local_name_length = u16_at(bytes, local_offset + 26) as usize;
        let local_extra_length = u16_at(bytes, local_offset + 28) as usize;
        let data_start = local_offset + 30 + local_name_length + local_extra_length;
        if data_start
            .checked_add(compressed)
            .map_or(true, |end| end > bytes.len())
        {
            return Err(format!("bad-zip:data-out-of-range:{name}"));
        }
        let local_name = decode(slice(
            bytes,
            local_offset + 30,
            local_offset + 30 + local_name_length,
        ));
        if local_name != name {
            return Err(format!("bad-zip:name-mismatch:{name}"));
        }
        let data = slice(bytes, data_start, data_start + compressed);
        if crc32(data) != expected_crc {
            return Err(format!("bad-zip:crc:{name}"));
        }
        files.insert(name.clone(), data.to_vec());
        names.push(name);
        cursor += 46 + name_length + extra_length + comment_length;
        if cursor > bytes.len() {
            return Err("bad-zip:central-overrun".to_string());
        }
    }
    Ok(Archive {
        files,
        names,
        entries: total,
        central_offset,
        local_scan: false,
    })
}

pub fn read_stored_zip_local(bytes: &[u8], limits: &Limits) -> Result<Archive, String> {
    if bytes.len() < 30 {
        return Err("not-a-zip:too-short".to_string());
    }
    let mut files = BTreeMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut total_bytes = 0usize;
    let mut cursor = 0usize;
    while cursor + 30 <= bytes.len() {
        if u32_at(bytes, cursor) != LOCAL_SIG {
            break;
        }
        let method = u16_at(bytes, cursor + 8);
        if method != 0 {
            return Err(format!("bad-zip:unsupported-compression:{method}"));
        }
        let expected_crc = u32_at(bytes, cursor + 14);
        let size = u32_at(bytes, cursor + 18) as usize;
        let name_length = u16_at(bytes, cursor + 26) as usize;
        let extra_length = u16_at(bytes, cursor + 28) as usize;
        if name_length > limits.max_name {
            return Err("limit:name-too-long".to_string());
        }
        if names.len() >= limits.max_entries {
            return Err("limit:too-many-entries".to_string());
        }
        total_bytes = total_bytes.saturating_add(size);
        if total_bytes > limits.max_total {
            return Err("limit:too-much-data".to_string());
        }
        let name = decode(slice(bytes, cursor + 30, cursor + 30 + name_length));
        if name.is_empty() {
            return Err("bad-zip:empty-name".to_string());
        }
        if name.starts_with('/') || name.contains("..") {
            return Err(format!("bad-zip:unsafe-name:{name}"));
        }
        let data_start = cursor + 30 + name_length + extra_length;
        if data_start
            .checked_add(size)
            .map_or(true, |end| end > bytes.len())
        {
            return Err(format!("bad-zip:data-out-of-range:{name}"));
        }
        let data = slice(bytes, data_start, data_start + size);
        if crc32(data) != expected_crc {
            return Err(format!("bad-zip:crc:{name}"));
        }
        files.insert(name.clone(), data.to_vec());
        names.push(name);
        cursor = data_start + size;
    }
    if names.is_empty() {
        return Err("not-a-zip:no-local-entries".to_string());
    }
    Ok(Archive {
        entries: names.len(),
        files,
        names,
        central_offset: 0,
        local_scan: true,
    })
}

pub fn read_xml(files: &BTreeMap<String, Vec<u8>>, name: &str) -> Option<String> {
    files.get(name).map(|bytes| decode(bytes))
}

pub fn count_tag(xml: &str, local: &str) -> usize {
    let pattern = format!(
        r"<(?:[A-Za-z_][\w.-]*:)?{}(?=[\s/>])",
        regex::escape(local)
    );
    match Regex::new(&pattern) {
        Ok(rx) => rx.find_iter(xml).count(),
        Err(_) => 0,
    }
}

pub fn count_attr(xml: &str, attr: &str, value: &str) -> usize {
    let pattern = format!(
        r#"<[^>]*?\b(?:[A-Za-z_][\w.-]*:)?{}\s*=\s*["']{}["'][^>]*>"#,
        regex::escape(attr),
        regex::escape(value)
    );
    match Regex::new(&pattern) {
        Ok(rx) => rx.find_iter(xml).count(),
        Err(_) => 0,
    }
}

pub fn text_of(parts: &[String]) -> String {
    let pattern = r"(?s)<(?:[A-Za-z_][\w.-]*:)?t(?:\s[^>]*)?>(.*?)</(?:[A-Za-z_][\w.-]*:)?t>";
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(_) => return String::new(),
    };
    let mut chunks: Vec<String> = Vec::new();
    for xml in parts {
        for caps in rx.captures_iter(xml) {
            if let Some(text) = caps.get(1) {
                chunks.push(text.as_str().to_string());
            }
        }
    }
    normalize_text(&chunks.join(" "))
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Builds a store-only ZIP archive with a central directory (makeZipStored).
pub fn make_stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    struct Entry {
        name: Vec<u8>,
        crc: u32,
        size: u32,
        offset: u32,
    }
    let mut out = Vec::new();
    let mut entries = Vec::new();
    for &(name, data) in files {
        let name_bytes = name.as_bytes().to_vec();
        let crc = crc32(data);
        let size = data.len() as u32;
        let offset = out.len() as u32;
        push_u32(&mut out, LOCAL_SIG);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, crc);
        push_u32(&mut out, size);
        push_u32(&mut out, size);
        push_u16(&mut out, name_bytes.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(&name_bytes);
        out.extend_from_slice(data);
        entries.push(Entry {
            name: name_bytes,
            crc,
            size,
            offset,
        });
    }
    let central_offset = out.len() as u32;
    for entry in &entries {
        push_u32(&mut out, CENTRAL_SIG);
        push_u16(&mut out, 20);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, entry.crc);
        push_u32(&mut out, entry.size);
        push_u32(&mut out, entry.size);
        push_u16(&mut out, entry.name.len() as u16);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, 0);
        push_u32(&mut out, entry.offset);
        out.extend_from_slice(&entry.name);
    }
    let central_size = out.len() as u32 - central_offset;
    push_u32(&mut out, EOCD_SIG);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, entries.len() as u16);
    push_u16(&mut out, entries.len() as u16);
    push_u32(&mut out, central_size);
    push_u32(&mut out, central_offset);
    push_u16(&mut out, 0);
    out
}

