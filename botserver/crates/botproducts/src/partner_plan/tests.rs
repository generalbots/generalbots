use botbilling::partner_quota::{
    fixture_policy_a, fixture_policy_b, fixture_policy_over_ceiling, PartnerQuotaError,
    PartnerQuotaFixture,
};

use super::*;

#[test]
fn attach_partner_policy_is_immutable_and_scoped_to_the_seller_branch() {
    let fixture = PartnerQuotaFixture::deterministic();
    let revision = partner_commerce_offer_revision_fixture();
    let attached = attach_partner_quota_policy(
        &revision,
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        fixture_policy_a(),
        None,
    )
    .expect("partner policy attaches");
    let again = attach_partner_quota_policy(
        &revision,
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        fixture_policy_a(),
        None,
    )
    .expect("idempotent attach");
    assert_eq!(attached, again);
    assert_eq!(attached.policy_sha256(), again.policy_sha256());
    assert_eq!(attached.quota_snapshot.offer_revision, 1);
    assert_eq!(attached.quota_snapshot.provider_org_id, fixture.provider_a_org_id);

    let wrong_branch = attach_partner_quota_policy(
        &revision,
        fixture.provider_a_org_id,
        fixture.provider_b_branch_id,
        fixture_policy_a(),
        None,
    );
    assert!(matches!(
        wrong_branch,
        Err(PartnerQuotaError::CrossBranchPolicy { .. })
    ));

    let over_ceiling = attach_partner_quota_policy(
        &revision,
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        fixture_policy_over_ceiling(),
        None,
    );
    assert!(matches!(
        over_ceiling,
        Err(PartnerQuotaError::CeilingExceeded { .. })
    ));
}

#[test]
fn pinned_snapshot_must_match_the_accepted_revision_and_provider() {
    let fixture = PartnerQuotaFixture::deterministic();
    let attached = partner_commerce_offer_fixture().expect("fixture attached");
    let revision = partner_commerce_offer_revision_fixture();
    assert_eq!(
        validate_pinned_partner_snapshot(
            &attached.quota_snapshot,
            &revision,
            fixture.provider_a_org_id,
        ),
        Ok(())
    );
    let wrong_provider = validate_pinned_partner_snapshot(
        &attached.quota_snapshot,
        &revision,
        fixture.provider_b_org_id,
    );
    assert!(matches!(
        wrong_provider,
        Err(PartnerQuotaError::CrossProviderPolicy { .. })
    ));

    let mut newer = revision.clone();
    newer.revision = 2;
    let stale = validate_pinned_partner_snapshot(
        &attached.quota_snapshot,
        &newer,
        fixture.provider_a_org_id,
    );
    assert!(matches!(stale, Err(PartnerQuotaError::AmbiguousPolicy(_))));

    let mut tampered = attached.quota_snapshot.clone();
    tampered.policy = fixture_policy_b();
    let tampered_result = validate_pinned_partner_snapshot(
        &tampered,
        &revision,
        fixture.provider_a_org_id,
    );
    assert_eq!(tampered_result, Err(PartnerQuotaError::SnapshotHashMismatch));
}
