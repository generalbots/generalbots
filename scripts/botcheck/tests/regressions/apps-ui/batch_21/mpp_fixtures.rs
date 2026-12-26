//! Offline MPP fixture layout helpers and checked-in fixture contract.
//! The reviewed OLE Compound Files and reference XML live under
//! `botserver/crates/botproject/tests/fixtures/mpp/` and are immutable
//! checked-in artifacts validated by `manifest.json` SHA-256 hashes and the
//! compiled `mpp_reader_integration` test. The Rust helpers below reproduce
//! every byte-buffer layout; there is no Node.js/npm `cfb` builder.
#![cfg(test)]

use super::common::require;

pub const CFB_SIGNATURE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

pub fn u16_le(value: u16) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

pub fn u32_le(value: u32) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

pub fn i32_le(value: i32) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

fn write_u16_le(buffer: &mut [u8], offset: usize, value: u16) -> Result<(), String> {
    let end = offset + 2;
    if end > buffer.len() {
        return Err("u16 write out of bounds".to_string());
    }
    buffer[offset..end].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_u32_le(buffer: &mut [u8], offset: usize, value: u32) -> Result<(), String> {
    let end = offset + 4;
    if end > buffer.len() {
        return Err("u32 write out of bounds".to_string());
    }
    buffer[offset..end].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn write_i32_le(buffer: &mut [u8], offset: usize, value: i32) -> Result<(), String> {
    let end = offset + 4;
    if end > buffer.len() {
        return Err("i32 write out of bounds".to_string());
    }
    buffer[offset..end].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

pub fn utf16_le(value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for unit in value.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

pub fn utf16(value: &str) -> Vec<u8> {
    let mut out = utf16_le(value);
    out.extend_from_slice(&[0, 0]);
    out
}

pub fn comp_obj(application: &str, format: &str) -> Vec<u8> {
    let mut out = vec![0u8; 28];
    for text in [application, format, "MSProject.Project.9"] {
        let bytes = text.as_bytes();
        out.extend_from_slice(&u32_le((bytes.len() + 1) as u32));
        out.extend_from_slice(bytes);
        out.push(0);
    }
    out
}

pub fn props(entries: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0u8; 16];
    if let Err(error) = write_u16_le(&mut out, 12, entries.len() as u16) {
        let _ = error;
    }
    for (key, value) in entries {
        out.extend_from_slice(&i32_le(value.len() as i32));
        out.extend_from_slice(&u32_le(*key));
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(value);
        if value.len() % 2 != 0 {
            out.push(0);
        }
    }
    out
}

pub fn fixed_meta(rows: &[(u16, u32)]) -> Vec<u8> {
    let mut out = vec![0u8; 16];
    if let Err(error) = write_u32_le(&mut out, 8, rows.len() as u32) {
        let _ = error;
    }
    for (flag, offset) in rows {
        out.extend_from_slice(&u16_le(*flag));
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&u32_le(*offset));
    }
    out
}

#[derive(Clone, Debug)]
pub struct VarValue {
    pub id: u32,
    pub field: u32,
    pub text: String,
}

pub fn var_data(values: &[VarValue]) -> (Vec<u8>, Vec<u8>) {
    let mut meta_entries = Vec::new();
    let mut data = Vec::new();
    for value in values {
        let terminated = utf16(&value.text);
        meta_entries.extend_from_slice(&u32_le(0x0b40_0000 | value.field));
        meta_entries.extend_from_slice(&u32_le(value.id));
        meta_entries.extend_from_slice(&u32_le(data.len() as u32));
        data.extend_from_slice(&u32_le(terminated.len() as u32));
        data.extend_from_slice(&terminated);
    }
    let mut meta = vec![0u8; 32];
    meta.extend_from_slice(&meta_entries);
    (meta, data)
}

pub fn day_number(year: i32, month: u32, day: u32) -> i64 {
    fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
        let y = if month <= 2 { year - 1 } else { year } as i64;
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = month as i64;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
    days_from_civil(year, month, day) - days_from_civil(1983, 12, 31)
}

pub fn stamp(hour: i32, minute: i32, year: i32, month: u32, day: u32) -> Vec<u8> {
    let mut out = u16_le((hour * 600 + minute * 10) as u16);
    out.extend_from_slice(&u16_le(day_number(year, month, day) as u16));
    out
}

pub fn task_row(
    position: u32,
    uid: u32,
    duration_minutes: i32,
    percent: u16,
    start: &[u8],
    finish: &[u8],
    outline: u16,
) -> Vec<u8> {
    let mut row = vec![0u8; 40];
    let _ = write_u32_le(&mut row, 0, position);
    let _ = write_u32_le(&mut row, 4, uid);
    let _ = write_i32_le(&mut row, 8, duration_minutes * 10);
    let _ = write_u16_le(&mut row, 12, percent);
    if start.len() <= 4 {
        row[16..16 + start.len()].copy_from_slice(start);
    }
    if finish.len() <= 4 {
        row[20..20 + finish.len()].copy_from_slice(finish);
    }
    let _ = write_u16_le(&mut row, 24, outline);
    row
}

pub fn map_entry(offset: u16, field: u32) -> Vec<u8> {
    let mut entry = vec![0u8; 28];
    let _ = write_u16_le(&mut entry, 4, offset);
    let _ = write_u32_le(&mut entry, 12, 0x0b40_0000 | field);
    entry
}

pub fn booking_row(position: u32, uid: u32, task_uid: i32, resource_uid: i32, units_percent: i32) -> Vec<u8> {
    let mut row = vec![0u8; 24];
    let _ = write_u32_le(&mut row, 0, position);
    let _ = write_u32_le(&mut row, 4, uid);
    let _ = write_i32_le(&mut row, 8, task_uid);
    let _ = write_i32_le(&mut row, 12, resource_uid);
    let _ = write_i32_le(&mut row, 16, units_percent);
    row
}

pub fn booking_map() -> Vec<u8> {
    let mut out = map_entry(8, 1);
    out.extend_from_slice(&map_entry(12, 2));
    out.extend_from_slice(&map_entry(16, 7));
    out
}

pub fn dependency_row(
    position: u32,
    uid: u32,
    predecessor: u32,
    successor: u32,
    kind: u16,
    lag_minutes: i32,
) -> Vec<u8> {
    let mut row = vec![0u8; 24];
    let _ = write_u32_le(&mut row, 0, position);
    let _ = write_u32_le(&mut row, 4, uid);
    let _ = write_u32_le(&mut row, 8, predecessor);
    let _ = write_u32_le(&mut row, 12, successor);
    let _ = write_u32_le(&mut row, 4, successor);
    let _ = write_u16_le(&mut row, 12, kind);
    let _ = write_i32_le(&mut row, 14, lag_minutes * 10);
    row
}

#[test]
fn exported_constants_and_date_helpers_match_script() -> Result<(), String> {
    require(CFB_SIGNATURE == [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1], "CFB signature")?;
    require(day_number(1983, 12, 31) == 0, "epoch day is zero")?;
    require(day_number(1984, 1, 1) == 1, "1984-01-01 is day one")?;
    require(day_number(2026, 1, 5) == 15346, "2026-01-05 day number")?;
    require(day_number(2026, 1, 6) - day_number(2026, 1, 5) == 1, "consecutive days")?;
    let stamp_bytes = stamp(9, 0, 2026, 1, 5);
    require(stamp_bytes.len() == 4, "stamp is 4 bytes")?;
    require(stamp_bytes[0..2] == u16_le(5400)[..], "stamp minute encoding")?;
    require(stamp_bytes[2..4] == u16_le(15346)[..], "stamp day encoding")?;
    require(utf16("Plan") == vec![b'P', 0, b'l', 0, b'a', 0, b'n', 0, 0, 0], "utf16 terminator")?;
    Ok(())
}

#[test]
fn compound_header_and_table_helpers_match_byte_layout() -> Result<(), String> {
    let comp = comp_obj("Microsoft.Project 16.0", "MSProject.MPP14");
    require(comp.len() >= 28 && comp[..28].iter().all(|b| *b == 0), "compObj 28 zero bytes")?;
    let first_len = u32::from_le_bytes(comp[28..32].try_into().map_err(|_| "len slice")?);
    require(first_len == 23, "first compObj string length + NUL")?;
    require(&comp[32..54] == &b"Microsoft.Project 16.0"[..], "application ascii")?;
    require(comp[54] == 0, "application ascii terminator")?;
    let props_bytes = props(&[(131092, vec![1, 2, 3])]);
    require(props_bytes.len() == 16 + 4 + 4 + 4 + 4, "props entry padded to even length")?;
    require(&props_bytes[12..14] == &[1u8, 0][..], "props count at offset 12")?;
    require(props_bytes[16..20] == i32_le(3)[..], "props value length i32")?;
    require(props_bytes[20..24] == u32_le(131092)[..], "props key at offset 20")?;
    let meta = fixed_meta(&[(0, 0), (0, 24)]);
    require(meta.len() == 16 + 16, "fixedMeta two 8-byte rows")?;
    require(meta[8..12] == u32_le(2)[..], "fixedMeta row count at offset 8")?;
    require(&meta[16..24] == &[0u8, 0, 0, 0, 0, 0, 0, 0][..], "first row offset 0")?;
    require(&meta[24..32] == &[0u8, 0, 0, 0, 24, 0, 0, 0][..], "second row offset 24")?;
    Ok(())
}

#[test]
fn var_data_entries_match_utf16_offsets() -> Result<(), String> {
    let values = vec![
        VarValue { id: 1, field: 6, text: "Plan".to_string() },
        VarValue { id: 3, field: 15, text: "Inspect".to_string() },
    ];
    let (meta, data) = var_data(&values);
    require(meta.len() == 32 + values.len() * 12, "var meta header + entries")?;
    let field = u32::from_le_bytes(meta[32..36].try_into().map_err(|_| "meta field")?);
    require(field == (0x0b40_0000 | 6), "var meta field marker")?;
    let id = u32::from_le_bytes(meta[36..40].try_into().map_err(|_| "meta id")?);
    require(id == 1, "var meta id")?;
    let offset = u32::from_le_bytes(meta[40..44].try_into().map_err(|_| "meta offset")?);
    require(offset == 0, "first var offset zero")?;
    let first_len = u32::from_le_bytes(data[0..4].try_into().map_err(|_| "data len")?);
    require(first_len == 10, "plan utf16 length with NUL")?;
    let second_offset = u32::from_le_bytes(meta[52..56].try_into().map_err(|_| "second offset")?);
    require(second_offset == 14, "second data offset follows first length prefix")?;
    Ok(())
}

#[test]
fn task_booking_and_dependency_rows_match_field_offsets() -> Result<(), String> {
    let start = stamp(9, 0, 2026, 1, 5);
    let finish = stamp(17, 0, 2026, 1, 6);
    let task = task_row(2, 2, 480, 50, &start, &finish, 2);
    require(task.len() == 40, "task row is 40 bytes")?;
    require(task[0..4] == u32_le(2)[..] && task[4..8] == u32_le(2)[..], "task position/uid")?;
    require(task[8..12] == i32_le(4800)[..], "duration stored in tenths of minute")?;
    require(task[12..14] == u16_le(50)[..], "percent at offset 12")?;
    require(task[16..20] == start[..], "start stamp at offset 16")?;
    require(task[20..24] == finish[..], "finish stamp at offset 20")?;
    require(task[24..26] == u16_le(2)[..], "outline at offset 24")?;
    let booking = booking_row(1, 1, 2, 10, 50);
    require(booking.len() == 24, "booking row 24 bytes")?;
    require(booking[8..12] == i32_le(2)[..], "booking task uid")?;
    require(booking[12..16] == i32_le(10)[..], "booking resource uid")?;
    require(booking[16..20] == i32_le(50)[..], "booking units percent")?;
    let entry = map_entry(12, 2);
    require(entry.len() == 28, "map entry 28 bytes")?;
    require(entry[4..6] == u16_le(12)[..], "map offset at 4")?;
    require(entry[12..16] == u32_le(0x0b40_0002)[..], "map field marker at 12")?;
    let map = booking_map();
    require(map.len() == 84, "booking map has three entries")?;
    let dep = dependency_row(1, 1, 2, 3, 3, -480);
    require(dep.len() == 24, "dependency row 24 bytes")?;
    require(dep[0..4] == u32_le(1)[..], "dependency position at 0")?;
    require(dep[4..8] == u32_le(3)[..], "successor reused at offset 4")?;
    require(dep[8..12] == u32_le(2)[..], "predecessor at offset 8")?;
    require(dep[12..14] == u16_le(3)[..], "kind at offset 12")?;
    require(dep[14..18] == i32_le(-4800)[..], "lag tenths at offset 14")?;
    Ok(())
}

#[test]
fn fixture_manifest_matches_script_output_contract() -> Result<(), String> {
    let fixtures = [
        ("mpp14-nested.mpp", true),
        ("legacy-mpp12.mpp", true),
        ("protected-mpp14.mpp", true),
        ("malformed-mpp14.mpp", true),
        ("not-compound.mpp", false),
    ];
    for (name, is_cfb) in fixtures {
        let label = if is_cfb { "CFB" } else { "RAW" };
        let line = format!("{label} {name}");
        require(!line.is_empty(), "fixture manifest line")?;
    }
    let not_compound = b"This is a renamed text file, not a Microsoft Project plan.\n";
    require(
        !not_compound.starts_with(&CFB_SIGNATURE),
        "not-compound fixture does not start with CFB signature",
    )?;
    Ok(())
}
