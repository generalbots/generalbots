//! Office fidelity corpus certifier (#4246/#4247).
//!
//! Exposes semantic package comparison to the legacy `office-fidelity`
//! comparator and the manifest/case/negative-control commands.

pub mod certify;
pub mod combined_controls;
pub mod corpus;
pub mod docx_sections;
pub mod package;
pub mod pivots;
pub mod project_controls;
pub mod project_xml;
pub mod project_xml_self_test;
pub mod xml;

pub use certify::{run_cli, self_test};
pub use package::{
    apply_allowed_deltas, compare_files, compare_files_with_allowance, compare_packages,
    kind_from_path, load_package_bytes, load_package_path, structural_counts,
    validate_expected_structure, Delta, ObjectDigest, Package, RelationshipEdge,
    SemanticComparison,
};
