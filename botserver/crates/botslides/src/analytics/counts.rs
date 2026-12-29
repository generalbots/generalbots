//! #4853 — dependency-free slide count summarizer shared by native and WASM.
//!
//! Only pre-aggregated counts and stable slide IDs enter this module. It never
//! sees personal identifiers or network addresses. Distinct session counts
//! are authoritative inputs and are never summed across overlapping groups.

use std::collections::BTreeSet;

pub const PROTOCOL_VERSION: u32 = 1;
pub const PROTOCOL_HEADER: &str = "gb-slide-counts-v1";
pub const MAX_SLIDES: usize = 1024;
pub const MAX_ID_CHARS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountStatus {
    Ready,
    Empty,
    Disabled,
    Unavailable,
}

impl CountStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Empty => "empty",
            Self::Disabled => "disabled",
            Self::Unavailable => "unavailable",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "ready" | "ok" => Some(Self::Ready),
            "empty" => Some(Self::Empty),
            "disabled" | "off" => Some(Self::Disabled),
            "unavailable" | "error" => Some(Self::Unavailable),
            _ => None,
        }
    }

    pub const fn is_disabled(self) -> bool {
        matches!(self, Self::Disabled)
    }

    pub const fn is_unavailable(self) -> bool {
        matches!(self, Self::Unavailable)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideCountRow {
    pub slide_id: String,
    pub order: usize,
    pub entries: u64,
    pub sessions: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideCountInput {
    pub status: CountStatus,
    pub opens: u64,
    pub sessions: u64,
    pub slide_entries: u64,
    pub slides: Vec<SlideCountRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideCountSummary {
    pub status: CountStatus,
    pub opens: u64,
    pub sessions: u64,
    pub slide_entries: u64,
    pub rows: Vec<SlideCountRow>,
    pub empty: bool,
    pub disabled: bool,
    pub unavailable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideCountError {
    UnsupportedProtocol,
    MalformedStatus,
    MalformedTotals,
    MalformedSlide,
    SlideLimit,
    DuplicateOrder,
    DuplicateSlide,
    InconsistentCounts,
}

impl SlideCountError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnsupportedProtocol => "unsupported-protocol",
            Self::MalformedStatus => "malformed-status",
            Self::MalformedTotals => "malformed-totals",
            Self::MalformedSlide => "malformed-slide",
            Self::SlideLimit => "slide-limit",
            Self::DuplicateOrder => "duplicate-order",
            Self::DuplicateSlide => "duplicate-slide",
            Self::InconsistentCounts => "inconsistent-counts",
        }
    }
}

fn valid_slide_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= MAX_ID_CHARS
        && !id.chars().any(|c| c == '\t' || c == '\n' || c == '\r' || c.is_control())
}

