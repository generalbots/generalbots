use super::reconcile_model::{
    jobs_attempts, jobs_outcome, jobs_reconcile, jobs_scope_key, Entry, RawJob, Reconciled, Row,
    Verification,
};
use super::reconcile_queries::{jobs_reconcile_pages, jobs_reconcile_rows};
use super::support::Checks;
use std::collections::BTreeMap;

fn original_report() -> Vec<Entry> {
    let mut report = Vec::new();
    for index in 0..90 {
        report.push(Entry::new(&format!("item-{index}"), "imported", "", ""));
    }
    for index in 90..94 {
        report.push(Entry::new(
            &format!("item-{index}"),
            "skipped",
            "v1",
            "already there",
        ));
    }
    for index in 94..100 {
        report.push(Entry::new(
            &format!("item-{index}"),
            "failed",
            "v1",
            "quota",
        ));
    }
    report
}

fn recovery_report() -> Vec<Entry> {
    let mut report = Vec::new();
    for index in 94..98 {
        report.push(Entry::new(&format!("item-{index}"), "imported", "", ""));
    }
    report.push(Entry::new("item-94", "imported", "", ""));
    for index in 98..100 {
        report.push(Entry::new(
            &format!("item-{index}"),
            "failed",
            "v1",
            "revoked",
        ));
    }
    report
}

pub(super) fn fixture() -> Vec<RawJob> {
    vec![
        RawJob::new(
            "job-original",
            "2026-01-01T00:00:00Z",
            100,
            original_report(),
            "",
            Some((90, 4, 6)),
        ),
        RawJob::new(
            "job-recovery",
            "2026-01-02T00:00:00Z",
            6,
            recovery_report(),
            "",
            Some((4, 0, 2)),
        ),
    ]
}

fn big_report() -> Vec<Entry> {
    let mut report = Vec::new();
    for index in 0..200 {
        report.push(Entry::new(&format!("big-{index}"), "imported", "", ""));
    }
    for index in 200..225 {
        report.push(Entry::new(&format!("big-{index}"), "skipped", "", ""));
    }
    for index in 225..250 {
        report.push(Entry::new(&format!("big-{index}"), "failed", "", ""));
    }
    report
}

pub(super) fn find_row<'a>(recon: &'a Reconciled, identity: &str) -> Option<&'a Row> {
    recon.rows.iter().find(|row| row.identity == identity)
}

#[test]
fn reconcile_totals_rows_and_filters_match_fixture() -> Result<(), String> {
    let mut checks = Checks::new();
    let jobs = fixture();
    let recon = jobs_reconcile(&jobs, None);
    checks.same(recon.totals.attempts, 2, "both attempts are counted");
    checks.same(recon.totals.items, 100, "original denominator stays 100");
    checks.same(recon.totals.imported, 94, "90 imported plus 4 recovered = 94 imported");
    checks.same(recon.totals.skipped, 4, "four skipped items stay skipped");
    checks.same(recon.totals.unresolved, 2, "two retry records remain unresolved");
    checks.same(recon.totals.recovered, 4, "four failures were recovered");
    checks.same(recon.totals.missing, 0, "every original item has a report row");
    checks.same(recon.totals.revisions, 100, "a replayed success does not add a row");
    checks.same(recon.rows.len(), 100, "retry records never increase the row set");
    if let Some(row) = find_row(&recon, "item-94") {
        checks.same(row.initial_outcome.as_str(), "failed", "recovered row remembers initial failure");
        checks.same(row.last_outcome.as_str(), "imported", "recovered row carries recovery outcome");
        checks.same(row.attempt_ids.len(), 2, "both attempts are linked to recovered item");
    } else {
        checks.ok(false, "item-94 row exists");
    }

    checks.same(jobs_reconcile_rows(&recon, "failing").len(), 2, "still-failing filter shows two items");
    checks.same(jobs_reconcile_rows(&recon, "recovered").len(), 4, "recovered filter shows four items");
    checks.same(
        jobs_reconcile_rows(&recon, "unverified").len(),
        94,
        "known imports stay unverified until observed",
    );

    let mut later = jobs.clone();
    later.push(RawJob::new(
        "job-later",
        "2026-01-03T00:00:00Z",
        1,
        vec![Entry::new("item-0", "failed", "v1", "later failure")],
        "",
        None,
    ));
    let failed_after = jobs_reconcile(&later, None);
    checks.same(failed_after.totals.imported, 93, "later failure removes one import");
    checks.same(failed_after.totals.unresolved, 3, "later failure is unresolved");
    if let Some(row) = find_row(&failed_after, "item-0") {
        checks.ok(
            row.initial_outcome == "imported" && row.last_outcome == "failed",
            "row keeps initial outcome and later failure",
        );
    } else {
        checks.ok(false, "item-0 row exists after later failure");
    }

    let mut revised_jobs = jobs.clone();
    revised_jobs.push(RawJob::new(
        "job-revision",
        "2026-01-03T00:00:00Z",
        1,
        vec![Entry::new("item-50", "imported", "v2", "")],
        "",
        None,
    ));
    let revised = jobs_reconcile(&revised_jobs, None);
    checks.same(revised.totals.items, 100, "revised source item keeps denominator");
    checks.same(revised.totals.revisions, 101, "revised source item adds one revision row");
    checks.same(revised.totals.imported, 94, "revision rows collapse to one outcome per item");
    let revision_rows: Vec<&Row> = revised
        .rows
        .iter()
        .filter(|row| row.identity == "item-50")
        .collect();
    checks.same(revision_rows.len(), 2, "both revisions remain visible");
    checks.ok(revision_rows.iter().any(|row| row.is_latest), "newest revision is latest");
    checks.ok(
        revision_rows
            .iter()
            .any(|row| !row.is_latest && row.remaining == "previous"),
        "earlier revision is marked superseded, not retry",
    );

    let missing_report: Vec<Entry> = original_report()
        .into_iter()
        .filter(|entry| entry.remote_id != "item-90" && entry.remote_id != "item-91")
        .collect();
    let missing = jobs_reconcile(
        &[RawJob::new(
            "job-missing",
            "2026-01-01T00:00:00Z",
            100,
            missing_report,
            "",
            None,
        )],
        None,
    );
    checks.same(missing.totals.missing, 2, "missing items are counted separately");
    checks.same(missing.totals.skipped, 2, "skips stay distinct from missing items");

    let mut verified_at = BTreeMap::new();
    for row in recon.rows.iter().filter(|row| row.last_outcome == "imported") {
        verified_at.insert(row.identity.clone(), "2026-01-04T10:00:00Z".to_string());
    }
    let verified = jobs_reconcile(
        &jobs,
        Some(&Verification {
            status: "ready".to_string(),
            at: verified_at,
        }),
    );
    checks.same(verified.totals.verified, 94, "fresh observation verifies 94 imports");
    checks.same(verified.totals.unverified, 0, "no import stays unverified after verification");
    checks.same(
        find_row(&verified, "item-0").map(|row| row.verified_at.as_str()),
        Some("2026-01-04T10:00:00Z"),
        "verification timestamp carried on row",
    );
    checks.same(
        jobs_reconcile_rows(&verified, "unverified").len(),
        0,
        "verified reconciliation clears unverified filter",
    );
    checks.ok(
        jobs_outcome("created") == "imported" && jobs_outcome("unknown") == "failed",
        "unknown statuses stay unresolved instead of counting as imports",
    );

    let unavailable = jobs_reconcile(
        &jobs,
        Some(&Verification {
            status: "unavailable".to_string(),
            at: BTreeMap::new(),
        }),
    );
    checks.ok(
        unavailable.totals.verified == 0 && unavailable.totals.unverified == 94,
        "failed verification leaves every import unverified",
    );
    checks.same(
        find_row(&unavailable, "item-0").map(|row| row.verification.as_str()),
        Some("unavailable"),
        "unavailable state explicit on row",
    );
    checks.finish("4118_reconcile_model")
}

