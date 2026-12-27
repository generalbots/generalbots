//! Local, dependency-free text vectors for memory recall.
//!
//! The durable store has no external embedding service wired at boot, so recall
//! used to rank rows only by exact word/substring overlap. This module builds a
//! deterministic hashed bag-of-words + character-trigram vector from the text
//! itself. It is intentionally small and local: no network, no model call, and
//! stable across processes. Recall blends it with the lexical score as a
//! semantic tie-breaker and to surface related wording when no exact word
//! matches.

/// Number of hash buckets in a local embedding.
pub const EMBEDDING_DIM: usize = 96;

/// FNV-1a 64-bit hash over UTF-8 bytes (stable across runs and platforms).
fn hash64(value: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn add_feature(vector: &mut [f32], feature: &str, weight: f32) {
    let hash = hash64(feature);
    let index = (hash as usize) % vector.len();
    let sign = if (hash >> 17) & 1 == 0 { 1.0 } else { -1.0 };
    vector[index] += sign * weight;
}

/// Builds a normalized local embedding for `text`.
///
/// Features: lowercased alphanumeric words, a short prefix stem for longer
/// words (so "invoices" and "invoice" overlap), and character trigrams over the
/// normalized text (so typos and related spellings still share mass).
pub fn local_embedding(text: &str) -> Vec<f32> {
    let mut vector = vec![0.0_f32; EMBEDDING_DIM];
    let lowered = text.to_lowercase();
    let words: Vec<String> = lowered
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(ToString::to_string)
        .collect();
    for word in &words {
        add_feature(&mut vector, &format!("w:{word}"), 1.0);
        let chars: Vec<char> = word.chars().collect();
        if chars.len() > 4 {
            let stem: String = chars.iter().take(5).collect();
            add_feature(&mut vector, &format!("s:{stem}"), 0.65);
        }
    }
    let normalized = words.join(" ");
    let chars: Vec<char> = normalized.chars().collect();
    if chars.len() >= 3 {
        for window in chars.windows(3) {
            let trigram: String = window.iter().collect();
            add_feature(&mut vector, &format!("t:{trigram}"), 0.35);
        }
    }
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut vector {
            *value /= norm;
        }
    }
    vector
}

/// Encodes a local embedding for storage in `user_memories.embedding_ref`.
pub fn encode_embedding(vector: &[f32]) -> String {
    vector
        .iter()
        .map(|value| format!("{value:.6}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Decodes a stored local embedding; malformed text yields `None`.
pub fn decode_embedding(raw: &str) -> Option<Vec<f32>> {
    let mut values = Vec::with_capacity(EMBEDDING_DIM);
    for part in raw.split(',') {
        let value = part.trim().parse::<f32>().ok()?;
        if !value.is_finite() {
            return None;
        }
        values.push(value);
    }
    if values.len() != EMBEDDING_DIM {
        return None;
    }
    Some(values)
}

/// Cosine similarity of two equal-length vectors; zero when either is empty.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0_f32;
    let mut norm_a = 0.0_f32;
    let mut norm_b = 0.0_f32;
    for (left, right) in a.iter().zip(b.iter()) {
        dot += left * right;
        norm_a += left * left;
        norm_b += right * right;
    }
    if norm_a <= 0.0 || norm_b <= 0.0 {
        return 0.0;
    }
    dot / (norm_a.sqrt() * norm_b.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn related_wording_scores_higher_than_unrelated_text() {
        let query = local_embedding("invoice payment deadline");
        let related = local_embedding("invoices are paid before the payment deadline");
        let unrelated = local_embedding("owns a red bicycle and likes hiking");
        assert!(cosine_similarity(&query, &related) > cosine_similarity(&query, &unrelated));
    }

    #[test]
    fn embeddings_are_deterministic_and_normalized() {
        let first = local_embedding("Prefers dark mode and weekly summaries.");
        let second = local_embedding("prefers dark mode and weekly summaries.");
        assert_eq!(first, second);
        let norm = first.iter().map(|value| value * value).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-4, "norm was {norm}");
    }

    #[test]
    fn encoding_round_trips_and_rejects_garbage() {
        let vector = local_embedding("sample memory");
        let encoded = encode_embedding(&vector);
        let decoded = decode_embedding(&encoded).expect("valid embedding");
        assert_eq!(decoded.len(), EMBEDDING_DIM);
        assert!(decode_embedding("not-a-vector").is_none());
        assert!(decode_embedding("1,2,3").is_none());
    }

    #[test]
    fn empty_text_and_mismatched_lengths_score_zero() {
        assert!(local_embedding("").iter().all(|value| *value == 0.0));
        assert_eq!(cosine_similarity(&[], &[]), 0.0);
        assert_eq!(cosine_similarity(&[1.0], &[1.0, 2.0]), 0.0);
    }
}
