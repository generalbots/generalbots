//! #4661 — Bounded RAR 4/5 header metadata parser (no entry extraction).

use super::archive::{dos_time, safe_ratio};
use super::registry::*;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    err: bool,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            err: false,
        }
    }
    fn byte(&mut self) -> Option<u8> {
        let value = self.data.get(self.pos).copied();
        if value.is_some() {
            self.pos += 1;
        } else {
            self.err = true;
        }
        value
    }
    fn vint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        let mut shift = 0u32;
        for _ in 0..9 {
            let Some(byte) = self.byte() else {
                return None;
            };
            value = value
                .saturating_add(u64::from(byte & 0x7f).saturating_mul(1u64 << shift));
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
        }
        self.err = true;
        None
    }
}

struct RarEntry {
    name: String,
    size: u64,
    compressed: u64,
    modified: Option<String>,
    directory: bool,
    encrypted: bool,
}

fn unix_iso(seconds: u64) -> Option<String> {
    let dt = chrono::DateTime::<chrono::Utc>::from_timestamp(seconds as i64, 0)?;
    Some(dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

fn parse_rar5(data: &[u8]) -> serde_json::Value {
    let mut entries: Vec<RarEntry> = Vec::new();
    let mut encrypted = false;
    let mut truncated = false;
    let mut corrupt = false;
    let mut total_uncompressed = 0u64;
    let mut total_compressed = 0u64;
    let mut pos = 8usize;
    let mut saw_end = false;
    while pos < data.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
        if pos + 5 > data.len() {
            truncated = true;
            break;
        }
        pos += 4;
        let mut reader = Reader::new(data, pos);
        let Some(header_size) = reader.vint() else {
            truncated = true;
            break;
        };
        if header_size < 2 {
            truncated = true;
            break;
        }
        let header_start = reader.pos;
        let Ok(header_len) = usize::try_from(header_size) else {
            truncated = true;
            break;
        };
        let header_end = header_start.saturating_add(header_len);
        if header_end > data.len() {
            truncated = true;
            break;
        }
        let Some(kind) = reader.vint() else {
            corrupt = true;
            break;
        };
        let Some(flags) = reader.vint() else {
            corrupt = true;
            break;
        };
        let extra_size = if flags & 1 != 0 {
            reader.vint().unwrap_or(0) as usize
        } else {
            0
        };
        let data_size = if flags & 2 != 0 {
            reader.vint().unwrap_or(0)
        } else {
            0
        };
        match kind {
            4 => {
                encrypted = true;
                pos = header_end.saturating_add(data_size as usize);
            }
            5 => {
                saw_end = true;
                pos = header_end;
                break;
            }
            2 => {
                let file_flags = reader.vint().unwrap_or(0);
                let unpacked = reader.vint().unwrap_or(0);
                let _attributes = reader.vint().unwrap_or(0);
                let mtime = if file_flags & 2 != 0 {
                    let value = u64::from(u32le(data, reader.pos));
                    reader.pos += 4;
                    value
                } else {
                    0
                };
                if file_flags & 4 != 0 {
                    reader.pos += 4;
                }
                let _comp_info = reader.vint();
                let _host_os = reader.vint();
                let name_size = reader.vint().unwrap_or(0) as usize;
                if reader.pos.saturating_add(name_size) > header_end {
                    truncated = true;
                    break;
                }
                let name = String::from_utf8_lossy(
                    &data[reader.pos..reader.pos.saturating_add(name_size)],
                )
                .to_string();
                reader.pos = reader.pos.saturating_add(name_size);
                let mut encrypted_entry = false;
                if extra_size > 0 {
                    let mut ep = header_end.saturating_sub(extra_size);
                    while ep < header_end {
                        let record_start = ep;
                        let mut extra_reader = Reader::new(data, ep);
                        let Some(record_size) = extra_reader.vint() else {
                            break;
                        };
                        if record_size == 0 {
                            break;
                        }
                        let record_type = extra_reader.vint().unwrap_or(0);
                        if record_type == 1 {
                            encrypted_entry = true;
                        }
                        let next = record_start.saturating_add(record_size as usize);
                        if next <= record_start {
                            break;
                        }
                        ep = next;
                    }
                }
                let directory = file_flags & 1 != 0;
                if encrypted_entry {
                    encrypted = true;
                }
                entries.push(RarEntry {
                    name,
                    size: if directory { 0 } else { unpacked },
                    compressed: if directory { 0 } else { data_size },
                    modified: if mtime > 0 { unix_iso(mtime) } else { None },
                    directory,
                    encrypted: encrypted_entry,
                });
                if !directory {
                    total_uncompressed = total_uncompressed.saturating_add(unpacked);
                    total_compressed = total_compressed.saturating_add(data_size);
                }
                pos = header_end.saturating_add(data_size as usize);
            }
            _ => {
                pos = header_end.saturating_add(data_size as usize);
            }
        }
        if pos > data.len() {
            truncated = true;
            break;
        }
    }
    if entries.is_empty() && !saw_end && !encrypted && data.len() > 14 {
        corrupt = true;
    }
    finish_rar(
        5,
        entries,
        encrypted,
        truncated,
        corrupt,
        total_uncompressed,
        total_compressed,
        data.len(),
    )
}

fn parse_rar4(data: &[u8]) -> serde_json::Value {
    let mut entries: Vec<RarEntry> = Vec::new();
    let mut encrypted = false;
    let mut truncated = false;
    let mut corrupt = false;
    let mut total_uncompressed = 0u64;
    let mut total_compressed = 0u64;
    let mut pos = 7usize;
    let mut saw_end = false;
    while pos + 7 <= data.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
        let block_start = pos;
        let head_type = data[pos + 2];
        let head_flags = u16le(data, pos + 3);
        let head_size = u16le(data, pos + 5) as usize;
        if head_size < 7 || block_start.saturating_add(head_size) > data.len() {
            truncated = true;
            break;
        }
        match head_type {
            0x73 => {
                if head_flags & 0x0080 != 0 {
                    encrypted = true;
                }
                pos = block_start.saturating_add(head_size);
            }
            0x74 => {
                if head_size < 32 {
                    corrupt = true;
                    break;
                }
                let pack_size = u32le(data, block_start + 7) as u64;
                let unp_size = u32le(data, block_start + 11) as u64;
                let host_os = data[block_start + 15];
                let ftime = u32le(data, block_start + 20);
                let name_len = u16le(data, block_start + 26) as usize;
                let attr = u32le(data, block_start + 28);
                let max_name = name_len
                    .min(head_size - 32)
                    .min(data.len().saturating_sub(block_start + 32));
                let name = String::from_utf8_lossy(
                    &data[block_start + 32..block_start + 32 + max_name],
                )
                .to_string();
                let directory = name.ends_with('/')
                    || name.ends_with('\\')
                    || (host_os == 3 && (((attr >> 16) & 0xf000) == 0x4000))
                    || ((host_os == 0 || host_os == 2) && (attr & 0x10) != 0);
                let enc = head_flags & 0x0004 != 0;
                if enc {
                    encrypted = true;
                }
                entries.push(RarEntry {
                    name,
                    size: if directory { 0 } else { unp_size },
                    compressed: if directory { 0 } else { pack_size },
                    modified: if ftime > 0 {
                        dos_time(ftime & 0xffff, ftime >> 16)
                    } else {
                        None
                    },
                    directory,
                    encrypted: enc,
                });
                if !directory {
                    total_uncompressed = total_uncompressed.saturating_add(unp_size);
                    total_compressed = total_compressed.saturating_add(pack_size);
                }
                pos = block_start
                    .saturating_add(head_size)
                    .saturating_add(pack_size as usize);
                if pos > data.len() {
                    truncated = true;
                    break;
                }
            }
            0x7b => {
                encrypted = true;
                pos = block_start.saturating_add(head_size);
            }
            0x7d => {
                saw_end = true;
                break;
            }
            _ => {
                let long_data = if head_flags & 0x8000 != 0 && block_start + 11 <= data.len() {
                    u32le(data, block_start + 7) as usize
                } else {
                    0
                };
                pos = block_start
                    .saturating_add(head_size)
                    .saturating_add(long_data);
                if pos > data.len() {
                    truncated = true;
                    break;
                }
            }
        }
    }
    if entries.is_empty() && !saw_end && !encrypted && data.len() > 14 {
        corrupt = true;
    }
    finish_rar(
        4,
        entries,
        encrypted,
        truncated,
        corrupt,
        total_uncompressed,
        total_compressed,
        data.len(),
    )
}

