//! Shared list and badge scope validation (#4306).
//!
//! The risk list fragment and the stat badges (REST and HTMX) must apply the
//! exact same owner, priority and stage scope, and bound pages the same way.
//! Keeping the allowed values and page bounds here stops one surface from
//! accepting a filter the other silently ignores.

pub(crate) const DEFAULT_PAGE_LIMIT: i64 = 100;
pub(crate) const MAX_PAGE_LIMIT: i64 = 100;
pub(crate) const MAX_PAGE_OFFSET: i64 = 1_000_000;

/// Returns the canonical stage only when it is a known stage value.
pub(crate) fn canonical_stage(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim() {
        "plan" => Some("plan"),
        "build" => Some("build"),
        "review" => Some("review"),
        "deploy" => Some("deploy"),
        "monitor" => Some("monitor"),
        _ => None,
    }
}

/// Returns the canonical priority only when it is a known priority value.
pub(crate) fn canonical_priority(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim() {
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "urgent" => Some("urgent"),
        _ => None,
    }
}

/// Clamps caller-supplied pagination to the bounded window shared by every
/// risk view. Negative or oversized values never turn into an unbounded scan.
pub(crate) fn page_bounds(offset: Option<i64>, limit: Option<i64>) -> (i64, i64) {
    let offset = offset.unwrap_or(0).clamp(0, MAX_PAGE_OFFSET);
    let limit = limit
        .unwrap_or(DEFAULT_PAGE_LIMIT)
        .clamp(1, MAX_PAGE_LIMIT);
    (offset, limit)
}

#[cfg(test)]
mod tests {
    use super::{canonical_priority, canonical_stage, page_bounds};

    #[test]
    fn unknown_stage_and_priority_values_are_ignored() {
        assert_eq!(canonical_stage(Some("build")), Some("build"));
        assert_eq!(canonical_stage(Some("unknown")), None);
        assert_eq!(canonical_stage(None), None);
        assert_eq!(canonical_priority(Some("urgent")), Some("urgent"));
        assert_eq!(canonical_priority(Some("p0")), None);
        assert_eq!(canonical_priority(None), None);
    }

    #[test]
    fn page_bounds_default_and_clamp() {
        assert_eq!(page_bounds(None, None), (0, 100));
        assert_eq!(page_bounds(Some(-5), Some(0)), (0, 1));
        assert_eq!(page_bounds(Some(100), Some(100)), (100, 100));
        assert_eq!(page_bounds(Some(9_999_999_999), Some(500)), (1_000_000, 100));
    }
}
