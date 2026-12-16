//! Shared support for the offline fidelity/interop/perf tool ports.
//! Standard library only: deterministic ZIP (stored read, raw-deflate read,
//! deterministic stored write), a small strict-enough XML reader, SHA-256,
//! Python-compatible JSON rendering and a few argument/formatting helpers.

#![allow(dead_code)]

use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// fnmatch (case-sensitive, Unix shell wildcards)
// ---------------------------------------------------------------------------

pub fn fnmatchcase(name: &str, pattern: &str) -> bool {
    let n: Vec<char> = name.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    fnmatch_chars(&n, 0, &p, 0)
}

fn fnmatch_chars(n: &[char], mut ni: usize, p: &[char], mut pi: usize) -> bool {
    while pi < p.len() {
        match p[pi] {
            '*' => {
                while pi < p.len() && p[pi] == '*' {
                    pi += 1;
                }
                if pi == p.len() {
                    return true;
                }
                let mut k = ni;
                while k <= n.len() {
                    if fnmatch_chars(n, k, p, pi) {
                        return true;
                    }
                    k += 1;
                }
                return false;
            }
            '?' => {
                if ni >= n.len() {
                    return false;
                }
                ni += 1;
                pi += 1;
            }
            '[' => {
                if ni >= n.len() {
                    return false;
                }
                let mut j = pi + 1;
                let mut negate = false;
                if j < p.len() && (p[j] == '!' || p[j] == '^') {
                    negate = true;
                    j += 1;
                }
                if j < p.len() && p[j] == ']' {
                    j += 1;
                }
                let mut matched = false;
                let mut closed = false;
                let c = n[ni];
                while j < p.len() {
                    if p[j] == ']' {
                        closed = true;
                        j += 1;
                        break;
                    }
                    let start = p[j];
                    if j + 2 < p.len() && p[j + 1] == '-' && p[j + 2] != ']' {
                        let end = p[j + 2];
                        if start <= c && c <= end {
                            matched = true;
                        }
                        j += 3;
                    } else {
                        if start == c {
                            matched = true;
                        }
                        j += 1;
                    }
                }
                if !closed {
                    // treat unmatched '[' literally
                    if c != '[' {
                        return false;
                    }
                    ni += 1;
                    pi += 1;
                    continue;
                }
                if matched == negate {
                    return false;
                }
                ni += 1;
                pi = j;
            }
            ch => {
                if ni >= n.len() || n[ni] != ch {
                    return false;
                }
                ni += 1;
                pi += 1;
            }
        }
    }
    ni == n.len()
}

// ---------------------------------------------------------------------------
// CRC32 + SHA-256
// ---------------------------------------------------------------------------

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

pub fn sha256_hex(data: &[u8]) -> String {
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
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        if chunk.len() < 64 {
            continue;
        }
        let mut w = [0u32; 64];
        for i in 0..16 {
            let j = i * 4;
            w[i] = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h.iter() {
        out.push_str(&format!("{:08x}", *word));
    }
    out
}

// ---------------------------------------------------------------------------
// Deterministic ZIP: read (stored + deflate), write (stored)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipError {
    NotZip,
    Io,
}

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub crc: u32,
    pub comp_size: usize,
    pub uncomp_size: usize,
    pub local_offset: usize,
}

fn le_u16(d: &[u8], off: usize) -> Option<u16> {
    if off.checked_add(2)? <= d.len() {
        Some(u16::from_le_bytes([d[off], d[off + 1]]))
    } else {
        None
    }
}

fn le_u32(d: &[u8], off: usize) -> Option<u32> {
    if off.checked_add(4)? <= d.len() {
        Some(u32::from_le_bytes([
            d[off],
            d[off + 1],
            d[off + 2],
            d[off + 3],
        ]))
    } else {
        None
    }
}

