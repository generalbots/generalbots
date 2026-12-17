use super::support::{
    between, count_matches, forbid_text, ordered, read, require_text, slice_from,
};

const MIGRATION: &str = "botserver/migrations/6.9.6-resource-links-download-policy/up.sql";
const DTO: &str = "botserver/src/main_module/routes/collab_routes/dto.rs";
const DTO_TESTS: &str = "botserver/src/main_module/routes/collab_routes/dto/dto_tests.rs";
const LINKS: &str = "botserver/src/main_module/routes/collab_routes/links.rs";
const SHARED: &str = "botserver/crates/botdocs/src/shared_link.rs";
const GATES: &str = "botserver/crates/botdocs/src/shared_link_gates.rs";

#[test]
fn migration_adds_nullable_allow_download_and_dto_accepts_optional_bool() {
    let sql = read(MIGRATION);
    let dto = read(DTO);
    let tests = read(DTO_TESTS);

    require_text(&sql, "ALTER TABLE resource_links", "download-policy migration ships");
    require_text(&dto, "pub struct LinkBody {", "LinkBody request DTO ships");
    require_text(&dto, "impl LinkBody {", "LinkBody helper impl ships");
    require_text(
        &tests,
        "fn link_body_without_a_download_policy_keeps_legacy_behaviour()",
        "request-side legacy-behaviour test ships",
    );

    let alter = between(
        &sql,
        "ALTER TABLE resource_links",
        "COMMENT ON COLUMN resource_links.allow_download IS",
        "download-policy migration",
    );
    require_text(
        &alter,
        "ADD COLUMN IF NOT EXISTS allow_download BOOLEAN DEFAULT TRUE;",
        "allow_download is a nullable boolean defaulting to TRUE",
    );
    forbid_text(
        &sql,
        "NOT NULL",
        "migration must not add a NOT NULL constraint",
    );
    require_text(
        &sql,
        "When FALSE, a shared-link read never emits editable source bytes.",
        "migration documents the deny-on-FALSE semantics",
    );
    require_text(
        &sql,
        "NULL or TRUE keeps the legacy allow-download behaviour.",
        "migration records the backward-compatible NULL/TRUE rule",
    );

    let body = between(&dto, "pub struct LinkBody {", "impl LinkBody {", "LinkBody");
    require_text(
        &body,
        "#[serde(default)]\n    pub allow_download: Option<bool>,",
        "LinkBody accepts an optional, serde-defaulted allow_download",
    );
    let helper = between(
        &dto,
        "impl LinkBody {",
        "pub struct PermissionItem {",
        "LinkBody helper impl",
    );
    require_text(
        &helper,
        "pub(crate) fn downloads_allowed(&self) -> bool {",
        "downloads_allowed helper ships on the request DTO",
    );
    require_text(
        &helper,
        "self.allow_download.unwrap_or(true)",
        "an absent request policy resolves to allowed",
    );
    forbid_text(
        &helper,
        "unwrap_or(false)",
        "an absent policy must never resolve to denied",
    );

    assert_eq!(
        count_matches(
            &tests,
            "fn link_body_without_a_download_policy_keeps_legacy_behaviour()"
        ),
        1,
        "legacy-behaviour request test must be declared exactly once"
    );
    assert_eq!(
        count_matches(
            &tests,
            "fn link_body_with_downloads_disabled_is_recorded_explicitly()"
        ),
        1,
        "explicit-disable request test must be declared exactly once"
    );
    require_text(
        &tests,
        "assert_eq!(body.allow_download, None);",
        "absent request policy stays None",
    );
    require_text(
        &tests,
        "assert!(body.downloads_allowed());",
        "absent request policy is allowed",
    );
    require_text(
        &tests,
        "assert_eq!(disabled.allow_download, Some(false));",
        "explicit FALSE is preserved",
    );
    require_text(
        &tests,
        "assert!(!disabled.downloads_allowed());",
        "explicit FALSE denies downloads",
    );
    require_text(
        &tests,
        "assert_eq!(enabled.allow_download, Some(true));",
        "explicit TRUE is preserved",
    );
    require_text(
        &tests,
        "assert!(enabled.downloads_allowed());",
        "explicit TRUE allows downloads",
    );
}

