//! Hashed lexical tokens per indexed KB point. Only token hashes are kept
//! (never document text) so `search_text` can reject hash-collision matches for
//! absent terms without storing content in the process index.

use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};

use botcore::kb::structured::{SearchHit, UpsertPoint};

use crate::state::{fnv1a, index_key};

#[derive(Debug, Clone)]
struct TokenEntry {
    source: String,
    tokens: HashSet<u64>,
}

type TokenMap = HashMap<usize, HashMap<String, TokenEntry>>;

fn token_map() -> &'static RwLock<TokenMap> {
    static KB_TOKENS: OnceLock<RwLock<TokenMap>> = OnceLock::new();
    KB_TOKENS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn token_hash(token: &str) -> u64 {
    fnv1a(&token.to_lowercase())
}

fn lexical_tokens(text: &str) -> HashSet<u64> {
    text.split_whitespace()
        .map(|token| token.trim_matches(|character: char| !character.is_alphanumeric()))
        .filter(|token| token.len() >= 2)
        .map(token_hash)
        .collect()
}

fn is_stopword(token: &str) -> bool {
    matches!(
        token,
        "a" | "an" | "and" | "are" | "as" | "at" | "be" | "by" | "do" | "does" | "for"
            | "from" | "how" | "i" | "in" | "is" | "it" | "of" | "on" | "or" | "that" | "the"
            | "this" | "to" | "was" | "what" | "when" | "where" | "which" | "who" | "why"
            | "with"
    )
}

fn query_tokens(query: &str) -> HashSet<u64> {
    let all: Vec<&str> = query
        .split_whitespace()
        .map(|token| token.trim_matches(|character: char| !character.is_alphanumeric()))
        .filter(|token| token.len() >= 2)
        .collect();
    let filtered: HashSet<u64> = all
        .iter()
        .filter(|token| !is_stopword(&token.to_lowercase()))
        .map(|token| token_hash(token))
        .collect();
    if filtered.is_empty() {
        all.iter().map(|token| token_hash(token)).collect()
    } else {
        filtered
    }
}

pub(crate) fn remember_point(key: usize, point: &UpsertPoint) {
    let content = point
        .payload
        .get("content")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let source = point
        .payload
        .get("document_path")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut all = match token_map().write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    all.entry(key).or_default().insert(
        point.id.clone(),
        TokenEntry {
            source,
            tokens: lexical_tokens(content),
        },
    );
}

pub(crate) fn retain_matching(key: usize, hits: &mut Vec<SearchHit>, query: &str) {
    let wanted = query_tokens(query);
    if wanted.is_empty() {
        hits.clear();
        return;
    }
    let all = match token_map().read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let entries = all.get(&key);
    hits.retain(|hit| match entries.and_then(|map| map.get(&hit.id)) {
        Some(entry) => entry.tokens.iter().any(|token| wanted.contains(token)),
        None => false,
    });
}

pub(crate) fn forget_source(key: usize, source_prefix: &str) {
    let mut all = match token_map().write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(map) = all.get_mut(&key) {
        map.retain(|_, entry| entry.source != source_prefix);
    }
}

pub(crate) fn forget_document(key: usize, document_id: &str, source_file: &str) {
    let mut all = match token_map().write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(map) = all.get_mut(&key) {
        map.retain(|id, entry| {
            !id.starts_with(document_id) && entry.source != source_file
        });
    }
}