fn le_u64(d: &[u8], off: usize) -> Option<u64> {
    if off.checked_add(8)? <= d.len() {
        let mut b = [0u8; 8];
        b.copy_from_slice(&d[off..off + 8]);
        Some(u64::from_le_bytes(b))
    } else {
        None
    }
}

pub fn zip_entries(data: &[u8]) -> Result<Vec<ZipEntry>, ZipError> {
    if data.len() < 22 {
        return Err(ZipError::NotZip);
    }
    let mut eocd = None;
    let min = data.len().saturating_sub(22 + 65535);
    let mut i = data.len() - 22;
    loop {
        if data[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let comment_len = le_u16(data, i + 20).ok_or(ZipError::NotZip)? as usize;
            if i + 22 + comment_len == data.len() {
                eocd = Some(i);
                break;
            }
        }
        if i == min {
            break;
        }
        i -= 1;
    }
    let eocd = eocd.ok_or(ZipError::NotZip)?;
    let mut total = le_u16(data, eocd + 10).ok_or(ZipError::NotZip)? as u64;
    let mut cd_offset = le_u32(data, eocd + 16).ok_or(ZipError::NotZip)? as u64;
    let mut cd_size = le_u32(data, eocd + 12).ok_or(ZipError::NotZip)? as u64;
    if total == 0xffff || cd_offset == 0xffff_ffff || cd_size == 0xffff_ffff {
        if eocd >= 20 {
            let loc = eocd - 20;
            if data[loc..loc + 4] == [0x50, 0x4b, 0x06, 0x07] {
                let z64off = le_u64(data, loc + 8).ok_or(ZipError::NotZip)? as usize;
                if z64off + 56 <= data.len() && data[z64off..z64off + 4] == [0x50, 0x4b, 0x06, 0x06]
                {
                    total = le_u64(data, z64off + 32).ok_or(ZipError::NotZip)?;
                    cd_size = le_u64(data, z64off + 40).ok_or(ZipError::NotZip)?;
                    cd_offset = le_u64(data, z64off + 48).ok_or(ZipError::NotZip)?;
                }
            }
        }
    }
    let start = cd_offset as usize;
    let end = start
        .checked_add(cd_size as usize)
        .ok_or(ZipError::NotZip)?;
    if end > data.len() {
        return Err(ZipError::NotZip);
    }
    let mut entries = Vec::new();
    let mut pos = start;
    for _ in 0..total {
        if pos + 46 > data.len() || data[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err(ZipError::NotZip);
        }
        let method = le_u16(data, pos + 10).ok_or(ZipError::NotZip)?;
        let crc = le_u32(data, pos + 16).ok_or(ZipError::NotZip)?;
        let mut comp_size = le_u32(data, pos + 20).ok_or(ZipError::NotZip)? as u64;
        let mut uncomp_size = le_u32(data, pos + 24).ok_or(ZipError::NotZip)? as u64;
        let name_len = le_u16(data, pos + 28).ok_or(ZipError::NotZip)? as usize;
        let extra_len = le_u16(data, pos + 30).ok_or(ZipError::NotZip)? as usize;
        let comment_len = le_u16(data, pos + 32).ok_or(ZipError::NotZip)? as usize;
        let mut local_offset = le_u32(data, pos + 42).ok_or(ZipError::NotZip)? as u64;
        let name_start = pos + 46;
        let name_end = name_start.checked_add(name_len).ok_or(ZipError::NotZip)?;
        if name_end > data.len() {
            return Err(ZipError::NotZip);
        }
        let name = String::from_utf8_lossy(&data[name_start..name_end]).into_owned();
        let extra_start = name_end;
        let extra_end = extra_start
            .checked_add(extra_len)
            .ok_or(ZipError::NotZip)?;
        if extra_end > data.len() {
            return Err(ZipError::NotZip);
        }
        // Minimal ZIP64 extra field support.
        if comp_size == 0xffff_ffff || uncomp_size == 0xffff_ffff || local_offset == 0xffff_ffff {
            let mut ep = extra_start;
            while ep + 4 <= extra_end {
                let id = le_u16(data, ep).ok_or(ZipError::NotZip)?;
                let sz = le_u16(data, ep + 2).ok_or(ZipError::NotZip)? as usize;
                let body = ep + 4;
                if body + sz > extra_end {
                    break;
                }
                if id == 0x0001 {
                    let mut q = body;
                    if uncomp_size == 0xffff_ffff && q + 8 <= body + sz {
                        uncomp_size = le_u64(data, q).ok_or(ZipError::NotZip)?;
                        q += 8;
                    }
                    if comp_size == 0xffff_ffff && q + 8 <= body + sz {
                        comp_size = le_u64(data, q).ok_or(ZipError::NotZip)?;
                        q += 8;
                    }
                    if local_offset == 0xffff_ffff && q + 8 <= body + sz {
                        local_offset = le_u64(data, q).ok_or(ZipError::NotZip)?;
                    }
                }
                ep = body + sz;
            }
        }
        entries.push(ZipEntry {
            name,
            method,
            crc,
            comp_size: comp_size as usize,
            uncomp_size: uncomp_size as usize,
            local_offset: local_offset as usize,
        });
        pos = extra_end
            .checked_add(comment_len)
            .ok_or(ZipError::NotZip)?;
    }
    Ok(entries)
}

