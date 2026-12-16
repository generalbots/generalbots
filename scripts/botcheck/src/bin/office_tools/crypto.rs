//! Minimal SHA-256, HMAC, scrypt and AES-256-GCM used by the offline drill.

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    length: u64,
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buffer: [0; 64],
            buffered: 0,
            length: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks_exact(4).take(16).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.buffered > 0 {
            let need = 64 - self.buffered;
            let take = need.min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                Self::compress(&mut self.state, &block);
                self.buffered = 0;
            }
        }
        while data.len() >= 64 {
            Self::compress(&mut self.state, &data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffered = data.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.length.wrapping_mul(8);
        self.buffer[self.buffered] = 0x80;
        self.buffered += 1;
        if self.buffered > 56 {
            for byte in &mut self.buffer[self.buffered..64] {
                *byte = 0;
            }
            let block = self.buffer;
            Self::compress(&mut self.state, &block);
            self.buffered = 0;
        }
        for byte in &mut self.buffer[self.buffered..56] {
            *byte = 0;
        }
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        Self::compress(&mut self.state, &block);
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let digest = sha256(key);
        block[..32].copy_from_slice(&digest);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    let mut ipad = [0u8; 64];
    let mut opad = [0u8; 64];
    for i in 0..64 {
        ipad[i] = block[i] ^ 0x36;
        opad[i] = block[i] ^ 0x5c;
    }
    inner.update(&ipad);
    inner.update(data);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_digest);
    outer.finalize()
}

pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dk_len);
    let blocks = (dk_len + 31) / 32;
    for block in 1..=blocks {
        let mut input = Vec::with_capacity(salt.len() + 4);
        input.extend_from_slice(salt);
        input.extend_from_slice(&(block as u32).to_be_bytes());
        let mut u = hmac_sha256(password, &input);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha256(password, &u);
            for i in 0..32 {
                t[i] ^= u[i];
            }
        }
        out.extend_from_slice(&t);
    }
    out.truncate(dk_len);
    out
}

macro_rules! salsa_qr {
    ($a:ident, $b:ident, $c:ident, $d:ident) => {
        $b ^= $a.wrapping_add($d).rotate_left(7);
        $c ^= $b.wrapping_add($a).rotate_left(9);
        $d ^= $c.wrapping_add($b).rotate_left(13);
        $a ^= $d.wrapping_add($c).rotate_left(18);
    };
}

#[inline(always)]
fn salsa20_8(input: &[u8; 64]) -> [u8; 64] {
    let load = |i: usize| -> u32 {
        u32::from_le_bytes([input[i * 4], input[i * 4 + 1], input[i * 4 + 2], input[i * 4 + 3]])
    };
    let mut x0 = load(0);
    let mut x1 = load(1);
    let mut x2 = load(2);
    let mut x3 = load(3);
    let mut x4 = load(4);
    let mut x5 = load(5);
    let mut x6 = load(6);
    let mut x7 = load(7);
    let mut x8 = load(8);
    let mut x9 = load(9);
    let mut x10 = load(10);
    let mut x11 = load(11);
    let mut x12 = load(12);
    let mut x13 = load(13);
    let mut x14 = load(14);
    let mut x15 = load(15);
    let (o0, o1, o2, o3, o4, o5, o6, o7) = (x0, x1, x2, x3, x4, x5, x6, x7);
    let (o8, o9, o10, o11, o12, o13, o14, o15) = (x8, x9, x10, x11, x12, x13, x14, x15);
    for _ in 0..4 {
        salsa_qr!(x0, x4, x8, x12);
        salsa_qr!(x5, x9, x13, x1);
        salsa_qr!(x10, x14, x2, x6);
        salsa_qr!(x15, x3, x7, x11);
        salsa_qr!(x0, x1, x2, x3);
        salsa_qr!(x5, x6, x7, x4);
        salsa_qr!(x10, x11, x8, x9);
        salsa_qr!(x15, x12, x13, x14);
    }
    let values = [
        x0.wrapping_add(o0),
        x1.wrapping_add(o1),
        x2.wrapping_add(o2),
        x3.wrapping_add(o3),
        x4.wrapping_add(o4),
        x5.wrapping_add(o5),
        x6.wrapping_add(o6),
        x7.wrapping_add(o7),
        x8.wrapping_add(o8),
        x9.wrapping_add(o9),
        x10.wrapping_add(o10),
        x11.wrapping_add(o11),
        x12.wrapping_add(o12),
        x13.wrapping_add(o13),
        x14.wrapping_add(o14),
        x15.wrapping_add(o15),
    ];
    let mut out = [0u8; 64];
    for (i, value) in values.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    out
}

