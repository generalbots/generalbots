//! Compatibility post-processing for MPP14 bytes from the vendored writer.
//!
//! The vendored `alterion-mpp-parser` writer is intentionally left untouched
//! so upstream updates remain drop-in. Its MPP14 output is missing presentation
//! storage. Calendar shifts are already in MPP14 layout in the vendored writer.
//! This module patches the compound file after the vendored writer returns:
//!
//! - `/   214` presentation storage (`Props` and empty view/table streams)
//! - table `Props` custom-field slots for tasks, resources and assignments
//! - an RTF notes entry for every assignment so readers enumerate bookings
//!
//! Callers must still keep native save gated by the verified-writer contract.

use std::io::{Cursor, Read, Write};

const ROOT: &str = "/   114";
const PRESENTATION_ROOT: &str = "/   214";
const TABLE_CUSTOM_FIELDS: u32 = 0x0440_0001;
const MAGIC: u32 = 0xFADF_ADBA;
const BOOKING_BASE: u32 = 0x0F40_0000;
const BOOKING_NOTES: u16 = 71;
const EMPTY_RTF: &[u8] =
    b"{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0\\fnil Segoe UI;}}\\uc1\\pard\\f0\\fs20 }";

struct VarEntry {
    uid: u32,
    key: u32,
    value: Vec<u8>,
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(raw))
}

fn read_stream(
    file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>,
    path: &str,
) -> Result<Vec<u8>, String> {
    let mut stream = file
        .open_stream(path)
        .map_err(|error| format!("could not open {path}: {error}"))?;
    let mut bytes = Vec::new();
    stream
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {path}: {error}"))?;
    Ok(bytes)
}

fn write_stream(
    file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>,
    path: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let mut stream = file
        .create_stream(path)
        .map_err(|error| format!("could not create {path}: {error}"))?;
    stream
        .write_all(bytes)
        .map_err(|error| format!("could not write {path}: {error}"))
}

fn ensure_storage(
    file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>,
    path: &str,
) -> Result<(), String> {
    if !file.is_storage(path) {
        file.create_storage(path)
            .map_err(|error| format!("could not create storage {path}: {error}"))?;
    }
    Ok(())
}

