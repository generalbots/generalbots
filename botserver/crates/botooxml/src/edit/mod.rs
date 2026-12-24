//! Revision-bound edit targets and immutable splices.

pub mod splice;
pub mod target;

pub use splice::{apply_splices, apply_xml_splices, escape_xml, EscapeContext, Splice};
pub use target::{
    resolve_operation, selector_value, EditOperation, ElementStep, TargetSelector,
};