pub fn zip_read_entry(data: &[u8], entry: &ZipEntry) -> Result<Vec<u8>, ZipError> {
    let off = entry.local_offset;
    if off + 30 > data.len() || data[off..off + 4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err(ZipError::NotZip);
    }
    let name_len = le_u16(data, off + 26).ok_or(ZipError::NotZip)? as usize;
    let extra_len = le_u16(data, off + 28).ok_or(ZipError::NotZip)? as usize;
    let start = off
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or(ZipError::NotZip)?;
    let end = start
        .checked_add(entry.comp_size)
        .ok_or(ZipError::NotZip)?;
    if end > data.len() {
        return Err(ZipError::NotZip);
    }
    let raw = &data[start..end];
    let out = match entry.method {
        0 => raw.to_vec(),
        8 => inflate_raw(raw)?,
        _ => return Err(ZipError::NotZip),
    };
    if out.len() != entry.uncomp_size && !(entry.uncomp_size == 0 && out.is_empty()) {
        return Err(ZipError::NotZip);
    }
    if crc32(&out) != entry.crc {
        return Err(ZipError::NotZip);
    }
    Ok(out)
}

// Raw DEFLATE (RFC 1951) decoder, puff-style canonical Huffman.
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit: 0,
        }
    }
    fn read_bit(&mut self) -> Result<u32, ZipError> {
        if self.pos >= self.data.len() {
            return Err(ZipError::NotZip);
        }
        let b = (self.data[self.pos] >> self.bit) & 1;
        self.bit += 1;
        if self.bit == 8 {
            self.bit = 0;
            self.pos += 1;
        }
        Ok(b as u32)
    }
    fn read_bits(&mut self, n: u32) -> Result<u32, ZipError> {
        let mut v = 0u32;
        let mut k = 0;
        while k < n {
            v |= self.read_bit()? << k;
            k += 1;
        }
        Ok(v)
    }
    fn align_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }
    fn read_byte(&mut self) -> Result<u8, ZipError> {
        if self.pos >= self.data.len() {
            return Err(ZipError::NotZip);
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }
}

struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self, ZipError> {
        let mut count = [0u16; 16];
        for &l in lengths {
            if l as usize > 15 {
                return Err(ZipError::NotZip);
            }
            if l != 0 {
                count[l as usize] += 1;
            }
        }
        let mut offs = [0u16; 16];
        let mut total = 0u16;
        for len in 1..16 {
            offs[len] = total;
            total = total
                .checked_add(count[len])
                .ok_or(ZipError::NotZip)?;
        }
        let mut symbol = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                let idx = offs[l as usize] as usize;
                if idx >= symbol.len() {
                    return Err(ZipError::NotZip);
                }
                symbol[idx] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Self { count, symbol })
    }
    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, ZipError> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: usize = 0;
        for len in 1..=15 {
            code |= br.read_bit()? as i32;
            let cnt = self.count[len] as i32;
            if code >= first && code - first < cnt {
                let idx = index + (code - first) as usize;
                if let Some(&s) = self.symbol.get(idx) {
                    return Ok(s);
                }
                return Err(ZipError::NotZip);
            }
            index += cnt as usize;
            first = (first + cnt) << 1;
            code <<= 1;
        }
        Err(ZipError::NotZip)
    }
}

fn inflate_raw(data: &[u8]) -> Result<Vec<u8>, ZipError> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12,
        12, 13, 13,
    ];
    let mut br = BitReader::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = br.read_bit()?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_byte()? as u16 | ((br.read_byte()? as u16) << 8);
                let nlen = br.read_byte()? as u16 | ((br.read_byte()? as u16) << 8);
                if len != !nlen {
                    return Err(ZipError::NotZip);
                }
                for _ in 0..len {
                    out.push(br.read_byte()?);
                }
            }
            1 | 2 => {
                let (litlen, dist) = if btype == 1 {
                    let mut ll = [0u8; 288];
                    for i in 0..144 {
                        ll[i] = 8;
                    }
                    for i in 144..256 {
                        ll[i] = 9;
                    }
                    for i in 256..280 {
                        ll[i] = 7;
                    }
                    for i in 280..288 {
                        ll[i] = 8;
                    }
                    let dd = [5u8; 32];
                    (
                        Huffman::from_lengths(&ll)?,
                        Huffman::from_lengths(&dd)?,
                    )
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    let order = [
                        16usize, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                    ];
                    let mut cl = [0u8; 19];
                    for i in 0..hclen {
                        let idx = order[i];
                        cl[idx] = br.read_bits(3)? as u8;
                    }
                    let clh = Huffman::from_lengths(&cl)?;
                    let total = hlit + hdist;
                    let mut lengths = Vec::with_capacity(total);
                    while lengths.len() < total {
                        let sym = clh.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths.last().ok_or(ZipError::NotZip)?;
                                let rep = br.read_bits(2)? as usize + 3;
                                for _ in 0..rep {
                                    lengths.push(prev);
                                }
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                for _ in 0..rep {
                                    lengths.push(0);
                                }
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                for _ in 0..rep {
                                    lengths.push(0);
                                }
                            }
                            _ => return Err(ZipError::NotZip),
                        }
                    }
                    if lengths.len() < total {
                        return Err(ZipError::NotZip);
                    }
                    let ll = Huffman::from_lengths(&lengths[..hlit])?;
                    let dd = Huffman::from_lengths(&lengths[hlit..total])?;
                    (ll, dd)
                };
                loop {
                    let sym = litlen.decode(&mut br)?;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let li = (sym as usize).wrapping_sub(257);
                        if li >= LEN_BASE.len() {
                            return Err(ZipError::NotZip);
                        }
                        let extra = br.read_bits(LEN_EXTRA[li])? as usize;
                        let length = LEN_BASE[li] + extra;
                        let dsym = dist.decode(&mut br)? as usize;
                        if dsym >= DIST_BASE.len() {
                            return Err(ZipError::NotZip);
                        }
                        let dextra = br.read_bits(DIST_EXTRA[dsym])? as usize;
                        let distance = DIST_BASE[dsym] + dextra;
                        if distance == 0 || distance > out.len() {
                            return Err(ZipError::NotZip);
                        }
                        for _ in 0..length {
                            let b = out[out.len() - distance];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err(ZipError::NotZip),
        }
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

pub struct ZipBuildEntry {
    pub name: String,
    pub data: Vec<u8>,
}

pub fn zip_stored(entries: &[ZipBuildEntry], external_attr: u32) -> Vec<u8> {
    let mut sorted: Vec<&ZipBuildEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    let count = sorted.len() as u16;
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for e in sorted {
        let name = e.name.as_bytes();
        let offset = out.len() as u32;
        let crc = crc32(&e.data);
        let size = e.data.len() as u32;
        // local file header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&33u16.to_le_bytes()); // date 1980-01-01
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(&e.data);
        // central directory header
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by (0<<8)|20
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&33u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attr
        central.extend_from_slice(&external_attr.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------
// Minimal XML parser (enough for OOXML parts)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct XmlElement {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<XmlElement>,
}

impl XmlElement {
    pub fn iter(&self) -> Vec<&XmlElement> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }
    fn collect<'a>(&'a self, out: &mut Vec<&'a XmlElement>) {
        out.push(self);
        for c in &self.children {
            c.collect(out);
        }
    }
    pub fn attr(&self, local: &str) -> Option<&str> {
        for (k, v) in &self.attrs {
            if k.as_str() == local {
                return Some(v.as_str());
            }
        }
        None
    }
    pub fn attr_value(&self, local: &str) -> String {
        self.attr(local).unwrap_or("").to_string()
    }
}

fn local_part(raw: &str) -> &str {
    match raw.rsplit(':').next() {
        Some(v) => v,
        None => raw,
    }
}

struct XmlParser {
    chars: Vec<char>,
    pos: usize,
}

impl XmlParser {
    fn new(s: &str) -> Self {
        let chars: Vec<char> = s.chars().collect();
        let pos = if chars.first() == Some(&'\u{feff}') { 1 } else { 0 };
        Self { chars, pos }
    }
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn starts(&self, lit: &str) -> bool {
        let lc: Vec<char> = lit.chars().collect();
        if self.pos + lc.len() > self.chars.len() {
            return false;
        }
        for (i, c) in lc.iter().enumerate() {
            if self.chars[self.pos + i] != *c {
                return false;
            }
        }
        true
    }
    fn advance(&mut self, n: usize) -> Result<(), ()> {
        if self.pos + n > self.chars.len() {
            return Err(());
        }
        self.pos += n;
        Ok(())
    }
    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
    fn skip_until(&mut self, lit: &str) -> Result<(), ()> {
        let lc: Vec<char> = lit.chars().collect();
        while self.pos + lc.len() <= self.chars.len() {
            if self.starts(lit) {
                self.pos += lc.len();
                return Ok(());
            }
            self.pos += 1;
        }
        Err(())
    }
    fn skip_misc(&mut self) -> Result<(), ()> {
        loop {
            self.skip_ws();
            if self.starts("<!--") {
                self.advance(4)?;
                self.skip_until("-->")?;
            } else if self.starts("<?") {
                self.advance(2)?;
                self.skip_until("?>")?;
            } else if self.starts("<!DOCTYPE") || self.starts("<!doctype") {
                // skip declaration, respecting one level of internal subset
                let mut depth = 0i32;
                while let Some(c) = self.peek() {
                    self.pos += 1;
                    if c == '[' {
                        depth += 1;
                    } else if c == ']' {
                        depth -= 1;
                    } else if c == '>' && depth <= 0 {
                        break;
                    }
                }
            } else {
                return Ok(());
            }
        }
    }
    fn name(&mut self) -> Result<String, ()> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_whitespace() || c == '/' || c == '>' || c == '=' || c == '<' {
                break;
            }
            self.pos += 1;
        }
        if self.pos == start {
            return Err(());
        }
        Ok(self.chars[start..self.pos].iter().copied().collect())
    }
    fn decode_entities(&self, raw: &str) -> Result<String, ()> {
        let mut out = String::new();
        let mut it = raw.chars().peekable();
        while let Some(c) = it.next() {
            if c != '&' {
                out.push(c);
                continue;
            }
            let mut ent = String::new();
            let mut done = false;
            while let Some(&ec) = it.peek() {
                it.next();
                if ec == ';' {
                    done = true;
                    break;
                }
                if ec == '&' || ec == '<' || ent.len() > 32 {
                    return Err(());
                }
                ent.push(ec);
            }
            if !done {
                return Err(());
            }
            match ent.as_str() {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    let v = u32::from_str_radix(&ent[2..], 16).map_err(|_| ())?;
                    out.push(char::from_u32(v).ok_or(())?);
                }
                _ if ent.starts_with('#') => {
                    let v = ent[1..].parse::<u32>().map_err(|_| ())?;
                    out.push(char::from_u32(v).ok_or(())?);
                }
                _ => return Err(()),
            }
        }
        Ok(out)
    }
    fn parse_element(&mut self) -> Result<XmlElement, ()> {
        if !self.starts("<") || self.starts("</") || self.starts("<!") || self.starts("<?") {
            return Err(());
        }
        self.advance(1)?;
        let raw_name = self.name()?;
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            self.skip_ws();
            if self.starts("/>") {
                self.advance(2)?;
                return Ok(XmlElement {
                    name: local_part(&raw_name).to_string(),
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                });
            }
            if self.starts(">") {
                self.advance(1)?;
                break;
            }
            let aname = self.name()?;
            self.skip_ws();
            if !self.starts("=") {
                return Err(());
            }
            self.advance(1)?;
            self.skip_ws();
            let quote = self.peek().ok_or(())?;
            if quote != '"' && quote != '\'' {
                return Err(());
            }
            self.advance(1)?;
            let vstart = self.pos;
            while let Some(c) = self.peek() {
                if c == quote {
                    break;
                }
                if c == '<' {
                    return Err(());
                }
                self.pos += 1;
            }
            if self.peek() != Some(quote) {
                return Err(());
            }
            let raw_val: String = self.chars[vstart..self.pos].iter().copied().collect();
            self.advance(1)?;
            let val = self.decode_entities(&raw_val)?;
            if aname != "xmlns" && !aname.starts_with("xmlns:") {
                attrs.push((local_part(&aname).to_string(), val));
            }
        }
        let mut text = String::new();
        let mut children: Vec<XmlElement> = Vec::new();
        loop {
            if self.pos >= self.chars.len() {
                return Err(());
            }
            if self.starts("</") {
                self.advance(2)?;
                let close = self.name()?;
                self.skip_ws();
                if !self.starts(">") {
                    return Err(());
                }
                self.advance(1)?;
                if close != raw_name {
                    return Err(());
                }
                return Ok(XmlElement {
                    name: local_part(&raw_name).to_string(),
                    attrs,
                    text,
                    children,
                });
            }
            if self.starts("<!--") {
                self.advance(4)?;
                self.skip_until("-->")?;
            } else if self.starts("<?") {
                self.advance(2)?;
                self.skip_until("?>")?;
            } else if self.starts("<![CDATA[") {
                self.advance(9)?;
                let start = self.pos;
                while self.pos < self.chars.len() && !self.starts("]]>") {
                    self.pos += 1;
                }
                if !self.starts("]]>") {
                    return Err(());
                }
                let seg: String = self.chars[start..self.pos].iter().copied().collect();
                if children.is_empty() {
                    text.push_str(&seg);
                }
                self.advance(3)?;
            } else if self.starts("<!") {
                // skip declaration
                self.skip_until(">")?;
            } else if self.starts("<") {
                let child = self.parse_element()?;
                children.push(child);
            } else {
                let start = self.pos;
                while let Some(c) = self.peek() {
                    if c == '<' {
                        break;
                    }
                    self.pos += 1;
                }
                let raw: String = self.chars[start..self.pos].iter().copied().collect();
                let decoded = self.decode_entities(&raw)?;
                if children.is_empty() {
                    text.push_str(&decoded);
                }
            }
        }
    }
}

