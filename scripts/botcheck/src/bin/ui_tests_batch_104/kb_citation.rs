//! Port of webtest-office-fidelity/26_kb_citation.js.

use super::support::{
    find_after, find_index, forbid_match, forbid_text, read, require_match, require_text,
};

const KB_SEARCH: &str = "botserver/crates/botdocs/src/handlers_api/kb_search.rs";
const VECTOR_INDEX: &str = "botserver/crates/botcore/src/kb/structured/vector_index.rs";
const CHUNK: &str = "botserver/crates/botcore/src/kb/structured/chunk.rs";

fn struct_body(rel_path: &str, name: &str) -> String {
    let src = read(rel_path);
    let marker = format!("pub struct {name} {{");
    let start = find_index(&src, &marker, &format!("struct {name} in {rel_path}"));
    let open = find_after(&src, "{", start, &format!("open brace for {name}"));
    let close = find_after(&src, "}", open + 1, &format!("close brace for {name}"));
    src[open + 1..close].to_string()
}

#[test]
fn kb_search_response_carries_citation_metadata_only_no_content() {
    let body = struct_body(KB_SEARCH, "KbSearchHitDto");
    for field in ["pub id:", "pub source_ref:", "pub section:", "pub score:"] {
        require_text(
            &body,
            field,
            &format!("KbSearchHitDto must expose {field}"),
        );
    }
    for forbidden in ["content", "text", "body", "payload", "document_bytes"] {
        forbid_text(
            &body,
            forbidden,
            &format!("KbSearchHitDto must NOT expose {forbidden}"),
        );
    }
    let wrapper = struct_body(KB_SEARCH, "KbSearchResponse");
    require_text(
        &wrapper,
        "pub hits: Vec<KbSearchHitDto>",
        "KbSearchResponse must wrap only citation DTOs",
    );
}

#[test]
fn kb_search_returns_typed_400s_and_derives_principal_from_doc_user() {
    let src = read(KB_SEARCH);
    require_text(
        &src,
        "Self::MissingQuery => (StatusCode::BAD_REQUEST, \"query is required\")",
        "blank query maps to typed 400",
    );
    require_text(
        &src,
        "Self::InvalidLimit => (StatusCode::BAD_REQUEST, \"limit must be between 1 and 50\")",
        "out-of-range limit maps to typed 400",
    );
    require_text(&src, "if text.is_empty() {", "blank q is rejected after trim");
    require_text(
        &src,
        "if limit == 0 || limit > MAX_LIMIT {",
        "limit outside 1..50 rejected",
    );

    let query = struct_body(KB_SEARCH, "KbSearchQuery");
    require_text(&query, "pub q:", "KbSearchQuery carries q");
    require_text(&query, "pub limit:", "KbSearchQuery carries limit");
    forbid_match(
        &query,
        r"(?i)user|principal|owner|tenant|email|role",
        "query string must not carry a caller-supplied identity",
    );

    let fn_at = find_index(&src, "pub async fn handle_kb_search(", "handle_kb_search present");
    let open = find_after(&src, "{", fn_at, "handle_kb_search body");
    let head = &src[fn_at..open];
    require_text(
        head,
        "user: DocUser,",
        "handler must take the verified DocUser",
    );
    forbid_match(
        head,
        r"(?i)user_id|principal|owner",
        "handler must not accept an identity from query/body",
    );
    require_text(&src, "principal_for(&state, &user)", "principal derived in handler");
    require_text(
        &src,
        "parse_owner_id(user.id())",
        "owner id from DocUser, not params",
    );
}

#[test]
fn kb_search_filters_tenant_then_acl_before_cosine_scoring() {
    let src = read(VECTOR_INDEX);
    let tenant_filter = find_index(
        &src,
        ".filter(|(_, point)| organization.as_deref() == Some(point.tenant_id.as_str()))",
        "tenant filter present in search()",
    );
    let acl_filter = find_index(
        &src,
        ".filter(|(_, point)| point.acl.allows(user))",
        "ACL filter present in search()",
    );
    let filter_map = find_index(
        &src,
        ".filter_map(|(id, point)|",
        "filter_map present in search()",
    );
    let scoring = find_index(
        &src,
        "let score = cosine(query_embedding, &point.vector);",
        "cosine scoring present in search()",
    );
    assert!(tenant_filter < acl_filter, "tenant filter must precede ACL filter");
    assert!(acl_filter < filter_map, "ACL filter must precede scoring stage");
    assert!(
        filter_map < scoring,
        "scoring must happen inside filter_map, after both filters"
    );
    require_text(
        &src,
        "apply `AclMetadata::allows`, then score",
        "filter-order contract stays documented as authoritative",
    );
}

#[test]
fn acl_metadata_allows_denies_foreign_tenants_before_public_and_allow_list() {
    let src = read(CHUNK);
    let allows = find_index(
        &src,
        "pub fn allows(&self, user: &UserContext) -> bool {",
        "AclMetadata::allows present",
    );
    let body = &src[allows..];
    let tenant_check = find_index(
        body,
        "if self.tenant_id != Self::tenant_of(user) {",
        "tenant check present in allows()",
    );
    let tenant_deny = find_after(body, "return false;", tenant_check, "tenant mismatch denial");
    let public_branch = find_index(body, "if self.is_public {", "public branch present in allows()");
    let users = find_index(body, ".allowed_users", "allowed_users branch present");
    let roles = find_index(body, ".allowed_roles", "allowed_roles branch present");
    let groups = find_index(body, ".allowed_groups", "allowed_groups branch present");
    let allow_list = users.min(roles).min(groups);
    assert!(
        tenant_check < tenant_deny,
        "tenant check must return false immediately"
    );
    assert!(
        tenant_deny < public_branch,
        "tenant denial must precede public shortcut"
    );
    assert!(
        public_branch < allow_list,
        "public branch must precede allow-list matching"
    );
}

#[test]
fn kb_search_source_patterns_are_single_port_contract() {
    let src = read(KB_SEARCH);
    require_match(
        &src,
        r"pub async fn handle_kb_search\(",
        "handler signature regex",
    );
}
