//! Offline tests for the joiner, mover and leaver evidence checks.

use super::*;
use chrono::{DateTime, Duration, Utc};

fn approval(kind: RightKind, reference: &str) -> ApprovedAccess {
    ApprovedAccess {
        reference: reference.to_string(),
        kind,
    }
}

fn effective(kind: RightKind, reference: &str, active: bool) -> EffectiveAccess {
    EffectiveAccess {
        reference: reference.to_string(),
        kind,
        active,
    }
}

fn reviewer() -> ReviewEvidence {
    ReviewEvidence {
        reviewer_reference: synthetic_reference("reviewer"),
        independent_of_subject: true,
        reviewed_at: Utc::now() - Duration::days(2),
    }
}

fn base_sample(
    stage: LifecycleStage,
    role_class: RoleClass,
    authorizing_function: AuthorizingFunction,
    now: DateTime<Utc>,
) -> LifecycleSample {
    LifecycleSample {
        sample_reference: synthetic_reference("sample"),
        stage,
        identity_kind: IdentityKind::Employee,
        role_class,
        authorizing_function,
        approval_reference: synthetic_reference("approval"),
        approved_at: now - Duration::days(3),
        review_due_at: now + Duration::days(30),
        accountable_owner: "platform_owner".to_string(),
        approved_access: vec![approval(RightKind::Application, "app-read")],
        effective_access: vec![effective(RightKind::Application, "app-read", true)],
        removals: Vec::new(),
        sessions: Vec::new(),
        reviewer: Some(reviewer()),
        exception: None,
        evidence_reference: synthetic_reference("evidence"),
    }
}

fn joiner(now: DateTime<Utc>) -> LifecycleSample {
    base_sample(
        LifecycleStage::Joiner,
        RoleClass::Standard,
        AuthorizingFunction::LineManager,
        now,
    )
}

fn mover(now: DateTime<Utc>) -> LifecycleSample {
    let mut sample = base_sample(
        LifecycleStage::Mover,
        RoleClass::Privileged,
        AuthorizingFunction::SecurityFunction,
        now,
    );
    sample.removals = vec![AccessRemoval {
        access_reference: "legacy-admin".to_string(),
        target: RemovalTarget::ApplicationAccess,
        required: true,
        removed_at: Some(now - Duration::days(1)),
    }];
    sample
}

fn leaver(now: DateTime<Utc>) -> LifecycleSample {
    let mut sample = base_sample(
        LifecycleStage::Leaver,
        RoleClass::Standard,
        AuthorizingFunction::LineManager,
        now,
    );
    sample.effective_access = vec![effective(RightKind::Application, "app-read", false)];
    sample.removals = vec![AccessRemoval {
        access_reference: "app-read".to_string(),
        target: RemovalTarget::ApplicationAccess,
        required: true,
        removed_at: Some(now - Duration::days(1)),
    }];
    sample.sessions = vec![SessionClosure {
        session_reference: "session-1".to_string(),
        must_close: true,
        closed_at: Some(now - Duration::days(1)),
    }];
    sample
}

#[test]
fn default_map_covers_every_role_class_and_requires_privileged_review() {
    let map = default_control_map();
    for class in [
        RoleClass::Standard,
        RoleClass::Privileged,
        RoleClass::Emergency,
        RoleClass::NonHuman,
    ] {
        assert!(map.policies.contains_key(&class), "{class:?} is mapped");
    }
    assert!(
        map.policies[&RoleClass::Privileged].independent_reviewer_required,
        "privileged access needs an independent reviewer"
    );
    assert!(
        map.policies[&RoleClass::Emergency].independent_reviewer_required,
        "emergency access needs an independent reviewer"
    );
    assert!(
        map.policies[&RoleClass::NonHuman].accountable_owner_required,
        "nonhuman access needs an accountable owner"
    );
}

#[test]
fn a_clean_joiner_is_sufficient() {
    let now = Utc::now();
    let report = assess_sample(&joiner(now), &default_control_map(), now);
    assert_eq!(report.status, EvidenceStatus::Sufficient);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.owner_role, "platform_owner");
    assert_eq!(report.review_period_days, 365);
    assert_eq!(report.stage, LifecycleStage::Joiner);
}

#[test]
fn a_mover_records_removal_and_independent_review() {
    let now = Utc::now();
    let mut sample = mover(now);
    let clean = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(clean.status, EvidenceStatus::Sufficient);
    assert!(clean.findings.is_empty(), "{:?}", clean.findings);

    sample.removals[0].removed_at = None;
    let dirty = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(dirty.status, EvidenceStatus::Gaps);
    assert!(dirty
        .findings
        .iter()
        .any(|finding| finding.code == "removal_outstanding"));

    sample.removals[0].removed_at = Some(now);
    sample.reviewer = None;
    let unreviewed = assess_sample(&sample, &default_control_map(), now);
    assert!(unreviewed
        .findings
        .iter()
        .any(|finding| finding.code == "independent_reviewer_missing"));
}

#[test]
fn a_leaver_cannot_keep_access_or_an_open_session() {
    let now = Utc::now();
    let mut sample = leaver(now);
    let clean = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(clean.status, EvidenceStatus::Sufficient);

    sample.effective_access[0].active = true;
    sample.sessions[0].closed_at = None;
    let dirty = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(dirty.status, EvidenceStatus::Gaps);
    assert!(dirty
        .findings
        .iter()
        .any(|finding| finding.code == "leaver_access_active"));
    assert!(dirty
        .findings
        .iter()
        .any(|finding| finding.code == "session_open"));
}