pub fn parse_xml(data: &[u8]) -> Result<XmlElement, ()> {
    let s = std::str::from_utf8(data).map_err(|_| ())?;
    // handle UTF-8 BOM only; OOXML parts are UTF-8
    let mut p = XmlParser::new(s);
    p.skip_misc()?;
    if !p.starts("<") {
        return Err(());
    }
    let root = p.parse_element()?;
    p.skip_misc()?;
    if p.pos != p.chars.len() {
        return Err(());
    }
    Ok(root)
}

pub type XmlParts = BTreeMap<String, XmlElement>;

pub fn count_local(root: Option<&XmlElement>, name: &str) -> usize {
    match root {
        Some(r) => r.iter().into_iter().filter(|e| e.name == name).count(),
        None => 0,
    }
}

pub fn count_parts(parts: &XmlParts, name: &str) -> usize {
    parts.values().map(|r| count_local(Some(r), name)).sum()
}

pub fn count_nodes(roots: &[&XmlElement], name: &str) -> usize {
    roots.iter().map(|r| count_local(Some(r), name)).sum()
}

pub fn count_attr_value(parts: &XmlParts, attr: &str, value: &str) -> usize {
    let mut total = 0usize;
    for root in parts.values() {
        for el in root.iter() {
            if el.attrs.iter().any(|(k, v)| k.as_str() == attr && v.as_str() == value) {
                total += 1;
            }
        }
    }
    total
}