fn finish_rar(
    version: u8,
    entries: Vec<RarEntry>,
    encrypted: bool,
    truncated: bool,
    corrupt: bool,
    total_uncompressed: u64,
    total_compressed: u64,
    archive_len: usize,
) -> serde_json::Value {
    let compressed = if total_compressed > 0 {
        total_compressed
    } else {
        archive_len as u64
    };
    let mut seen = std::collections::HashSet::new();
    let mut top_names = Vec::new();
    for entry in &entries {
        let top = entry.name.split('/').next().unwrap_or("");
        if !top.is_empty() && seen.insert(top.to_string()) && top_names.len() < MAX_TOP_LEVEL_NAMES
        {
            top_names.push(top.to_string());
        }
    }
    let entries_json: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "name": entry.name,
                "size": entry.size,
                "compressedSize": entry.compressed,
                "modified": entry.modified,
                "directory": entry.directory,
                "encrypted": entry.encrypted
            })
        })
        .collect();
    let warning = if corrupt {
        Some("rar-header-corrupt")
    } else if truncated {
        Some("rar-truncated")
    } else {
        None
    };
    serde_json::json!({
        "format": "rar",
        "container": format!("RAR {version}"),
        "version": version.to_string(),
        "entryCount": entries.len(),
        "parsedEntries": entries.len(),
        "totalUncompressed": total_uncompressed,
        "totalCompressed": compressed,
        "ratio": safe_ratio(compressed, total_uncompressed),
        "encrypted": encrypted,
        "topLevelNames": top_names,
        "entries": entries_json,
        "truncated": truncated,
        "corrupt": corrupt,
        "warning": warning
    })
}

pub(super) fn parse_rar(data: &[u8]) -> serde_json::Value {
    let is_v5 = bytes_match(data, 0, &hex_decode("526172211A070100"));
    let is_v4 = bytes_match(data, 0, &hex_decode("526172211A0700"));
    if is_v5 {
        parse_rar5(data)
    } else if is_v4 {
        parse_rar4(data)
    } else {
        serde_json::json!({
            "format": "rar", "container": "RAR", "version": null, "entryCount": null,
            "totalUncompressed": null, "totalCompressed": data.len(), "ratio": null,
            "encrypted": null, "topLevelNames": [], "entries": [],
            "truncated": false, "corrupt": true, "warning": "rar-signature"
        })
    }
}
