use regex::Regex;
use std::collections::BTreeMap;

pub const LOCAL_SIG: u32 = 0x0403_4b50;
pub const CENTRAL_SIG: u32 = 0x0201_4b50;
pub const EOCD_SIG: u32 = 0x0605_4b50;

const DOS_TIME: u16 = 0x6000;
const DOS_DATE: u16 = 0x5c2f;

#[derive(Clone, Debug)]
pub struct Archive {
    pub files: BTreeMap<String, Vec<u8>>,
    pub names: Vec<String>,
    pub entries: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct ZipOptions {
    pub max_entries: usize,
    pub max_total_bytes: usize,
    pub max_name_bytes: usize,
}

impl Default for ZipOptions {
    fn default() -> Self {
        Self {
            max_entries: 512,
            max_total_bytes: 16 * 1024 * 1024,
            max_name_bytes: 4096,
        }
    }
}

pub fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    let low = match bytes.get(offset) {
        Some(byte) => *byte,
        None => 0,
    };
    let high = match bytes.get(offset + 1) {
        Some(byte) => *byte,
        None => 0,
    };
    u16::from_le_bytes([low, high])
}

pub fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    let mut buf = [0u8; 4];
    for (index, slot) in buf.iter_mut().enumerate() {
        if let Some(byte) = bytes.get(offset + index) {
            *slot = *byte;
        }
    }
    u32::from_le_bytes(buf)
}

pub fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    let encoded = value.to_le_bytes();
    if let Some(slot) = bytes.get_mut(offset) {
        *slot = encoded[0];
    }
    if let Some(slot) = bytes.get_mut(offset + 1) {
        *slot = encoded[1];
    }
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc ^ 0xffff_ffff
}

pub fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes).to_string();
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

fn slice_clamped(bytes: &[u8], start: usize, end: usize) -> &[u8] {
    let len = bytes.len();
    let from = start.min(len);
    let to = end.min(len);
    if from >= to {
        &[]
    } else {
        &bytes[from..to]
    }
}

pub fn make_zip_stored(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut local_all: Vec<u8> = Vec::new();
    let mut central_all: Vec<u8> = Vec::new();
    let count = files.len() as u16;
    for (name, data) in files {
        let crc = crc32(data);
        let name_bytes = name.as_bytes();
        let local_offset = local_all.len() as u32;

        let mut local = Vec::with_capacity(30 + name_bytes.len());
        push_u32(&mut local, LOCAL_SIG);
        push_u16(&mut local, 20);
        push_u16(&mut local, 0);
        push_u16(&mut local, 0);
        push_u16(&mut local, DOS_TIME);
        push_u16(&mut local, DOS_DATE);
        push_u32(&mut local, crc);
        push_u32(&mut local, data.len() as u32);
        push_u32(&mut local, data.len() as u32);
        push_u16(&mut local, name_bytes.len() as u16);
        push_u16(&mut local, 0);
        local.extend_from_slice(name_bytes);
        local_all.extend_from_slice(&local);
        local_all.extend_from_slice(data);

        let mut central = Vec::with_capacity(46 + name_bytes.len());
        push_u32(&mut central, CENTRAL_SIG);
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, DOS_TIME);
        push_u16(&mut central, DOS_DATE);
        push_u32(&mut central, crc);
        push_u32(&mut central, data.len() as u32);
        push_u32(&mut central, data.len() as u32);
        push_u16(&mut central, name_bytes.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, local_offset);
        central.extend_from_slice(name_bytes);
        central_all.extend_from_slice(&central);
    }

    let central_start = local_all.len() as u32;
    let central_size = central_all.len() as u32;
    let mut out = local_all;
    out.extend_from_slice(&central_all);
    push_u32(&mut out, EOCD_SIG);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, count);
    push_u16(&mut out, count);
    push_u32(&mut out, central_size);
    push_u32(&mut out, central_start);
    push_u16(&mut out, 0);
    out
}

