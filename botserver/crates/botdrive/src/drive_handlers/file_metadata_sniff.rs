//! #4661 — Magic/sniff format detection and spoofing precedence.

use super::registry::*;
use super::archive::zip_markers_match;

pub(super) fn signature_matches(sig: &MagicSignature, data: &[u8]) -> bool {
    let offset = match &sig.offset {
        Some(serde_json::Value::String(text)) if text == "footer" => {
            if data.len() < 512 {
                return false;
            }
            data.len() - 512
        }
        Some(serde_json::Value::Number(number)) => number.as_u64().unwrap_or(0) as usize,
        Some(serde_json::Value::String(text)) => text.parse::<usize>().unwrap_or(0),
        _ => 0,
    };
    let expected = hex_decode(&sig.hex);
    if !bytes_match(data, offset, &expected) {
        return false;
    }
    if let Some(and_hex) = &sig.and_hex {
        let and_expected = hex_decode(and_hex);
        if !bytes_match(data, sig.and_offset.unwrap_or(0) as usize, &and_expected) {
            return false;
        }
    }
    if !sig.ftyp_brands.is_empty() {
        if data.len() < 12 {
            return false;
        }
        let brand = &data[8..12];
        if !sig
            .ftyp_brands
            .iter()
            .any(|candidate| candidate.as_bytes().eq_ignore_ascii_case(brand))
        {
            return false;
        }
    }
    if !sig.zip_markers.is_empty() && !zip_markers_match(data, &sig.zip_markers) {
        return false;
    }
    true
}

pub(super) fn has_signature_match(format: &RegistryFormat, data: &[u8]) -> bool {
    format
        .signatures
        .iter()
        .any(|sig| signature_matches(sig, data))
}

pub(super) fn is_text_entry(format: &RegistryFormat) -> bool {
    if format.sniff.as_deref() == Some("text") {
        return true;
    }
    matches!(
        format.renderer.as_deref(),
        Some("text") | Some("rich-text")
    ) || matches!(
        format.category.as_str(),
        "text" | "config" | "email" | "calendar" | "contact"
    )
}

pub(super) fn sniff_matches(format: &RegistryFormat, data: &[u8]) -> bool {
    match format.sniff.as_deref() {
        Some("text") => looks_like_text(data),
        Some("svg") => {
            if !looks_like_text(data) {
                return false;
            }
            let head = String::from_utf8_lossy(&data[..data.len().min(4096)]).to_ascii_lowercase();
            head.contains("<svg")
        }
        Some("stl") => {
            if looks_like_text(data) {
                let head = String::from_utf8_lossy(&data[..data.len().min(512)]);
                head.trim_start().to_ascii_lowercase().starts_with("solid")
            } else {
                data.len() >= 84 && (data.len() - 84) % 50 == 0
            }
        }
        Some("binary") => false,
        Some("riff-webp") | Some("riff-wav") | Some("riff-avi") => has_signature_match(format, data),
        _ => false,
    }
}

pub(super) fn entry_matches(format: &RegistryFormat, data: &[u8]) -> bool {
    if !format.signatures.is_empty() {
        return has_signature_match(format, data);
    }
    if format.sniff.as_deref() == Some("binary") {
        return false;
    }
    sniff_matches(format, data)
}

pub(super) fn specificity(format: &RegistryFormat) -> i32 {
    let mut score = 0;
    if !format.zip_markers.is_empty() {
        score += 4;
    }
    for sig in &format.signatures {
        if !sig.ftyp_brands.is_empty() {
            score += 3;
        }
        if sig.and_hex.is_some() {
            score += 2;
        }
        if matches!(&sig.offset, Some(serde_json::Value::String(s)) if s == "footer") {
            score += 2;
        }
        if sig.hex.len() >= 12 {
            score += 1;
        }
    }
    if format.sniff.is_some() {
        score += 1;
    }
    if format.generic {
        score -= 1;
    }
    score
}

