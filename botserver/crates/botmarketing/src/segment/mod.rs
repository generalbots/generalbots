//! Structured audience segments for marketing lists (#2537).
//!
//! Replaces the `query_text.contains("status=")` heuristic in `lists.rs` with a
//! validated JSON model, a side-effect-free preview and idempotent
//! materialization into `marketing_list_contacts`.

mod evaluate;
mod frequency;
mod frequency_preview;
mod model;
mod static_list;
mod store;
mod ui_preview;
mod ui_wire;
mod validate;
mod wire_list;

pub use evaluate::{
    candidate_matches, consent_flags, is_suppressed, ConsentFlags, SegmentCandidate,
    SUPPRESSED_STATUSES,
};
pub use model::{
    DriftReport, FieldSpec, Segment, SegmentCondition, SegmentError, SegmentErrorCode,
    SegmentMatch, SegmentMeta, ValueKind, FIELD_CATALOG,
};
pub use store::{
    current_member_count, drop_suppressed, materialize_segment, preview_segment,
    resolve_send_contacts, segment_from_list,
    suppressed_xrm_emails, suppressed_marketing_contact, MaterializeResult, SegmentPreview,
    SegmentPreviewMatch, SegmentStoreError,
};
pub use static_list::static_list_preview;
pub use frequency_preview::{preview_segment_with_frequency, PreviewListRequest};
pub use frequency::{
    evaluate_frequency, exposure_count, next_eligible_at, DeliveryEvent, FrequencyHeldContact,
    FrequencyPolicy, FrequencyPreview, MatchedContact, DEFAULT_LIMIT, DEFAULT_WINDOW_DAYS,
    MAX_LIMIT, MAX_WINDOW_DAYS,
};
pub use ui_preview::{preview_wire_segment, WirePreview, WirePreviewMatch};
pub use ui_wire::{WirePreviewRequest, WireSegment};
pub use wire_list::{
    detect_stored_drift, legacy_value, materialize_stored, member_count, normalize_stored_value,
    parse_stored_value, preview_stored, stored_from_list, StoredSegment,
};
pub use validate::{
    compile_legacy_query, detect_drift, parse_segment, segment_fingerprint, SegmentField, SegmentOp,
    ValidCondition, ValidSegment,
};

#[cfg(test)]
mod tests;