fn block_mix(input: &[u8], r: usize) -> Vec<u8> {
    let mut y = vec![0u8; 128 * r];
    let mut x = [0u8; 64];
    let last = input.len() - 64;
    x.copy_from_slice(&input[last..]);
    for i in 0..2 * r {
        let mut block = [0u8; 64];
        for j in 0..64 {
            block[j] = x[j] ^ input[i * 64 + j];
        }
        x = salsa20_8(&block);
        y[i * 64..i * 64 + 64].copy_from_slice(&x);
    }
    let mut out = vec![0u8; 128 * r];
    for i in 0..r {
        out[i * 64..(i + 1) * 64].copy_from_slice(&y[(i * 2) * 64..(i * 2 + 1) * 64]);
        out[(r + i) * 64..(r + i + 1) * 64]
            .copy_from_slice(&y[(i * 2 + 1) * 64..(i * 2 + 2) * 64]);
    }
    out
}

fn ro_mix(block: &mut Vec<u8>, n: usize, r: usize) {
    let block_len = 128 * r;
    let mut v = vec![0u8; n * block_len];
    let mut x = block.clone();
    for i in 0..n {
        v[i * block_len..(i + 1) * block_len].copy_from_slice(&x);
        x = block_mix(&x, r);
    }
    for _ in 0..n {
        let offset = (2 * r - 1) * 64;
        let mut low = [0u8; 8];
        low.copy_from_slice(&x[offset..offset + 8]);
        let integer = u64::from_le_bytes(low);
        let j = (integer % n as u64) as usize;
        for k in 0..block_len {
            x[k] ^= v[j * block_len + k];
        }
        x = block_mix(&x, r);
    }
    *block = x;
}

pub fn scrypt(password: &[u8], salt: &[u8], n: usize, r: usize, p: usize, dk_len: usize) -> Vec<u8> {
    let mut b = pbkdf2_sha256(password, salt, 1, p * 128 * r);
    for i in 0..p {
        let mut block = b[i * 128 * r..(i + 1) * 128 * r].to_vec();
        ro_mix(&mut block, n, r);
        b[i * 128 * r..(i + 1) * 128 * r].copy_from_slice(&block);
    }
    pbkdf2_sha256(password, &b, 1, dk_len)
}

const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

fn sub_word(word: u32) -> u32 {
    let b = word.to_be_bytes();
    u32::from_be_bytes([
        SBOX[b[0] as usize],
        SBOX[b[1] as usize],
        SBOX[b[2] as usize],
        SBOX[b[3] as usize],
    ])
}

fn xtime(value: u8) -> u8 {
    let shifted = value << 1;
    if value & 0x80 != 0 {
        shifted ^ 0x1b
    } else {
        shifted
    }
}

fn expand_key(key: &[u8; 32]) -> [u32; 60] {
    let mut w = [0u32; 60];
    for i in 0..8 {
        w[i] = u32::from_be_bytes([key[i * 4], key[i * 4 + 1], key[i * 4 + 2], key[i * 4 + 3]]);
    }
    let mut rcon: u8 = 1;
    for i in 8..60 {
        let mut temp = w[i - 1];
        if i % 8 == 0 {
            temp = sub_word(temp.rotate_left(8)) ^ ((rcon as u32) << 24);
            rcon = xtime(rcon);
        } else if i % 8 == 4 {
            temp = sub_word(temp);
        }
        w[i] = w[i - 8] ^ temp;
    }
    w
}

