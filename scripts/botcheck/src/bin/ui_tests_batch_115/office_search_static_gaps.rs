use super::support::{
    exists, forbid_match, forbid_text, locale_catalog, read, require_match, require_text, suite,
};
const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const PALETTE: &str = "js/command-palette.js";
const RANK: &str = "js/command-palette-rank.js";
const SEARCH: &str = "js/gb-search.js";
const ENDPOINT: &str = "botserver/src/main_module/routes/unified_search.rs";
const SEARCH_RS: &str = "botserver/crates/botsearch/src/search/search.rs";
const SEARCH_MOD: &str = "botserver/crates/botsearch/src/search/mod.rs";
const SEARCH_MIGRATION: &str =
    "botserver/crates/botsearch/src/search/create_search_index_migration.rs";

fn strip_line_comments(source: &str) -> String {
    let mut out = String::new();
    for line in source.lines() {
        let code = match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        };
        out.push_str(code);
        out.push('\n');
    }
    out
}

#[test]
fn search_static_browser_surfaces_are_wired_into_desktop_shell() {
    let desktop = suite("desktop.html");
    require_text(&desktop, "/suite/js/command-palette.js", "palette script tag");
    require_text(&desktop, "/suite/js/command-palette-rank.js", "ranking script tag");
    let rank_at = super::support::find_index(&desktop, "/suite/js/command-palette-rank.js", "rank tag");
    let palette_at = super::support::find_index(&desktop, "/suite/js/command-palette.js", "palette tag");
    assert!(rank_at < palette_at, "ranking loads before overlay");
    require_text(&desktop, "/suite/js/gb-search.js", "search script tag");
    require_text(
        &suite("desktop-inline/06_taskbar_search.js"),
        "GBUniversalSearch.mount",
        "taskbar mounts universal search",
    );
    let palette = suite(PALETTE);
    require_text(&palette, "e.stopImmediatePropagation()", "Ctrl+K owns shortcut");
    require_text(&palette, "api.rank({", "palette delegates ordering");
    require_text(&suite(RANK), "rows.sort(", "rank module sorts results");
    require_text(&palette, "function escapeHtml(s)", "rendered titles escaped");
}

#[test]
fn search_static_endpoint_is_org_permissioned_and_product_gated() {
    let src = read(ENDPOINT);
    let admin_scope = format!("u.organization_id.un{}", "wrap_or_else(uuid::Uuid::nil)");
    for token in [
        "/api/ui/search",
        "org_column: Option<&'static str>",
        "websearch_to_tsquery('english', $1)",
        "ORDER BY ts_rank(",
        "Role::Admin",
        "PRODUCT_CONFIG",
        "enabled_apps.contains(source.app)",
        "bot_id IN (SELECT id FROM bots WHERE org_id = '{id}')",
        "diesel::sql_query(&sql)",
        "MAX_QUERY_LEN: usize = 128",
        "MAX_RESULTS_PER_SOURCE: i64 = 8",
    ] {
        require_text(&src, token, &format!("endpoint carries {token}"));
    }
    require_text(&src, &admin_scope, "endpoint carries admin scope fallback");
}

#[test]
fn search_static_fts_index_crate_ships_snippets_ranking_and_reindex_tooling() {
    let sql = read(SEARCH_RS);
    for token in [
        "StartSel=<mark>, StopSel=</mark>",
        "ts_headline($1, content, plainto_tsquery($1, $2)",
        "ts_rank_cd(search_vector, plainto_tsquery($1, $2))",
        "WHERE organization_id = $3",
        "ORDER BY score DESC",
        "{date_filter}",
        "pub async fn delete_document(",
        "DELETE FROM search_index WHERE organization_id = $1 AND id = $2 AND source = $3",
    ] {
        require_text(&sql, token, &format!("search crate carries {token}"));
    }
    let migration = read(SEARCH_MIGRATION);
    for token in [
        "CREATE TABLE IF NOT EXISTS search_index",
        "organization_id UUID NOT NULL",
        "USING GIN(search_vector)",
        "BEFORE INSERT OR UPDATE",
    ] {
        require_text(&migration, token, &format!("migration carries {token}"));
    }
    assert!(
        exists("botserver/crates/botsearch/src/search/reindex_source.rs"),
        "reindex tool exists"
    );
    require_text(
        &read("botserver/crates/botsearch/src/routes.rs"),
        "/api/search/reindex/:source",
        "reindex route exists",
    );
}

