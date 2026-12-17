//! Typed WBS generation refusals (#4289).

use uuid::Uuid;

use super::structure::validation_summary;
use super::types::*;
use super::{MAX_WBS_TASKS, WBS_BATCH_SIZE};

#[derive(Debug, Clone, PartialEq)]
pub enum GenerationFailure {
    MalformedResponse { reason: &'static str },
    Interrupted,
    BatchOutOfOrder { expected: usize, got: usize },
    Validation(WbsValidation),
}

impl GenerationFailure {
    pub fn code(&self) -> &'static str {
        match self {
            Self::MalformedResponse { .. } => "malformed_response",
            Self::Interrupted => "interrupted",
            Self::BatchOutOfOrder { .. } => "batch_out_of_order",
            Self::Validation(_) => "wbs_validation",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::MalformedResponse { reason } => format!("Malformed WBS response: {reason}"),
            Self::Interrupted => {
                "WBS generation was interrupted; last valid draft preserved".to_string()
            }
            Self::BatchOutOfOrder { expected, got } => {
                format!("WBS batch out of order: expected {expected}, got {got}")
            }
            Self::Validation(validation) => validation_summary(validation),
        }
    }
}

pub(super) fn malformed(reason: &'static str) -> GenerationFailure {
    GenerationFailure::MalformedResponse { reason }
}

pub(super) fn validation_error(
    code: &str,
    message: String,
    task_id: Option<Uuid>,
) -> GenerationFailure {
    GenerationFailure::Validation(WbsValidation {
        valid: false,
        errors: vec![WbsValidationError {
            code: code.to_string(),
            message,
            task_id,
        }],
        unresolved_questions: Vec::new(),
        batch_size: WBS_BATCH_SIZE,
        resumable: true,
    })
}

pub(super) fn oversized_validation(found: usize) -> WbsValidation {
    WbsValidation {
        valid: false,
        errors: vec![WbsValidationError {
            code: "oversized_response".to_string(),
            message: format!("WBS has {found} rows; limit is {MAX_WBS_TASKS}"),
            task_id: None,
        }],
        unresolved_questions: Vec::new(),
        batch_size: WBS_BATCH_SIZE,
        resumable: true,
    }
}
