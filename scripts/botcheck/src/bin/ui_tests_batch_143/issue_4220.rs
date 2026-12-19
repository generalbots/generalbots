use super::review_load::{load_more_weekly_review, load_weekly_review};
use super::review_state::{item, ReviewElements, ReviewState};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[test]
fn issue_4220_partial_and_truncated_reviews_are_never_all_clear() {
    let payload = json!({
        "items": [],
        "counts": {},
        "total": 501,
        "authorized_total": 501,
        "cursor": "c100",
        "next_cursor": "c100",
        "has_more": true,
        "truncated": false,
        "complete": true,
        "filter_options": {
            "periods": ["q4-2026"],
            "owners": [{"id": "owner-1", "name": "Ada"}],
            "teams": [{"id": "team-z", "name": "Z Team"}]
        }
    });
    let fetch = |_url: &str| (200u16, payload.clone());
    let mut state = ReviewState::new();
    let mut elements = ReviewElements::new();
    assert!(load_weekly_review(&mut state, &mut elements, &fetch, false));
    assert!(
        !elements.list_html.contains("Nothing needs review"),
        "a partial empty page never declares all-clear"
    );
    assert!(
        elements.incomplete_html.contains("The review is partial"),
        "the partial state is explicit"
    );
    assert!(
        elements.list_html.contains("incomplete"),
        "the partial empty list copy stays explicit"
    );
    assert!(!elements.incomplete_hidden, "the incomplete region is visible");
    assert!(
        state.review_is_incomplete(),
        "the review is marked incomplete"
    );
    assert!(
        elements.team_html.contains("Z Team"),
        "filter options come from the independent options payload"
    );

    let truncated_payload = json!({
        "items": [],
        "counts": {},
        "total": 5001,
        "truncated": true,
        "complete": false
    });
    let truncated_fetch = |_url: &str| (200u16, truncated_payload.clone());
    let mut state = ReviewState::new();
    let mut elements = ReviewElements::new();
    assert!(load_weekly_review(
        &mut state,
        &mut elements,
        &truncated_fetch,
        false
    ));
    assert!(
        elements.incomplete_html.contains("Retry"),
        "a truncated review exposes retry"
    );
    assert!(
        !elements.list_html.contains("Nothing needs review"),
        "a truncated review never declares all-clear"
    );

    let complete_payload = json!({
        "items": [],
        "counts": {},
        "total": 0,
        "complete": true,
        "truncated": false,
        "has_more": false
    });
    let complete_fetch = |_url: &str| (200u16, complete_payload.clone());
    let mut state = ReviewState::new();
    let mut elements = ReviewElements::new();
    assert!(load_weekly_review(
        &mut state,
        &mut elements,
        &complete_fetch,
        false
    ));
    assert!(
        elements.list_html.contains("Nothing needs review"),
        "a complete zero-match review says nothing needs review"
    );
}

#[test]
fn issue_4220_cursor_pages_have_no_gaps_or_duplicates() {
    let all = (0..501)
        .map(|index| item(&format!("kr-{index}"), None))
        .collect::<Vec<_>>();
    let pattern = match regex::Regex::new("cursor=([^&]+)") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad cursor regex: {error}");
            return;
        }
    };
    let fetch = |url: &str| {
        let cursor = pattern
            .captures(url)
            .and_then(|caps| caps.get(1))
            .map(|entry| entry.as_str().to_string());
        let start = match cursor {
            Some(text) => {
                let digits = match text.strip_prefix('c') {
                    Some(rest) => rest,
                    None => text.as_str(),
                };
                match digits.parse::<usize>() {
                    Ok(value) => value,
                    Err(_) => 0,
                }
            }
            None => 0,
        };
        let end = start.saturating_add(100).min(all.len());
        let slice = if start <= all.len() {
            all[start..end].to_vec()
        } else {
            Vec::new()
        };
        let next_end = start + slice.len();
        let next = if next_end < all.len() {
            Some(format!("c{next_end}"))
        } else {
            None
        };
        let mut body = Map::new();
        body.insert("items".to_string(), Value::Array(slice));
        body.insert("counts".to_string(), json!({}));
        body.insert("total".to_string(), json!(all.len()));
        body.insert(
            "cursor".to_string(),
            match next.as_ref() {
                Some(value) => json!(value),
                None => Value::Null,
            },
        );
        body.insert("has_more".to_string(), json!(next_end < all.len()));
        body.insert("complete".to_string(), json!(true));
        body.insert("truncated".to_string(), json!(false));
        (200u16, Value::Object(body))
    };

    let mut state = ReviewState::new();
    let mut elements = ReviewElements::new();
    assert!(load_weekly_review(&mut state, &mut elements, &fetch, false));
    assert_eq!(state.items.len(), 100, "first page is bounded");
    let mut guard = 0;
    while state.has_more && guard < 10 {
        assert!(load_more_weekly_review(&mut state, &mut elements, &fetch));
        guard += 1;
    }
    let ids = state
        .items
        .iter()
        .filter_map(|entry| entry.get("key_result_id").and_then(Value::as_str))
        .map(str::to_string)
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 501, "every page is walked");
    let unique = ids.iter().cloned().collect::<BTreeSet<_>>();
    assert_eq!(unique.len(), 501, "no duplicate rows across pages");
}
