//! #4663 — Typed summaries and extraction issues for formats that do not have
//! a safe, bounded pure-Rust reader (7z, RAR/RAR5, CAB, ISO, RPM, packages).
//!
//! Encrypted 7z/RAR headers are still detected so callers receive the explicit
//! `encrypted_archive` reason instead of a generic unsupported/empty result.

use super::archive_format::FormatSpec;
use super::archive_types::{safe_ratio, ArchiveIssue, ArchiveSummary};

fn read_u64le(data: &[u8], offset: usize) -> Option<u64> {
    let slice = data.get(offset..offset.checked_add(8)?)?;
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(slice);
    Some(u64::from_le_bytes(bytes))
}

fn sevenz_encrypted(data: &[u8]) -> bool {
    if data.len() < 32 || !data.starts_with(b"7z\xbc\xaf'\x1c") {
        return false;
    }
    let Some(next_offset) = read_u64le(data, 12) else {
        return false;
    };
    let Some(header_size) = read_u64le(data, 20) else {
        return false;
    };
    if header_size == 0 {
        return false;
    }
    let start = match next_offset.checked_add(32) {
        Some(value) if value <= data.len() as u64 => value as usize,
        _ => return false,
    };
    let scan_len = header_size.min(4096) as usize;
    let end = start.saturating_add(scan_len).min(data.len());
    data[start..end]
        .windows(4)
        .any(|window| window == [0x06, 0xf1, 0x07, 0x01])
}

fn read_vint(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0u32;
    let mut count = 0usize;
    while *pos < data.len() && count < 9 {
        let byte = data[*pos];
        *pos += 1;
        value |= u64::from(byte & 0x7f) << shift;
        count += 1;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
    }
    None
}

fn rar5_encrypted(data: &[u8]) -> bool {
    if data.len() < 15 || !data.starts_with(&[0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00]) {
        return false;
    }
    let mut pos = 12usize;
    let Some(header_size) = read_vint(data, &mut pos) else {
        return false;
    };
    let Some(header_end) = pos.checked_add(usize::try_from(header_size).unwrap_or(usize::MAX)) else {
        return false;
    };
    if header_end > data.len() {
        return false;
    }
    let Some(header_type) = read_vint(data, &mut pos) else {
        return false;
    };
    let Some(flags) = read_vint(data, &mut pos) else {
        return false;
    };
    header_type == 4 || flags & 4 != 0
}

fn rar4_encrypted(data: &[u8]) -> bool {
    if data.len() < 12 || !data.starts_with(&[0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x00]) {
        return false;
    }
    let head_type = data[9];
    let flags = u16::from(data[10]) | (u16::from(data[11]) << 8);
    head_type == 0x7b || (head_type == 0x73 && flags & 0x0080 != 0)
}

fn encrypted_unsupported(spec: &FormatSpec, data: &[u8]) -> bool {
    match spec.id {
        "7z" => sevenz_encrypted(data),
        "rar" => rar5_encrypted(data) || rar4_encrypted(data),
        _ => false,
    }
}

pub(crate) fn unsupported_summary(spec: &FormatSpec, data: &[u8]) -> ArchiveSummary {
    let mut summary = ArchiveSummary::base(
        spec.id,
        spec.name,
        spec.extensions,
        spec.capabilities(),
        data.len() as u64,
    );
    if encrypted_unsupported(spec, data) {
        summary.set_status("encrypted", Some("encrypted_archive"), Some("encrypted_archive"));
        return summary;
    }
    let reason = spec.reason.unwrap_or("unsupported_format");
    summary.set_status("unsupported", Some(reason), Some(reason));
    if spec.id == "gz" || spec.id == "tgz" {
        apply_gzip_header_facts(&mut summary, data);
    }
    summary
}

pub(crate) fn unsupported_issue(spec: &FormatSpec, data: &[u8]) -> ArchiveIssue {
    if encrypted_unsupported(spec, data) {
        return ArchiveIssue::new(
            "encrypted_archive",
            format!("{} is password-protected and cannot be extracted in Drive", spec.name),
        );
    }
    let reason = spec.reason.unwrap_or("unsupported_format");
    ArchiveIssue::new(
        reason,
        format!("{} cannot be extracted in Drive", spec.name),
    )
}

fn apply_gzip_header_facts(summary: &mut ArchiveSummary, data: &[u8]) {
    if data.len() < 18 {
        summary.truncated = true;
        summary.warning = Some("gzip-too-small".to_string());
        return;
    }
    let flags = data[3];
    let mut pos = 10usize;
    if flags & 4 != 0 && pos + 2 <= data.len() {
        let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        pos = pos.saturating_add(2).saturating_add(xlen);
    }
    if flags & 8 != 0 {
        let start = pos;
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        if pos >= data.len() {
            summary.truncated = true;
        } else if pos > start {
            summary.original_name =
                Some(String::from_utf8_lossy(&data[start..pos]).to_string());
        }
    }
    let end = data.len();
    let isize = u32::from_le_bytes([
        data[end - 4],
        data[end - 3],
        data[end - 2],
        data[end - 1],
    ]) as u64;
    summary.total_uncompressed = isize;
    summary.ratio = safe_ratio(data.len() as u64, isize);
}
