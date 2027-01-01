//! #4661 — Bounded raw LZMA1 decoder used only for 7z metadata headers.

struct RangeDecoder<'a> {
    bytes: &'a [u8],
    pos: usize,
    range: u32,
    code: u32,
}

impl<'a> RangeDecoder<'a> {
    fn new(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() < 5 || bytes[0] != 0 {
            return None;
        }
        let code = ((u32::from(bytes[1]) << 24)
            | (u32::from(bytes[2]) << 16)
            | (u32::from(bytes[3]) << 8)
            | u32::from(bytes[4])) as u32;
        Some(Self {
            bytes,
            pos: 5,
            range: 0xffff_ffff,
            code,
        })
    }

    fn next_byte(&mut self) -> u32 {
        if self.pos >= self.bytes.len() {
            return 0;
        }
        let byte = u32::from(self.bytes[self.pos]);
        self.pos += 1;
        byte
    }

    fn normalize(&mut self) {
        if self.range < 0x0100_0000 {
            self.range = self.range.wrapping_shl(8);
            self.code = self.code.wrapping_shl(8).wrapping_add(self.next_byte());
        }
    }

    fn bit(&mut self, probs: &mut [u16], index: usize) -> u32 {
        let Some(slot) = probs.get_mut(index) else {
            return 0;
        };
        let prob = u32::from(*slot);
        let bound = (self.range >> 11).wrapping_mul(prob);
        let result;
        if self.code < bound {
            self.range = bound;
            *slot = (prob + ((2048 - prob) >> 5)) as u16;
            result = 0;
        } else {
            self.range = self.range.wrapping_sub(bound);
            self.code = self.code.wrapping_sub(bound);
            *slot = (prob - (prob >> 5)) as u16;
            result = 1;
        }
        self.normalize();
        result
    }

    fn direct(&mut self, count: u32) -> u32 {
        let mut result = 0u32;
        for _ in 0..count {
            self.range >>= 1;
            let bit = u32::from(self.code >= self.range);
            if bit == 1 {
                self.code = self.code.wrapping_sub(self.range);
            }
            result = result.wrapping_mul(2).wrapping_add(bit);
            self.normalize();
        }
        result
    }
}

fn probs(size: usize) -> Vec<u16> {
    vec![1024; size]
}

fn bit_tree(rc: &mut RangeDecoder<'_>, array: &mut [u16], offset: usize, bits: u32) -> u32 {
    let mut m = 1usize;
    for _ in 0..bits {
        let bit = rc.bit(array, offset + m) as usize;
        m = (m << 1) | bit;
    }
    (m as u32).wrapping_sub(1 << bits)
}

fn bit_tree_reverse(rc: &mut RangeDecoder<'_>, array: &mut [u16], offset: usize, bits: u32) -> u32 {
    let mut m = 1usize;
    let mut symbol = 0u32;
    for i in 0..bits {
        let bit = rc.bit(array, offset + m) as u32;
        m = (m << 1) | (bit as usize);
        symbol |= bit << i;
    }
    symbol
}

struct LenModel {
    choice: Vec<u16>,
    choice2: Vec<u16>,
    low: Vec<u16>,
    mid: Vec<u16>,
    high: Vec<u16>,
}

impl LenModel {
    fn new() -> Self {
        Self {
            choice: probs(1),
            choice2: probs(1),
            low: probs(16 * 8),
            mid: probs(16 * 8),
            high: probs(256),
        }
    }
}

fn decode_len(rc: &mut RangeDecoder<'_>, model: &mut LenModel, pos_state: usize) -> u32 {
    if rc.bit(&mut model.choice, 0) == 0 {
        return bit_tree(rc, &mut model.low, pos_state * 8, 3) + 2;
    }
    if rc.bit(&mut model.choice2, 0) == 0 {
        return bit_tree(rc, &mut model.mid, pos_state * 8, 3) + 10;
    }
    bit_tree(rc, &mut model.high, 0, 8) + 18
}

