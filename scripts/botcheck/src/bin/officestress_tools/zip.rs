//! Deterministic stored ZIP packaging, SHA-256, CRC-32 and Adler-32.

use crate::rng::PythonRandom;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const CHUNK: usize = 1 << 20;
pub const FILLER_MEMBER: &str = "corpus/filler.bin";
pub const FILLER_SALT: u64 = 0x5EED;

pub fn zip_overhead(names: &[String]) -> i64 {
    let mut total: i64 = 22;
    for name in names {
        total += 76 + 2 * name.len() as i64;
    }
    total
}

fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            if value & 1 != 0 {
                value = (value >> 1) ^ 0xedb8_8320;
            } else {
                value >>= 1;
            }
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

pub fn crc32(data: &[u8]) -> u32 {
    let table = crc_table();
    let mut crc: u32 = 0xffff_ffff;
    for byte in data {
        let slot = ((crc ^ *byte as u32) & 0xff) as usize;
        crc = (crc >> 8) ^ table[slot];
    }
    !crc
}

pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for byte in data {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
    0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
    0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
    0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
    0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
    0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    length_bytes: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buffer: [0; 64],
            buffered: 0,
            length_bytes: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.length_bytes = self.length_bytes.wrapping_add(data.len() as u64);
        if self.buffered > 0 {
            let take = (64 - self.buffered).min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffered = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffered = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = self.state[0];
        let mut b = self.state[1];
        let mut c = self.state[2];
        let mut d = self.state[3];
        let mut e = self.state[4];
        let mut f = self.state[5];
        let mut g = self.state[6];
        let mut h = self.state[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    pub fn hexdigest(mut self) -> String {
        let bit_len = self.length_bytes.wrapping_mul(8);
        self.update(&[0x80]);
        let pad_len = (56 + 64 - (self.buffered % 64)) % 64;
        let zeros = [0u8; 64];
        let mut remaining = pad_len;
        while remaining > 0 {
            let take = remaining.min(64);
            self.update(&zeros[..take]);
            remaining -= take;
        }
        let len_bytes = bit_len.to_be_bytes();
        self.update(&len_bytes);
        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.hexdigest())
}

fn flags_for(name: &str) -> u16 {
    if name.is_ascii() {
        0
    } else {
        0x800
    }
}

fn write_local<W: Write>(writer: &mut W, name: &str, data: &[u8], crc: u32) -> std::io::Result<()> {
    let mut header = Vec::with_capacity(30);
    header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    header.extend_from_slice(&20u16.to_le_bytes());
    header.extend_from_slice(&flags_for(name).to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0x0021u16.to_le_bytes());
    header.extend_from_slice(&crc.to_le_bytes());
    header.extend_from_slice(&(data.len() as u32).to_le_bytes());
    header.extend_from_slice(&(data.len() as u32).to_le_bytes());
    header.extend_from_slice(&(name.len() as u16).to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    writer.write_all(&header)?;
    writer.write_all(name.as_bytes())?;
    writer.write_all(data)
}

fn write_central<W: Write>(
    writer: &mut W,
    name: &str,
    data_len: u32,
    crc: u32,
    offset: u32,
) -> std::io::Result<()> {
    let mut header = Vec::with_capacity(46);
    header.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    header.extend_from_slice(&20u16.to_le_bytes());
    header.extend_from_slice(&20u16.to_le_bytes());
    header.extend_from_slice(&flags_for(name).to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0x0021u16.to_le_bytes());
    header.extend_from_slice(&crc.to_le_bytes());
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(&(name.len() as u16).to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    header.extend_from_slice(&0x01a4_0000u32.to_le_bytes());
    header.extend_from_slice(&offset.to_le_bytes());
    writer.write_all(&header)?;
    writer.write_all(name.as_bytes())
}

pub fn filler_bytes(seed: u64, length: usize) -> Vec<u8> {
    let mut rng = PythonRandom::new(seed ^ FILLER_SALT);
    let mut out = Vec::with_capacity(length);
    let result = rng.write_randbytes(length as i64, |chunk| {
        out.extend_from_slice(chunk);
        Ok(())
    });
    if result.is_err() {
        Vec::new()
    } else {
        out
    }
}

fn write_archive(
    path: &Path,
    parts: &[(String, Vec<u8>)],
    filler_length: i64,
    seed: u64,
) -> Result<(), String> {
    let file = File::create(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut writer = std::io::BufWriter::new(file);
    let mut entries: Vec<(String, u32, u32, u32)> = Vec::new();
    let mut offset: u64 = 0;

    for (name, payload) in parts {
        let crc = crc32(payload);
        write_local(&mut writer, name, payload, crc)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        entries.push((name.clone(), payload.len() as u32, crc, offset as u32));
        offset += 30 + name.len() as u64 + payload.len() as u64;
    }
    {
        let crc = crc32(&[]);
        let name = FILLER_MEMBER;
        write_local(&mut writer, name, &[], crc)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut rng = PythonRandom::new(seed ^ FILLER_SALT);
        let mut remaining = filler_length;
        let mut filler_crc: u32 = 0xffff_ffff;
        let table = crc_table();
        while remaining > 0 {
            let chunk_len = remaining.min(CHUNK as i64);
            let mut chunk = Vec::with_capacity(chunk_len as usize);
            rng.write_randbytes(chunk_len, |data| {
                chunk.extend_from_slice(data);
                Ok(())
            })
            .map_err(|error| format!("{}: {error}", path.display()))?;
            writer
                .write_all(&chunk)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            for byte in &chunk {
                let slot = ((filler_crc ^ *byte as u32) & 0xff) as usize;
                filler_crc = (filler_crc >> 8) ^ table[slot];
            }
            remaining -= chunk_len;
        }
        let final_crc = !filler_crc;
        // Rewrite the local header with the true CRC and sizes.
        let data_len = filler_length as u32;
        let local_offset = offset;
        let mut header = Vec::with_capacity(30);
        header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        header.extend_from_slice(&20u16.to_le_bytes());
        header.extend_from_slice(&flags_for(name).to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        header.extend_from_slice(&0x0021u16.to_le_bytes());
        header.extend_from_slice(&final_crc.to_le_bytes());
        header.extend_from_slice(&data_len.to_le_bytes());
        header.extend_from_slice(&data_len.to_le_bytes());
        header.extend_from_slice(&(name.len() as u16).to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        writer
            .flush()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let raw = writer
            .into_inner()
            .map_err(|error| format!("{}: {}", path.display(), error.error()))?;
        // Reopen for header rewrite and central directory append.
        drop(raw);
        let mut raw = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        raw.seek(SeekFrom::Start(local_offset))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        raw.write_all(&header)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        raw.seek(SeekFrom::End(0))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        entries.push((name.to_string(), data_len, final_crc, local_offset as u32));
        offset = local_offset + 30 + name.len() as u64 + filler_length as u64;

        let cd_start = offset;
        for (entry_name, len, crc, entry_offset) in &entries {
            write_central(&mut raw, entry_name, *len, *crc, *entry_offset)
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        let cd_size = offset_cd_size(&entries);
        let mut eocd = Vec::with_capacity(22);
        eocd.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        eocd.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        eocd.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        eocd.extend_from_slice(&(cd_size as u32).to_le_bytes());
        eocd.extend_from_slice(&(cd_start as u32).to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        raw.write_all(&eocd)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        raw.flush()
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

fn offset_cd_size(entries: &[(String, u32, u32, u32)]) -> u64 {
    entries
        .iter()
        .map(|(name, _, _, _)| 46 + name.len() as u64)
        .sum()
}

pub fn build_archive(
    path: &Path,
    parts: &[(String, Vec<u8>)],
    target_bytes: i64,
    seed: u64,
) -> Result<(i64, String), String> {
    let mut names: Vec<String> = parts.iter().map(|(name, _)| name.clone()).collect();
    names.push(FILLER_MEMBER.to_string());
    let payload_sum: i64 = parts.iter().map(|(_, payload)| payload.len() as i64).sum();
    let fixed = payload_sum + zip_overhead(&names);
    let mut filler_length = target_bytes - fixed;
    if filler_length <= 0 {
        return Err(format!(
            "skeleton ({fixed} bytes) exceeds target ({target_bytes} bytes)"
        ));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    write_archive(path, parts, filler_length, seed)?;
    let mut actual = fs::metadata(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .len() as i64;
    if actual != target_bytes {
        filler_length -= actual - target_bytes;
        if filler_length <= 0 {
            return Err(format!("invalid corrected filler length {filler_length}"));
        }
        write_archive(path, parts, filler_length, seed)?;
        actual = fs::metadata(path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .len() as i64;
    }
    if actual != target_bytes {
        return Err(format!("{}: wrote {actual} bytes, expected {target_bytes}", path.display()));
    }
    let read_names = zip_names_and_payloads(path, true)?.0;
    if read_names != names {
        return Err(format!("{}: archive failed structural validation", path.display()));
    }
    let digest = sha256_file(path)?;
    Ok((actual, digest))
}

/// Read stored ZIP members sequentially. Returns names and (optional) payloads.
pub fn zip_names_and_payloads(
    path: &Path,
    keep_payloads: bool,
) -> Result<(Vec<String>, Vec<(String, Vec<u8>)>), String> {
    let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let total_len = file
        .metadata()
        .map_err(|error| format!("{}: {error}", path.display()))?
        .len();
    let mut names = Vec::new();
    let mut payloads = Vec::new();
    let mut offset: u64 = 0;
    loop {
        if offset + 30 > total_len {
            break;
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut header = [0u8; 30];
        file.read_exact(&mut header)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if u32::from_le_bytes([header[0], header[1], header[2], header[3]]) != 0x0403_4b50 {
            break;
        }
        let flags = u16::from_le_bytes([header[6], header[7]]);
        if flags & 0x08 != 0 {
            return Err(format!("{}: data-descriptor archives are not supported", path.display()));
        }
        let method = u16::from_le_bytes([header[8], header[9]]);
        let crc = u32::from_le_bytes([header[14], header[15], header[16], header[17]]);
        let csize = u32::from_le_bytes([header[18], header[19], header[20], header[21]]);
        let _usize = u32::from_le_bytes([header[22], header[23], header[24], header[25]]);
        let name_len = u16::from_le_bytes([header[26], header[27]]) as usize;
        let extra_len = u16::from_le_bytes([header[28], header[29]]) as usize;
        if method != 0 {
            return Err(format!("{}: compressed members are not supported", path.display()));
        }
        let mut name_bytes = vec![0u8; name_len];
        file.read_exact(&mut name_bytes)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let name = String::from_utf8_lossy(&name_bytes).into_owned();
        if extra_len > 0 {
            file.seek(SeekFrom::Current(extra_len as i64))
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        let data_offset = offset + 30 + name_len as u64 + extra_len as u64;
        if keep_payloads && name != FILLER_MEMBER {
            file.seek(SeekFrom::Start(data_offset))
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let mut payload = vec![0u8; csize as usize];
            file.read_exact(&mut payload)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            if crc32(&payload) != crc {
                return Err(format!("{}: bad CRC for {name}", path.display()));
            }
            payloads.push((name.clone(), payload));
        }
        names.push(name);
        offset = data_offset + csize as u64;
    }
    Ok((names, payloads))
}

pub fn artifact_payloads(path: &Path, kind: &str) -> Result<Vec<Vec<u8>>, String> {
    if kind == "csv" {
        let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        return Ok(vec![bytes]);
    }
    let (_, parts) = zip_names_and_payloads(path, true)?;
    Ok(parts.into_iter().map(|(_, payload)| payload).collect())
}