#[test]
fn reconcile_aggregates_pages_caps_and_accounts() -> Result<(), String> {
    let mut checks = Checks::new();
    let big_report = big_report();
    let mut big_recovery = Vec::new();
    for index in 225..250 {
        big_recovery.push(Entry::new(&format!("big-{index}"), "imported", "", ""));
    }
    let big = jobs_reconcile_pages(
        &[
            vec![RawJob::new(
                "big-original",
                "2026-02-01T00:00:00Z",
                250,
                big_report.clone(),
                "",
                Some((200, 25, 25)),
            )],
            vec![RawJob::new(
                "big-recovery",
                "2026-02-02T00:00:00Z",
                25,
                big_recovery,
                "",
                Some((25, 0, 0)),
            )],
        ],
        None,
    );
    checks.same(big.totals.items, 250, "more than 200 items aggregate without report cap");
    checks.ok(
        big.totals.imported == 225 && big.totals.skipped == 25 && big.totals.unresolved == 0,
        "250-item aggregate totals hold",
    );
    checks.same(big.totals.missing, 0, "counter-backed remainder is not missing");

    let capped = jobs_reconcile(
        &[RawJob::new(
            "big-capped",
            "2026-02-01T00:00:00Z",
            250,
            big_report,
            "",
            Some((200, 25, 25)),
        )],
        None,
    );
    checks.ok(
        capped.totals.items == 250
            && capped.totals.imported == 200
            && capped.totals.skipped == 25
            && capped.totals.unresolved == 25,
        "counters cover items the 200-entry report cannot list",
    );
    checks.same(capped.totals.missing, 0, "capped report with matching counters reports no missing item");

    let account_a = RawJob::new(
        "account-a",
        "2026-03-01T00:00:00Z",
        1,
        vec![Entry::new("shared", "failed", "", "")],
        "account-a",
        None,
    );
    let account_b = RawJob::new(
        "account-b",
        "2026-03-02T00:00:00Z",
        1,
        vec![Entry::new("shared", "imported", "", "")],
        "account-b",
        None,
    );
    checks.ok(
        jobs_scope_key(&account_a, "") != jobs_scope_key(&account_b, ""),
        "two accounts on one provider keep separate scopes",
    );
    let items = [account_a.clone(), account_b.clone()];
    let attempts = jobs_attempts(&items, Some(&account_a), &account_a);
    checks.same(attempts.len(), 1, "attempts never mix two accounts on the same provider");
    checks.finish("4118_reconcile_pages")
}

