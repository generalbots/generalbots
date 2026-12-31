use super::support::{forbid_match, forbid_text, locale_catalog, read, require_match, require_text, LOCALES};


const KEYS: &[&str] = &[
    "cloud-bot-create-title",
    "cloud-bot-destination",
    "cloud-bot-name",
    "cloud-bot-address",
    "cloud-bot-allowance",
    "cloud-bot-slots-used",
    "cloud-bot-slots-pending",
    "cloud-bot-slot-limit",
    "cloud-bot-address-label",
    "cloud-bot-template",
    "cloud-create-bot",
    "cloud-bot-back",
    "cloud-bot-cancel",
    "cloud-bot-creating",
    "cloud-bot-limit-reached",
    "cloud-bot-compare-copy",
    "cloud-bot-compare-standard",
    "cloud-bot-stay-free",
    "cloud-bot-owner-required",
    "cloud-bot-pending",
    "cloud-bot-ready",
    "cloud-bot-failed",
    "cloud-bot-open",
    "cloud-bot-retry",
    "cloud-bot-suggestions",
    "cloud-bot-not-found",
];
fn escape_html(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}


#[test]
fn issue_4232_html_fragments_routes_css_and_locales() {
    let render = read("botserver/crates/botcloud/src/bot_create/render.rs");
    let fragment = read("botserver/crates/botcloud/src/bot_create/fragment.rs");
    let api_mod = read("botserver/crates/botcloud/src/api/mod.rs");
    let cloud_ui = read("botserver/crates/botcloud/src/cloud_ui.rs");
    let provision = read("botserver/crates/botcloud/src/bot_create/provision.rs");
    let storage = read("botserver/crates/botcloud/src/bot_create/storage.rs");
    let css = read("botui/ui/cloud/css/cloud-bot-create.css");

    assert_eq!(
        escape_html("<img src=\"x\" onerror='y'>&"),
        "&lt;img src=&quot;x&quot; onerror=&#39;y&#39;&gt;&amp;"
    );
    for needle in [
        "pub fn escape_html",
        "pub fn render_sheet",
        "pub fn render_pending",
        "pub fn render_ready",
        "pub fn render_failed",
        "pub fn render_status",
        "pub fn render_error",
        "pub fn render_not_found",
        "hx-post=",
        "/cloud/partials/bots/create",
        "hx-target=",
        "#bot-sheet",
        "hx-swap=",
        "innerHTML",
        "hx-disabled-elt=",
        "hx-sync=",
        "data-bot-create-name",
        "new-bot-address",
        "cloud-bot-creating",
        "cloud-bot-pending",
        "hx-get=",
        "/cloud/partials/bots/status/",
        "every 2s",
        "hx-trigger=",
        "data-autofocus",
        "data-bot-open-id",
        "cloud-bot-open",
        "data-bot-failed",
        "cloud-bot-retry",
        "BotCreateError::NameCollision",
        "BotCreateError::QuotaExceeded",
        "BotCreateError::OwnerRequired",
        "BotCreateError::CleanupPending",
        "data-bot-create-suggestion",
        "cloud-bot-suggestions",
        "cloud-bot-owner-required",
        "cloud-bot-not-found",
        "draft_inputs(draft, true)",
        "STATUS_READY => render_ready(creation)",
        "STATUS_FAILED => render_failed(creation)",
    ] {
        require_text(&render, needle, "bot create fragment contract");
    }
    require_text(&render, "assert!(!fragment.contains(\"token=\"));", "ready tile token regression test");

    for needle in [
        "pub struct BotCreateForm",
        "pub creation_id: String",
        "pub bot_name: String",
        "pub template: Option<String>",
        "pub workspace_id: Option<String>",
        "pub retry: Option<String>",
        "fn authenticated_headers",
        "cookie_value(headers, \"gb-access-token\")",
        "format!(\"Bearer {token}\")",
        "fn csrf_valid",
        "cookie_value(headers, \"csrf_token\")",
        "x-csrf-token",
        "botsecurity::constant_time::eq_str",
        "fn same_origin_or_absent",
        "header::ORIGIN",
        "header::HOST",
        "eq_ignore_ascii_case",
        "Cross-origin form submission refused.",
        "The request could not be verified. Reload the page and try again.",
        "BotCreateError::InvalidCreationId",
        "bots_new_partial",
        "bots_create_partial",
        "bot_status_partial",
        "render_sheet(&context)",
        "render_status(&creation)",
        "render_not_found()",
    ] {
        require_text(&fragment, needle, "bot create HTMX adapter contract");
    }
    require_text(
        &fragment,
        r#"Some("1") | Some("true") | Some("on")"#,
        "retry accepts form truthy values",
    );

    for needle in [
        ".route(\"/api/cloud/bots\", get(list_bots).post(create_bot_json))",
        ".route(\"/api/cloud/bots/create-context\", get(get_bot_create_context))",
        ".route(\"/api/cloud/bots/creations\", get(list_bot_creations))",
        ".route(\"/api/cloud/bots/creations/:creation_id\", get(get_bot_creation))",
    ] {
        require_text(&api_mod, needle, "Cloud bots API route");
    }
    require_text(
        &api_mod,
        ".merge(crate::cloud_ui::bot_creation_fragments())",
        "creation fragments share the authenticated Cloud API router",
    );
    for needle in [
        "#4232",
        "\"/cloud/partials/bots/new\"",
        "\"/cloud/partials/bots/create\"",
        "\"/cloud/partials/bots/status/:creation_id\"",
        "bot_create::fragment::bots_new_partial",
        "bot_create::fragment::bots_create_partial",
        "bot_create::fragment::bot_status_partial",
    ] {
        require_text(&cloud_ui, needle, "Cloud bots partial route");
    }

    for needle in [
        "fail_and_release",
        "fail_keep_reservation",
        "is_default_for_branch = false",
        "mark_ready",
        "cleanup_bot(&layout)",
        "run_provisioning_job",
        "spawn_reconcile_stale",
        "status = 'ready'",
    ] {
        require_text(&provision, needle, "bot provisioning and cleanup contract");
    }
    for needle in [
        "SafeCommand::new",
        "layout.owned_prefixes()",
        "layout.marker_keys()",
        "cleanup_targets_cover_only_this_bot_prefixes",
        "marker_keys_are_strictly_inside_the_bot_prefix",
    ] {
        require_text(&storage, needle, "bot storage isolation contract");
    }

    require_text(&css, "#4232", "stylesheet issue marker");
    require_text(&css, "min-block-size: 44px;", "44px touch target");
    require_text(&css, "var(--id-focus)", "identity focus token");
    require_text(&css, "var(--id-accent)", "identity accent token");
    require_text(&css, "var(--id-on-accent)", "identity on-accent token");
    require_text(&css, "overflow-wrap: anywhere;", "long name wrapping");
    require_text(&css, "@media (max-width: 26rem)", "mobile breakpoint");
    require_text(&css, "@media (prefers-reduced-motion: reduce)", "reduced motion");
    require_text(&css, "transition: none;", "motion disabled");
    forbid_text(&css, "rgb(", "no raw rgb colors");
    forbid_text(&css, "hsl(", "no raw hsl colors");
    let css_without_issue = css.replace("#4232", "");
    forbid_match(
        &css_without_issue,
        r"#[0-9a-fA-F]{3,6}\b",
        "no hex color literals in bot create styles",
    );

    for key in KEYS {
        require_text(&render, key, "render fragment uses locale key");
    }
    let en = locale_catalog("en", "cloud-bots.ftl");
    require_text(&en, "cloud-bot-create-title = Create a bot", "English title");
    require_text(&en, "cloud-bot-address = Address: lowercase letters, numbers and hyphens", "English address hint");
    require_text(&en, "cloud-bot-pending = Preparing your bot…", "English pending copy");
    require_text(&en, "cloud-bot-ready = Ready", "English ready copy");
    require_text(&en, "cloud-bot-retry = Retry", "English retry copy");
    require_text(&en, "cloud-bot-not-found = That bot creation was not found in this workspace.", "English not-found copy");
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "cloud-bots.ftl");
        for key in KEYS {
            require_match(
                &catalog,
                &format!("(?m)^{key}\\s*=\\s*\\S.*$"),
                &format!("{locale} carries non-empty {key}"),
            );
        }
    }
}
