//! Legacy table classification and the table → target mapping document.
//!
//! Classification is deliberately conservative: a table we have never reviewed
//! is `archive_only` with a reason instead of being imported by guesswork. The
//! archive-only list is fixed here (and mirrored by the manifest), so the
//! inventory and the decommission export cannot disagree about a table.

use serde::{Deserialize, Serialize};

/// Archive-only tables of the legacy XRM. They are retained for legal/records
/// reasons and never written into a GB target app.
pub const ARCHIVE_ONLY: &[&str] = &[
    "mailing_members",
    "datasets",
    "dataset_rows",
    "dataset_columns",
    "legacy_leads",
    "contact_qa",
];

/// How one legacy table is treated by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableClass {
    pub area: &'static str,
    pub archive_only: bool,
    pub reason: Option<&'static str>,
    pub natural_key: Option<&'static str>,
    pub target: Option<&'static str>,
}

/// Reviewed tables. The first column is the legacy name; the second the GB
/// target entity; the third an optional natural key used for duplicates.
///
/// #3327 — the targets name the app that ships the capability today. Before
/// the rename they pointed at crates that never existed (`people.companies`,
/// `campaigns.leads`, `sales.price_books`), so a cutover manifest could claim
/// a destination no screen served. `SHIPPED_TARGETS` below is the proof list
/// and the module tests refuse a target that is neither shipped nor a declared
/// gap.
const REVIEWED: &[(&str, &str, Option<&str>)] = &[
    ("contacts", "xrm.contacts", Some("email")),
    ("accounts", "xrm.accounts", Some("name")),
    ("companies", "xrm.accounts", Some("name")),
    ("leads", "xrm.leads", Some("email")),
    ("deals", "xrm.deals", Some("name")),
    ("opportunities", "xrm.opportunities", Some("name")),
    ("pipeline_stages", "xrm.pipeline_stages", Some("name")),
    ("activities", "xrm.activities", None),
    ("notes", "workspace.notes", None),
    ("attachments", "drive.files", None),
    ("users", "directory.users", Some("email")),
    ("teams", "people.teams", Some("name")),
    ("products", "products", Some("sku")),
    ("price_books", "products.price_lists", Some("name")),
    ("quotes", "xrm.quotes", Some("number")),
    ("orders", "xrm.orders", Some("number")),
];

/// #3327 — GB target → canonical route that proves the capability shipped.
/// Mirrors `botxrm::compat::SHIPPED_ROUTES`; the rows no mapped table reaches
/// belong to the offline importers (`scripts/xrm/import_*.py`).
const SHIPPED_TARGETS: &[(&str, &str)] = &[
    ("xrm.contacts", "/api/xrm/contacts"),
    ("xrm.accounts", "/api/xrm/accounts"),
    ("xrm.leads", "/api/xrm/leads"),
    ("xrm.deals", "/api/xrm/deals"),
    ("xrm.opportunities", "/api/xrm/opportunities"),
    ("xrm.pipeline_stages", "/api/xrm/pipeline/stages"),
    ("xrm.activities", "/api/xrm/activities"),
    ("xrm.quotes", "/api/xrm/quotes"),
    ("xrm.orders", "/api/xrm/orders"),
    ("xrm.campaigns", "/api/xrm/campaigns"),
    ("drive.files", "/api/files/list"),
    ("directory.users", "/api/users"),
    ("people.teams", "/api/people/teams"),
    // `scripts/xrm/import_people.py` (#3322) — public people, private HR fields
    // and recruitment postings.
    ("people", "/api/people"),
    ("people_private", "/api/people"),
    ("people.jobs", "/api/people/skills"),
    // `scripts/xrm/import_campaigns.py` (#3319).
    ("xrm.campaign_templates", "/api/xrm/campaigns"),
    ("xrm.campaign_targets", "/api/xrm/campaigns"),
    ("xrm.campaign_messages", "/api/xrm/campaigns"),
    ("xrm.campaign_suppressions", "/api/xrm/lists"),
    // `scripts/xrm/import_finance.py` (#3323) — customers and ledger entries.
    ("billing.customers", "/api/billing/invoices"),
    ("billing.ledger", "/api/billing/invoices"),
    // `scripts/xrm/import_okr.py` — OKR, knowledge, products and work items.
    ("goals", "/api/goals"),
    ("docs", "/api/docs"),
    ("products", "/api/products"),
    ("products.price_lists", "/api/products/price-lists"),
    ("tasks", "/api/tasks"),
    // `scripts/vault/import_credentials.py` (#3321).
    ("vault", "/api/vault/items"),
];

