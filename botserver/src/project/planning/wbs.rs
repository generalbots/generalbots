//! #4289 — deterministic, editable WBS drafts. A provider trait lets tests
//! plug a deterministic provider without any model call; the built-in
//! provider produces the synthetic aircraft / construction / software plan.

use uuid::Uuid;

use super::types::{self, *};

mod errors;
pub mod generation;
mod normalize;
mod parse;
pub mod refine;
pub mod structure;
pub mod templates;

pub use generation::*;
pub use refine::*;
pub use structure::*;
pub use templates::*;

pub const MAX_WBS_TASKS: usize = 2_000;
pub const WBS_BATCH_SIZE: u32 = 200;

pub fn stable_uuid(seed: &str, key: &str) -> Uuid {
    let mut lo: u64 = 0xcbf29ce484222325;
    let mut hi: u64 = 0x84222325cbf29ce4;
    for byte in seed.bytes().chain([0u8]).chain(key.bytes()) {
        lo ^= u64::from(byte);
        lo = lo.wrapping_mul(0x100000001b3);
        hi ^= u64::from(byte);
        hi = hi.wrapping_mul(0x100000001b3);
        hi = hi.rotate_left(13);
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&lo.to_be_bytes());
    bytes[8..].copy_from_slice(&hi.to_be_bytes());
    Uuid::from_bytes(bytes)
}

pub trait WorkPlanProvider {
    fn generate(&self, seed: &str, inputs: &PlanningInputs) -> Vec<PlanningTask>;
}

#[derive(Debug, Default)]
pub struct DeterministicPlanProvider;

impl WorkPlanProvider for DeterministicPlanProvider {
    fn generate(&self, seed: &str, inputs: &PlanningInputs) -> Vec<PlanningTask> {
        generate_template(seed, inputs)
    }
}

impl EstimateRange {
    /// Human-readable confidence explanation attached to generated estimates.
    pub fn uncertainty_explanation(&self) -> String {
        format!(
            "Estimate provenance {:?}; confidence {:.0}% (range {:.0}-{:.0} h) - validate with a responsible specialist before commitment.",
            self.provenance,
            (self.confidence.clamp(0.0, 1.0) * 100.0).round(),
            self.low_hours,
            self.high_hours
        )
    }
}

pub fn date_or_none(year: i32, month: u32, day: u32) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::from_ymd_opt(year, month, day)
}