pub fn count_attr_truthy(parts: &XmlParts, attr: &str) -> usize {
    let falsey = ["", "0", "none", "false", "off"];
    let mut total = 0usize;
    for root in parts.values() {
        for el in root.iter() {
            if el.attrs.iter().any(|(k, v)| {
                if k.as_str() != attr {
                    return false;
                }
                let lower = v.trim().to_lowercase();
                !falsey.contains(&lower.as_str())
            }) {
                total += 1;
            }
        }
    }
    total
}

pub fn gather_text(parts: &XmlParts, tags: &[&str]) -> String {
    let mut tokens: Vec<&str> = Vec::new();
    for root in parts.values() {
        for el in root.iter() {
            if tags.contains(&el.name.as_str()) && !el.text.is_empty() {
                tokens.push(el.text.as_str());
            }
        }
    }
    let joined = tokens.join(" ");
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn gather_text_refs<'a, I>(roots: I, tags: &[&str]) -> String
where
    I: IntoIterator<Item = &'a XmlElement>,
{
    let mut tokens: Vec<&str> = Vec::new();
    for root in roots {
        for el in root.iter() {
            if tags.contains(&el.name.as_str()) && !el.text.is_empty() {
                tokens.push(el.text.as_str());
            }
        }
    }
    let joined = tokens.join(" ");
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// Python-compatible JSON rendering
// ---------------------------------------------------------------------------

pub fn map_insert(map: &mut Map<String, Value>, key: &str, value: Value) {
    map.insert(key.to_string(), value);
}

pub fn new_object() -> Value {
    Value::Object(Map::new())
}

pub fn number_from_i64(v: i64) -> Value {
    Value::Number(Number::from(v))
}

pub fn number_from_f64(v: f64) -> Value {
    match Number::from_f64(v) {
        Some(n) => Value::Number(n),
        None => Value::Null,
    }
}

fn encode_json_string(s: &str, ensure_ascii: bool, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => {
                let cp = c as u32;
                if cp < 0x20 || (ensure_ascii && cp > 0x7e) {
                    if cp <= 0xffff {
                        out.push_str(&format!("\\u{:04x}", cp));
                    } else {
                        let v = cp - 0x10000;
                        let hi = 0xd800 + (v >> 10);
                        let lo = 0xdc00 + (v & 0x3ff);
                        out.push_str(&format!("\\u{:04x}\\u{:04x}", hi, lo));
                    }
                } else {
                    out.push(c);
                }
            }
        }
    }
    out.push('"');
}

