use super::support::{require_text, suite};
use std::collections::BTreeMap;

const PAGE_IDS: [&str; 4] = ["kyc-stat-pending", "kyc-stat-verified", "stat-failed", "stat-total"];
const LEGACY_IDS: [&str; 2] = ["kyc-stat-failed", "kyc-stat-total"];

fn status_bucket(status: &str) -> &'static str {
    match status.to_lowercase().as_str() {
        "approved" => "verified",
        "rejected" | "expired" => "failed",
        _ => "pending",
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Stats {
    pending: usize,
    verified: usize,
    failed: usize,
    total: usize,
}

fn compute_stats(rows: &[serde_json::Value]) -> Stats {
    let mut counts = Stats { pending: 0, verified: 0, failed: 0, total: 0 };
    for row in rows {
        let status = row.get("status").and_then(|v| v.as_str()).unwrap_or("");
        match status_bucket(status) {
            "verified" => counts.verified += 1,
            "failed" => counts.failed += 1,
            _ => counts.pending += 1,
        }
    }
    counts.total = (counts.pending + counts.verified + counts.failed).max(rows.len());
    counts
}

fn stat_values(stats: &Stats) -> BTreeMap<&'static str, String> {
    let mut map = BTreeMap::new();
    let all = [
        ("kyc-stat-pending", stats.pending),
        ("kyc-stat-verified", stats.verified),
        ("kyc-stat-failed", stats.failed),
        ("kyc-stat-total", stats.total),
        ("stat-pending", stats.pending),
        ("stat-verified", stats.verified),
        ("stat-failed", stats.failed),
        ("stat-total", stats.total),
    ];
    for (id, value) in all {
        map.insert(id, value.to_string());
    }
    map
}

fn apply_dom(dom_ids: &[&str], stats: &Stats) -> BTreeMap<String, String> {
    let values = stat_values(stats);
    let mut rendered = BTreeMap::new();
    for id in dom_ids {
        if let Some(value) = values.get(id) {
            rendered.insert((*id).to_string(), value.clone());
        }
    }
    rendered
}

fn assert_cards_match(rows: &[serde_json::Value], stats: &Stats, dom_ids: &[&str]) {
    let rendered = apply_dom(dom_ids, stats);
    let expected_pending = rows.iter().filter(|r| status_bucket(r.get("status").and_then(|v| v.as_str()).unwrap_or("")) == "pending").count();
    let expected_verified = rows.iter().filter(|r| status_bucket(r.get("status").and_then(|v| v.as_str()).unwrap_or("")) == "verified").count();
    let expected_failed = rows.iter().filter(|r| status_bucket(r.get("status").and_then(|v| v.as_str()).unwrap_or("")) == "failed").count();
    let pending_text = expected_pending.to_string();
    let verified_text = expected_verified.to_string();
    let failed_text = expected_failed.to_string();
    assert_eq!(rendered.get("kyc-stat-pending").map(String::as_str), Some(pending_text.as_str()));
    assert_eq!(rendered.get("kyc-stat-verified").map(String::as_str), Some(verified_text.as_str()));
    assert_eq!(rendered.get("stat-failed").map(String::as_str), Some(failed_text.as_str()));
    assert_eq!(rendered.get("stat-total").and_then(|v| v.parse::<usize>().ok()), Some(rows.len()));
    let total = rendered.get("stat-total").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    assert!(total >= expected_pending + expected_verified + expected_failed);
}

fn rows(values: &[(&str, Option<&str>)]) -> Vec<serde_json::Value> {
    values
        .iter()
        .map(|(id, status)| match status {
            Some(status) => serde_json::json!({ "id": id, "kind": "Identity check", "status": status }),
            None => serde_json::json!({ "id": id, "kind": "Identity check" }),
        })
        .collect()
}