#[test]
fn mint_persists_flag_list_exposes_it_and_dto_serializes_nullable() {
    let permissions = read(LINKS);
    let dto = read(DTO);

    require_text(
        &permissions,
        "pub async fn create_link(",
        "link mint handler ships",
    );
    require_text(
        &permissions,
        "pub async fn list_links(",
        "link list handler ships",
    );
    require_text(&dto, "pub struct LinkItem {", "link response DTO ships");
    require_text(&dto, "pub(crate) struct LinkRow {", "link query row ships");

    let create = between(
        &permissions,
        "pub async fn create_link(",
        "/// `GET /api/collab/links?resource_type=&resource_id=` — list active links.",
        "create_link",
    );
    require_text(
        &create,
        "let allow_download = req.downloads_allowed();",
        "mint resolves the request policy with the legacy-aware helper",
    );
    require_text(
        &create,
        "created_by, owner_id, ",
        "mint INSERT names the owner_id column before the policy",
    );
    require_text(
        &create,
        "allow_download)",
        "mint INSERT includes the allow_download column",
    );
    require_text(
        &create,
        "VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        "mint INSERT binds eight values including the policy",
    );
    require_text(
        &create,
        ".bind::<Bool, _>(allow_download)",
        "mint binds the resolved policy as a boolean",
    );
    require_text(
        &create,
        "allow_download: Some(allow_download),",
        "mint response exposes the stored policy",
    );
    ordered(
        &create,
        "let allow_download = req.downloads_allowed();",
        ".bind::<Bool, _>(allow_download)",
        "policy must be resolved before it is persisted",
    );
    ordered(
        &create,
        ".bind::<Bool, _>(allow_download)",
        "Ok(Json(LinkItem {",
        "policy must be persisted before the response is built",
    );
    forbid_text(
        &create,
        ".bind::<Bool, _>(!allow_download)",
        "mint must not invert the requested policy",
    );
    forbid_text(
        &create,
        ".bind::<Bool, _>(true)",
        "mint must not hard-code downloads as allowed",
    );

    let list = between(
        &permissions,
        "pub async fn list_links(",
        "/// `DELETE /api/collab/links/:token` — revoke a link (owner of its resource",
        "list_links",
    );
    require_text(
        &list,
        "SELECT token, role, expires_at, created_at, allow_download FROM resource_links",
        "list SELECT reads the persisted policy",
    );
    require_text(
        &list,
        "allow_download: r.allow_download,",
        "list forwards the policy without rewriting it",
    );
    ordered(
        &list,
        "SELECT token, role, expires_at, created_at, allow_download FROM resource_links",
        "allow_download: r.allow_download,",
        "list must read the column before mapping it",
    );

    let item = between(
        &dto,
        "pub struct LinkItem {",
        "pub(crate) struct PermissionRow {",
        "LinkItem",
    );
    require_text(
        &item,
        "pub allow_download: Option<bool>,",
        "LinkItem serializes a nullable policy",
    );
    let row = between(
        &dto,
        "pub(crate) struct LinkRow {",
        "pub(crate) fn valid_editable_role(",
        "LinkRow",
    );
    require_text(
        &row,
        "#[diesel(sql_type = Nullable<Bool>)]",
        "LinkRow treats the column as nullable",
    );
    require_text(
        &row,
        "pub(crate) allow_download: Option<bool>,",
        "LinkRow reads the nullable policy",
    );
}

#[test]
fn body_for_link_gates_source_on_allow_download_alongside_token_expiry_role() {
    let gates = read(GATES);
    let src = read(SHARED);
    let dto_tests = read(DTO_TESTS);

    require_text(&gates, "fn body_for_link<'a>(", "source-body gate ships");
    require_text(&gates, "fn role_allows_source(", "role capability gate ships");
    require_text(
        &src,
        "pub async fn handle_shared_document(",
        "shared-link handler ships",
    );
    require_text(&src, "#[cfg(test)]", "shared_link test module ships");
    let tests = slice_from(&src, "#[cfg(test)]", "shared_link test module");
    assert!(
        !tests.is_empty(),
        "shared_link test module span must be non-empty"
    );

    let body = between(
        &gates,
        "fn body_for_link<'a>(",
        "/// Unknown, expired, revoked and wrong-type links are indistinguishable:",
        "body_for_link",
    );
    require_text(
        &body,
        "allow_download: Option<bool>,",
        "body gate takes the nullable link policy",
    );
    require_text(
        &body,
        "is_valid_token(token)",
        "body gate checks the token shape",
    );
    require_text(
        &body,
        "!link_is_expired(expires_at, now)",
        "body gate checks expiry",
    );
    require_text(
        &body,
        "allow_download.unwrap_or(true)",
        "body gate denies only explicit FALSE",
    );
    require_text(
        &body,
        "role_allows_source(role)",
        "body gate checks source-capable roles",
    );
    require_text(
        &body,
        "if allowed { source } else { \"\" }",
        "a disallowed link yields an empty body",
    );
    ordered(
        &body,
        "is_valid_token(token)",
        "!link_is_expired(expires_at, now)",
        "token check must precede expiry check",
    );
    ordered(
        &body,
        "!link_is_expired(expires_at, now)",
        "allow_download.unwrap_or(true)",
        "expiry check must precede the download policy",
    );
    ordered(
        &body,
        "allow_download.unwrap_or(true)",
        "role_allows_source(role)",
        "download policy must gate before the role capability",
    );
    forbid_text(
        &body,
        "unwrap_or(false)",
        "legacy NULL must never deny the body",
    );
    forbid_text(
        &body,
        concat!(".", "unwrap()"),
        "nullable policy must not be force-unwrapped",
    );

    require_text(
        &src,
        "expires_at, allow_download",
        "load_link SELECT reads the policy column",
    );
    require_text(
        &src,
        "link.allow_download,",
        "handler passes the stored policy into body_for_link",
    );

    assert_eq!(
        count_matches(
            &dto_tests,
            "fn link_body_without_a_download_policy_keeps_legacy_behaviour()"
        ),
        1,
        "request legacy-behaviour test must be declared exactly once"
    );
    assert_eq!(
        count_matches(
            &dto_tests,
            "fn link_body_with_downloads_disabled_is_recorded_explicitly()"
        ),
        1,
        "request explicit-disable test must be declared exactly once"
    );
    for name in [
        "fn download_disabled_commenter_link_releases_no_source()",
        "fn download_disabled_viewer_link_releases_no_source()",
        "fn absent_or_enabled_download_policy_keeps_role_behaviour()",
    ] {
        assert_eq!(
            count_matches(&tests, name),
            1,
            "read-side test <{name}> must be declared exactly once"
        );
        require_text(
            &tests,
            name,
            &format!("read-side policy test <{name}> ships"),
        );
    }
    require_text(
        &tests,
        "body_for_link(&token, role, Some(false), None, now, SOURCE)",
        "download-disabled commenter/editor get an empty body",
    );
    require_text(
        &tests,
        "body_for_link(&token, \"viewer\", Some(false), None, now, SOURCE)",
        "download-disabled viewer stays empty",
    );
    require_text(
        &tests,
        "for policy in [None, Some(true)]",
        "legacy NULL and explicit TRUE keep the prior role behaviour",
    );
}
