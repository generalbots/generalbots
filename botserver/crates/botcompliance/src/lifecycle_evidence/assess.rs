use chrono::{DateTime, Utc};
use std::collections::{BTreeSet, HashMap};

use super::policy::LifecycleControlMap;
use super::types::{
    EffectiveAccess, EvidenceStatus, LifecycleEvidencePack, LifecycleEvidenceReport,
    LifecycleException, LifecycleFinding, LifecycleSample, LifecycleStage,
};

fn finding(code: &str, detail: impl Into<String>) -> LifecycleFinding {
    LifecycleFinding {
        code: code.to_string(),
        detail: detail.into(),
    }
}

/// Evidence records must not carry an e-mail address or a similar personal
/// identifier. A malformed reference is replaced instead of copied into the
/// assessment output.
fn safe_reference(value: &str) -> String {
    if value.contains('@') {
        "[redacted]".to_string()
    } else {
        value.to_string()
    }
}

fn exception_is_complete(exception: &LifecycleException, as_of: DateTime<Utc>) -> bool {
    !exception.reference.trim().is_empty()
        && !exception.reason.trim().is_empty()
        && exception.remediation_due > as_of
        && exception
            .recheck_evidence
            .as_ref()
            .is_some_and(|value| !value.trim().is_empty())
}

/// Check one synthetic sample against the control map.
///
/// The check covers the parts an assessor can reconcile offline: the role
/// class mapping, the authorizing function, approval and review evidence,
/// reviewer independence, approved-versus-effective rights, outstanding
/// removals and session closure. It does not query a live directory.
pub fn assess_sample(
    sample: &LifecycleSample,
    map: &LifecycleControlMap,
    as_of: DateTime<Utc>,
) -> LifecycleEvidenceReport {
    let mut findings = Vec::new();
    let Some(policy) = map.policies.get(&sample.role_class) else {
        findings.push(finding(
            "role_class_unmapped",
            format!("no control map entry for {}", sample.role_class.label()),
        ));
        return LifecycleEvidenceReport {
            sample_reference: safe_reference(&sample.sample_reference),
            stage: sample.stage,
            status: EvidenceStatus::Gaps,
            owner_role: "unmapped".to_string(),
            review_period_days: 0,
            evidence_reference: safe_reference(&sample.evidence_reference),
            assessed_at: as_of,
            findings,
        };
    };

    if sample.authorizing_function != policy.authorizing_function {
        findings.push(finding(
            "wrong_authorizing_function",
            format!(
                "{} requires {}, sample names {}",
                sample.role_class.label(),
                policy.authorizing_function.label(),
                sample.authorizing_function.label()
            ),
        ));
    }

    if sample.approval_reference.trim().is_empty() {
        findings.push(finding(
            "approval_reference_missing",
            "the sample carries no reference to its approval evidence",
        ));
    }
    if sample.evidence_reference.trim().is_empty() {
        findings.push(finding(
            "evidence_reference_missing",
            "the sample carries no restricted evidence reference",
        ));
    }
    if policy.accountable_owner_required && sample.accountable_owner.trim().is_empty() {
        findings.push(finding(
            "accountable_owner_missing",
            "no accountable owner role is recorded for the access",
        ));
    }

    let exception_recorded = if sample.review_due_at < as_of {
        match &sample.exception {
            Some(exception) if exception_is_complete(exception, as_of) => true,
            Some(_) => {
                findings.push(finding(
                    "exception_incomplete",
                    "the review is overdue and the exception lacks a future remediation date or recheck evidence",
                ));
                false
            }
            None => {
                findings.push(finding(
                    "review_overdue",
                    "the access review is past its due date and no exception is recorded",
                ));
                false
            }
        }
    } else {
        false
    };

    if policy.independent_reviewer_required {
        match &sample.reviewer {
            Some(reviewer) if reviewer.independent_of_subject => {
                if reviewer.reviewer_reference.trim().is_empty() {
                    findings.push(finding(
                        "reviewer_reference_missing",
                        "the independent review has no reviewer reference",
                    ));
                }
            }
            Some(_) => findings.push(finding(
                "reviewer_not_independent",
                "a privileged or emergency grant was reviewed by someone not independent of the subject",
            )),
            None => findings.push(finding(
                "independent_reviewer_missing",
                "a privileged or emergency grant has no independent review evidence",
            )),
        }
    }

    reconcile_rights(sample, &mut findings);
    check_removals(sample, &mut findings);
    check_sessions(sample, &mut findings);

    let has_gap = !findings.is_empty();
    let status = if has_gap {
        EvidenceStatus::Gaps
    } else if exception_recorded {
        EvidenceStatus::ExceptionRecorded
    } else {
        EvidenceStatus::Sufficient
    };

    LifecycleEvidenceReport {
        sample_reference: safe_reference(&sample.sample_reference),
        stage: sample.stage,
        status,
        owner_role: if sample.accountable_owner.trim().is_empty() {
            format!("{}_owner", sample.role_class.label())
        } else {
            safe_reference(&sample.accountable_owner)
        },
        review_period_days: policy.review_interval_days,
        evidence_reference: safe_reference(&sample.evidence_reference),
        assessed_at: as_of,
        findings,
    }
}

