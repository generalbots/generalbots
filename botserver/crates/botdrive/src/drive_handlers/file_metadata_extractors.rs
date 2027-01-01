//! #4661 — Bounded format-specific metadata extractors.

use super::registry::*;

pub(super) fn image_facts(format_id: &str, data: &[u8]) -> serde_json::Value {
    let mut width = serde_json::Value::Null;
    let mut height = serde_json::Value::Null;
    let mut depth = serde_json::Value::Null;
    let mut color = serde_json::Value::Null;
    let mut animated = serde_json::Value::Null;
    // The color type follows bit depth, so a 25-byte prefix has no byte 25.
    // Malformed inputs still receive metadata without panicking.
    if format_id == "png" && data.len() >= 26 {
        width = serde_json::json!(u32be(data, 16));
        height = serde_json::json!(u32be(data, 20));
        depth = serde_json::json!(data[24]);
        let ct = data[25];
        color = serde_json::json!(match ct {
            0 => "grayscale",
            2 => "rgb",
            3 => "indexed",
            4 => "grayscale+alpha",
            6 => "rgba",
            _ => "unknown",
        });
        animated = serde_json::json!(contains_text_bounded(data, "acTL"));
    } else if format_id == "gif" && data.len() >= 10 {
        width = serde_json::json!(u16le(data, 6));
        height = serde_json::json!(u16le(data, 8));
        color = serde_json::json!("indexed");
        animated = serde_json::json!(false);
    } else if format_id == "jpg" && data.len() >= 4 {
        let mut pos = 2usize;
        let limit = data.len().min(1_048_576);
        while pos + 4 <= limit {
            if data[pos] != 0xFF {
                pos += 1;
                continue;
            }
            let marker = data[pos + 1];
            if marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) {
                pos += 2;
                continue;
            }
            if marker == 0xDA {
                break;
            }
            let seg_len = u16be(data, pos + 2) as usize;
            if seg_len < 2 {
                break;
            }
            if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) && pos + 9 < data.len() {
                depth = serde_json::json!(data[pos + 4]);
                height = serde_json::json!(u16be(data, pos + 5));
                width = serde_json::json!(u16be(data, pos + 7));
                color = serde_json::json!(match data[pos + 9] {
                    1 => "grayscale",
                    3 => "ycbcr",
                    4 => "cmyk",
                    _ => "unknown",
                });
                break;
            }
            pos += 2 + seg_len;
        }
        animated = serde_json::json!(false);
    } else if format_id == "bmp" && data.len() >= 30 {
        width = serde_json::json!(u32le(data, 18));
        height = serde_json::json!(u32le(data, 22));
        depth = serde_json::json!(u16le(data, 28));
        color = serde_json::json!("rgb");
        animated = serde_json::json!(false);
    } else if format_id == "psd" && data.len() >= 26 {
        height = serde_json::json!(u32be(data, 14));
        width = serde_json::json!(u32be(data, 18));
        depth = serde_json::json!(u16be(data, 22));
        let mode = u16be(data, 24);
        color = serde_json::json!(match mode {
            1 => "grayscale",
            3 => "rgb",
            4 => "cmyk",
            _ => "unknown",
        });
        animated = serde_json::json!(false);
    }
    serde_json::json!({
        "width": width,
        "height": height,
        "bitDepth": depth,
        "colorSpace": color,
        "animated": animated,
        "exif": null
    })
}

pub(super) fn pdf_facts(data: &[u8]) -> (serde_json::Value, bool, bool) {
    let head = &data[..data.len().min(MAX_TEXT_BYTES)];
    let text = String::from_utf8_lossy(head);
    let lower = text.to_ascii_lowercase();
    let pages = lower.matches("/type /page").count()
        + lower.matches("/type/page").count();
    let encrypted = text.contains("/Encrypt");
    let truncated = !encrypted
        && !String::from_utf8_lossy(&data[data.len().saturating_sub(2048)..]).contains("%%EOF");
    let mut title = serde_json::Value::Null;
    let mut author = serde_json::Value::Null;
    if let Some(start) = text.find("/Title") {
        let rest = &text[start..];
        if let (Some(open), Some(close)) = (rest.find('('), rest.find(')')) {
            if close > open {
                title = serde_json::json!(rest[open + 1..close].trim());
            }
        }
    }
    if let Some(start) = text.find("/Author") {
        let rest = &text[start..];
        if let (Some(open), Some(close)) = (rest.find('('), rest.find(')')) {
            if close > open {
                author = serde_json::json!(rest[open + 1..close].trim());
            }
        }
    }
    (
        serde_json::json!({
            "pages": if pages > 0 { Some(pages) } else { None },
            "encrypted": encrypted,
            "title": title,
            "author": author
        }),
        encrypted,
        truncated,
    )
}

