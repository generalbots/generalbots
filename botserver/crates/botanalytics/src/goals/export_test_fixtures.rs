//! Fixtures shared by the goals export tests (#3255): records and a sample
//! envelope assembled through the same pure path the handler uses.

use super::export::{assemble_envelope, ExportedObjectiveSource};
use super::export_types::{ExportScopeInfo, GoalsExport};
use super::*;

pub(super) fn org() -> Uuid {
    Uuid::from_u128(0x0a)
}

pub(super) fn branch() -> Uuid {
    Uuid::from_u128(0x0b)
}

pub(super) fn bot() -> Uuid {
    Uuid::from_u128(0x0c)
}

pub(super) fn viewer() -> Uuid {
    Uuid::from_u128(0x0d)
}

pub(super) fn other_user() -> Uuid {
    Uuid::from_u128(0x0e)
}

pub(super) fn at(day: u32) -> DateTime<Utc> {
    let naive = NaiveDate::from_ymd_opt(2026, 10, day)
        .and_then(|date| date.and_hms_opt(9, 0, 0))
        .unwrap_or_default();
    DateTime::from_naive_utc_and_offset(naive, Utc)
}

pub(super) fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 15).unwrap_or_default()
}

pub(super) fn objective_record(
    id: Uuid,
    title: &str,
    owner: Uuid,
    parent: Option<Uuid>,
    visibility: &str,
    archived_at: Option<DateTime<Utc>>,
) -> ObjectiveRecord {
    ObjectiveRecord {
        id,
        org_id: org(),
        bot_id: bot(),
        owner_id: owner,
        parent_id: parent,
        title: title.to_string(),
        description: Some(format!("{title} description")),
        period: "q4-2026".to_string(),
        period_start: NaiveDate::from_ymd_opt(2026, 10, 1),
        period_end: NaiveDate::from_ymd_opt(2026, 12, 31),
        status: "active".to_string(),
        progress: BigDecimal::from(0),
        visibility: visibility.to_string(),
        weight: BigDecimal::from(1),
        tags: vec![Some("goal".to_string())],
        created_at: at(1),
        updated_at: at(1),
        branch_id: branch(),
        archived_at,
        level: "individual".to_string(),
        department_id: None,
        team_id: None,
    }
}

pub(super) fn key_result_record(
    id: Uuid,
    objective_id: Uuid,
    title: &str,
    scoring_type: &str,
    start: f64,
    target: f64,
    current: f64,
) -> KeyResultRecord {
    KeyResultRecord {
        id,
        org_id: org(),
        bot_id: bot(),
        objective_id,
        owner_id: viewer(),
        title: title.to_string(),
        description: None,
        metric_type: "number".to_string(),
        start_value: BigDecimal::try_from(start).unwrap_or_default(),
        target_value: BigDecimal::try_from(target).unwrap_or_default(),
        current_value: BigDecimal::try_from(current).unwrap_or_default(),
        unit: Some("count".to_string()),
        weight: BigDecimal::from(1),
        status: "in_progress".to_string(),
        due_date: NaiveDate::from_ymd_opt(2026, 12, 31),
        scoring_type: scoring_type.to_string(),
        created_at: at(2),
        updated_at: at(2),
        branch_id: branch(),
    }
}

pub(super) fn check_in_record(
    id: Uuid,
    key_result_id: Uuid,
    previous: Option<f64>,
    new_value: f64,
    note: &str,
    created_at: DateTime<Utc>,
) -> CheckInRecord {
    CheckInRecord {
        id,
        org_id: org(),
        bot_id: bot(),
        key_result_id,
        user_id: viewer(),
        previous_value: previous.map(|value| BigDecimal::try_from(value).unwrap_or_default()),
        new_value: BigDecimal::try_from(new_value).unwrap_or_default(),
        note: Some(note.to_string()),
        confidence: Some("high".to_string()),
        blockers: None,
        source: "manual".to_string(),
        created_at,
        branch_id: branch(),
        commitment_revision: 0,
    }
}

pub(super) fn grade(objective_id: Uuid, score: Option<f64>, status: Option<&str>) -> GradeRecord {
    GradeRecord {
        objective_id,
        period: "q4-2026".to_string(),
        org_id: org(),
        bot_id: bot(),
        branch_id: branch(),
        score_override: score.map(|value| BigDecimal::try_from(value).unwrap_or_default()),
        override_reason: Some("manual".to_string()),
        override_by: Some(viewer()),
        override_at: Some(at(3)),
        status_override: status.map(str::to_string),
        status_reason: Some("manual".to_string()),
        status_by: Some(viewer()),
        status_at: Some(at(3)),
        pinned_grade: None,
        pinned_at: None,
        created_at: at(3),
        updated_at: at(3),
    }
}

pub(super) fn source(
    record: ObjectiveRecord,
    key_results: Vec<KeyResultRecord>,
    check_ins: Vec<CheckInRecord>,
    grade: Option<GradeRecord>,
) -> ExportedObjectiveSource {
    ExportedObjectiveSource {
        record,
        key_results,
        check_ins,
        grade,
        owner: Some("ana".to_string()),
    }
}

pub(super) fn scope_info(include_archived: bool) -> ExportScopeInfo {
    ExportScopeInfo {
        org_id: org(),
        branch_id: branch(),
        bot_id: bot(),
        visibility: "visible".to_string(),
        period: None,
        include_archived,
        viewer_id: viewer(),
    }
}

/// Two objectives, one alignment edge, two key results and three check-ins —
/// with one manual score override so both grading sources are exercised.
pub(super) fn sample_export(include_archived: bool) -> GoalsExport {
    let parent_id = Uuid::from_u128(0x01);
    let child_id = Uuid::from_u128(0x02);
    let parent_kr = Uuid::from_u128(0x11);
    let child_kr = Uuid::from_u128(0x12);

    let mut sources = vec![
        source(
            objective_record(parent_id, "Grow ARR", viewer(), None, "team", None),
            vec![key_result_record(
                parent_kr,
                parent_id,
                "New customers",
                "linear",
                0.0,
                100.0,
                50.0,
            )],
            vec![
                check_in_record(
                    Uuid::from_u128(0x21),
                    parent_kr,
                    Some(0.0),
                    20.0,
                    "start",
                    at(4),
                ),
                check_in_record(
                    Uuid::from_u128(0x22),
                    parent_kr,
                    Some(20.0),
                    50.0,
                    "mid, \"quoted\"",
                    at(5),
                ),
            ],
            None,
        ),
        source(
            objective_record(
                child_id,
                "Ship faster",
                viewer(),
                Some(parent_id),
                "team",
                None,
            ),
            vec![key_result_record(
                child_kr,
                child_id,
                "Deploys per week",
                "percentage",
                0.0,
                20.0,
                10.0,
            )],
            vec![check_in_record(
                Uuid::from_u128(0x23),
                child_kr,
                Some(0.0),
                10.0,
                "first deploy",
                at(6),
            )],
            Some(grade(child_id, Some(0.8), Some("at_risk"))),
        ),
    ];
    if include_archived {
        sources.push(source(
            objective_record(
                Uuid::from_u128(0x03),
                "Old goal",
                viewer(),
                None,
                "team",
                Some(at(7)),
            ),
            Vec::new(),
            Vec::new(),
            None,
        ));
    }
    assemble_envelope(scope_info(include_archived), at(1), today(), sources)
}
