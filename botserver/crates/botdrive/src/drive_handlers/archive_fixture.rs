//! #4663 — Deterministic in-memory archive fixtures (no binary fixtures on
//! disk, no external tools). Used by the offline Rust regression tests.

pub(super) fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub(super) fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Stored ZIP with explicit flags. `clen` overrides the recorded compressed
/// size for bomb/budget tests while the local body stays `body`.
pub(super) fn make_zip(
    entries: &[(&str, &[u8], u16, Option<u32>)],
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, body, flags, compressed_override) in entries {
        let local_offset = out.len() as u32;
        let crc = 0u32;
        out.extend_from_slice(b"PK\x03\x04");
        push_u16(&mut out, 20);
        push_u16(&mut out, *flags);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, crc);
        let compressed = compressed_override.unwrap_or(body.len() as u32);
        push_u32(&mut out, compressed);
        push_u32(&mut out, body.len() as u32);
        push_u16(&mut out, name.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(*body);

        central.extend_from_slice(b"PK\x01\x02");
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, *flags);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, crc);
        push_u32(&mut central, compressed);
        push_u32(&mut central, body.len() as u32);
        push_u16(&mut central, name.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, local_offset);
        central.extend_from_slice(name.as_bytes());
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, entries.len() as u16);
    push_u16(&mut out, entries.len() as u16);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);
    out
}

fn write_tar_header(
    out: &mut Vec<u8>,
    name: &str,
    size: u64,
    typeflag: u8,
    mode: u32,
) {
    let mut header = [0u8; 512];
    let name_bytes = name.as_bytes();
    let copy_len = name_bytes.len().min(100);
    header[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
    let mode_text = format!("{mode:07o}\0");
    header[100..108].copy_from_slice(mode_text.as_bytes());
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    let size_text = format!("{size:011o}\0");
    header[124..136].copy_from_slice(size_text.as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[148..156].copy_from_slice(b"        ");
    header[156] = typeflag;
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let mut sum = 0u32;
    for byte in header {
        sum += u32::from(byte);
    }
    let checksum = format!("{sum:06o}\0 ");
    header[148..156].copy_from_slice(checksum.as_bytes());
    out.extend_from_slice(&header);
}

pub(super) fn make_tar(entries: &[(&str, &[u8], u8, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, body, typeflag, mode) in entries {
        write_tar_header(&mut out, name, body.len() as u64, *typeflag, *mode);
        out.extend_from_slice(*body);
        let pad = (512 - (body.len() % 512)) % 512;
        out.extend(std::iter::repeat(0u8).take(pad));
    }
    out.extend(std::iter::repeat(0u8).take(1024));
    out
}

pub(super) fn make_ar(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = b"!<arch>\n".to_vec();
    for (name, body) in entries {
        let mut header = [b' '; 60];
        let name_field = format!("{name}/");
        let name_bytes = name_field.as_bytes();
        header[..name_bytes.len().min(16)].copy_from_slice(&name_bytes[..name_bytes.len().min(16)]);
        let date = b"1700000000";
        header[16..26].copy_from_slice(date);
        header[28..34].copy_from_slice(b"000000");
        header[34..40].copy_from_slice(b"000000");
        header[40..48].copy_from_slice(b"100644  ");
        let size_text = format!("{:<10}", body.len());
        header[48..58].copy_from_slice(size_text.as_bytes());
        header[58..60].copy_from_slice(b"`\n");
        out.extend_from_slice(&header);
        let fp: &[u8] = *body;
        out.extend_from_slice(fp);
        if fp.len() % 2 == 1 {
            out.push(b'\n');
        }
    }
    out
}

pub(super) fn make_cpio(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ino = 1u32;
    for (name, body, mode) in entries {
        let namesize = name.len() + 1;
        let header = format!(
            "070701{ino:08x}{mode:08x}{uid:08x}{gid:08x}{nlink:08x}{mtime:08x}{size:08x}{devmaj:08x}{devmin:08x}{rdevmaj:08x}{rdevmin:08x}{namesize:08x}{check:08x}",
            uid = 0,
            gid = 0,
            nlink = 1,
            mtime = 1_700_000_000u32,
            size = body.len(),
            devmaj = 0,
            devmin = 0,
            rdevmaj = 0,
            rdevmin = 0,
            check = 0,
        );
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out.extend_from_slice(*body);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        ino += 1;
    }
    let trailer = "TRAILER!!!";
    let namesize = trailer.len() + 1;
    let header = format!(
        "070701{ino:08x}{mode:08x}{uid:08x}{gid:08x}{nlink:08x}{mtime:08x}{size:08x}{devmaj:08x}{devmin:08x}{rdevmaj:08x}{rdevmin:08x}{namesize:08x}{check:08x}",
        ino = ino,
        mode = 0,
        uid = 0,
        gid = 0,
        nlink = 1,
        mtime = 0,
        size = 0,
        devmaj = 0,
        devmin = 0,
        rdevmaj = 0,
        rdevmin = 0,
        check = 0,
    );
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(trailer.as_bytes());
    out.push(0);
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}
