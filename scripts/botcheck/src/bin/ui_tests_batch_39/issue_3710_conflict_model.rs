use super::conflict_model::{
    comment, count_occurrences, fixture, heading, paragraph, table, ConflictServer,
};
use super::support::synthetic_doc;

#[test]
fn conflict_fixture_matches_deterministic_shape() {
    let html = fixture();
    assert!(html.contains("<h2 data-block-id=\"h1\">Five editors</h2>"));
    assert!(html.contains("<p data-block-id=\"b0\">beginning</p>"));
    assert!(html.contains("<p data-block-id=\"b7\">end</p>"));
    assert!(html.contains("<table data-block-id=\"t1\"><tbody><tr><td>A</td><td>B</td></tr><tr><td>C</td><td>D</td></tr></tbody></table>"));
    assert!(html.contains("data-comment-id=\"c1\""));
    assert_eq!(heading("h1", "Five editors"), address_heading());
    assert_eq!(paragraph("p", "x"), "<p data-block-id=\"p\">x</p>");
    assert_eq!(table("t", &[["A", "B"]]), "<table data-block-id=\"t\"><tbody><tr><td>A</td><td>B</td></tr></tbody></table>");
    assert_eq!(comment("c", "text"), "<div data-comment-id=\"c\" data-block-id=\"c\">text</div>");
    assert_eq!(count_occurrences(&html, "review: keep this comment"), 1);
}

fn address_heading() -> String {
    "<h2 data-block-id=\"h1\">Five editors</h2>".to_string()
}

#[test]
fn conflict_server_refuses_stale_and_counts_unconditional_overwrites() {
    let html = fixture();
    let mut server = ConflictServer::new(&html);
    let accepted = server.save("alice", &html.replace("beginning", "beginning-A"), Some(1));
    assert!(accepted.ok);
    assert_eq!(accepted.status, 200);
    assert_eq!(server.state.version, 2);
    assert_eq!(accepted.body["new_version"].as_str(), Some("2"));
    assert_eq!(accepted.body["previous_version"].as_str(), Some("1"));

    let stale = server.save("bob", &html.replace("middle", "middle-B"), Some(1));
    assert!(!stale.ok);
    assert_eq!(stale.status, 409);
    assert_eq!(stale.body["code"].as_str(), Some("stale_version"));
    assert_eq!(stale.body["current_version"].as_i64(), Some(2));
    assert!(stale
        .body["current_content"]
        .as_str()
        .unwrap_or("")
        .contains("beginning-A"));
    assert_eq!(server.metrics.refused, 1);
    assert_eq!(server.state.version, 2);

    server.save("carol", &html.replace("end", "end-C"), None);
    assert_eq!(server.metrics.overwrites, 1);
    assert_eq!(server.state.content, html.replace("end", "end-C"));
    assert_eq!(server.metrics.accepted, 2);
}

#[test]
fn conflict_server_snapshot_restore_preserves_revision_and_body() {
    let mut server = ConflictServer::new(&fixture());
    server.save("alice", "<p>first</p>", Some(1));
    let checkpoint = server.snapshot();
    let mut restarted = ConflictServer::with_id("", &checkpoint.id);
    restarted.restore(&checkpoint);
    assert_eq!(restarted.state.version, checkpoint.version);
    assert_eq!(restarted.state.content, checkpoint.content);
    assert_eq!(restarted.read()["version"], server.read()["version"]);
}

#[test]
fn occurrences_counts_do_not_overlap_on_synthetic_body() {
    let body = synthetic_doc(2);
    assert_eq!(count_occurrences(&body, "Page 1 heading"), 1);
    assert_eq!(count_occurrences(&body, "baseline"), 18);
    assert_eq!(count_occurrences(&body, ""), 0);
}