pub fn format_python_float(f: f64) -> String {
    if f.is_nan() {
        return "NaN".to_string();
    }
    if f.is_infinite() {
        return if f.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        };
    }
    let abs = f.abs();
    let raw = if abs != 0.0 && (abs < 1e-4 || abs >= 1e16) {
        format!("{:e}", f)
    } else {
        format!("{:?}", f)
    };
    let mut s = raw;
    if let Some(epos) = s.find(|c| c == 'e' || c == 'E') {
        let (mant, exp_part) = s.split_at(epos);
        let exp_str = &exp_part[1..];
        if let Ok(exp) = exp_str.parse::<i32>() {
            s = format!(
                "{}e{}{:02}",
                mant,
                if exp < 0 { "-" } else { "+" },
                exp.abs()
            );
        }
    } else if !s.contains('.') {
        s.push_str(".0");
    }
    s
}

fn write_json(value: &Value, indent: Option<usize>, level: usize, ensure_ascii: bool, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if n.is_f64() {
                match n.as_f64() {
                    Some(f) => out.push_str(&format_python_float(f)),
                    None => out.push_str(&n.to_string()),
                }
            } else {
                out.push_str(&n.to_string());
            }
        }
        Value::String(s) => encode_json_string(s, ensure_ascii, out),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    if indent.is_none() {
                        out.push(' ');
                    }
                }
                if let Some(width) = indent {
                    out.push('\n');
                    out.push_str(&" ".repeat((level + 1) * width));
                }
                write_json(item, indent, level + 1, ensure_ascii, out);
            }
            if let Some(width) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(level * width));
            }
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    if indent.is_none() {
                        out.push(' ');
                    }
                }
                if let Some(width) = indent {
                    out.push('\n');
                    out.push_str(&" ".repeat((level + 1) * width));
                }
                encode_json_string(key.as_str(), ensure_ascii, out);
                out.push_str(": ");
                if let Some(v) = map.get(*key) {
                    write_json(v, indent, level + 1, ensure_ascii, out);
                }
            }
            if let Some(width) = indent {
                out.push('\n');
                out.push_str(&" ".repeat(level * width));
            }
            out.push('}');
        }
    }
}

