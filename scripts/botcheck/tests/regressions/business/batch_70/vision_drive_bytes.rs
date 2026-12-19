//! Byte, hashing and base64 helpers for the Vision -> Drive model.

pub fn bytes_to_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        let first = bytes[index];
        let second = if index + 1 < bytes.len() { bytes[index + 1] } else { 0 };
        let third = if index + 2 < bytes.len() { bytes[index + 2] } else { 0 };
        out.push(TABLE[(first >> 2) as usize] as char);
        out.push(TABLE[((((first & 3) << 4) | (second >> 4)) & 63) as usize] as char);
        if index + 1 < bytes.len() {
            out.push(TABLE[((((second & 15) << 2) | (third >> 6)) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if index + 2 < bytes.len() {
            out.push(TABLE[(third & 63) as usize] as char);
        } else {
            out.push('=');
        }
        index += 3;
    }
    out
}

pub fn utf8_hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        out.push_str(&format!("{:02x}", byte));
    }
    out
}

pub fn base64_decode(text: &str) -> Vec<u8> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lookup = [255u8; 256];
    for (value, byte) in TABLE.iter().enumerate() {
        lookup[*byte as usize] = value as u8;
    }
    let input = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index + 3 < input.len() {
        let a = lookup[input[index] as usize];
        let b = lookup[input[index + 1] as usize];
        let c = if input[index + 2] == b'=' {
            0
        } else {
            lookup[input[index + 2] as usize]
        };
        let d = if input[index + 3] == b'=' {
            0
        } else {
            lookup[input[index + 3] as usize]
        };
        out.push((a << 2) | (b >> 4));
        if input[index + 2] != b'=' {
            out.push((b << 4) | (c >> 2));
        }
        if input[index + 3] != b'=' {
            out.push((c << 6) | d);
        }
        index += 4;
    }
    out
}

pub fn checksum(bytes: &[u8]) -> String {
    let mut hash: u32 = 0x811c9dc5;
    for byte in bytes {
        hash ^= *byte as u32;
        let mixed = hash
            .wrapping_shl(1)
            .wrapping_add(hash.wrapping_shl(4))
            .wrapping_add(hash.wrapping_shl(7))
            .wrapping_add(hash.wrapping_shl(8))
            .wrapping_add(hash.wrapping_shl(24));
        hash = hash.wrapping_add(mixed);
    }
    format!("{:08x}", hash)
}
