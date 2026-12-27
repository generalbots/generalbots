pub mod chart;
pub mod chart_report;
pub mod collab_message;
pub mod core;
pub mod enterprise_policy;
pub mod enterprise_policy_access;
pub mod enterprise_policy_rules;
pub mod enterprise_policy_store;
pub mod fidelity;
pub mod import_report;
pub mod media;
pub mod passthrough_report;
pub mod pivot;
pub mod pivot_cache;
pub mod pivot_report;
pub mod print_setup;
pub mod requests;
pub mod requests_feature;
pub mod rich_text;
pub mod rich_text_report;
pub mod scenarios;
pub mod workbook_settings;
pub mod workbook_settings_store;
pub mod workbook_snapshot;

pub use chart::{ChartAnchor, ChartDefinition, ChartPassthrough, ChartSeries};
pub use chart_report::{ChartFeature, ChartFeatureEntry, ChartReport};
pub use core::*;
pub use enterprise_policy::{
    codes as policy_codes, AuditEntry, AuditPolicy, ClassificationLevel, ClassificationPolicy,
    EnterprisePolicy, ExportPolicy, ExternalShare, PolicyAction, PolicyError, PolicyStatus,
    ProtectionPolicy, ProtectionScope, WatermarkPolicy, DEFAULT_RETENTION_DAYS, MAX_AUDIT_ENTRIES,
    MAX_HISTORY_ENTRIES, MAX_RETENTION_DAYS, POLICY_VERSION,
};
pub use enterprise_policy_rules::{parse_range as parse_policy_range, protection_covers};
pub use enterprise_policy_access::{RangeAccessRule, MAX_RANGE_ACCESS_RULES};
pub use enterprise_policy_store::{
    embed_policy_in_workbook_json, enterprise_policy, forget_enterprise_policy,
    policy_from_workbook_bytes, policy_from_workbook_json, set_enterprise_policy,
    update_enterprise_policy,
};
pub use fidelity::ContentFidelity;
pub use import_report::{DropReason, DroppedFeature, ImportFeature, ImportReport, KeptFeature};
pub use media::SheetImage;
pub use passthrough_report::{
    PassthroughReport, PassthroughWarning, PassthroughWarningCode, SheetSaveOutcome,
};
pub use pivot::{
    PivotAggregation, PivotAxis, PivotField, PivotPart, PivotSource, PivotSourceStatus, PivotTable,
};
pub use pivot_cache::{
    plan_pivot_items, PivotCacheError, PivotCacheFieldPlan, PivotCachePlan, PivotCacheRecord,
    PivotCacheValue,
};
pub use pivot_report::{PivotFeature, PivotFeatureEntry, PivotFidelity, PivotReport};
pub use print_setup::{PrintSetup, PrintTitles};
pub use requests::*;
pub use requests_feature::*;
pub use rich_text::{assign_stable_spans, utf16_len, RichTextRun, RichTextSpan};
pub use rich_text_report::{RichTextFeature, RichTextFeatureEntry, RichTextReport};
pub use scenarios::{
    embed_scenarios_in_workbook_json, forget_workbook_scenarios, normalize_scenario,
    scenarios_from_workbook_bytes, scenarios_from_workbook_json, set_workbook_scenarios,
    workbook_scenarios, SavedScenario, ScenarioError, ScenarioValue, MAX_SCENARIOS,
    MAX_SCENARIO_DESCRIPTION_CHARS, MAX_SCENARIO_NAME_CHARS, MAX_SCENARIO_VALUES,
    MAX_SCENARIO_VALUE_CHARS,
};
pub use workbook_settings::{
    embed_settings_in_workbook_json, settings_from_workbook_bytes, settings_from_workbook_json,
    CalcMode, DateSystem, FormulaLocale, IterativeSettings, Separators, WorkbookSettings,
};
pub use workbook_settings_store::{
    forget_workbook_settings, set_workbook_settings, workbook_settings,
};
pub use crate::validation::{RuleKind, RuleOperator, RuleOutcome, RuleValue, NormalizedRule};
pub use crate::validation_rule::{evaluate_validation_rule, normalize_validation_rule, rule_value};
pub use workbook_snapshot::{
    canonical_rules as canonical_snapshot_rules, create as create_workbook_snapshot,
    digest as snapshot_digest, verify as verify_workbook_snapshot, WorkbookSnapshot,
    ALGORITHM_HMAC_SHA256, ALGORITHM_SHA256, MIN_SECRET_LEN as MIN_SNAPSHOT_SECRET_LEN,
    SNAPSHOT_VERSION,
};