/// Deterministic summarizer used natively after permission/policy checks and
/// in the browser worker/WASM over permitted aggregate buckets.
pub fn summarize_slide_counts(
    input: &SlideCountInput,
) -> Result<SlideCountSummary, SlideCountError> {
    if input.slides.len() > MAX_SLIDES {
        return Err(SlideCountError::SlideLimit);
    }
    match input.status {
        CountStatus::Disabled | CountStatus::Unavailable => {
            if input.opens != 0
                || input.sessions != 0
                || input.slide_entries != 0
                || !input.slides.is_empty()
            {
                return Err(SlideCountError::InconsistentCounts);
            }
            return Ok(SlideCountSummary {
                status: input.status,
                opens: 0,
                sessions: 0,
                slide_entries: 0,
                rows: Vec::new(),
                empty: false,
                disabled: input.status.is_disabled(),
                unavailable: input.status.is_unavailable(),
            });
        }
        CountStatus::Ready | CountStatus::Empty => {}
    }

    if input.sessions > input.opens {
        return Err(SlideCountError::InconsistentCounts);
    }
    let mut seen_orders = BTreeSet::new();
    let mut seen_ids = BTreeSet::new();
    let mut total_entries = 0u64;
    for row in &input.slides {
        if !valid_slide_id(&row.slide_id) {
            return Err(SlideCountError::MalformedSlide);
        }
        if row.order >= input.slides.len() || !seen_orders.insert(row.order) {
            return Err(SlideCountError::DuplicateOrder);
        }
        if !seen_ids.insert(row.slide_id.as_str()) {
            return Err(SlideCountError::DuplicateSlide);
        }
        if row.sessions > input.sessions || row.sessions > row.entries {
            return Err(SlideCountError::InconsistentCounts);
        }
        total_entries = total_entries
            .checked_add(row.entries)
            .ok_or(SlideCountError::InconsistentCounts)?;
    }
    if total_entries != input.slide_entries {
        return Err(SlideCountError::InconsistentCounts);
    }
    if input.status == CountStatus::Empty
        && (input.opens != 0 || input.sessions != 0 || input.slide_entries != 0)
    {
        return Err(SlideCountError::InconsistentCounts);
    }
    if input.status == CountStatus::Ready
        && input.opens == 0
        && input.slide_entries == 0
        && input.sessions == 0
    {
        // A server-confirmed empty dataset is zero, not unavailable.
    } else if input.status == CountStatus::Ready && input.opens == 0 {
        return Err(SlideCountError::InconsistentCounts);
    }

    let mut rows = input.slides.clone();
    rows.sort_by_key(|row| row.order);
    let empty = input.opens == 0 && input.slide_entries == 0 && input.sessions == 0;
    let status = if empty && input.status == CountStatus::Ready {
        CountStatus::Empty
    } else {
        input.status
    };
    Ok(SlideCountSummary {
        status,
        opens: input.opens,
        sessions: input.sessions,
        slide_entries: input.slide_entries,
        rows,
        empty,
        disabled: false,
        unavailable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(order: usize, id: &str, entries: u64, sessions: u64) -> SlideCountRow {
        SlideCountRow {
            slide_id: id.to_string(),
            order,
            entries,
            sessions,
        }
    }

    #[test]
    fn two_opens_two_sessions_one_slide_two_entry() {
        let input = SlideCountInput {
            status: CountStatus::Ready,
            opens: 2,
            sessions: 2,
            slide_entries: 1,
            slides: vec![
                row(1, "slide-2", 1, 1),
                row(0, "slide-1", 0, 0),
            ],
        };
        let summary = summarize_slide_counts(&input).expect("valid aggregate");
        assert_eq!(summary.status, CountStatus::Ready);
        assert_eq!(summary.opens, 2);
        assert_eq!(summary.sessions, 2);
        assert_eq!(summary.slide_entries, 1);
        assert_eq!(summary.rows[0].slide_id, "slide-1");
        assert_eq!(summary.rows[1].slide_id, "slide-2");
        assert_eq!(summary.rows[1].entries, 1);
        assert!(!summary.empty);
    }

    #[test]
    fn disabled_empty_and_unavailable_are_distinct() {
        let disabled = summarize_slide_counts(&SlideCountInput {
            status: CountStatus::Disabled,
            opens: 0,
            sessions: 0,
            slide_entries: 0,
            slides: Vec::new(),
        })
        .expect("disabled");
        assert!(disabled.disabled && !disabled.empty && !disabled.unavailable);

        let empty = summarize_slide_counts(&SlideCountInput {
            status: CountStatus::Empty,
            opens: 0,
            sessions: 0,
            slide_entries: 0,
            slides: vec![row(0, "s1", 0, 0)],
        })
        .expect("empty");
        assert!(empty.empty && !empty.disabled && empty.opens == 0);

        let unavailable = summarize_slide_counts(&SlideCountInput {
            status: CountStatus::Unavailable,
            opens: 0,
            sessions: 0,
            slide_entries: 0,
            slides: Vec::new(),
        })
        .expect("unavailable");
        assert!(unavailable.unavailable && !unavailable.disabled);
    }

    #[test]
    fn inconsistent_counts_are_rejected() {
        let bad_sessions = SlideCountInput {
            status: CountStatus::Ready,
            opens: 1,
            sessions: 2,
            slide_entries: 0,
            slides: vec![row(0, "s1", 0, 0)],
        };
        assert_eq!(
            summarize_slide_counts(&bad_sessions),
            Err(SlideCountError::InconsistentCounts)
        );
        let bad_total = SlideCountInput {
            status: CountStatus::Ready,
            opens: 2,
            sessions: 1,
            slide_entries: 2,
            slides: vec![row(0, "s1", 1, 1)],
        };
        assert_eq!(
            summarize_slide_counts(&bad_total),
            Err(SlideCountError::InconsistentCounts)
        );
        let duplicate = SlideCountInput {
            status: CountStatus::Ready,
            opens: 1,
            sessions: 1,
            slide_entries: 0,
            slides: vec![row(0, "same", 0, 0), row(1, "same", 0, 0)],
        };
        assert_eq!(
            summarize_slide_counts(&duplicate),
            Err(SlideCountError::DuplicateSlide)
        );
    }

    #[test]
    fn identifiers_are_not_part_of_the_input_shape() {
        // Compile-time surface: only aggregate counts and stable slide IDs are
        // accepted by the shared summarizer.
        let input = SlideCountInput {
            status: CountStatus::Ready,
            opens: 1,
            sessions: 1,
            slide_entries: 1,
            slides: vec![row(0, "slide-1", 1, 1)],
        };
        let summary = summarize_slide_counts(&input).expect("aggregate only");
        assert_eq!(summary.rows.len(), 1);
    }
}