/// Python `json.dumps(value, sort_keys=True, indent=2, ensure_ascii=True)`.
pub fn json_pretty(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, Some(2), 0, true, &mut out);
    out
}

/// Python `json.dumps(value)` (default separators `, ` and `: `).
pub fn json_compact(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, None, 0, true, &mut out);
    out
}

/// Python-style dict/list equality with numeric int/float equivalence.
pub fn json_equals(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(xf), Some(yf)) => xf == yf,
            _ => false,
        },
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(a, b)| json_equals(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).map(|yv| json_equals(v, yv)).unwrap_or(false))
        }
        _ => a == b,
    }
}

pub fn python_repr_str(s: &str) -> String {
    let mut out = String::new();
    out.push('\'');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

pub fn python_str_value(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(b) => {
            if *b {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Value::Number(n) => {
            if n.is_f64() {
                match n.as_f64() {
                    Some(f) => format_python_float(f),
                    None => n.to_string(),
                }
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => json_compact(v),
    }
}

// ---------------------------------------------------------------------------
// Numbers / time / temp paths
// ---------------------------------------------------------------------------

pub fn round_places(x: f64, places: usize) -> f64 {
    let s = format!("{:.*}", places, x);
    match s.parse::<f64>() {
        Ok(v) => v,
        Err(_) => x,
    }
}

pub fn utc_now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y, m, d, hh, mm, ss
    )
}

fn civil_from_days(z0: i64) -> (i64, u32, u32) {
    let z = z0 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn unique_temp_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut attempt = 0u32;
    loop {
        let name = format!("{}{}-{}-{}", prefix, pid, nanos, attempt);
        let dir = parent.join(name);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                attempt = attempt.saturating_add(1);
                if attempt > 1000 {
                    return Err("cannot allocate temporary directory".to_string());
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

pub fn read_stdin_to_string() -> Result<String, String> {
    let mut s = String::new();
    std::io::stdin()
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s)
}