#[test]
fn kyc_stats_use_page_ids_and_match_rendered_cards() {
    let html = suite("kyc/kyc.html");
    let source = suite("kyc/kyc.js");
    let review = suite("kyc/kyc-review.js");
    let model = suite("kyc/kyc-review-model.js");
    let kit = suite("js/gb-app-kit.js");

    for id in PAGE_IDS {
        require_text(&html, &format!("id=\"{id}\""), &format!("kyc.html id {id}"));
    }
    assert!(!html.contains("id=\"kyc-stat-failed\""));
    assert!(!html.contains("id=\"kyc-stat-total\""));
    require_text(&source, "function statBucket(status)", "status bucket helper");
    require_text(&source, "if(window.GBKycReview && typeof window.GBKycReview.statusKey==='function') return window.GBKycReview.statusKey(value);", "review model bucket");
    require_text(&source, "if(value==='approved') return 'verified';", "approved bucket");
    require_text(&source, "if(value==='rejected'||value==='expired') return 'failed';", "rejected/expired bucket");
    require_text(&source, "var total=Math.max(counts.pending+counts.verified+counts.failed,rows.length);", "total cannot shrink below cards");
    for id in ["kyc-stat-pending", "kyc-stat-verified", "kyc-stat-failed", "kyc-stat-total", "stat-pending", "stat-verified", "stat-failed", "stat-total"] {
        require_text(&source, &format!("'{id}':"), &format!("updateStats maps {id}"));
    }
    require_text(&source, "if(kit && typeof kit.setStatValues==='function') kit.setStatValues(values);", "kit updates present ids");
    require_text(&source, "Object.keys(values).forEach(function(id){ var el=document.getElementById(id); if(el) el.textContent=String(values[id]); });", "only DOM ids update");
    require_text(&kit, "function setStatValues(map)", "kit helper exists");
    require_text(&source, "if(!result.ok){", "failure branch");
    require_text(&source, "verifications=[];updateStats();", "denied reload clears stats");
    require_text(&source, "if(result.status===401||result.status===403) renderDeniedState(grid,loadVerifications,'cards');", "denied state");
    require_text(&review, "window.GBKycReviewModel", "review checks model");
    require_text(&review, "window.GBKycReview = {", "review module exports");
    require_text(&model, "function statusKey(status)", "model status bucket");
    require_text(&model, "if (value === 'rejected' || value === 'expired') return 'failed';", "model failed bucket");
    require_text(&review, "return '<article class=\"kyc-card kyc-review-card'", "cards render with kyc-card class");
    require_text(&review, "'<div class=\"kyc-card-header\"><span class=\"kyc-card-title\">'", "card header");
    require_text(&review, "M.statusKey(row.status)", "card badge bucketed");

    // Five cards: 1 pending and 4 approved fill FAILED and TOTAL.
    let five = rows(&[
        ("c1", Some("approved")), ("c2", Some("approved")), ("c3", Some("approved")),
        ("c4", Some("approved")), ("c5", Some("pending")),
    ]);
    let stats = compute_stats(&five);
    assert_eq!(stats, Stats { pending: 1, verified: 4, failed: 0, total: 5 });
    let rendered = apply_dom(&PAGE_IDS, &stats);
    for id in PAGE_IDS {
        assert!(rendered.contains_key(id), "kyc.html id {id} resolves");
    }
    assert_eq!(rendered.get("kyc-stat-pending").map(String::as_str), Some("1"));
    assert_eq!(rendered.get("kyc-stat-verified").map(String::as_str), Some("4"));
    assert_eq!(rendered.get("stat-failed").map(String::as_str), Some("0"));
    assert_eq!(rendered.get("stat-total").map(String::as_str), Some("5"));
    assert_cards_match(&five, &stats, &PAGE_IDS);

    // Rejected and expired count as failed exactly like the cards.
    let failed_rows = rows(&[
        ("r1", Some("approved")), ("r2", Some("approved")), ("r3", Some("pending")),
        ("r4", Some("rejected")), ("r5", Some("expired")),
    ]);
    let failed_stats = compute_stats(&failed_rows);
    assert_eq!(failed_stats.failed, 2);
    assert_eq!(failed_stats.total, 5);
    assert_eq!(failed_rows.iter().filter(|r| status_bucket(r.get("status").and_then(|v| v.as_str()).unwrap_or("")) == "failed").count(), 2);
    assert_cards_match(&failed_rows, &failed_stats, &PAGE_IDS);

    // Unknown or missing statuses stay pending and still count once.
    let unknown_rows = rows(&[("u1", Some("approved")), ("u2", Some("submitted")), ("u3", None)]);
    let unknown_stats = compute_stats(&unknown_rows);
    assert_eq!(unknown_stats.pending, 2);
    assert_eq!(unknown_stats.total, 3);
    assert_cards_match(&unknown_rows, &unknown_stats, &PAGE_IDS);

    // Both stat id sets resolve and agree.
    let legacy_rows = rows(&[("d1", Some("rejected")), ("d2", Some("approved"))]);
    let legacy_stats = compute_stats(&legacy_rows);
    let mut ids = PAGE_IDS.to_vec();
    ids.extend(LEGACY_IDS.iter().copied());
    let both = apply_dom(&ids, &legacy_stats);
    for id in LEGACY_IDS {
        assert!(both.contains_key(id), "defensive id {id} resolves");
    }
    assert_eq!(both.get("kyc-stat-failed"), both.get("stat-failed"));
    assert_eq!(both.get("kyc-stat-total"), both.get("stat-total"));
    assert_cards_match(&legacy_rows, &legacy_stats, &ids);

    // A denied reload resets every page stat to 0 instead of leaving stale counts.
    let first = compute_stats(&rows(&[("s1", Some("approved"))]));
    assert_eq!(apply_dom(&PAGE_IDS, &first).get("stat-total").map(String::as_str), Some("1"));
    let denied = compute_stats(&[]);
    let reset = apply_dom(&PAGE_IDS, &denied);
    for id in PAGE_IDS {
        assert_eq!(reset.get(id).map(String::as_str), Some("0"), "{id} resets to 0 when denied");
    }
}
