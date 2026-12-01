//! Process-wide record of free models that stalled or were not found
//! recently, so the free model fallback never bounces back to one of them.

use std::time::Instant;

/// How long a model that stalled or 404ed stays excluded (seconds).
const BAD_TTL_SECS: u64 = 30 * 60;

static BAD_MODELS: std::sync::Mutex<Vec<(String, Instant)>> = std::sync::Mutex::new(Vec::new());

/// Pure decision: is a model marked `age_secs` ago still excluded?
pub(super) fn still_bad(age_secs: u64, ttl_secs: u64) -> bool {
    age_secs < ttl_secs
}

/// Marks `model` as bad from now on (for `BAD_TTL_SECS`).
pub(super) fn mark_bad(model: &str) {
    match BAD_MODELS.lock() {
        Ok(mut list) => {
            let now = Instant::now();
            list.retain(|(id, at)| {
                id.as_str() != model && still_bad(now.duration_since(*at).as_secs(), BAD_TTL_SECS)
            });
            list.push((model.to_string(), now));
        }
        Err(e) => log::warn!("[free_fallback] bad-model list unavailable: {e}"),
    }
}

/// Ids of the models marked bad within the last `BAD_TTL_SECS`.
pub(super) fn recently_bad() -> Vec<String> {
    match BAD_MODELS.lock() {
        Ok(list) => {
            let now = Instant::now();
            list.iter()
                .filter(|(_, at)| still_bad(now.duration_since(*at).as_secs(), BAD_TTL_SECS))
                .map(|(id, _)| id.clone())
                .collect()
        }
        Err(e) => {
            log::warn!("[free_fallback] bad-model list unavailable: {e}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_is_kept_within_ttl_only() {
        assert!(still_bad(0, BAD_TTL_SECS));
        assert!(still_bad(BAD_TTL_SECS - 1, BAD_TTL_SECS));
        assert!(!still_bad(BAD_TTL_SECS, BAD_TTL_SECS));
    }

    #[test]
    fn marked_model_is_listed_once() {
        let id = "test-vendor/marked-twice:free";
        mark_bad(id);
        mark_bad(id);
        let listed = recently_bad();
        assert_eq!(listed.iter().filter(|m| m.as_str() == id).count(), 1);
    }
}
