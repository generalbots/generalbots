//! Validation findings shared by the supplier register and its records.

use serde::{Deserialize, Serialize};

/// One validation finding. `field` is stable for tooling; `message` is written
/// for the reviewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplierDefect {
    pub supplier_id: String,
    pub field: String,
    pub message: String,
}

impl SupplierDefect {
    pub fn field(supplier_id: &str, field: &str, message: &str) -> Self {
        Self {
            supplier_id: supplier_id.to_string(),
            field: field.to_string(),
            message: message.to_string(),
        }
    }
}

pub(super) fn require_text(
    defects: &mut Vec<SupplierDefect>,
    supplier_id: &str,
    field: &str,
    value: &str,
) {
    if !has_text(Some(value)) {
        defects.push(SupplierDefect::field(
            supplier_id,
            field,
            &format!("{field} is required"),
        ));
    }
}

pub(super) fn has_text(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|text| !text.is_empty())
}
