//! #4661 — Shared Drive format registry and byte helpers.

use std::sync::OnceLock;

pub(super) const REGISTRY_JSON: &str = include_str!("../../../../../botui/ui/suite/drive/format_registry.v1.json");
pub(super) const MAX_ARCHIVE_ENTRIES: usize = 2000;
pub(super) const MAX_TOP_LEVEL_NAMES: usize = 100;
pub(super) const MAX_TEXT_BYTES: usize = 1_048_576;
pub(super) const MAX_TAR_SCAN_BYTES: usize = 16_777_216;
pub(super) const MAX_METADATA_BYTES: usize = 8_388_608;

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct RegistryFile {
    pub(super) version: String,
    pub(super) schema: String,
    pub(super) formats: Vec<RegistryFormat>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RegistryFormat {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) category: String,
    pub(super) extensions: Vec<String>,
    pub(super) mime: Vec<String>,
    #[serde(default)]
    pub(super) signatures: Vec<MagicSignature>,
    #[serde(default)]
    pub(super) sniff: Option<String>,
    #[serde(default)]
    pub(super) renderer: Option<String>,
    #[serde(default)]
    pub(super) previewable: bool,
    #[serde(default)]
    pub(super) fields: Vec<String>,
    #[serde(default)]
    pub(super) icon: Option<String>,
    #[serde(default)]
    pub(super) tone: Option<String>,
    #[serde(default)]
    pub(super) office_kind: Option<String>,
    #[serde(default)]
    pub(super) zip_markers: Vec<String>,
    #[serde(default)]
    pub(super) generic: bool,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MagicSignature {
    #[serde(default)]
    pub(super) offset: Option<serde_json::Value>,
    #[serde(default)]
    pub(super) hex: String,
    #[serde(default)]
    pub(super) and_offset: Option<u32>,
    #[serde(default)]
    pub(super) and_hex: Option<String>,
    #[serde(default)]
    pub(super) ftyp_brands: Vec<String>,
    #[serde(default)]
    pub(super) zip_markers: Vec<String>,
}

pub(super) static REGISTRY: OnceLock<RegistryFile> = OnceLock::new();

pub(super) fn registry() -> &'static RegistryFile {
    REGISTRY.get_or_init(|| match serde_json::from_str::<RegistryFile>(REGISTRY_JSON) {
        Ok(parsed) => parsed,
        Err(error) => {
            log::error!("Drive format registry JSON could not be parsed: {error}");
            RegistryFile {
                version: "0.0.0".to_string(),
                schema: "gb.drive.format-registry.v1".to_string(),
                formats: Vec::new(),
            }
        }
    })
}

#[derive(Debug, Default)]
pub(super) struct Detection {
    pub(super) format_id: Option<String>,
    pub(super) method: &'static str,
    pub(super) confidence: &'static str,
    pub(super) expected_extension: String,
    pub(super) extension: String,
    pub(super) extension_catalogued: bool,
    pub(super) catalogued: bool,
    pub(super) mismatch: bool,
    pub(super) spoofed: bool,
    pub(super) warnings: Vec<String>,
    pub(super) declared_mime: Option<String>,
    pub(super) encrypted_office_container: bool,
}


pub(super) fn u16le(data: &[u8], offset: usize) -> u32 {
    if offset + 2 > data.len() {
        return 0;
    }
    u32::from(data[offset]) | (u32::from(data[offset + 1]) << 8)
}

pub(super) fn u16be(data: &[u8], offset: usize) -> u32 {
    if offset + 2 > data.len() {
        return 0;
    }
    (u32::from(data[offset]) << 8) | u32::from(data[offset + 1])
}

pub(super) fn u32le(data: &[u8], offset: usize) -> u32 {
    if offset + 4 > data.len() {
        return 0;
    }
    u32::from(data[offset])
        | (u32::from(data[offset + 1]) << 8)
        | (u32::from(data[offset + 2]) << 16)
        | (u32::from(data[offset + 3]) << 24)
}

pub(super) fn u32be(data: &[u8], offset: usize) -> u32 {
    if offset + 4 > data.len() {
        return 0;
    }
    (u32::from(data[offset]) << 24)
        | (u32::from(data[offset + 1]) << 16)
        | (u32::from(data[offset + 2]) << 8)
        | u32::from(data[offset + 3])
}