#[test]
fn an_overdue_review_needs_a_complete_exception() {
    let now = Utc::now();
    let mut sample = joiner(now);
    sample.review_due_at = now - Duration::days(1);

    let overdue = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(overdue.status, EvidenceStatus::Gaps);
    assert!(overdue
        .findings
        .iter()
        .any(|finding| finding.code == "review_overdue"));

    sample.exception = Some(LifecycleException {
        reference: synthetic_reference("exception"),
        reason: "reviewer unavailable during migration".to_string(),
        remediation_due: now + Duration::days(14),
        recheck_evidence: Some(synthetic_reference("recheck")),
    });
    let excepted = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(excepted.status, EvidenceStatus::ExceptionRecorded);
    assert!(excepted.findings.is_empty(), "{:?}", excepted.findings);

    sample.exception = Some(LifecycleException {
        reference: synthetic_reference("exception"),
        reason: "reviewer unavailable during migration".to_string(),
        remediation_due: now - Duration::days(1),
        recheck_evidence: None,
    });
    let incomplete = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(incomplete.status, EvidenceStatus::Gaps);
    assert!(incomplete
        .findings
        .iter()
        .any(|finding| finding.code == "exception_incomplete"));
}

#[test]
fn an_unmapped_role_class_is_a_gap() {
    let now = Utc::now();
    let map = default_control_map();
    let sample = joiner(now);
    let empty = LifecycleControlMap::default();
    let report = assess_sample(&sample, &empty, now);
    assert_eq!(report.status, EvidenceStatus::Gaps);
    assert_eq!(report.owner_role, "unmapped");
    assert!(report
        .findings
        .iter()
        .any(|finding| finding.code == "role_class_unmapped"));

    let wrong_function = {
        let mut value = sample;
        value.authorizing_function = AuthorizingFunction::SecurityFunction;
        value
    };
    let mutated = assess_sample(&wrong_function, &map, now);
    assert!(mutated
        .findings
        .iter()
        .any(|finding| finding.code == "wrong_authorizing_function"));
}

#[test]
fn rights_are_reconciled_between_approval_and_effective_state() {
    let now = Utc::now();
    let mut sample = joiner(now);
    sample.effective_access = vec![
        effective(RightKind::Application, "app-read", true),
        effective(RightKind::Workspace, "workspace-admin", true),
    ];
    let extra = assess_sample(&sample, &default_control_map(), now);
    assert!(extra
        .findings
        .iter()
        .any(|finding| finding.code == "effective_access_unapproved"));

    sample.effective_access = vec![effective(RightKind::Workspace, "app-read", true)];
    let mismatched = assess_sample(&sample, &default_control_map(), now);
    assert!(mismatched
        .findings
        .iter()
        .any(|finding| finding.code == "right_kind_mismatch"));

    sample.effective_access = Vec::new();
    let missing = assess_sample(&sample, &default_control_map(), now);
    assert!(missing
        .findings
        .iter()
        .any(|finding| finding.code == "approved_access_not_effective"));
}

#[test]
fn a_service_identity_needs_an_accountable_owner() {
    let now = Utc::now();
    let mut sample = base_sample(
        LifecycleStage::Joiner,
        RoleClass::NonHuman,
        AuthorizingFunction::SystemOwner,
        now,
    );
    sample.identity_kind = IdentityKind::ServiceIdentity;
    sample.accountable_owner.clear();

    let report = assess_sample(&sample, &default_control_map(), now);
    assert_eq!(report.status, EvidenceStatus::Gaps);
    assert!(report
        .findings
        .iter()
        .any(|finding| finding.code == "accountable_owner_missing"));
}

#[test]
fn the_pack_requires_all_three_stages() {
    let now = Utc::now();
    let map = default_control_map();
    let partial = assess_pack(&[joiner(now), mover(now)], &map, now);
    assert_eq!(partial.status, EvidenceStatus::Gaps);
    assert!(partial
        .findings
        .iter()
        .any(|finding| finding.code == "lifecycle_stage_missing"));
    assert_eq!(partial.covered_stages.len(), 2);

    let full = assess_pack(&[joiner(now), mover(now), leaver(now)], &map, now);
    assert_eq!(full.status, EvidenceStatus::Sufficient);
    assert!(full.findings.is_empty(), "{:?}", full.findings);
    assert_eq!(
        full.covered_stages,
        vec![
            LifecycleStage::Joiner,
            LifecycleStage::Mover,
            LifecycleStage::Leaver
        ]
    );
}

#[test]
fn the_report_redacts_personal_identifiers_in_references() {
    let now = Utc::now();
    let mut sample = joiner(now);
    sample.sample_reference = "person@example.com".to_string();
    sample.evidence_reference = "person@example.com".to_string();
    sample.accountable_owner = "person@example.com".to_string();
    sample.approved_access[0].reference = "person@example.com".to_string();
    sample.effective_access[0].reference = "person@example.com".to_string();

    let report = assess_sample(&sample, &default_control_map(), now);
    let encoded = serde_json::to_string(&report).expect("the report is serializable");
    assert!(!encoded.contains('@'), "e-mail addresses must not leak");
    assert!(!encoded.contains("first_name"));
    assert!(!encoded.contains("last_name"));
    assert!(encoded.contains("[redacted]"));
    assert!(encoded.contains("sample_reference"));
}