pub fn aes256_encrypt_block(key: &[u8; 32], input: &[u8; 16]) -> [u8; 16] {
    let w = expand_key(key);
    let mut s = *input;
    for i in 0..16 {
        let word = w[i / 4];
        let shift = 24 - 8 * (i % 4);
        s[i] ^= ((word >> shift) & 0xff) as u8;
    }
    for round in 1..15 {
        for byte in &mut s {
            *byte = SBOX[*byte as usize];
        }
        let old = s;
        for c in 0..4 {
            for r in 0..4 {
                s[r + 4 * c] = old[r + 4 * ((c + r) % 4)];
            }
        }
        if round < 14 {
            for c in 0..4 {
                let a0 = s[4 * c];
                let a1 = s[4 * c + 1];
                let a2 = s[4 * c + 2];
                let a3 = s[4 * c + 3];
                s[4 * c] = xtime(a0) ^ xtime(a1) ^ a1 ^ a2 ^ a3;
                s[4 * c + 1] = a0 ^ xtime(a1) ^ xtime(a2) ^ a2 ^ a3;
                s[4 * c + 2] = a0 ^ a1 ^ xtime(a2) ^ xtime(a3) ^ a3;
                s[4 * c + 3] = xtime(a0) ^ a0 ^ a1 ^ a2 ^ xtime(a3);
            }
        }
        for c in 0..4 {
            let word = w[round * 4 + c];
            for r in 0..4 {
                s[r + 4 * c] ^= ((word >> (24 - 8 * r)) & 0xff) as u8;
            }
        }
    }
    s
}

fn gf_mul(mut x: u128, mut y: u128) -> u128 {
    let mut z = 0u128;
    let mut v = y;
    for _ in 0..128 {
        if x & (1u128 << 127) != 0 {
            z ^= v;
        }
        x <<= 1;
        let lsb = v & 1;
        v >>= 1;
        if lsb != 0 {
            v ^= 0xe1000000000000000000000000000000u128;
        }
    }
    z
}

fn ghash_update(y: &mut u128, h: u128, data: &[u8]) {
    for chunk in data.chunks(16) {
        let mut block = [0u8; 16];
        block[..chunk.len()].copy_from_slice(chunk);
        *y = gf_mul(*y ^ u128::from_be_bytes(block), h);
    }
}

fn ghash(h: u128, aad: &[u8], ciphertext: &[u8]) -> [u8; 16] {
    let mut y = 0u128;
    ghash_update(&mut y, h, aad);
    ghash_update(&mut y, h, ciphertext);
    let mut lengths = [0u8; 16];
    lengths[..8].copy_from_slice(&((aad.len() as u64) * 8).to_be_bytes());
    lengths[8..].copy_from_slice(&((ciphertext.len() as u64) * 8).to_be_bytes());
    y = gf_mul(y ^ u128::from_be_bytes(lengths), h);
    y.to_be_bytes()
}

fn inc32(counter: &mut [u8; 16]) {
    let value = u32::from_be_bytes([counter[12], counter[13], counter[14], counter[15]]);
    counter[12..16].copy_from_slice(&value.wrapping_add(1).to_be_bytes());
}

fn gctr(key: &[u8; 32], icb: &[u8; 16], input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    let mut counter = *icb;
    for chunk in input.chunks(16) {
        let keystream = aes256_encrypt_block(key, &counter);
        for (i, byte) in chunk.iter().enumerate() {
            output.push(byte ^ keystream[i]);
        }
        inc32(&mut counter);
    }
    output
}

pub fn aes256_gcm_encrypt(key: &[u8; 32], nonce: &[u8; 12], plaintext: &[u8], aad: &[u8]) -> Vec<u8> {
    let h = u128::from_be_bytes(aes256_encrypt_block(key, &[0u8; 16]));
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(nonce);
    j0[15] = 1;
    let mut first = j0;
    inc32(&mut first);
    let mut output = gctr(key, &first, plaintext);
    let digest = ghash(h, aad, &output);
    let mask = aes256_encrypt_block(key, &j0);
    for i in 0..16 {
        output.push(digest[i] ^ mask[i]);
    }
    output
}

pub fn aes256_gcm_decrypt(
    key: &[u8; 32],
    nonce: &[u8; 12],
    sealed: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>, String> {
    if sealed.len() < 16 {
        return Err("ciphertext too short".to_string());
    }
    let split = sealed.len() - 16;
    let ciphertext = &sealed[..split];
    let tag = &sealed[split..];
    let h = u128::from_be_bytes(aes256_encrypt_block(key, &[0u8; 16]));
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(nonce);
    j0[15] = 1;
    let digest = ghash(h, aad, ciphertext);
    let mask = aes256_encrypt_block(key, &j0);
    let mut expected = [0u8; 16];
    for i in 0..16 {
        expected[i] = digest[i] ^ mask[i];
    }
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= expected[i] ^ tag[i];
    }
    if diff != 0 {
        return Err("authentication failed".to_string());
    }
    let mut first = j0;
    inc32(&mut first);
    Ok(gctr(key, &first, ciphertext))
}