#[test]
fn search_static_gap_has_no_unified_index_for_office_content() {
    let endpoint = read(ENDPOINT);
    let module = read(SEARCH_MOD);
    for token in [
        "footnote",
        "ocr",
        "cell_value",
        "slide_note",
        "presentation_slides",
        "pdf_text",
    ] {
        forbid_text(&endpoint, token, &format!("endpoint has no {token} source"));
        forbid_text(&module, token, &format!("index crate has no {token} source"));
    }
    require_text(&module, "pub enum SearchSource", "source enum coverage contract");
    for variant in [
        "Email",
        "Drive",
        "Calendar",
        "Tasks",
        "Transcription",
        "Chat",
        "Contacts",
        "Notes",
    ] {
        require_text(&module, variant, &format!("source variant {variant}"));
    }
    for variant in ["Docs", "Slides", "Sheet", "PDF"] {
        forbid_match(
            &module,
            &format!(r"(?m)^\s*{variant}\s*[,}}]"),
            &format!("unexpected office variant {variant}"),
        );
    }
    require_text(
        &endpoint,
        "searchable_columns: &[\"name\", \"file_path\"]",
        "drive search is filename metadata only",
    );
    require_text(
        &endpoint,
        "searchable_columns: &[\"file_path\", \"collection_name\"]",
        "KB search is collection metadata only",
    );
}

#[test]
fn search_static_gap_permission_scope_is_org_level() {
    let endpoint = read(ENDPOINT);
    let sql = read(SEARCH_RS);
    require_text(&endpoint, "Some(uuid::Uuid::nil())", "anonymous global scope");
    require_text(&read(SEARCH_MOD), "pub user_id: Option<Uuid>", "query carries user id");
    forbid_match(&sql, r"user_id\s*(?:=|IN|LIKE|=)", "no SQL predicate consumes user_id");
    forbid_text(&sql, "acl", "no ACL column joined");
    // Legacy JS checked raw endpoint text for /permission/. The current file
    // mentions "permissioned search" only in comments (#1179), so check code.
    let endpoint_code = strip_line_comments(&endpoint);
    forbid_match(
        &endpoint_code,
        "can_open|can_read|permission",
        "no per-object permission predicate in endpoint code",
    );
}

#[test]
fn search_static_gap_deep_links_stop_at_app_landing_pages() {
    let endpoint = read(ENDPOINT);
    let search = suite(SEARCH);
    require_text(&endpoint, "\"url\": source.url", "rows carry static app URL");
    for token in ["page_number", "slide_index", "cell_ref", "deep_link"] {
        forbid_text(&endpoint, token, &format!("no {token} in result mapping"));
    }
    require_text(
        &search,
        "r.type === \"person\" || r.type === \"contact\"",
        "only person/contact rows deep-link",
    );
    require_text(&search, "person_id: r.id", "person deep link carries id");
    let ranking = suite(RANK);
    require_text(&ranking, "deep_link.match(", "commands support link templates");
    require_text(&ranking, "{key?}", "optional placeholders documented");
}

#[test]
fn search_static_gap_filters_saved_searches_and_freshness_absent() {
    let all = format!(
        "{}{}{}{}",
        read(ENDPOINT),
        read(SEARCH_RS),
        read(SEARCH_MOD),
        suite(SEARCH)
    );
    for token in [
        "saved_search",
        "savedSearch",
        "recent_search",
        "recentSearch",
        "zero-result",
        "clickThrough",
        "click_through",
        "shared-with-me",
        "sharedWithMe",
        "workspace_filter",
        "index_freshness",
        "60 s",
    ] {
        forbid_text(&all, token, &format!("no {token} in shipped search surfaces"));
    }
    require_text(&read(SEARCH_RS), "{date_filter}", "only date filter exists");
}

#[test]
fn search_static_palette_keys_exist_in_eight_locale_catalogs() {
    for key in [
        "palette-placeholder",
        "palette-open-app",
        "palette-kind-app",
        "palette-hint",
        "palette-empty",
        "palette-value-prompt",
        "palette-execute",
        "palette-use-command",
    ] {
        for locale in LOCALES {
            let catalog = locale_catalog(locale, "ui-shell.ftl");
            require_match(
                &catalog,
                &format!(r"(?m)^{key}\s*="),
                &format!("{locale} missing {key}"),
            );
        }
    }
}

#[test]
fn search_static_palette_tour_keys_exist_in_eight_locale_catalogs() {
    let palette = suite(PALETTE);
    for key in ["palette-show-tour", "palette-show-tour-hint", "palette-kind-tour"] {
        require_text(&palette, &format!("\"{key}\""), &format!("code asks gbT for {key}"));
        for locale in LOCALES {
            let catalog = locale_catalog(locale, "ui-shell.ftl");
            require_match(
                &catalog,
                &format!(r"(?m)^{key}\s*="),
                &format!("{locale} missing {key}"),
            );
        }
    }
}