/// Decode a raw LZMA1 stream with bounded output. Returns `None` on malformed input.
pub(super) fn decode_lzma(
    input: &[u8],
    props: &[u8],
    out_size: usize,
    max_out: usize,
) -> Option<Vec<u8>> {
    if input.len() < 5 || props.len() < 5 {
        return None;
    }
    let declared = out_size.min(max_out);
    let d = u32::from(props[0]);
    if d >= 225 {
        return None;
    }
    let pb = (d / 45) as u32;
    let rem = d % 45;
    let lp = (rem / 9) as u32;
    let lc = (rem % 9) as u32;
    if lc + lp > 4 {
        return None;
    }
    let mut rc = RangeDecoder::new(input)?;
    let mut out = Vec::with_capacity(declared);
    let mut state = 0usize;
    let mut reps = [0usize; 4];
    let mut is_match = probs(12 * 16);
    let mut is_rep = probs(12);
    let mut is_rep_g0 = probs(12);
    let mut is_rep_g1 = probs(12);
    let mut is_rep_g2 = probs(12);
    let mut is_rep0_long = probs(12 * 16);
    let mut pos_slot_probs = probs(4 * 64);
    let mut pos_decoders = probs(114);
    let mut pos_align = probs(16);
    let lit_size = 0x300usize << (lc + lp);
    let mut literal = probs(lit_size);
    let mut len_model = LenModel::new();
    let mut rep_len_model = LenModel::new();
    let lp_mask = (1usize << lp) - 1;
    let pb_mask = (1usize << pb) - 1;

    while out.len() < declared {
        let out_pos = out.len();
        let pos_state = out_pos & pb_mask;
        if rc.bit(&mut is_match, state * 16 + pos_state) == 0 {
            let prev = out.last().copied().unwrap_or(0);
            let lit_state = ((out_pos & lp_mask) << lc) + (u32::from(prev) >> (8 - lc)) as usize;
            let base = lit_state * 0x300;
            let mut symbol = 1usize;
            if state >= 7 {
                let rep0 = reps[0];
                if rep0 < out_pos {
                    let mut match_byte = u16::from(out[out_pos - rep0 - 1]);
                    loop {
                        match_byte <<= 1;
                        let match_bit = match_byte & 0x100;
                        let bit = rc.bit(
                            &mut literal,
                            base + ((1 + (match_bit >> 8) as usize) << 8) + symbol,
                        );
                        symbol = (symbol << 1) | bit as usize;
                        if match_bit != (((bit & 1) as u16) << 8) {
                            while symbol < 0x100 {
                                let b = rc.bit(&mut literal, base + symbol);
                                symbol = (symbol << 1) | b as usize;
                            }
                            break;
                        }
                        if symbol >= 0x100 {
                            break;
                        }
                    }
                } else {
                    while symbol < 0x100 {
                        let b = rc.bit(&mut literal, base + symbol);
                        symbol = (symbol << 1) | b as usize;
                    }
                }
            } else {
                while symbol < 0x100 {
                    let b = rc.bit(&mut literal, base + symbol);
                    symbol = (symbol << 1) | b as usize;
                }
            }
            out.push((symbol & 0xff) as u8);
            state = if state < 4 {
                0
            } else if state < 10 {
                state - 3
            } else {
                state - 6
            };
            continue;
        }
        let len: usize;
        if rc.bit(&mut is_rep, state) == 1 {
            if rc.bit(&mut is_rep_g0, state) == 0 {
                if rc.bit(&mut is_rep0_long, state * 16 + pos_state) == 0 {
                    state = if state < 7 { 9 } else { 11 };
                    let rep0 = reps[0];
                    if rep0 >= out.len() {
                        return None;
                    }
                    let byte = out[out.len() - rep0 - 1];
                    out.push(byte);
                    continue;
                }
            } else {
                let dist;
                if rc.bit(&mut is_rep_g1, state) == 0 {
                    dist = reps[1];
                } else {
                    if rc.bit(&mut is_rep_g2, state) == 0 {
                        dist = reps[2];
                    } else {
                        dist = reps[3];
                        reps[3] = reps[2];
                    }
                    reps[2] = reps[1];
                }
                reps[1] = reps[0];
                reps[0] = dist;
            }
            len = decode_len(&mut rc, &mut rep_len_model, pos_state) as usize;
            state = if state < 7 { 8 } else { 11 };
        } else {
            reps[3] = reps[2];
            reps[2] = reps[1];
            reps[1] = reps[0];
            len = decode_len(&mut rc, &mut len_model, pos_state) as usize;
            state = if state < 7 { 7 } else { 10 };
            let len_state = if len < 6 { len - 2 } else { 3 };
            let pos_slot = bit_tree(&mut rc, &mut pos_slot_probs, len_state * 64, 6);
            if pos_slot < 4 {
                reps[0] = pos_slot as usize;
            } else {
                let direct_bits = (pos_slot >> 1) - 1;
                let mut dist = ((2 | (pos_slot & 1)) as usize) << direct_bits;
                if pos_slot < 14 {
                    let offset = dist.saturating_sub(pos_slot as usize).saturating_sub(1);
                    dist += bit_tree_reverse(&mut rc, &mut pos_decoders, offset, direct_bits)
                        as usize;
                } else {
                    dist += (rc.direct(direct_bits - 4) as usize) * 16;
                    dist += bit_tree_reverse(&mut rc, &mut pos_align, 0, 4) as usize;
                }
                reps[0] = dist;
            }
        }
        let rep0 = reps[0];
        if rep0 >= out.len() {
            return None;
        }
        for _ in 0..len {
            if out.len() >= declared {
                break;
            }
            let byte = out[out.len() - rep0 - 1];
            out.push(byte);
        }
    }
    Some(out)
}
