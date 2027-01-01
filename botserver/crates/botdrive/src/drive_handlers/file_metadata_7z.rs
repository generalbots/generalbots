//! #4661 — Bounded 7z header metadata parser (encoded or plain header).

use super::archive::safe_ratio;
use super::lzma::decode_lzma;
use super::registry::*;

#[path = "file_metadata_7z_streams.rs"]
mod streams;
use streams::*;

const MAX_HEADER_DECODE: usize = 4 * 1024 * 1024;

fn utf16_names(data: &[u8], num_files: usize) -> Vec<String> {
    if data.first().copied().unwrap_or(0) != 0 {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut units: Vec<u16> = Vec::new();
    let mut pos = 1usize;
    while pos + 1 < data.len() {
        let code = u16::from_le_bytes([data[pos], data[pos + 1]]);
        pos += 2;
        if code == 0 {
            names.push(String::from_utf16_lossy(&units));
            units.clear();
            if names.len() >= num_files {
                break;
            }
        } else {
            units.push(code);
        }
    }
    if !units.is_empty() && names.len() < num_files {
        names.push(String::from_utf16_lossy(&units));
    }
    names
}

fn filetime_to_iso(filetime: u64) -> Option<String> {
    let ms = (filetime / 10_000) as i64 - 11_644_473_600_000i64;
    let dt = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)?;
    Some(dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

fn parse_times(data: &[u8], num_files: usize) -> Vec<Option<String>> {
    let mut out = vec![None; num_files];
    let Some(all_defined) = data.first().copied() else {
        return out;
    };
    let mut pos = 1usize;
    let defined = if all_defined != 0 {
        vec![1u8; num_files]
    } else {
        let size = (num_files + 7) >> 3;
        let bits = read_bit_vector(data, pos, num_files);
        pos += size;
        bits
    };
    let Some(external) = data.get(pos).copied() else {
        return out;
    };
    pos += 1;
    if external != 0 {
        return out;
    }
    for index in 0..num_files {
        if defined.get(index).copied().unwrap_or(0) == 1 && pos + 8 <= data.len() {
            let ft = u64::from_le_bytes([
                data[pos],
                data[pos + 1],
                data[pos + 2],
                data[pos + 3],
                data[pos + 4],
                data[pos + 5],
                data[pos + 6],
                data[pos + 7],
            ]);
            pos += 8;
            out[index] = filetime_to_iso(ft);
        }
    }
    out
}

struct FileEntry {
    name: String,
    size: u64,
    modified: Option<String>,
    directory: bool,
    encrypted: bool,
}

struct FilesInfo {
    entries: Vec<FileEntry>,
    entry_count: usize,
    total_uncompressed: u64,
    top_names: Vec<String>,
}

fn parse_files_info(reader: &mut Reader<'_>, num_files: usize, streams: &StreamsInfo) -> FilesInfo {
    let mut empty_stream = vec![0u8; num_files];
    let mut empty_file = vec![0u8; num_files];
    let mut names: Vec<String> = Vec::new();
    let mut mtimes: Vec<Option<String>> = Vec::new();
    while reader.pos < reader.data.len() {
        let Some(id) = reader.byte() else { break };
        if id == 0 {
            break;
        }
        let Some(size) = reader.uint() else { break };
        let Ok(size) = usize::try_from(size) else {
            reader.err = true;
            break;
        };
        let Some(data) = reader.take(size) else { break };
        match id {
            0x0e => empty_stream = read_bit_vector(data, 0, num_files),
            0x0f => empty_file = read_bit_vector(data, 0, num_files),
            0x11 => names = utf16_names(data, num_files),
            0x14 => mtimes = parse_times(data, num_files),
            _ => {}
        }
    }
    let mut sub_flat: Vec<u64> = Vec::new();
    for (index, folder) in streams.folders.iter().enumerate() {
        let _ = folder;
        if let Some(sizes) = streams.sub_sizes.get(index) {
            sub_flat.extend_from_slice(sizes);
        } else {
            sub_flat.push(streams.folder_unpack.get(index).copied().unwrap_or(0));
        }
    }
    let mut entries = Vec::new();
    let mut total_uncompressed = 0u64;
    let mut sub_index = 0usize;
    for index in 0..num_files.min(MAX_ARCHIVE_ENTRIES) {
        let is_empty = empty_stream.get(index).copied().unwrap_or(0) == 1;
        let is_dir = is_empty && empty_file.get(index).copied().unwrap_or(0) == 0;
        let name = names.get(index).cloned().unwrap_or_default();
        let mut size = 0u64;
        if !is_empty {
            size = sub_flat.get(sub_index).copied().unwrap_or(0);
            sub_index += 1;
            total_uncompressed = total_uncompressed.saturating_add(size);
        }
        entries.push(FileEntry {
            name,
            size,
            modified: mtimes.get(index).cloned().flatten(),
            directory: is_dir,
            encrypted: streams.encrypted,
        });
    }
    if num_files > entries.len() {
        reader.err = true;
    }
    let mut seen = std::collections::HashSet::new();
    let mut top_names = Vec::new();
    for entry in &entries {
        let top = entry.name.split('/').next().unwrap_or("");
        if !top.is_empty() && seen.insert(top.to_string()) && top_names.len() < MAX_TOP_LEVEL_NAMES
        {
            top_names.push(top.to_string());
        }
    }
    FilesInfo {
        entries,
        entry_count: num_files,
        total_uncompressed,
        top_names,
    }
}

pub(super) fn parse_7z(data: &[u8]) -> serde_json::Value {
    if data.len() < 32 {
        return serde_json::json!({
            "format": "7z", "container": "7z", "version": null, "entryCount": null,
            "totalUncompressed": null, "totalCompressed": data.len(), "ratio": null,
            "encrypted": null, "headerEncoded": false, "nextHeaderSize": 0,
            "nextHeaderOffset": 0, "topLevelNames": [], "entries": [],
            "truncated": true, "corrupt": false, "warning": "7z-too-small"
        });
    }
    let version = format!("{}.{}", data[6], data[7]);
    let next_offset = u64le(data, 12);
    let next_size = u64le(data, 20);
    let mut header_encoded = false;
    let mut encrypted: Option<bool> = None;
    let mut truncated = false;
    let mut corrupt = false;
    let mut warning: Option<&str> = None;
    let mut entries_json: Vec<serde_json::Value> = Vec::new();
    let mut entry_count: Option<usize> = None;
    let mut total_uncompressed: Option<u64> = None;
    let mut total_compressed = data.len() as u64;
    let mut top_names: Vec<String> = Vec::new();
    let mut blocks: Option<usize> = None;

    if next_size > 0
        && next_offset
            .saturating_add(next_size)
            .saturating_add(32)
            > (data.len() as u64).saturating_add(4)
    {
        truncated = true;
        warning = Some("7z-header-out-of-range");
    } else if next_size > 0 {
        let header_start = usize::try_from(32u64.saturating_add(next_offset)).unwrap_or(usize::MAX);
        let header_len = usize::try_from(next_size).unwrap_or(0);
        if header_start >= data.len() || header_start.saturating_add(header_len) > data.len() {
            truncated = true;
            warning = Some("7z-header-out-of-range");
        } else {
            let mut header = data[header_start..header_start + header_len].to_vec();
            if header.first().copied() == Some(0x17) {
                header_encoded = true;
                let mut enc_reader = Reader::new(&header, 1);
                let enc_streams = parse_streams(&mut enc_reader);
                if enc_reader.err {
                    corrupt = true;
                    warning = Some("7z-encoded-header-invalid");
                } else if enc_streams.encrypted {
                    encrypted = Some(true);
                    warning = Some("7z-header-encrypted");
                } else if let Some(folder) = enc_streams.folders.first() {
                    if let Some(coder) = folder.coders.first() {
                        let pack_index = folder.packed.first().copied().unwrap_or(0);
                        let mut pack_offset =
                            32usize.saturating_add(enc_streams.pack_pos as usize);
                        for index in 0..pack_index.min(enc_streams.pack_sizes.len()) {
                            pack_offset = pack_offset
                                .saturating_add(enc_streams.pack_sizes[index] as usize);
                        }
                        let pack_size = enc_streams
                            .pack_sizes
                            .get(pack_index)
                            .copied()
                            .unwrap_or(0) as usize;
                        if enc_streams.pack_sizes.is_empty()
                            || pack_offset.saturating_add(pack_size) > data.len()
                        {
                            truncated = true;
                            warning = Some("7z-encoded-header-truncated");
                        } else {
                            let packed = &data[pack_offset..pack_offset + pack_size];
                            let unpack_size =
                                enc_streams.folder_unpack.first().copied().unwrap_or(0) as usize;
                            let decoded = if coder.id == "030101" {
                                coder.props.as_deref().and_then(|props| {
                                    decode_lzma(packed, props, unpack_size, MAX_HEADER_DECODE)
                                })
                            } else if coder.id == "00" {
                                Some(packed.to_vec())
                            } else {
                                None
                            };
                            match decoded {
                                Some(bytes) => header = bytes,
                                None => {
                                    corrupt = true;
                                    warning = Some("7z-header-decode-failed");
                                }
                            }
                        }
                    } else {
                        corrupt = true;
                        warning = Some("7z-encoded-header-invalid");
                    }
                } else {
                    corrupt = true;
                    warning = Some("7z-encoded-header-invalid");
                }
            }
            if !corrupt && !truncated && header.first().copied() != Some(0x01) {
                corrupt = true;
                warning = Some("7z-header-invalid");
            }
            if !corrupt && !truncated && header.first().copied() == Some(0x01) {
                let mut reader = Reader::new(&header, 1);
                let mut streams = StreamsInfo::default();
                let mut files: Option<FilesInfo> = None;
                while reader.pos < header.len() {
                    let Some(id) = reader.byte() else { break };
                    match id {
                        0 => break,
                        0x03 | 0x04 => {
                            streams = parse_streams(&mut reader);
                            if reader.err {
                                corrupt = true;
                                warning = Some("7z-streams-invalid");
                                break;
                            }
                        }
                        0x02 => {
                            while let Some(prop) = reader.byte() {
                                if prop == 0 {
                                    break;
                                }
                                let size = reader.uint().unwrap_or(0) as usize;
                                if reader.take(size).is_none() {
                                    break;
                                }
                            }
                        }
                        0x05 => {
                            let Some(num_files) = reader.uint() else {
                                corrupt = true;
                                break;
                            };
                            let num_files = usize::try_from(num_files).unwrap_or(0);
                            files = Some(parse_files_info(&mut reader, num_files, &streams));
                            if reader.err {
                                corrupt = true;
                            }
                            break;
                        }
                        _ => {
                            reader.err = true;
                            break;
                        }
                    }
                }
                if reader.err && warning.is_none() {
                    warning = Some("7z-header-corrupt");
                }
                if reader.err {
                    corrupt = true;
                }
                encrypted = Some(streams.encrypted);
                blocks = Some(streams.folders.len());
                let pack_total: u64 = streams.pack_sizes.iter().copied().sum();
                if pack_total > 0 {
                    total_compressed = pack_total;
                }
                if let Some(info) = files {
                    entry_count = Some(info.entry_count);
                    total_uncompressed = Some(info.total_uncompressed);
                    top_names = info.top_names;
                    entries_json = info
                        .entries
                        .into_iter()
                        .map(|entry| {
                            serde_json::json!({
                                "name": entry.name,
                                "size": entry.size,
                                "compressedSize": 0,
                                "modified": entry.modified,
                                "directory": entry.directory,
                                "encrypted": entry.encrypted
                            })
                        })
                        .collect();
                } else if !corrupt {
                    entry_count = Some(0);
                    total_uncompressed = Some(0);
                }
            }
        }
    }
    let ratio = total_uncompressed.and_then(|unpacked| safe_ratio(total_compressed, unpacked));
    let parsed_entries = entries_json.len();
    serde_json::json!({
        "format": "7z",
        "container": "7z",
        "version": version,
        "entryCount": entry_count,
        "parsedEntries": parsed_entries,
        "totalUncompressed": total_uncompressed,
        "totalCompressed": total_compressed,
        "ratio": ratio,
        "encrypted": encrypted,
        "headerEncoded": header_encoded,
        "nextHeaderSize": next_size,
        "nextHeaderOffset": next_offset,
        "topLevelNames": top_names,
        "entries": entries_json,
        "truncated": truncated,
        "corrupt": corrupt,
        "warning": warning,
        "blocks": blocks
    })
}