pub(super) fn u64le(data: &[u8], offset: usize) -> u64 {
    u64::from(u32le(data, offset)) | (u64::from(u32le(data, offset + 4)) << 32)
}

pub(super) fn hex_decode(hex: &str) -> Vec<u8> {
    let clean: Vec<u8> = hex
        .bytes()
        .filter(|b| b.is_ascii_hexdigit())
        .collect();
    let mut out = Vec::with_capacity(clean.len() / 2);
    let mut i = 0;
    while i + 1 < clean.len() {
        let hi = (clean[i] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (clean[i + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

pub(super) fn bytes_match(data: &[u8], offset: usize, expected: &[u8]) -> bool {
    if expected.is_empty() || offset + expected.len() > data.len() {
        return false;
    }
    &data[offset..offset + expected.len()] == expected
}

pub(super) fn ascii(data: &[u8], offset: usize, length: usize) -> String {
    if offset >= data.len() {
        return String::new();
    }
    let end = (offset + length).min(data.len());
    let mut out = String::new();
    for byte in &data[offset..end] {
        if *byte == 0 {
            break;
        }
        out.push(*byte as char);
    }
    out
}

pub(super) fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|window| window == needle)
}

pub(super) fn contains_text_bounded(data: &[u8], needle: &str) -> bool {
    let target = needle.as_bytes();
    if target.is_empty() {
        return false;
    }
    let head_end = data.len().min(262_144);
    if contains_bytes(&data[..head_end], target) {
        return true;
    }
    if data.len() > 524_288 {
        let tail_start = data.len() - 524_288;
        if contains_bytes(&data[tail_start..], target) {
            return true;
        }
    }
    false
}

pub(super) fn looks_like_text(data: &[u8]) -> bool {
    if data.is_empty() {
        return false;
    }
    if data.len() >= 2
        && ((data[0] == 0xFF && data[1] == 0xFE) || (data[0] == 0xFE && data[1] == 0xFF))
    {
        return true;
    }
    let head = &data[..data.len().min(8192)];
    match std::str::from_utf8(head) {
        Ok(text) => {
            let mut control = 0usize;
            for c in text.chars() {
                let code = c as u32;
                if code == 0 {
                    return false;
                }
                if code < 32 && code != 9 && code != 10 && code != 13 {
                    control += 1;
                }
            }
            control <= text.len() / 50
        }
        Err(error) => {
            let valid = &head[..error.valid_up_to()];
            std::str::from_utf8(valid).is_ok_and(|text| {
                !text.chars().any(|c| {
                    let code = c as u32;
                    code == 0 || (code < 32 && code != 9 && code != 10 && code != 13)
                })
            })
        }
    }
}

pub(super) fn extension_for_name<'a>(
    reg: &'a RegistryFile,
    name: &str,
) -> (String, Option<&'a RegistryFormat>) {
    let lower = name.to_ascii_lowercase();
    let base = lower
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or(&lower);
    let mut best: Option<(usize, String, &RegistryFormat)> = None;
    for format in &reg.formats {
        for ext in &format.extensions {
            let ext_lower = ext.to_ascii_lowercase();
            if base.len() <= ext_lower.len() + 1 || !base.ends_with(&ext_lower) {
                continue;
            }
            let cut = base.len() - ext_lower.len() - 1;
            if base.as_bytes().get(cut) != Some(&b'.') {
                continue;
            }
            let is_media = |f: &RegistryFormat| f.category == "video" || f.category == "audio";
            let better = match &best {
                Some((len, _, current)) => {
                    ext_lower.len() > *len
                        || (ext_lower.len() == *len && is_media(*current) && !is_media(format))
                }
                None => true,
            };
            if better {
                best = Some((ext_lower.len(), ext_lower.clone(), format));
            }
        }
    }
    if let Some((_, ext, format)) = best {
        return (ext, Some(format));
    }
    if let Some((_, last)) = base.rsplit_once('.') {
        if !last.is_empty() {
            return (last.to_string(), None);
        }
    }
    (String::new(), None)
}

pub(super) fn format_by_id<'a>(reg: &'a RegistryFile, id: &str) -> Option<&'a RegistryFormat> {
    reg.formats.iter().find(|format| format.id == id)
}
