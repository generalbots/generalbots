//! Declaration validation for the per-edition audit boundary (#3581).
//!
//! Split from `audit_boundary.rs` so each file stays under the 450-line limit.

use super::{AuditBoundary, ResponsibilityOwner};
use std::collections::HashSet;

/// A declaration defect an assessor would raise before the boundary is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryDefect {
    pub edition: &'static str,
    pub field: &'static str,
    pub message: String,
}

impl BoundaryDefect {
    fn new(edition: &'static str, field: &'static str, message: impl Into<String>) -> Self {
        Self {
            edition,
            field,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for BoundaryDefect {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} declares no usable {}: {}",
            self.edition, self.field, self.message
        )
    }
}

impl AuditBoundary {
    /// Defects that make the declaration unusable for an assessment.
    #[must_use]
    pub fn validate(&self) -> Vec<BoundaryDefect> {
        let mut defects = Vec::new();
        let edition = self.edition;

        for (field, value) in [
            ("audit_owner", self.audit_owner),
            ("reviewer", self.reviewer),
            ("owner_role", self.owner_role),
            ("product_profile", self.product_profile),
            ("matrix_tier", self.matrix_tier),
            ("version_source", self.version_source),
            ("claim", self.claim),
        ] {
            if value.trim().is_empty() {
                defects.push(BoundaryDefect::new(edition, field, "value is required"));
            }
        }

        if self.systems.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "systems",
                "at least one in-scope system is required",
            ));
        }
        let mut systems = HashSet::new();
        for system in self.systems {
            if system.trim().is_empty() {
                defects.push(BoundaryDefect::new(
                    edition,
                    "systems",
                    "system names must not be blank",
                ));
            } else if !systems.insert(*system) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "systems",
                    format!("duplicate system '{system}'"),
                ));
            }
        }

        if self.responsibilities.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "responsibilities",
                "at least one internal and one supplier responsibility are required",
            ));
        }
        let mut areas = HashSet::new();
        let mut internal = false;
        let mut supplier = false;
        for entry in self.responsibilities {
            if entry.area.trim().is_empty() {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.area",
                    "control area is required",
                ));
            } else if !areas.insert(entry.area) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.area",
                    format!("duplicate control area '{}'", entry.area),
                ));
            }
            if entry.evidence.trim().is_empty() {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.evidence",
                    format!("evidence is required for '{}'", entry.area),
                ));
            }
            if entry.owner != ResponsibilityOwner::for_party(entry.party) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "responsibilities.owner",
                    format!("owner disagrees with party for '{}'", entry.area),
                ));
            }
            match entry.owner {
                ResponsibilityOwner::Internal => internal = true,
                ResponsibilityOwner::Supplier => supplier = true,
            }
        }
        if !internal {
            defects.push(BoundaryDefect::new(
                edition,
                "responsibilities",
                "no internal responsibility is declared",
            ));
        }
        if !supplier {
            defects.push(BoundaryDefect::new(
                edition,
                "responsibilities",
                "no supplier responsibility is declared",
            ));
        }

        if self.release_inventory.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "release_inventory",
                "at least one release asset is required",
            ));
        }
        if self
            .release_inventory
            .iter()
            .any(|asset| asset.trim().is_empty())
        {
            defects.push(BoundaryDefect::new(
                edition,
                "release_inventory",
                "release asset names must not be blank",
            ));
        }

        if self.in_scope.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "in_scope",
                "at least one in-scope event is required",
            ));
        }
        if self.out_of_scope.is_empty() {
            defects.push(BoundaryDefect::new(
                edition,
                "out_of_scope",
                "at least one exclusion with a rationale is required",
            ));
        }
        let inside: HashSet<_> = self.in_scope.iter().copied().collect();
        for outside in self.out_of_scope {
            if inside.contains(outside) {
                defects.push(BoundaryDefect::new(
                    edition,
                    "out_of_scope",
                    format!("claims and excludes the same event: {outside}"),
                ));
            }
        }

        if self.retention_days == 0 {
            defects.push(BoundaryDefect::new(
                edition,
                "retention_days",
                "retention must be greater than zero",
            ));
        }
        if !(30..=730).contains(&self.review_period_days) {
            defects.push(BoundaryDefect::new(
                edition,
                "review_period_days",
                "review period must be between 30 and 730 days",
            ));
        }
        if !self.restricted_evidence_ref.starts_with("restricted://") {
            defects.push(BoundaryDefect::new(
                edition,
                "restricted_evidence_ref",
                "a restricted:// evidence pointer is required",
            ));
        }

        defects
    }

    /// `true` when [`Self::validate`] reports no defect.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }
}