/// #3327 — reviewed targets with no GB server surface. Kept explicit so the
/// gap is a decision with a reason, never an unresolved target string.
const KNOWN_GAPS: &[(&str, &str)] = &[(
    "workspace.notes",
    "the notes/notepad apps are client-local; XRM comments cover record notes",
)];

const ARCHIVE_REASON: &str = "retained for records; not imported";


/// Classify one legacy table by name. Unknown tables are archive-only.
pub fn classify(table: &str) -> TableClass {
    if ARCHIVE_ONLY.contains(&table) {
        return TableClass {
            area: "archive",
            archive_only: true,
            reason: Some(ARCHIVE_REASON),
            natural_key: None,
            target: None,
        };
    }
    for (name, target, natural_key) in REVIEWED {
        if *name == table {
            return TableClass {
                area: area_of(target),
                archive_only: false,
                reason: None,
                natural_key: *natural_key,
                target: Some(target),
            };
        }
    }
    TableClass {
        area: "unreviewed",
        archive_only: true,
        reason: Some("unreviewed legacy table; archive-only until mapped"),
        natural_key: None,
        target: None,
    }
}

fn area_of(target: &str) -> &'static str {
    match target.split('.').next().unwrap_or("xrm") {
        "people" => "people",
        "products" => "products",
        "workspace" => "workspace",
        "drive" => "drive",
        "directory" => "directory",
        _ => "xrm",
    }
}

/// The reviewed legacy tables, for the parity tests and the migration report.
pub(crate) fn reviewed() -> &'static [(&'static str, &'static str, Option<&'static str>)] {
    REVIEWED
}

/// The canonical route that proves a reviewed target shipped (`None` for a
/// declared gap).
pub(crate) fn shipped_route(target: &str) -> Option<&'static str> {
    SHIPPED_TARGETS
        .iter()
        .find(|(candidate, _)| *candidate == target)
        .map(|(_, route)| *route)
}

/// Declared gaps: reviewed targets with no GB server surface.
pub(crate) fn known_gaps() -> &'static [(&'static str, &'static str)] {
    KNOWN_GAPS
}

/// Decision for one table in the operator's map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Map,
    Archive,
    Skip,
    Reject,
    /// No decision was saved for this table yet.
    Unmatched,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Archive => "archive",
            Self::Skip => "skip",
            Self::Reject => "reject",
            Self::Unmatched => "unmatched",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "map" => Some(Self::Map),
            "archive" => Some(Self::Archive),
            "skip" => Some(Self::Skip),
            "reject" => Some(Self::Reject),
            "unmatched" => Some(Self::Unmatched),
            _ => None,
        }
    }
}

/// One saved mapping row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapEntry {
    pub table: String,
    pub target: String,
    #[serde(default)]
    pub transform: String,
    pub archive_only: bool,
    pub decision: Decision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub natural_key: Option<String>,
}

impl MapEntry {
    /// The default decision for a table, before an operator edits it.
    pub fn default_for(table: &str) -> Self {
        let class = classify(table);
        let decision = if class.archive_only {
            Decision::Archive
        } else {
            Decision::Map
        };
        Self {
            table: table.to_string(),
            target: class.target.unwrap_or_default().to_string(),
            transform: String::new(),
            archive_only: class.archive_only,
            decision,
            natural_key: class.natural_key.map(str::to_string),
        }
    }

