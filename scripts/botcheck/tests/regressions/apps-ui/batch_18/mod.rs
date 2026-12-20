//! Batch-18 Rust ports of assigned Mail JS regressions (pending.txt lines 137-144).
//!
//! Mapped sources:
//!   * botui/ui/suite/mail/tests/2953_mail_sanitize_test.js -> sanitize
//!   * botui/ui/suite/mail/tests/3212_imip_invite_test.js -> invite
//!   * botui/ui/suite/mail/tests/3468_3469_tracking_test.js -> tracking
//!   * botui/ui/suite/mail/tests/3484_signature_design_test.js -> signature
//!   * botui/ui/suite/mail/tests/3485_tone_review_test.js -> tone
//!   * botui/ui/suite/mail/tests/3486_thread_context_test.js -> context
//!   * botui/ui/suite/mail/tests/3751_bulk_selection_test.js -> bulk
//!   * botui/ui/suite/mail/tests/3814_mail_drawer_toggle_test.js -> drawer

pub mod bulk;
pub mod context;
pub mod drawer;
pub mod invite;
pub mod sanitize;
pub mod signature;
pub mod support;
pub mod tone;
pub mod tracking;
