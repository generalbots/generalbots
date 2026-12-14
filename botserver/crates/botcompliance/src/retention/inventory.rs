//! Restricted inventory of information classes and approved copy/derived rules.
//!
//! The inventory is code, reviewed with the policy owner. It names classes,
//! roles and windows; it never contains customer rows.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use super::types::{
    CopyPolicy, DeletionMethod, DerivedPolicy, InformationAsset, InformationClass, RetentionTrigger,
    Surface,
};

const PRIMARY_AND_DERIVED: &[Surface] = &[
    Surface::Primary,
    Surface::Derived,
    Surface::SearchIndex,
    Surface::NotificationQueue,
    Surface::RetrievalIndex,
    Surface::BackupCopy,
];

const PRIMARY_COPY_AND_DERIVED: &[Surface] = &[
    Surface::Primary,
    Surface::ExportedCopy,
    Surface::Derived,
    Surface::SearchIndex,
    Surface::NotificationQueue,
    Surface::RetrievalIndex,
    Surface::BackupCopy,
];

const PRIMARY_INDEXED: &[Surface] = &[
    Surface::Primary,
    Surface::SearchIndex,
    Surface::NotificationQueue,
    Surface::RetrievalIndex,
    Surface::BackupCopy,
];

const PRIMARY_ONLY: &[Surface] = &[Surface::Primary, Surface::BackupCopy];

/// Restricted inventory. It contains classes, roles and rules, never customer
/// rows. Keep additions reviewed with the relevant policy owner.
const INVENTORY: &[InformationAsset] = &[
    InformationAsset {
        class: InformationClass::Mail,
        purpose: "send, receive and retain business correspondence",
        owner_role: "exchange_admin",
        surfaces: PRIMARY_COPY_AND_DERIVED,
        retention_trigger: RetentionTrigger::LastActivity,
        retention_days: 365,
        deletion_method: DeletionMethod::HardDelete,
        copies: CopyPolicy {
            export_allowed: true,
            retain_days: 30,
            external_processors: &["approved-mail-archive"],
        },
        derived: DerivedPolicy {
            retain_days: 30,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex, Surface::RetrievalIndex],
        },
        exceptions: &["legal_hold", "statutory_retention"],
    },
    InformationAsset {
        class: InformationClass::Hr,
        purpose: "employment lifecycle and statutory personnel records",
        owner_role: "user_admin",
        surfaces: PRIMARY_COPY_AND_DERIVED,
        retention_trigger: RetentionTrigger::RecordClosed,
        retention_days: 2555,
        deletion_method: DeletionMethod::HardDelete,
        copies: CopyPolicy {
            export_allowed: true,
            retain_days: 90,
            external_processors: &["approved-payroll-processor"],
        },
        derived: DerivedPolicy {
            retain_days: 90,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex, Surface::RetrievalIndex],
        },
        exceptions: &["legal_hold", "statutory_retention", "works_council_hold"],
    },
    InformationAsset {
        class: InformationClass::Vault,
        purpose: "store credentials and secrets for authorised services",
        owner_role: "security_admin",
        surfaces: PRIMARY_ONLY,
        retention_trigger: RetentionTrigger::LastActivity,
        retention_days: 365,
        deletion_method: DeletionMethod::CryptoShred,
        copies: CopyPolicy {
            export_allowed: false,
            retain_days: 0,
            external_processors: &[],
        },
        derived: DerivedPolicy {
            retain_days: 1,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex],
        },
        exceptions: &["legal_hold", "break_glass_recovery"],
    },
    InformationAsset {
        class: InformationClass::Xrm,
        purpose: "customer relationship, pipeline and contact history",
        owner_role: "power_user",
        surfaces: PRIMARY_COPY_AND_DERIVED,
        retention_trigger: RetentionTrigger::LastActivity,
        retention_days: 730,
        deletion_method: DeletionMethod::HardDelete,
        copies: CopyPolicy {
            export_allowed: true,
            retain_days: 90,
            external_processors: &["approved-crm-export"],
        },
        derived: DerivedPolicy {
            retain_days: 90,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex, Surface::RetrievalIndex],
        },
        exceptions: &["legal_hold", "contract_dispute"],
    },
    InformationAsset {
        class: InformationClass::Chat,
        purpose: "conversation history and assistant context",
        owner_role: "compliance_admin",
        surfaces: PRIMARY_COPY_AND_DERIVED,
        retention_trigger: RetentionTrigger::LastActivity,
        retention_days: 365,
        deletion_method: DeletionMethod::HardDelete,
        copies: CopyPolicy {
            export_allowed: true,
            retain_days: 30,
            external_processors: &["approved-support-archive"],
        },
        derived: DerivedPolicy {
            retain_days: 30,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex, Surface::RetrievalIndex],
        },
        exceptions: &["legal_hold", "safety_investigation"],
    },
    InformationAsset {
        class: InformationClass::KnowledgeRetrieval,
        purpose: "retrieval index derived from approved knowledge documents",
        owner_role: "knowledge_admin",
        surfaces: PRIMARY_AND_DERIVED,
        retention_trigger: RetentionTrigger::CreatedAt,
        retention_days: 90,
        deletion_method: DeletionMethod::HardDelete,
        copies: CopyPolicy {
            export_allowed: false,
            retain_days: 0,
            external_processors: &[],
        },
        derived: DerivedPolicy {
            retain_days: 30,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex, Surface::RetrievalIndex],
        },
        exceptions: &["legal_hold"],
    },
    InformationAsset {
        class: InformationClass::Drive,
        purpose: "shared files and document storage",
        owner_role: "sharepoint_admin",
        surfaces: PRIMARY_COPY_AND_DERIVED,
        retention_trigger: RetentionTrigger::LastActivity,
        retention_days: 365,
        deletion_method: DeletionMethod::SoftDeleteThenPurge,
        copies: CopyPolicy {
            export_allowed: true,
            retain_days: 30,
            external_processors: &["approved-file-export"],
        },
        derived: DerivedPolicy {
            retain_days: 30,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex, Surface::RetrievalIndex],
        },
        exceptions: &["legal_hold", "statutory_retention"],
    },
    InformationAsset {
        class: InformationClass::MeetRecording,
        purpose: "meeting recordings, transcripts and retention for governance",
        owner_role: "teams_admin",
        surfaces: PRIMARY_INDEXED,
        retention_trigger: RetentionTrigger::RecordClosed,
        retention_days: 90,
        deletion_method: DeletionMethod::HardDelete,
        copies: CopyPolicy {
            export_allowed: false,
            retain_days: 0,
            external_processors: &[],
        },
        derived: DerivedPolicy {
            retain_days: 30,
            must_not_outlive_primary: true,
            index_surfaces: &[Surface::SearchIndex, Surface::RetrievalIndex],
        },
        exceptions: &["legal_hold", "moderation_hold"],
    },
];