pub fn read_stored_zip_local(
    bytes: &[u8],
    options: &ZipOptions,
) -> Result<Archive, String> {
    if bytes.len() < 30 {
        return Err("not-a-zip:too-short".to_string());
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut total_bytes: usize = 0;
    let mut cursor: usize = 0;
    while cursor + 30 <= bytes.len() {
        if read_u32(bytes, cursor) != LOCAL_SIG {
            break;
        }
        let method = read_u16(bytes, cursor + 8);
        if method != 0 {
            return Err(format!("bad-zip:unsupported-compression:{method}"));
        }
        let expected_crc = read_u32(bytes, cursor + 14);
        let size = read_u32(bytes, cursor + 18) as usize;
        let name_length = read_u16(bytes, cursor + 26) as usize;
        let extra_length = read_u16(bytes, cursor + 28) as usize;
        if name_length > options.max_name_bytes {
            return Err("limit:name-too-long".to_string());
        }
        if names.len() >= options.max_entries {
            return Err("limit:too-many-entries".to_string());
        }
        total_bytes = total_bytes.saturating_add(size);
        if total_bytes > options.max_total_bytes {
            return Err("limit:too-much-data".to_string());
        }
        let name = decode(slice_clamped(
            bytes,
            cursor + 30,
            cursor + 30 + name_length,
        ));
        if name.is_empty() {
            return Err("bad-zip:empty-name".to_string());
        }
        if name.starts_with('/') || name.contains("..") {
            return Err(format!("bad-zip:unsafe-name:{name}"));
        }
        let data_start = cursor + 30 + name_length + extra_length;
        if data_start.saturating_add(size) > bytes.len() {
            return Err(format!("bad-zip:data-out-of-range:{name}"));
        }
        let data = slice_clamped(bytes, data_start, data_start + size);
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
    let entries = names.len();
    Ok(Archive {
        files,
        names,
        entries,
    })
}

pub fn read_stored_zip(bytes: &[u8], options: &ZipOptions) -> Result<Archive, String> {
    if bytes.len() < 22 {
        return Err("not-a-zip:too-short".to_string());
    }
    if read_u32(bytes, 0) != LOCAL_SIG {
        return Err("not-a-zip:bad-local-signature".to_string());
    }
    let search_start = bytes.len().saturating_sub(65557);
    let mut eocd: Option<usize> = None;
    let mut index = bytes.len() - 22;
    loop {
        if read_u32(bytes, index) == EOCD_SIG {
            eocd = Some(index);
            break;
        }
        if index == search_start {
            break;
        }
        index -= 1;
    }
    let eocd = match eocd {
        Some(at) => at,
        None => return Err("bad-zip:no-eocd".to_string()),
    };
    let total = read_u16(bytes, eocd + 8) as usize;
    if total > options.max_entries {
        return Err(format!("limit:too-many-entries:{total}"));
    }
    let central_size = read_u32(bytes, eocd + 12) as usize;
    let central_offset = read_u32(bytes, eocd + 16) as usize;
    if central_offset.saturating_add(central_size) > bytes.len() {
        return Err("bad-zip:central-out-of-range".to_string());
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut total_bytes: usize = 0;
    let mut cursor = central_offset;
    for entry in 0..total {
        if read_u32(bytes, cursor) != CENTRAL_SIG {
            return Err(format!("bad-zip:central-signature@{entry}"));
        }
        let method = read_u16(bytes, cursor + 10);
        if method != 0 {
            return Err(format!("bad-zip:unsupported-compression:{method}"));
        }
        let expected_crc = read_u32(bytes, cursor + 16);
        let compressed = read_u32(bytes, cursor + 20) as usize;
        let uncompressed = read_u32(bytes, cursor + 24) as usize;
        let name_length = read_u16(bytes, cursor + 28) as usize;
        let extra_length = read_u16(bytes, cursor + 30) as usize;
        let comment_length = read_u16(bytes, cursor + 32) as usize;
        let local_offset = read_u32(bytes, cursor + 42) as usize;
        if name_length > options.max_name_bytes {
            return Err("limit:name-too-long".to_string());
        }
        if compressed != uncompressed {
            return Err("bad-zip:size-mismatch".to_string());
        }
        total_bytes = total_bytes.saturating_add(uncompressed);
        if total_bytes > options.max_total_bytes {
            return Err("limit:too-much-data".to_string());
        }
        if local_offset.saturating_add(30) > bytes.len() {
            return Err("bad-zip:local-out-of-range".to_string());
        }
        let name = decode(slice_clamped(
            bytes,
            cursor + 46,
            cursor + 46 + name_length,
        ));
        if name.starts_with('/') || name.contains("..") {
            return Err(format!("bad-zip:unsafe-name:{name}"));
        }
        if read_u32(bytes, local_offset) != LOCAL_SIG {
            return Err(format!("bad-zip:local-signature:{name}"));
        }
        let local_name_length = read_u16(bytes, local_offset + 26) as usize;
        let local_extra_length = read_u16(bytes, local_offset + 28) as usize;
        let data_start = local_offset + 30 + local_name_length + local_extra_length;
        if data_start.saturating_add(compressed) > bytes.len() {
            return Err(format!("bad-zip:data-out-of-range:{name}"));
        }
        let local_name = decode(slice_clamped(
            bytes,
            local_offset + 30,
            local_offset + 30 + local_name_length,
        ));
        if local_name != name {
            return Err(format!("bad-zip:name-mismatch:{name}"));
        }
        let data = slice_clamped(bytes, data_start, data_start + compressed);
        if crc32(data) != expected_crc {
            return Err(format!("bad-zip:crc:{name}"));
        }
        files.insert(name.clone(), data.to_vec());
        names.push(name);
        cursor = cursor.saturating_add(46 + name_length + extra_length + comment_length);
        if cursor > bytes.len() {
            return Err("bad-zip:central-overrun".to_string());
        }
    }
    Ok(Archive {
        files,
        names,
        entries: total,
    })
}

pub fn read_xml(files: &BTreeMap<String, Vec<u8>>, name: &str) -> Option<String> {
    files.get(name).map(|bytes| decode(bytes))
}

fn decode_entities(text: &str) -> String {
    let mut out = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    let numeric = match Regex::new(r"&#(\d+);") {
        Ok(rx) => rx,
        Err(_) => return out.replace("&amp;", "&"),
    };
    out = numeric
        .replace_all(&out, |caps: &regex::Captures<'_>| {
            let digits = match caps.get(1) {
                Some(found) => found.as_str(),
                None => "",
            };
            match digits.parse::<u32>().ok().and_then(char::from_u32) {
                Some(ch) => ch.to_string(),
                None => String::new(),
            }
        })
        .to_string();
    out.replace("&amp;", "&")
}

fn normalize_text(text: &str) -> String {
    let decoded = decode_entities(text);
    match Regex::new(r"\s+") {
        Ok(rx) => rx.replace_all(&decoded, " ").trim().to_string(),
        Err(_) => decoded.trim().to_string(),
    }
}

pub fn count_tag(xml: &str, local: &str) -> usize {
    if xml.is_empty() {
        return 0;
    }
    let pattern = format!(
        r"<(?:[A-Za-z_][\w.-]*:)?{}(?:[\s/>])",
        regex::escape(local)
    );
    match Regex::new(&pattern) {
        Ok(rx) => rx.find_iter(xml).count(),
        Err(_) => 0,
    }
}

pub fn count_attr(xml: &str, attr: &str, value: &str) -> usize {
    if xml.is_empty() {
        return 0;
    }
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
    let pattern = r"<(?:[A-Za-z_][\w.-]*:)?t(?:\s[^>]*)?>([\s\S]*?)</(?:[A-Za-z_][\w.-]*:)?t>";
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(_) => return String::new(),
    };
    let mut chunks: Vec<String> = Vec::new();
    for xml in parts {
        if xml.is_empty() {
            continue;
        }
        for caps in rx.captures_iter(xml) {
            if let Some(found) = caps.get(1) {
                chunks.push(found.as_str().to_string());
            }
        }
    }
    normalize_text(&chunks.join(" "))
}
