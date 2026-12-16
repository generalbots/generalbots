use super::support::{matches, read, require_match};

fn function_body(source: &str, name: &str) -> String {
    let marker = format!("pub async fn {name}");
    let start = match source.find(&marker) {
        Some(index) => index,
        None => {
            assert!(false, "handler {name} exists");
            return String::new();
        }
    };
    let next = source[start + 1..]
        .find("\npub async fn ")
        .map(|offset| start + 1 + offset);
    match next {
        Some(end) => source[start..end].to_string(),
        None => source[start..].to_string(),
    }
}

#[test]
fn vision_history_payload_contract() {
    let routes = read("botserver/crates/botvision/src/routes.rs");
    let handlers = read("botserver/crates/botvision/src/handlers.rs");

    assert!(
        routes.contains('"') && routes.contains("/api/vision/history/:id\""),
        "the detail route uses the axum `:id` syntax"
    );
    assert!(
        !matches(&routes, r#"\.route\(".*\{[a-z_]+\}.*""#),
        "no route uses the non-matching `{{param}}` syntax"
    );

    let list = function_body(&handlers, "list_history");
    let detail = function_body(&handlers, "get_history_item");
    assert!(
        !matches(&list, r#""image_url"\s*:\s*r\.image_url"#),
        "the history list does not serialise image_url"
    );
    assert!(
        matches(&detail, r#""image_url"\s*:\s*row\.image_url"#),
        "the single-record handler returns image_url only when a row is opened"
    );
    require_match(
        &detail,
        r"FROM vision_analysis WHERE id = \$1 AND branch_id = \$2",
        "the detail lookup is scoped to the row id and branch",
    );
}