pub(super) fn detect_format(reg: &RegistryFile, data: &[u8], name: &str) -> Detection {
    let (extension, expected) = extension_for_name(reg, name);
    let expected_id = expected.map(|format| format.id.as_str());
    let mut detection = Detection {
        expected_extension: extension.clone(),
        extension,
        extension_catalogued: expected.is_some(),
        ..Detection::default()
    };
    if data.is_empty() {
        return detection;
    }
    if bytes_match(data, 0, &hex_decode("D0CF11E0A1B11AE1"))
        && matches!(expected_id, Some("docx") | Some("xlsx") | Some("pptx") | Some("ods"))
    {
        detection.format_id = expected_id.map(str::to_string);
        detection.method = "magic";
        detection.confidence = "high";
        detection.catalogued = true;
        detection.encrypted_office_container = true;
        detection.warnings.push("office-encrypted-container".to_string());
        return detection;
    }
    if let Some(format) = expected {
        if entry_matches(format, data) {
            detection.format_id = Some(format.id.clone());
            detection.method = if !format.signatures.is_empty() {
                "magic"
            } else if format.sniff.as_deref() == Some("text") {
                "text+extension"
            } else {
                "sniff"
            };
            detection.confidence = "high";
            detection.catalogued = true;
            return detection;
        }
    }
    let mut candidates: Vec<&RegistryFormat> = reg
        .formats
        .iter()
        .filter(|format| {
            !format.signatures.is_empty()
                && format.sniff.as_deref() != Some("binary")
                && has_signature_match(format, data)
        })
        .collect();
    if !candidates.is_empty() {
        candidates.sort_by(|a, b| specificity(b).cmp(&specificity(a)));
        if let Some(detected) = candidates.first() {
            let shares_extension = expected.is_some_and(|format| {
                format.id != detected.id
                    && detected.extensions.iter().any(|ext| {
                        format
                            .extensions
                            .iter()
                            .any(|candidate| candidate.eq_ignore_ascii_case(ext))
                    })
            });
            let mismatch = expected
                .is_some_and(|format| format.id != detected.id && !shares_extension);
            let mut warnings = Vec::new();
            if mismatch {
                warnings.push("extension-spoofed".to_string());
            }
            if expected.is_none() {
                warnings.push("extension-not-catalogued".to_string());
            }
            detection.format_id = Some(detected.id.clone());
            detection.method = "magic";
            detection.confidence = "high";
            detection.mismatch = mismatch;
            detection.spoofed = mismatch;
            detection.catalogued = true;
            detection.warnings = warnings;
            return detection;
        }
    }
    if looks_like_text(data) {
        if let Some(format) = expected {
            if is_text_entry(format)
                && (format.id != "rtf" || bytes_match(data, 0, &hex_decode("7B5C727466")))
            {
                detection.format_id = Some(format.id.clone());
                detection.method = "text+extension";
                detection.confidence = "medium";
                detection.catalogued = true;
                return detection;
            }
        }
        if let Some(txt) = format_by_id(reg, "txt") {
            let spoof = expected.is_some_and(|format| format.id != "txt");
            let mut warnings = Vec::new();
            if spoof {
                warnings.push("extension-spoofed".to_string());
            }
            if expected.is_none() {
                warnings.push("extension-not-catalogued".to_string());
            }
            detection.format_id = Some(txt.id.clone());
            detection.method = "text";
            detection.confidence = if spoof { "high" } else { "medium" };
            detection.mismatch = spoof;
            detection.spoofed = spoof;
            detection.catalogued = expected.is_some();
            detection.warnings = warnings;
            return detection;
        }
    }
    if let Some(format) = expected {
        detection.format_id = Some(format.id.clone());
        detection.method = "extension";
        detection.confidence = "low";
        detection.catalogued = true;
        detection.warnings.push("signature-not-recognised".to_string());
        return detection;
    }
    detection.method = "none";
    detection.confidence = "low";
    detection.warnings.push("format-not-catalogued".to_string());
    detection
}