fn reconcile_rights(sample: &LifecycleSample, findings: &mut Vec<LifecycleFinding>) {
    let effective: HashMap<&str, &EffectiveAccess> = sample
        .effective_access
        .iter()
        .map(|access| (access.reference.as_str(), access))
        .collect();
    let approved: BTreeSet<&str> = sample
        .approved_access
        .iter()
        .map(|access| access.reference.as_str())
        .collect();

    if sample.stage == LifecycleStage::Mover
        && !sample.removals.iter().any(|removal| removal.required)
    {
        findings.push(finding(
            "mover_removal_unrecorded",
            "a change of duties records no superseded access to remove",
        ));
    }

    for access in &sample.approved_access {
        let Some(observed) = effective.get(access.reference.as_str()) else {
            findings.push(finding(
                "approved_access_not_effective",
                format!(
                    "approved {} right {} is missing from the effective rights",
                    access.kind_label(),
                    safe_reference(&access.reference)
                ),
            ));
            continue;
        };
        if observed.kind != access.kind {
            findings.push(finding(
                "right_kind_mismatch",
                format!(
                    "right {} was approved as {} but is effective as {}",
                    safe_reference(&access.reference),
                    access.kind_label(),
                    observed.kind_label()
                ),
            ));
        }
        if sample.stage == LifecycleStage::Leaver && observed.active {
            findings.push(finding(
                "leaver_access_active",
                format!(
                    "leaver still has active right {}",
                    safe_reference(&access.reference)
                ),
            ));
        }
        if sample.stage != LifecycleStage::Leaver && !observed.active {
            findings.push(finding(
                "approved_access_inactive",
                format!(
                    "approved right {} is not active",
                    safe_reference(&access.reference)
                ),
            ));
        }
    }

    for access in &sample.effective_access {
        if access.active && !approved.contains(access.reference.as_str()) {
            findings.push(finding(
                "effective_access_unapproved",
                format!(
                    "active {} right {} has no matching approval",
                    access.kind_label(),
                    safe_reference(&access.reference)
                ),
            ));
        }
    }
}

fn check_removals(sample: &LifecycleSample, findings: &mut Vec<LifecycleFinding>) {
    for removal in &sample.removals {
        let required = removal.required || sample.stage == LifecycleStage::Leaver;
        if required && removal.removed_at.is_none() {
            findings.push(finding(
                "removal_outstanding",
                format!(
                    "{} on {} is still present",
                    safe_reference(&removal.access_reference),
                    removal.target.label()
                ),
            ));
        }
    }
}

fn check_sessions(sample: &LifecycleSample, findings: &mut Vec<LifecycleFinding>) {
    for session in &sample.sessions {
        let must_close = session.must_close || sample.stage == LifecycleStage::Leaver;
        if must_close && session.closed_at.is_none() {
            findings.push(finding(
                "session_open",
                format!(
                    "session {} is still open",
                    safe_reference(&session.session_reference)
                ),
            ));
        }
    }
}

/// Assess all three stages and reject a package that leaves one out.
pub fn assess_pack(
    samples: &[LifecycleSample],
    map: &LifecycleControlMap,
    as_of: DateTime<Utc>,
) -> LifecycleEvidencePack {
    let reports: Vec<LifecycleEvidenceReport> = samples
        .iter()
        .map(|sample| assess_sample(sample, map, as_of))
        .collect();
    let covered: BTreeSet<LifecycleStage> = samples.iter().map(|sample| sample.stage).collect();
    let mut findings = Vec::new();
    for stage in [
        LifecycleStage::Joiner,
        LifecycleStage::Mover,
        LifecycleStage::Leaver,
    ] {
        if !covered.contains(&stage) {
            findings.push(finding(
                "lifecycle_stage_missing",
                format!("no synthetic {} sample was assessed", stage.label()),
            ));
        }
    }

    let status = if !findings.is_empty()
        || reports
            .iter()
            .any(|report| report.status == EvidenceStatus::Gaps)
    {
        EvidenceStatus::Gaps
    } else if reports
        .iter()
        .any(|report| report.status == EvidenceStatus::ExceptionRecorded)
    {
        EvidenceStatus::ExceptionRecorded
    } else {
        EvidenceStatus::Sufficient
    };

    LifecycleEvidencePack {
        generated_at: as_of,
        covered_stages: covered.into_iter().collect(),
        status,
        reports,
        findings,
    }
}
