use super::*;

fn filter_from(value: serde_json::Value) -> DirectoryFilter {
    serde_json::from_value(value).expect("test fixture must deserialize")
}

#[test]
fn like_pattern_escapes_metacharacters() {
    assert_eq!(like_pattern("  Acme  "), Some("%Acme%".to_string()));
    assert_eq!(like_pattern("50%"), Some("%50\\%%".to_string()));
    assert_eq!(like_pattern("a_b"), Some("%a\\_b%".to_string()));
    assert_eq!(
        like_pattern("back\\slash"),
        Some("%back\\\\slash%".to_string())
    );
    assert_eq!(like_pattern("   "), None);
}

#[test]
fn bound_drops_blank_filters() {
    let bound = filter_from(serde_json::json!({
        "search": "  ",
        "email": "",
        "company": "Acme Corp",
        "title": null,
        "status": "active"
    }))
    .bound();

    assert!(bound.search.is_none());
    assert!(bound.email.is_none());
    assert_eq!(bound.company, Some("%Acme Corp%".to_string()));
    assert!(bound.title.is_none());
    assert_eq!(bound.status, Some("active".to_string()));
}

#[test]
fn bound_splits_tags_and_uppercases_letter() {
    let bound = filter_from(serde_json::json!({
        "tags": "vip, partner ,, lead",
        "letter": "b"
    }))
    .bound();

    assert_eq!(
        bound.tags,
        Some(vec![
            Some("vip".to_string()),
            Some("partner".to_string()),
            Some("lead".to_string())
        ])
    );
    assert_eq!(bound.letter, Some("B".to_string()));
}

#[test]
fn bound_empty_tags_and_letter() {
    let bound = filter_from(serde_json::json!({ "tags": " , ", "letter": "" })).bound();
    assert!(bound.tags.is_none());
    assert!(bound.letter.is_none());
}

fn max_placeholder(sql: &str) -> i64 {
    let mut max = 0;
    let bytes = sql.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'$' {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > index + 1 {
                max = max.max(sql[index + 1..end].parse::<i64>().unwrap_or(0));
            }
            index = end;
        } else {
            index += 1;
        }
    }
    max
}

#[test]
fn count_and_page_share_the_same_where_clause() {
    let count = count_sql();
    let page = page_sql();

    assert!(count.contains("concat_ws(' ', first_name, last_name) ILIKE $2"));
    assert!(count.contains(WHERE_SQL));
    assert!(page.contains(WHERE_SQL));
    assert_eq!(max_placeholder(&count), 9, "filters bind $1..$9");
    assert_eq!(
        max_placeholder(&page),
        11,
        "the page also binds limit ($10) and offset ($11)"
    );
}

#[test]
fn filters_reach_every_supported_column() {
    for column in [
        "first_name ILIKE",
        "last_name ILIKE",
        "email ILIKE",
        "company ILIKE",
        "job_title ILIKE",
        "unnest(xrm_contacts.tags)",
        "source = $7",
        "status = $8",
        "upper(left(coalesce(nullif(last_name",
    ] {
        assert!(WHERE_SQL.contains(column), "missing filter on {column}");
    }
}

#[test]
fn projection_never_carries_the_password_hash() {
    assert!(!CONTACT_COLUMNS.contains("pass_hash"));
    assert!(CONTACT_COLUMNS.contains("custom_fields"));
}