/// The restricted inventory, as code. Callers may render aggregate coverage
/// but must not publish evidence contents or customer rows from it.
pub fn inventory() -> &'static [InformationAsset] {
    INVENTORY
}

pub(crate) fn asset_for(class: InformationClass) -> Option<&'static InformationAsset> {
    INVENTORY.iter().find(|asset| asset.class == class)
}

/// A consistency defect in the inventory itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryDefect {
    pub class: InformationClass,
    pub field: &'static str,
    pub message: String,
}

/// Validate that the inventory is internally consistent before it is used to
/// dispose data. A malformed rule (a copy or derived row allowed to outlive its
/// source) is a configuration error, not a runtime surprise.
pub fn validate_inventory() -> Vec<InventoryDefect> {
    let mut defects = Vec::new();
    let mut seen = BTreeSet::new();

    for asset in INVENTORY {
        if !seen.insert(asset.class) {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "class",
                message: "information class appears more than once".to_string(),
            });
        }
        if asset.purpose.trim().is_empty() {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "purpose",
                message: "processing purpose is required".to_string(),
            });
        }
        if asset.owner_role.trim().is_empty() {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "owner_role",
                message: "owning role is required".to_string(),
            });
        }
        if asset.retention_days == 0 {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "retention_days",
                message: "retention window must be positive".to_string(),
            });
        }
        if !asset.surfaces.contains(&Surface::Primary) {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "surfaces",
                message: "the primary store must be listed".to_string(),
            });
        }
        if asset.copies.retain_days > asset.retention_days {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "copies.retain_days",
                message: "a copy may not outlive its source retention window".to_string(),
            });
        }
        if !asset.copies.export_allowed && !asset.copies.external_processors.is_empty() {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "copies.external_processors",
                message: "an export-disabled class cannot name an external processor".to_string(),
            });
        }
        if asset.derived.retain_days > asset.retention_days {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "derived.retain_days",
                message: "derived data may not outlive its source retention window".to_string(),
            });
        }
        if asset.derived.must_not_outlive_primary
            && asset.derived.retain_days > asset.retention_days
        {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "derived.must_not_outlive_primary",
                message: "derived retention conflicts with the primary window".to_string(),
            });
        }
        if asset.derived.index_surfaces.is_empty() {
            defects.push(InventoryDefect {
                class: asset.class,
                field: "derived.index_surfaces",
                message: "derived data must name the indexes it feeds".to_string(),
            });
        }
    }

    for class in InformationClass::ALL {
        if !seen.contains(&class) {
            defects.push(InventoryDefect {
                class,
                field: "class",
                message: "information class has no inventory entry".to_string(),
            });
        }
    }

    defects
}