fn props_stream(entries: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (key, value) in entries {
        body.extend_from_slice(&(value.len() as u32).to_le_bytes());
        body.extend_from_slice(&key.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(value);
        if !value.len().is_multiple_of(2) {
            body.push(0);
        }
    }
    let size = (16 + body.len() - 4) as u32;
    let mut out = Vec::with_capacity(16 + body.len());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn ensure_props_entry(existing: &[u8], key: u32, value: &[u8]) -> Result<Vec<u8>, String> {
    if existing.len() < 16 {
        return Err("table Props stream is truncated".to_string());
    }
    let count = read_u32(existing, 12).ok_or_else(|| "missing Props count".to_string())? as usize;
    let mut at = 16usize;
    for _ in 0..count {
        let size = read_u32(existing, at).ok_or_else(|| "truncated Props entry".to_string())? as usize;
        let entry_key =
            read_u32(existing, at + 4).ok_or_else(|| "truncated Props entry".to_string())?;
        if entry_key == key {
            return Ok(existing.to_vec());
        }
        let padded = size + (size & 1);
        at = at
            .checked_add(12)
            .and_then(|value| value.checked_add(padded))
            .ok_or_else(|| "Props entry offset overflow".to_string())?;
        if at > existing.len() {
            return Err("Props entry exceeds stream".to_string());
        }
    }
    let mut out = existing.to_vec();
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(&key.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(value);
    if !value.len().is_multiple_of(2) {
        out.push(0);
    }
    let size = u32::try_from(out.len().saturating_sub(4))
        .map_err(|_| "Props stream too large".to_string())?;
    let next_count =
        u32::try_from(count + 1).map_err(|_| "too many Props entries".to_string())?;
    out[0..4].copy_from_slice(&size.to_le_bytes());
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out[12..16].copy_from_slice(&next_count.to_le_bytes());
    Ok(out)
}

fn write_presentation(file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>) -> Result<(), String> {
    ensure_storage(file, PRESENTATION_ROOT)?;
    write_stream(file, &format!("{PRESENTATION_ROOT}/Props"), &props_stream(&[]))?;
    let mut var_meta = vec![0u8; 24];
    var_meta[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    let mut fixed_meta = vec![0u8; 16];
    fixed_meta[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    fixed_meta[4..8].copy_from_slice(&4u32.to_le_bytes());
    for name in [
        "CV_iew", "CReport", "CGrouping", "CFilter", "CTable", "CEdl", "CMap", "CDrawing",
    ] {
        let at = format!("{PRESENTATION_ROOT}/{name}");
        ensure_storage(file, &at)?;
        write_stream(file, &format!("{at}/VarMeta"), &var_meta)?;
        write_stream(file, &format!("{at}/Var2Data"), &[])?;
        write_stream(file, &format!("{at}/FixedMeta"), &fixed_meta)?;
        write_stream(file, &format!("{at}/FixedData"), &[])?;
    }
    ensure_storage(file, &format!("{PRESENTATION_ROOT}/CVba"))
}

fn parse_var_entries(var_meta: &[u8], var2_data: &[u8]) -> Result<Vec<VarEntry>, String> {
    if var_meta.len() < 24 {
        return Err("VarMeta stream is truncated".to_string());
    }
    let count = read_u32(var_meta, 8).ok_or_else(|| "missing VarMeta count".to_string())? as usize;
    let needed = count
        .checked_mul(12)
        .and_then(|value| value.checked_add(24))
        .ok_or_else(|| "VarMeta entry count overflow".to_string())?;
    if var_meta.len() < needed {
        return Err("VarMeta entries are truncated".to_string());
    }
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let at = 24 + index * 12;
        let uid = read_u32(var_meta, at).ok_or_else(|| "truncated VarMeta".to_string())?;
        let offset =
            read_u32(var_meta, at + 4).ok_or_else(|| "truncated VarMeta".to_string())? as usize;
        let key = read_u32(var_meta, at + 8).ok_or_else(|| "truncated VarMeta".to_string())?;
        let len = read_u32(var2_data, offset).ok_or_else(|| "truncated Var2Data".to_string())? as usize;
        let start = offset
            .checked_add(4)
            .ok_or_else(|| "Var2Data offset overflow".to_string())?;
        let end = start
            .checked_add(len)
            .ok_or_else(|| "Var2Data length overflow".to_string())?;
        let value = var2_data
            .get(start..end)
            .ok_or_else(|| "Var2Data value is truncated".to_string())?
            .to_vec();
        entries.push(VarEntry { uid, key, value });
    }
    Ok(entries)
}

fn build_var_streams(mut entries: Vec<VarEntry>) -> Result<(Vec<u8>, Vec<u8>), String> {
    entries.sort_by_key(|entry| (entry.uid, entry.key));
    let mut var2_data = Vec::new();
    let mut index = Vec::new();
    for entry in entries {
        let offset = u32::try_from(var2_data.len())
            .map_err(|_| "Var2Data stream too large".to_string())?;
        index.extend_from_slice(&entry.uid.to_le_bytes());
        index.extend_from_slice(&offset.to_le_bytes());
        index.extend_from_slice(&entry.key.to_le_bytes());
        let len = u32::try_from(entry.value.len())
            .map_err(|_| "variable value too large".to_string())?;
        var2_data.extend_from_slice(&len.to_le_bytes());
        var2_data.extend_from_slice(&entry.value);
    }
    let count = u32::try_from(index.len() / 12)
        .map_err(|_| "too many variable entries".to_string())?;
    let data_len =
        u32::try_from(var2_data.len()).map_err(|_| "Var2Data stream too large".to_string())?;
    let mut var_meta = vec![0u8; 24];
    var_meta[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    var_meta[8..12].copy_from_slice(&count.to_le_bytes());
    var_meta[20..24].copy_from_slice(&data_len.to_le_bytes());
    var_meta.extend_from_slice(&index);
    Ok((var_meta, var2_data))
}

fn rewrite_assignments(
    file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>,
    booking_count: usize,
) -> Result<(), String> {
    let meta_path = format!("{ROOT}/TBkndAssn/VarMeta");
    let data_path = format!("{ROOT}/TBkndAssn/Var2Data");
    let meta = read_stream(file, &meta_path)?;
    let data = read_stream(file, &data_path)?;
    let mut entries = parse_var_entries(&meta, &data)?;
    let notes_key = BOOKING_BASE | u32::from(BOOKING_NOTES);
    for index in 0..booking_count {
        let uid = u32::try_from(index + 1).map_err(|_| "too many assignments".to_string())?;
        if !entries
            .iter()
            .any(|entry| entry.uid == uid && entry.key == notes_key)
        {
            entries.push(VarEntry {
                uid,
                key: notes_key,
                value: EMPTY_RTF.to_vec(),
            });
        }
    }
    let (meta, data) = build_var_streams(entries)?;
    write_stream(file, &meta_path, &meta)?;
    write_stream(file, &data_path, &data)
}

/// Patch bytes returned by `alterion_mpp_parser::to_bytes` into an MPP14 file
/// accepted by MPXJ and ProjectLibre.
pub fn finalize_mpp14(bytes: Vec<u8>, booking_count: usize) -> Result<Vec<u8>, String> {
    let mut file = cfb::OpenOptions::new()
        .open_with(Cursor::new(bytes))
        .map_err(|error| format!("could not reopen MPP container: {error}"))?;
    write_presentation(&mut file)?;
    for table in ["TBkndTask", "TBkndRsc", "TBkndAssn"] {
        let path = format!("{ROOT}/{table}/Props");
        let existing = read_stream(&mut file, &path)?;
        let updated = ensure_props_entry(&existing, TABLE_CUSTOM_FIELDS, &[0u8; 12])?;
        write_stream(&mut file, &path, &updated)?;
    }
    rewrite_assignments(&mut file, booking_count)?;
    // Preserve TBkndCal verbatim. Reinterpreting adjacent u16 starts as a
    // u32 corrupts split shifts and can reject otherwise valid calendars.
    file.flush()
        .map_err(|error| format!("could not flush MPP container: {error}"))?;
    Ok(file.into_inner().into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn props_entry_is_appended_once() {
        let empty = props_stream(&[]);
        let once = ensure_props_entry(&empty, TABLE_CUSTOM_FIELDS, &[0u8; 12]).expect("props");
        let twice = ensure_props_entry(&once, TABLE_CUSTOM_FIELDS, &[0u8; 12]).expect("props");
        assert_eq!(once, twice);
        assert_eq!(read_u32(&once, 12), Some(1));
        assert_eq!(read_u32(&once, 16), Some(12));
        assert_eq!(read_u32(&once, 20), Some(TABLE_CUSTOM_FIELDS));
    }

    #[test]
    fn variable_entries_round_trip_through_rebuild() {
        let entries = vec![VarEntry {
            uid: 1,
            key: BOOKING_BASE | u32::from(BOOKING_NOTES),
            value: EMPTY_RTF.to_vec(),
        }];
        let (meta, data) = build_var_streams(entries).expect("builds");
        let parsed = parse_var_entries(&meta, &data).expect("parses");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].uid, 1);
        assert_eq!(parsed[0].value, EMPTY_RTF);
    }
}
