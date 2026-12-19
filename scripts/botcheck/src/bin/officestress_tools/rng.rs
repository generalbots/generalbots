//! Exact CPython `random.Random` MT19937 reproduction (integer seed + randbytes).

const N: usize = 624;
const M: usize = 397;
const MATRIX_A: u32 = 0x9908_b0df;
const UPPER_MASK: u32 = 0x8000_0000;
const LOWER_MASK: u32 = 0x7fff_ffff;

pub struct PythonRandom {
    state: [u32; N],
    index: usize,
}

impl PythonRandom {
    pub fn new(seed: u64) -> Self {
        let mut key: Vec<u32> = Vec::new();
        if seed == 0 {
            key.push(0);
        } else {
            let mut value = seed;
            while value > 0 {
                key.push((value & 0xffff_ffff) as u32);
                value >>= 32;
            }
        }
        let mut rng = Self {
            state: [0; N],
            index: N,
        };
        rng.init_by_array(&key);
        rng
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.state[0] = 19_650_218;
        for i in 1..N {
            let prev = self.state[i - 1];
            self.state[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        let mut i = 1usize;
        let mut j = 0usize;
        let mut remaining = N.max(key.len());
        while remaining > 0 {
            let prev = self.state[i - 1];
            let mixed = self.state[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_664_525);
            self.state[i] = mixed.wrapping_add(key[j]).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                self.state[0] = self.state[N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
            remaining -= 1;
        }
        for _ in 0..N - 1 {
            let prev = self.state[i - 1];
            let mixed = self.state[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_566_083_941);
            self.state[i] = mixed.wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                self.state[0] = self.state[N - 1];
                i = 1;
            }
        }
        self.state[0] = 0x8000_0000;
        self.index = N;
    }

    fn twist(&mut self) {
        for kk in 0..N {
            let y = (self.state[kk] & UPPER_MASK)
                | (self.state[(kk + 1) % N] & LOWER_MASK);
            let mut next = self.state[(kk + M) % N] ^ (y >> 1);
            if y & 1 != 0 {
                next ^= MATRIX_A;
            }
            self.state[kk] = next;
        }
        self.index = 0;
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.index >= N {
            self.twist();
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    fn getrandbits(&mut self, mut bits: u32) -> u64 {
        if bits == 0 {
            return 0;
        }
        let words = ((bits - 1) / 32) + 1;
        let mut value: u64 = 0;
        for word in 0..words {
            let mut r = self.next_u32();
            if bits < 32 {
                r >>= 32 - bits;
            }
            if word < 2 {
                value |= (r as u64) << (32 * word);
            }
            bits = bits.saturating_sub(32);
        }
        value
    }

    fn randbelow(&mut self, n: u64) -> u64 {
        if n <= 1 {
            return 0;
        }
        let k = 64 - n.leading_zeros();
        let mut r = self.getrandbits(k);
        while r >= n {
            r = self.getrandbits(k);
        }
        r
    }

    pub fn randrange(&mut self, start: i64, stop: i64) -> i64 {
        start + self.randbelow((stop - start) as u64) as i64
    }

    pub fn choice_word(&mut self, words: &[&str]) -> String {
        let index = self.randrange(0, words.len() as i64) as usize;
        words.get(index).map(|word| (*word).to_string()).unwrap_or_default()
    }

    /// `random.Random(seed).randbytes(length)` as a streaming writer.
    pub fn write_randbytes<F: FnMut(&[u8]) -> std::io::Result<()>>(
        &mut self,
        length: i64,
        mut sink: F,
    ) -> std::io::Result<()> {
        let mut remaining = length;
        let mut buffer: Vec<u8> = Vec::with_capacity(1 << 16);
        while remaining > 0 {
            let chunk = remaining.min(1 << 20);
            buffer.clear();
            let mut left = chunk;
            while left > 0 {
                let word_bytes = left.min(4) as usize;
                let mut r = self.next_u32();
                if word_bytes < 4 {
                    r >>= 32 - (word_bytes as u32 * 8);
                }
                let bytes = r.to_le_bytes();
                buffer.extend_from_slice(&bytes[..word_bytes]);
                left -= word_bytes as i64;
            }
            sink(&buffer)?;
            remaining -= chunk;
        }
        Ok(())
    }

    pub fn randbytes(&mut self, length: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(length);
        let mut rng = PythonRandom {
            state: self.state,
            index: self.index,
        };
        let result = rng.write_randbytes(length as i64, |chunk| {
            out.extend_from_slice(chunk);
            Ok(())
        });
        self.state = rng.state;
        self.index = rng.index;
        if result.is_err() {
            return Vec::new();
        }
        out
    }
}
