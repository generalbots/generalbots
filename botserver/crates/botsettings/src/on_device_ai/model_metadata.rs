//! The two GGUF metadata values the engine guard needs (#3284).
//!
//! Comparing the configured context with the context a model was trained on
//! requires reading the model's own header.  Only the metadata block is
//! walked, and only up to a byte budget, so a truncated, foreign or very large
//! file yields `None` instead of a long read or a wrong answer: when the
//! trained context is unknown the guard simply cannot compare against it.

use std::io::Read;
use std::path::Path;

/// Metadata keys the guard reads (both are `{architecture}.<name>`).
const TRAINED_CTX_KEY: &str = ".context_length";
const BLOCK_COUNT_KEY: &str = ".block_count";
/// Metadata bytes that may be read before giving up.
const BUDGET_BYTES: u64 = 32 * 1_024 * 1_024;
/// A single metadata string longer than this is not a key the guard wants.
const MAX_STRING_BYTES: u64 = 65_536;
/// GGUF files carry a few dozen entries; thousands mean a foreign format.
const MAX_ENTRIES: u64 = 4_096;

/// The metadata values the guard needs from one model file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GgufFacts {
    pub trained_ctx: Option<u32>,
    pub layers: Option<u32>,
}

/// Read the facts from the model file at `path`; `None` when it is not a GGUF
/// file this reader understands, or when it cannot be opened.
pub fn read_facts(path: &str) -> Option<GgufFacts> {
    let file = std::fs::File::open(Path::new(path)).ok()?;
    read_gguf_facts(std::io::BufReader::new(file))
}

/// Read `{arch}.context_length` and `{arch}.block_count` from a GGUF header.
pub fn read_gguf_facts(mut reader: impl Read) -> Option<GgufFacts> {
    let mut magic = [0_u8; 4];
    reader.read_exact(&mut magic).ok()?;
    if &magic != b"GGUF" {
        return None;
    }
    let version = read_u32(&mut reader)?;
    if !(2..=3).contains(&version) {
        return None;
    }
    let _tensor_count = read_u64(&mut reader)?;
    let entry_count = read_u64(&mut reader)?;
    if entry_count == 0 || entry_count > MAX_ENTRIES {
        return None;
    }
    let mut budget = BUDGET_BYTES;
    let mut facts = GgufFacts {
        trained_ctx: None,
        layers: None,
    };
    for _ in 0..entry_count {
        let key = read_string(&mut reader, &mut budget)?;
        let value_type = read_u32(&mut reader)?;
        if key.ends_with(TRAINED_CTX_KEY) {
            // A matched key that cannot be read means the header is not
            // trustworthy: report nothing rather than half a picture.
            facts.trained_ctx = Some(read_scalar(&mut reader, value_type, &mut budget)?);
        } else if key.ends_with(BLOCK_COUNT_KEY) {
            facts.layers = Some(read_scalar(&mut reader, value_type, &mut budget)?);
        } else {
            skip_value(&mut reader, value_type, &mut budget)?;
        }
        if facts.trained_ctx.is_some() && facts.layers.is_some() {
            break;
        }
    }
    Some(facts)
}

fn read_u32(reader: &mut impl Read) -> Option<u32> {
    let mut bytes = [0_u8; 4];
    read_bytes(reader, &mut bytes)?;
    Some(u32::from_le_bytes(bytes))
}

fn read_u64(reader: &mut impl Read) -> Option<u64> {
    let mut bytes = [0_u8; 8];
    read_bytes(reader, &mut bytes)?;
    Some(u64::from_le_bytes(bytes))
}

fn read_bytes(reader: &mut impl Read, into: &mut [u8]) -> Option<()> {
    reader.read_exact(into).ok()
}

fn read_string(reader: &mut impl Read, budget: &mut u64) -> Option<String> {
    let len = read_u64(reader)?;
    if len > MAX_STRING_BYTES || *budget < len {
        return None;
    }
    *budget -= len;
    let mut bytes = vec![0_u8; len as usize];
    read_bytes(reader, &mut bytes)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A metadata scalar as `u32`; any other type (float, bool, string) is not a
/// context or layer count, so it is consumed and reported as unknown.
fn read_scalar(reader: &mut impl Read, value_type: u32, budget: &mut u64) -> Option<u32> {
    let value = match value_type {
        0 => u32::from(take::<1>(reader, budget)?[0]),
        2 => u32::from(u16::from_le_bytes(take::<2>(reader, budget)?)),
        4 => u32::from_le_bytes(take::<4>(reader, budget)?),
        10 => u32::try_from(u64::from_le_bytes(take::<8>(reader, budget)?)).unwrap_or(u32::MAX),
        _ => {
            skip_value(reader, value_type, budget)?;
            return None;
        }
    };
    Some(value)
}

/// Read `N` bytes, charging them to the budget.
fn take<const N: usize>(reader: &mut impl Read, budget: &mut u64) -> Option<[u8; N]> {
    if *budget < N as u64 {
        return None;
    }
    *budget -= N as u64;
    let mut bytes = [0_u8; N];
    read_bytes(reader, &mut bytes)?;
    Some(bytes)
}

/// Walk one metadata value without keeping it.
fn skip_value(reader: &mut impl Read, value_type: u32, budget: &mut u64) -> Option<()> {
    match value_type {
        0 | 1 | 7 => take::<1>(reader, budget).map(|_| ()),
        2 | 3 => take::<2>(reader, budget).map(|_| ()),
        4 | 5 | 6 => take::<4>(reader, budget).map(|_| ()),
        10 | 11 | 12 => take::<8>(reader, budget).map(|_| ()),
        8 => read_string(reader, budget).map(|_| ()),
        9 => {
            let element_type = read_u32(reader)?;
            let count = read_u64(reader)?;
            for _ in 0..count {
                skip_value(reader, element_type, budget)?;
            }
            Some(())
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "model_metadata_tests.rs"]
mod model_metadata_tests;
