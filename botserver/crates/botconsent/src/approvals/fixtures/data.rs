//! Static synthetic approval rows for the #4723 sample fixture.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::super::signing::chain_hash;
use super::super::types::{ApprovalRecord, ApprovalStatus, DecisionKind, PublishedArtifact};
use super::records::{
    append_decision, base_record, standard_route, utc, DecisionSpec, FixtureActors, RecordSpec,
};
use super::fixture_id;

fn approve<'a>(step_id: &'a str, actor: &'a str, comment: &'a str, at: DateTime<Utc>) -> DecisionSpec<'a> {
    DecisionSpec {
        step_id,
        actor,
        kind: DecisionKind::Approve,
        reason: "",
        comment,
        at,
    }
}

fn apply_route(
    record: &mut ApprovalRecord,
    actors: &FixtureActors,
    status: ApprovalStatus,
    current_step: usize,
) {
    record.route = standard_route(actors);
    record.status = status;
    record.current_step = current_step;
    record.step_progress = 0;
}

pub(super) fn build_records(
    tenant: &str,
    branch: Uuid,
    secret: &[u8],
) -> Vec<(ApprovalRecord, String)> {
    let actors = FixtureActors::sample(branch);
    let mut rows: Vec<(ApprovalRecord, String)> = Vec::new();

    // 1. Draft — the sample caller owns it, so it can be routed or edited.
    let draft_content = "Draft vendor security addendum. Review retention, access and incident terms.";
    let draft = base_record(
        tenant,
        branch,
        RecordSpec {
            key: "draft",
            doc_id: "vendor-security-addendum",
            doc_class: "contract",
            title: "Vendor security addendum",
        },
        &actors.draft_owner,
        draft_content,
        utc(1_796_115_600),
    );
    rows.push((draft, draft_content.to_string()));

    // 2. In review — parallel reviewers, sequential approver, then signature.
    let review_content = "Master services agreement for Q3 covering scope, service levels and renewal.";
    let mut review = base_record(
        tenant,
        branch,
        RecordSpec {
            key: "in-review",
            doc_id: "contract-q3-msa",
            doc_class: "contract",
            title: "Q3 master services agreement",
        },
        &actors.owner,
        review_content,
        utc(1_796_202_000),
    );
    apply_route(&mut review, &actors, ApprovalStatus::InReview, 0);
    review.message = "Please review the Q3 master services agreement.".to_string();
    review.due_at = Some(utc(1_796_288_400));
    rows.push((review, review_content.to_string()));

    // 3. Awaiting signature — reviewers and approver signed, signer still due.
    let policy_content = "Data retention policy: operational logs 90 days, audit records 5 years.";
    let mut awaiting = base_record(
        tenant,
        branch,
        RecordSpec {
            key: "awaiting-signature",
            doc_id: "policy-data-retention",
            doc_class: "policy",
            title: "Data retention policy",
        },
        &actors.owner,
        policy_content,
        utc(1_796_288_400),
    );
    apply_route(
        &mut awaiting,
        &actors,
        ApprovalStatus::AwaitingSignature,
        2,
    );
    awaiting.message = "Approved route; awaiting electronic signature.".to_string();
    awaiting.due_at = Some(utc(1_796_374_800));
    awaiting.step_started_at = utc(1_796_310_000);
    for spec in [
        approve("reviewers", &actors.reviewer_a, "Reviewed retention windows.", utc(1_796_295_000)),
        approve("reviewers", &actors.reviewer_b, "No open issues.", utc(1_796_298_000)),
        approve("approver", &actors.approver, "Approved for signature.", utc(1_796_310_000)),
    ] {
        append_decision(&mut awaiting, secret, branch, spec);
    }
    rows.push((awaiting, policy_content.to_string()));

    // 4. Signed — complete trail including the signature decision; publishable.
    let budget_content = "FY2027 operating budget: operations 4.2M, product 2.8M, reserve 1.1M.";
    let mut signed = base_record(
        tenant,
        branch,
        RecordSpec {
            key: "signed",
            doc_id: "budget-2027",
            doc_class: "budget",
            title: "FY2027 operating budget",
        },
        &actors.owner,
        budget_content,
        utc(1_796_374_800),
    );
    apply_route(&mut signed, &actors, ApprovalStatus::Signed, 3);
    signed.message = "Signed by all required parties.".to_string();
    signed.step_started_at = utc(1_796_392_000);
    for spec in [
        approve("reviewers", &actors.reviewer_a, "Numbers checked.", utc(1_796_380_000)),
        approve("reviewers", &actors.reviewer_b, "Variance explained.", utc(1_796_382_000)),
        approve("approver", &actors.approver, "Approved.", utc(1_796_388_000)),
        approve("esign", &actors.signer, "Signed electronically.", utc(1_796_392_000)),
    ] {
        append_decision(&mut signed, secret, branch, spec);
    }
    rows.push((signed, budget_content.to_string()));

    // 5. Published — immutable artifact with records entry and full trail.
    let charter_content = "Code of conduct charter covering ethics, conflicts and reporting.";
    let mut published = base_record(
        tenant,
        branch,
        RecordSpec {
            key: "published",
            doc_id: "charter-code-conduct",
            doc_class: "charter",
            title: "Code of conduct charter",
        },
        &actors.owner,
        charter_content,
        utc(1_796_468_400),
    );
    apply_route(&mut published, &actors, ApprovalStatus::Published, 3);
    published.message = "Published to the records vault.".to_string();
    published.step_started_at = utc(1_796_472_000);
    for spec in [
        approve("reviewers", &actors.reviewer_a, "Charter reviewed.", utc(1_796_480_000)),
        approve("reviewers", &actors.reviewer_b, "No amendments requested.", utc(1_796_482_000)),
        approve("approver", &actors.approver, "Approved for publication.", utc(1_796_486_000)),
        approve("esign", &actors.signer, "Signed electronically.", utc(1_796_490_000)),
    ] {
        append_decision(&mut published, secret, branch, spec);
    }
    let signed_hash = chain_hash(&published.decision_headers());
    let published_at = utc(1_796_500_000);
    published.published = Some(PublishedArtifact {
        artifact_id: fixture_id(branch, "artifact:published"),
        version_hash: published.version_hash.clone(),
        signed_hash,
        records_entry: format!(
            "records://{tenant}/{}/{}",
            published.doc_id, published.version_hash
        ),
        immutable: true,
        published_at,
    });
    published.updated_at = published_at;
    rows.push((published, charter_content.to_string()));

    // 6. Invalidated — a signed trail whose document changed after signature.
    let dpa_content = "Vendor data processing agreement with standard contractual clauses.";
    let mut invalidated = base_record(
        tenant,
        branch,
        RecordSpec {
            key: "invalidated",
            doc_id: "vendor-dpa",
            doc_class: "contract",
            title: "Vendor data processing agreement",
        },
        &actors.owner,
        dpa_content,
        utc(1_796_551_200),
    );
    apply_route(&mut invalidated, &actors, ApprovalStatus::Invalidated, 3);
    invalidated.message = "Content changed after signature; re-route required.".to_string();
    invalidated.step_started_at = utc(1_796_560_000);
    for spec in [
        approve("reviewers", &actors.reviewer_a, "Reviewed standard clauses.", utc(1_796_560_000)),
        approve("reviewers", &actors.reviewer_b, "Approved.", utc(1_796_562_000)),
        approve("approver", &actors.approver, "Approved.", utc(1_796_566_000)),
        approve("esign", &actors.signer, "Signed electronically.", utc(1_796_568_000)),
    ] {
        append_decision(&mut invalidated, secret, branch, spec);
    }
    invalidated.updated_at = utc(1_796_590_000);
    rows.push((invalidated, dpa_content.to_string()));

    rows
}
