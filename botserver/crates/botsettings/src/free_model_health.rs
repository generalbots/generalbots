//! Process-wide record of free models that stalled or were not found
//! recently, shared by the chat pipeline (which marks them) and by the
//! Settings "free" choice (which must not write one of them back).

use std::time::Instant;

use crate::model_config::FREE_MODEL;

/// The free models the app chooses from, best first. Only models run by the
/// company named in the free-model notice belong here.
pub const FREE_MODEL_PREFERRED: &[&str] = &[FREE_MODEL, "nvidia/nemotron-3-ultra-550b-a55b:free"];

/// How long a model that stalled or 404ed stays excluded (seconds).
const BAD_TTL_SECS: u64 = 30 * 60;

static BAD_MODELS: std::sync::Mutex<Vec<(String, Instant)>> = std::sync::Mutex::new(Vec::new());

/// Pure decision: is a model marked `age_secs` ago still excluded?
pub fn still_bad(age_secs: u64, ttl_secs: u64) -> bool {
    age_secs < ttl_secs
}

/// Marks `model` as bad from now on (for `BAD_TTL_SECS`).
pub fn mark_bad(model: &str) {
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
pub fn recently_bad() -> Vec<String> {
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

/// Pure choice: the first preferred model that is not in `bad`; the first
/// preferred one when all are bad (the next turn's stall handling covers it).
pub fn pick_default<'a>(preferred: &[&'a str], bad: &[String]) -> &'a str {
    preferred
        .iter()
        .find(|id| !bad.iter().any(|b| b.as_str() == **id))
        .or_else(|| preferred.first())
        .copied()
        .unwrap_or(FREE_MODEL)
}

/// The free model to configure now: [`FREE_MODEL`] unless it failed recently.
pub fn default_free_model() -> &'static str {
    pick_default(FREE_MODEL_PREFERRED, &recently_bad())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHTNING: &str = "nvidia/nemotron-3.5-lightning:free";
    const ULTRA: &str = "nvidia/nemotron-3-ultra-550b-a55b:free";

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

    #[test]
    fn preferred_list_starts_with_the_default_and_stays_with_one_vendor() {
        assert_eq!(FREE_MODEL, LIGHTNING);
        assert_eq!(FREE_MODEL_PREFERRED, &[LIGHTNING, ULTRA]);
        assert!(FREE_MODEL_PREFERRED.iter().all(|id| id.starts_with("nvidia/")));
    }

    #[test]
    fn default_skips_a_bad_model() {
        assert_eq!(pick_default(FREE_MODEL_PREFERRED, &[]), LIGHTNING);
        assert_eq!(pick_default(FREE_MODEL_PREFERRED, &[LIGHTNING.to_string()]), ULTRA);
        assert_eq!(pick_default(FREE_MODEL_PREFERRED, &[ULTRA.to_string()]), LIGHTNING);
    }

    #[test]
    fn default_is_the_first_preferred_when_all_are_bad_or_none_given() {
        let all = vec![LIGHTNING.to_string(), ULTRA.to_string()];
        assert_eq!(pick_default(FREE_MODEL_PREFERRED, &all), LIGHTNING);
        assert_eq!(pick_default(&[], &all), FREE_MODEL);
    }
}