    /// Complete means mapped with a target, archived, or explicitly skipped.
    pub fn is_complete(&self) -> bool {
        match self.decision {
            Decision::Map => !self.target.trim().is_empty(),
            Decision::Archive | Decision::Skip => true,
            Decision::Reject | Decision::Unmatched => false,
        }
    }
}

/// The whole map document returned by `GET`/`PUT /map`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationMap {
    pub version: i32,
    pub saved_at: Option<String>,
    pub entries: Vec<MapEntry>,
}

impl MigrationMap {
    pub fn default_for_tables(tables: &[String]) -> Self {
        Self {
            version: 0,
            saved_at: None,
            entries: tables
                .iter()
                .map(|table| MapEntry::default_for(table))
                .collect(),
        }
    }

    /// Tables the inventory has but the map does not cover, or covers with a
    /// blocking decision. The cutover gate blocks while this is non-empty.
    pub fn unmatched(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .entries
            .iter()
            .filter(|entry| !entry.is_complete())
            .map(|entry| entry.table.clone())
            .collect();
        out.sort();
        out
    }

    pub fn entry(&self, table: &str) -> Option<&MapEntry> {
        self.entries.iter().find(|entry| entry.table == table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_only_tables_and_unknowns_are_archived() {
        for table in ARCHIVE_ONLY {
            let class = classify(table);
            assert!(class.archive_only, "{table} must be archive-only");
            assert!(class.reason.is_some());
        }
        let unknown = classify("some_never_seen_table");
        assert!(unknown.archive_only);
        assert_eq!(unknown.area, "unreviewed");
    }

    #[test]
    fn reviewed_tables_are_not_archive_only_and_carry_a_natural_key() {
        let class = classify("contacts");
        assert!(!class.archive_only);
        assert_eq!(class.natural_key, Some("email"));
        assert_eq!(class.target, Some("xrm.contacts"));
    }

    #[test]
    fn no_crm_prefixed_table_survives_the_rename() {
        for (name, target, _) in REVIEWED {
            assert!(!name.starts_with("crm_"));
            assert!(!target.contains("crm_"));
        }
    }

    #[test]
    fn every_reviewed_target_is_shipped_or_a_declared_gap() {
        for (legacy, target, _) in reviewed() {
            let shipped = shipped_route(target).is_some();
            let gap = known_gaps().iter().any(|(candidate, _)| *candidate == *target);
            assert!(
                shipped || gap,
                "legacy table {legacy} maps to {target}, which no app ships and no gap declares"
            );
            assert!(!(shipped && gap), "{target} cannot be shipped and a gap");
            if let Some(route) = shipped_route(target) {
                assert!(route.starts_with("/api/"), "{target} names {route}");
            }
        }
    }

    #[test]
    fn the_declared_gap_list_matches_the_unshipped_targets() {
        let mut gaps: Vec<&str> = reviewed()
            .iter()
            .map(|(_, target, _)| *target)
            .filter(|target| shipped_route(target).is_none())
            .collect();
        gaps.sort_unstable();
        gaps.dedup();
        let declared: Vec<&str> = known_gaps().iter().map(|(target, _)| *target).collect();
        assert_eq!(gaps, declared);
        assert_eq!(gaps, ["workspace.notes"]);
        for (_, reason) in known_gaps() {
            assert!(!reason.trim().is_empty());
        }
    }

    #[test]
    fn importer_areas_have_a_shipped_target() {
        // The offline importers write areas the connector's REVIEWED list does
        // not scan: people/jobs (#3322), campaigns (#3319), finance (#3323),
        // OKR/knowledge/products/work items, and credentials (#3321).
        for target in [
            "people",
            "people.jobs",
            "xrm.campaigns",
            "xrm.campaign_templates",
            "xrm.campaign_targets",
            "xrm.campaign_messages",
            "xrm.campaign_suppressions",
            "billing.customers",
            "billing.ledger",
            "goals",
            "docs",
            "products",
            "products.price_lists",
            "tasks",
            "vault",
        ] {
            assert!(
                shipped_route(target).is_some(),
                "importer area {target} has no shipped route"
            );
        }
    }
}
