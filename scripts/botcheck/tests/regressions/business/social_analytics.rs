//! Offline Rust botcheck regression for #4428.
//!
//! The Social analytics route must aggregate only the authenticated
//! organization/bot scope, keep measured zero distinct from unavailable data,
//! and the Analytics view must reject failed or malformed responses without
//! writing into another view or keeping stale bars/recommendations.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const ANALYTICS_KEYS: [&str; 13] = [
    "social-analytics-title",
    "social-analytics-engagement",
    "social-analytics-followers",
    "social-analytics-history-title",
    "social-analytics-best-times-title",
    "social-analytics-loading",
    "social-analytics-unavailable",
    "social-analytics-history-empty",
    "social-analytics-posting-times-unavailable",
    "social-analytics-failed",
    "social-analytics-workspace-changed",
    "social-analytics-chart-label",
    "social-analytics-posts",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn social_analytics_is_scoped_once_and_has_no_invented_values() {
    let analytics = read("botserver/crates/botsocial/src/analytics.rs");
    let feed = read("botserver/crates/botsocial/src/handle_get_feed.rs");
    let lib = read("botserver/crates/botsocial/src/lib.rs");

    contains(&lib, "mod analytics;", "analytics module registered");
    contains(&lib, "pub use analytics::*;", "analytics handler re-exported");
    contains(
        &analytics,
        "Extension(user): Extension<AuthenticatedUser>",
        "analytics reads the authenticated user",
    );
    contains(
        &analytics,
        "let org_id = organization_id.unwrap_or_else(Uuid::nil);",
        "organization scope resolved from the authenticated user",
    );
    contains(
        &analytics,
        "let bot_id = current_bot_id.unwrap_or(default_bot_id);",
        "bot scope resolved from the authenticated bot",
    );
    contains(
        &analytics,
        "let visible_posts: Vec<(Uuid, i32)> = social_posts::table",
        "eligible posts are resolved once",
    );
    contains(
        &analytics,
        ".filter(social_posts::org_id.eq(org_id))",
        "posts are organization scoped",
    );
    contains(
        &analytics,
        ".filter(social_posts::bot_id.eq(bot_id))",
        "posts are bot scoped",
    );
    contains(
        &analytics,
        ".filter(social_posts::deleted_at.is_null())",
        "deleted posts are excluded",
    );
    contains(
        &analytics,
        "let post_ids: Vec<Uuid> = visible_posts.iter().map(|(id, _)| *id).collect();",
        "eligible post ids shared by aggregates",
    );
    contains(
        &analytics,
        ".filter(social_comments::post_id.eq_any(&post_ids))",
        "comments join through eligible post ids",
    );
    contains(
        &analytics,
        "WHERE post_id = ANY($1)",
        "reactions filter through eligible post ids",
    );
    contains(
        &analytics,
        "OR comment_id IN (SELECT id FROM social_comments WHERE post_id = ANY($1) AND deleted_at IS NULL)",
        "comment reactions stay inside eligible posts",
    );
    contains(
        &analytics,
        ".bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&post_ids[..])",
        "reaction query remains parameterized",
    );
    contains(
        &analytics,
        "let engagement_rate = if total_posts == 0 {",
        "empty denominator is explicit",
    );
    contains(&analytics, "None", "unsupported fields are absent");
    contains(
        &analytics,
        "followers: None,",
        "followers are not invented",
    );
    contains(
        &analytics,
        "best_times: None,",
        "posting times are not fixed",
    );
    contains(
        &analytics,
        "build_engagement_history(&reaction_times, &comment_times, Utc::now().date_naive())",
        "history uses recorded event timestamps",
    );
    contains(
        &analytics,
        "let engagement_history = if post_ids.is_empty() {",
        "no posts means no history bars",
    );

    for forbidden in [
        ".max(1)",
        "* 12 + 100",
        "* 47",
        "% 90 + 10",
        "Tue 9-11am, Thu 2-4pm",
    ] {
        excludes(&analytics, forbidden, "invented analytics formula");
    }
    excludes(&analytics, "let org_id = Uuid::nil();", "nil organization default");
    excludes(&feed, "fn handle_social_analytics", "old analytics handler removed from feed");
    excludes(&feed, "struct SocialAnalytics", "old analytics types removed from feed");
}

#[test]
fn social_analytics_view_handles_absence_refresh_failure_and_workspace_changes() {
    let html = read("botui/ui/suite/social/social.html");
    let shell = read("botui/ui/suite/social/social.js");
    let view = read("botui/ui/suite/social/social-analytics.js");

    contains(
        &html,
        r#"<script src="/suite/social/social-analytics.js?v=1"></script>"#,
        "analytics module loaded by social.html",
    );
    contains(&view, "\"use strict\";", "analytics module is strict mode");
    contains(&view, "function isValidPayload(data)", "payload validator present");
    contains(&view, "if (!response.ok)", "HTTP failures are rejected");
    contains(&view, "response.json()", "JSON is read after HTTP validation");
    contains(&view, "invalid analytics payload", "malformed payloads are rejected");
    contains(&view, "value === null", "null absence is distinct from zero");
    contains(&view, "el.textContent = String(value);", "measured zero renders as zero");
    contains(&view, "t(\"social-analytics-unavailable\", \"Unavailable\")", "unavailable state localized");
    contains(&view, "data-value=", "chart bar exposes its measured value");
    contains(&view, "max > 0 ? Math.round((value / max) * 100) : 0", "zero draws no positive bar");
    contains(&view, "requestGeneration += 1;", "refresh invalidates older requests");
    assert_eq!(html.matches("showAnalytics(this)").count(), 2,
        "both the tab and the composer pass their own trigger");
    contains(&view, "latest.get(content)", "request generations belong to one window");
    contains(&view, "latest.delete(content)", "changing workspace cancels each pending refresh");
    contains(&view, "view.isConnected", "stale views are not updated");
    contains(&view, "content.contains(view)", "updates stay in the owning view");
    contains(&view, "window.addEventListener(\"gb:workspace-changed\"", "workspace changes are observed");
    contains(&view, "function clearAnalyticsView", "stale state clears through one path");
    contains(&view, "clearChart(view);", "stale bars are cleared");
    contains(&view, "setBestTimes(view, \"social-analytics-posting-times-unavailable\"", "recommendations clear to unavailable");
    contains(&view, "social-analytics-failed", "failed refresh has its own state");
    contains(&view, "social-analytics-workspace-changed", "workspace change has its own state");
    contains(&view, "social-analytics-history-empty", "empty history is explicit");
    contains(&view, "role=\"status\" aria-live=\"polite\"", "status region is accessible");

    excludes(&view, "|| 0", "zero substitute");
    excludes(&view, "|| 10", "positive bar substitute");
    excludes(&view, "|| '0%'", "zero rate substitute");
    excludes(&shell, "window.showAnalytics = function", "old analytics view removed from social.js");
    excludes(&shell, "Number(v.value) || 10", "old chart zero fallback removed");
}

#[test]
fn social_analytics_locale_catalogs_cover_all_ten_locales() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-social.ftl"));
        for key in ANALYTICS_KEYS {
            contains(
                &catalog,
                &format!("{key} ="),
                &format!("{locale} analytics locale key"),
            );
        }
    }
}