pub(super) fn text_facts(format_id: &str, data: &[u8]) -> serde_json::Value {
    let head = &data[..data.len().min(MAX_TEXT_BYTES)];
    let encoding = if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
        "UTF-8 (BOM)"
    } else if head.starts_with(&[0xFF, 0xFE]) {
        "UTF-16LE"
    } else if head.starts_with(&[0xFE, 0xFF]) {
        "UTF-16BE"
    } else if std::str::from_utf8(head).is_ok() {
        "UTF-8"
    } else {
        "latin-1"
    };
    let text = String::from_utf8_lossy(head);
    let lines = if text.is_empty() {
        0
    } else {
        text.split(|c| c == '\r' || c == '\n')
            .filter(|line| !line.is_empty())
            .count()
            .max(1)
    };
    let mut json_valid: Option<bool> = None;
    let mut valid: Option<bool> = None;
    if format_id == "json" || format_id == "gltf" {
        let ok = serde_json::from_str::<serde_json::Value>(&text).is_ok();
        json_valid = Some(ok);
        valid = Some(ok);
    } else if matches!(format_id, "xml" | "html" | "svg") {
        valid = Some(text.contains('<') && text.contains('>'));
    }
    serde_json::json!({
        "encoding": encoding,
        "lineCount": lines,
        "language": format_id,
        "valid": valid,
        "jsonValid": json_valid,
        "xmlValid": if matches!(format_id, "xml" | "html" | "svg") { valid } else { None }
    })
}

pub(super) fn binary_facts(format_id: &str, data: &[u8]) -> serde_json::Value {
    let mut arch = serde_json::Value::Null;
    let mut bits = serde_json::Value::Null;
    let mut version = serde_json::Value::Null;
    let mut signed = serde_json::Value::Null;
    if matches!(format_id, "exe" | "dll" | "msi") && data.len() >= 64 {
        if format_id == "msi" {
            version = serde_json::json!("OLE2/MSI");
        } else {
            let pe = u32le(data, 0x3c) as usize;
            if pe + 6 <= data.len() && &data[pe..pe + 4] == b"PE\0\0" {
                let machine = u16le(data, pe + 4);
                let (a, b) = match machine {
                    0x8664 => ("x86-64", 64),
                    0x14c => ("x86", 32),
                    0xaa64 => ("arm64", 64),
                    _ => ("unknown", 0),
                };
                arch = serde_json::json!(a);
                bits = serde_json::json!(b);
                version = serde_json::json!("PE");
                if pe + 24 + 128 + 4 <= data.len() {
                    signed = serde_json::json!(u32le(data, pe + 24 + 128) > 0);
                }
            }
        }
    } else if format_id == "elf" && data.len() >= 20 {
        version = serde_json::json!("ELF");
        bits = serde_json::json!(match data[4] {
            2 => 64,
            1 => 32,
            _ => 0,
        });
        let machine = if data[5] == 1 {
            u16le(data, 18)
        } else {
            u16be(data, 18)
        };
        arch = serde_json::json!(match machine {
            0x03 => "x86",
            0x3e => "x86-64",
            0x28 => "arm",
            0xb7 => "arm64",
            0xf3 => "riscv",
            _ => "unknown",
        });
    }
    serde_json::json!({
        "architecture": arch,
        "bits": bits,
        "formatVersion": version,
        "signed": signed
    })
}

fn trim_ascii(data: &[u8], offset: usize, length: usize) -> Option<String> {
    let value = ascii(data, offset, length).trim().to_string();
    if value.is_empty() { None } else { Some(value) }
}

pub(super) fn iso_facts(data: &[u8]) -> serde_json::Value {
    let truncated = data.len() < 32841;
    serde_json::json!({
        "format": "iso",
        "container": "ISO 9660",
        "formatVersion": "ISO 9660",
        "volumeId": if data.len() >= 32840 { trim_ascii(data, 32808, 32) } else { None },
        "systemId": if data.len() >= 32808 { trim_ascii(data, 32776, 32) } else { None },
        "volumeSetId": if data.len() >= 33086 { trim_ascii(data, 32958, 128) } else { None },
        "publisher": if data.len() >= 33118 { trim_ascii(data, 33086, 32) } else { None },
        "preparer": if data.len() >= 33246 { trim_ascii(data, 33214, 32) } else { None },
        "application": if data.len() >= 33374 { trim_ascii(data, 33342, 32) } else { None },
        "blockCount": if data.len() >= 32852 { Some(u32le(data, 32848)) } else { None },
        "blockSize": if data.len() >= 32900 { Some(u32le(data, 32896)) } else { None },
        "volumeSetSize": if data.len() >= 32890 { Some(u16le(data, 32888)) } else { None },
        "volumeSequence": if data.len() >= 32894 { Some(u16le(data, 32892)) } else { None },
        "totalCompressed": data.len(),
        "encrypted": false,
        "entries": [],
        "truncated": truncated,
        "corrupt": false
    })
}

pub(super) fn font_facts(format_id: &str, data: &[u8]) -> serde_json::Value {
    let mut version = serde_json::Value::Null;
    let mut tables = serde_json::Value::Null;
    match format_id {
        "ttf" | "otf" => {
            version = serde_json::json!(if format_id == "otf" { "OpenType" } else { "TrueType" });
            if data.len() >= 6 {
                tables = serde_json::json!(u16be(data, 4).min(1024));
            }
        }
        "woff" => {
            let text = if data.len() >= 24 {
                format!("WOFF {}.{}", u16be(data, 20), u16be(data, 22))
            } else {
                "WOFF".to_string()
            };
            version = serde_json::json!(text);
            if data.len() >= 14 {
                tables = serde_json::json!(u16be(data, 12).min(1024));
            }
        }
        "woff2" => {
            let text = if data.len() >= 28 {
                format!("WOFF2 {}.{}", u16be(data, 24), u16be(data, 26))
            } else {
                "WOFF2".to_string()
            };
            version = serde_json::json!(text);
            if data.len() >= 14 {
                tables = serde_json::json!(u16be(data, 12).min(1024));
            }
        }
        _ => {}
    }
    serde_json::json!({
        "family": null,
        "style": null,
        "formatVersion": version,
        "tables": tables
    })
}
