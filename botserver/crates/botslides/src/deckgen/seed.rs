//! Deterministic ids and timestamps for a seeded deck request (#3095).
//!
//! A generation is content-deterministic by design — the same prompt always
//! outlines the same slides — but its identity was not: presentation ids came
//! from `Uuid::new_v4()` and timestamps from the wall clock, so two runs of the
//! same request produced different JSON. A caller that passes `seed` gets a
//! reproducible artifact: ids derived from the prompt and the seed, timestamps
//! on a fixed date, and every random-looking element id replaced with a value
//! derived from its slide. Role ids (`poster-headline`, …) are left alone,
//! because the layout looks its boxes up by role.
//!
//! No dependency is added: the id is an FNV-1a hash printed in uuid shape.

use crate::types::{Presentation, Slide};
use chrono::{DateTime, Utc};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// 2020-01-01T00:00:00Z, the first date a seeded artifact may carry.
const EPOCH_SECS: i64 = 1_577_836_800;
/// Ten years of seconds: enough spread that two seeds rarely share a date and
/// small enough that the timestamp can never leave the valid range.
const SPAN_SECS: i64 = 315_360_000;

fn feed(hash: u64, bytes: &[u8]) -> u64 {
    let mut hash = hash;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// A stable 64-bit hash of the seed, the prompt and a salt naming the artifact.
pub fn stable_hash(seed: u64, prompt: &str, salt: &str) -> u64 {
    let hash = feed(FNV_OFFSET, &seed.to_le_bytes());
    let hash = feed(hash, prompt.as_bytes());
    feed(hash, salt.as_bytes())
}

/// A uuid-shaped id derived from the seed, the prompt and the salt.
pub fn seeded_id(seed: u64, prompt: &str, salt: &str) -> String {
    let high = stable_hash(seed, prompt, salt);
    let low = stable_hash(high, prompt, salt);
    let mut hex = format!("{high:016x}{low:016x}");
    // Set the version nibble so the value reads as a v4-shaped uuid.
    hex.replace_range(12..13, "4");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The fixed timestamp a seeded artifact carries.
pub fn seeded_time(seed: u64) -> DateTime<Utc> {
    let offset = (seed % SPAN_SECS as u64) as i64;
    match DateTime::<Utc>::from_timestamp(EPOCH_SECS + offset, 0) {
        Some(time) => time,
        // Unreachable: the offset keeps the value far inside chrono's range.
        None => DateTime::<Utc>::MIN_UTC,
    }
}

/// True when an element id is a generated uuid rather than a semantic role.
fn is_random_id(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-')
}

fn stamp_slides(slides: &mut [Slide], seed: u64, prompt: &str, salt: &str) {
    for (index, slide) in slides.iter_mut().enumerate() {
        let slide_salt = format!("{salt}:slide:{index}");
        slide.id = seeded_id(seed, prompt, &slide_salt);
        let slide_id = slide.id.clone();
        for (position, element) in slide.elements.iter_mut().enumerate() {
            if is_random_id(&element.id) {
                element.id = format!("{slide_id}-e{position}");
            }
        }
    }
}

/// Gives one presentation its seeded identity and every slide its seeded id.
pub fn stamp_presentation(presentation: &mut Presentation, seed: u64, prompt: &str, salt: &str) {
    presentation.id = seeded_id(seed, prompt, salt);
    let time = seeded_time(stable_hash(seed, prompt, salt));
    presentation.created_at = time;
    presentation.updated_at = time;
    stamp_slides(&mut presentation.slides, seed, prompt, salt);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ElementContent, ElementStyle, SlideBackground};

    fn element(id: &str) -> crate::types::SlideElement {
        crate::types::SlideElement {
            id: id.to_string(),
            element_type: "text".to_string(),
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
            rotation: 0.0,
            content: ElementContent::default(),
            style: ElementStyle::default(),
            animations: vec![],
            z_index: 0,
            locked: false,
        }
    }

    fn slide(id: &str, element_ids: &[&str]) -> Slide {
        Slide {
            id: id.to_string(),
            layout: "poster".to_string(),
            elements: element_ids.iter().map(|id| element(id)).collect(),
            background: SlideBackground::default(),
            hidden: false,
            notes: None,
            transition: None,
            transition_config: None,
            media: None,
            diagrams: Vec::new(),
            groups: Vec::new(),
            connectors: Vec::new(),
        }
    }

    #[test]
    fn the_same_seed_and_prompt_hash_to_the_same_id() {
        assert_eq!(
            seeded_id(7, "a deck about freight", "deck"),
            seeded_id(7, "a deck about freight", "deck")
        );
    }

    #[test]
    fn a_different_seed_or_salt_names_a_different_artifact() {
        let base = seeded_id(7, "a deck about freight", "deck");
        assert_ne!(base, seeded_id(8, "a deck about freight", "deck"));
        assert_ne!(base, seeded_id(7, "a deck about freight", "poster"));
        assert_ne!(base, seeded_id(7, "another prompt", "deck"));
    }

    #[test]
    fn a_seeded_id_reads_as_a_uuid() {
        let id = seeded_id(7, "a deck about freight", "deck");
        assert_eq!(id.len(), 36);
        assert_eq!(id.matches('-').count(), 4);
        assert_eq!(id.as_bytes().get(14).copied(), Some(b'4'));
    }

    #[test]
    fn a_seeded_time_is_fixed_and_inside_the_valid_range() {
        let first = seeded_time(7);
        assert_eq!(first, seeded_time(7));
        for seed in [0, 1, u64::MAX, 1_577_836_800] {
            assert!(seeded_time(seed) >= seeded_time(0));
        }
        assert_eq!(
            seeded_time(0),
            DateTime::<Utc>::from_timestamp(EPOCH_SECS, 0).unwrap_or_else(|| seeded_time(1))
        );
    }

    #[test]
    fn stamping_replaces_random_ids_and_keeps_roles() {
        let random = "0b8f5d2e-1c3a-4f6b-9d8e-7a6b5c4d3e2f";
        let mut slides = vec![slide(random, &[random, "poster-headline"])];
        stamp_slides(&mut slides, 3, "a poster", "poster");
        assert_ne!(slides[0].id, random);
        assert_eq!(slides[0].elements[1].id, "poster-headline");
        assert_ne!(slides[0].elements[0].id, random);
        assert!(slides[0].elements[0].id.starts_with(&slides[0].id));
    }
}
