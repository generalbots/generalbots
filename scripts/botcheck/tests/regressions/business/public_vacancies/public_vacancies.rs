//! Rust-only offline regression checks for #4442.
//!
//! Covers the public vacancy permalink, JobPosting markup, sitemap, anonymous
//! application intake, private-by-default publication, tenant scoping and all
//! ten locale catalogs.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

const LOCALES: &[&str] = &[
    "en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN",
];

fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botserver/crates/bothr/src/lib.rs").is_file() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botserver/crates/bothr/src/lib.rs").is_file() {
            return current;
        }
        let parent = current.parent().map(|path| path.to_path_buf());
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

fn require_absent(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: unexpected {needle:?}");
}

fn catalog_keys(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('-'))
        .filter_map(|line| line.split_once('=').map(|(key, _)| key.trim().to_string()))
        .filter(|key| !key.is_empty())
        .collect()
}

#[test]
fn issue_4442_routes_and_public_allowlist_are_explicit() {
    let routes = read("botserver/crates/bothr/src/routes.rs");
    for route in [
        "/api/hr/recruitment/:id/publish",
        "/api/hr/recruitment/:id/withdraw",
        "/api/hr/recruitment/:id/applications",
        "/careers/:organization",
        "/careers/:organization/sitemap.xml",
        "/careers/:organization/:vacancy",
        "/careers/:organization/:vacancy/apply",
        "/careers/sitemap.xml",
    ] {
        require_text(&routes, route, "bothr routes");
    }
    let public_routes =
        read("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs");
    require_text(&public_routes, "/careers/:organization/:vacancy", "public auth route");
    require_text(&public_routes, "/careers/:organization/:vacancy/apply", "public apply route");
    require_text(&public_routes, "routes.form(", "apply route must be a public form");
    let rbac = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs");
    require_text(&rbac, "RoutePermission::new(\"/careers/**\", \"GET\"", "anonymous GET");
    require_text(&rbac, "RoutePermission::new(\"/careers/**\", \"POST\"", "anonymous POST");
    let admin_rbac = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs");
    require_text(
        &admin_rbac,
        "/api/hr/recruitment/{id}/applications",
        "applications read must be admin-only",
    );
    let csrf = read("botserver/src/main_module/server/run_axum_server_csrf_config.rs");
    require_text(&csrf, "\"/careers/*\"", "public application CSRF exemption");
    let proxy = read("botui/src/ui_server/mod.rs");
    require_text(&proxy, "\"/careers/*path\"", "UI proxy route");
}

#[test]
fn issue_4442_schema_is_private_by_default_and_count_is_derived() {
    let storage = read("botserver/crates/bothr/src/storage.rs");
    require_text(&storage, "ADD COLUMN IF NOT EXISTS public_slug TEXT", "slug column");
    require_text(&storage, "ADD COLUMN IF NOT EXISTS published_at TIMESTAMPTZ", "published timestamp");
    require_text(&storage, "ADD COLUMN IF NOT EXISTS closed_at TIMESTAMPTZ", "closed timestamp");
    require_text(&storage, "CREATE TABLE IF NOT EXISTS hr_job_applications", "application table");
    require_text(&storage, "hr_job_applications (vacancy_id, lower(email))", "per-vacancy idempotency");
    require_text(&storage, "hr_job_applications_branch_vacancy", "branch vacancy index");
    let store = read("botserver/crates/bothr/src/recruitment_store.rs");
    require_text(&store, "COUNT(*) FROM hr_job_applications", "derived application count");
    require_text(&store, "v.published_at IS NOT NULL", "private vacancies stay hidden");
    require_text(&store, "v.closed_at IS NULL", "withdrawn vacancies leave sitemap");
    require_text(
        &store,
        "v.application_deadline IS NULL OR v.application_deadline >= CURRENT_DATE",
        "expired vacancies leave sitemap",
    );
    let publish = read("botserver/crates/bothr/src/recruitment_publish.rs");
    require_text(&publish, "published_at = COALESCE(published_at, NOW())", "publish decision");
    require_text(&publish, "status = 'closed', closed_at = NOW()", "withdraw closes intake");
    require_text(&publish, "WHERE id = $1 AND branch_id = $2", "tenant-scoped withdraw");
    require_text(&publish, "pipeline_counts(&mut conn, branch)?", "branch pipeline totals");
    require_text(&publish, "if counts.total == 0", "distinguish an empty pipeline");
    require_text(&publish, "\"applied\": counts.applied", "pipeline applied count derived");
    require_text(&publish, "\"screening\": counts.screening", "stored screening count");
    require_text(&publish, "\"screening\": Value::Null", "unstored stages stay unavailable");
}

#[test]
fn issue_4442_public_page_and_json_ld_match() {
    let html = read("botserver/crates/bothr/src/recruitment_public_html.rs");
    let shell = read("botserver/crates/bothr/src/recruitment_public_shell.rs");
    let pages = read("botserver/crates/bothr/src/recruitment_public_pages.rs");
    require_text(&html, "\"@type\": \"JobPosting\"", "JobPosting JSON-LD");
    require_text(&html, "application/ld+json", "JSON-LD script");
    require_text(&html, "\"hiringOrganization\"", "employer in JSON-LD");
    require_text(&html, "\"jobLocation\"", "location in JSON-LD");
    require_text(&html, "\"datePosted\"", "posting date in JSON-LD");
    require_text(&html, "\"validThrough\"", "deadline in JSON-LD");
    require_text(&html, "action=\"{action}/apply\"", "application form endpoint");
    require_text(&html, "aria-invalid=\"true\"", "accessible validation");
    require_text(&html, "aria-describedby=\"careers-error-", "field error association");
    require_text(&shell, "rel=\"canonical\"", "canonical URL");
    require_text(&shell, "property=\"og:title\"", "social preview title");
    require_text(&shell, "property=\"og:url\"", "social preview URL");
    require_text(&shell, "noindex, nofollow", "noindex for private states");
    require_text(&shell, "box-shadow: var(--id-focus)", "focus token");
    require_absent(&shell, "gap: 12px", "no ad hoc spacing");
    require_text(&shell, "<html lang=", "server-rendered document");
    require_text(&pages, "sitemap", "sitemap renderer");
    require_text(&pages, "render_closed_page", "truthful stale link page");
}

#[test]
fn issue_4442_apply_accepts_only_live_vacancy_and_is_idempotent() {
    let apply = read("botserver/crates/bothr/src/recruitment_apply.rs");
    require_text(&apply, "ON CONFLICT DO NOTHING", "idempotent insert");
    require_text(&apply, "lower(email) = lower($3)", "same person per vacancy");
    require_text(&apply, "AND v.branch_id = $8", "branch resolved from published row");
    require_text(&apply, "v.published_at IS NOT NULL", "closed/unpublished refused in write");
    require_text(&apply, "v.closed_at IS NULL", "withdrawn refused in write");
    require_text(&apply, "rate_limited", "abuse control");
    require_text(&apply, "website", "honeypot");
    require_text(&apply, "html::text(", "localized validation message");
    require_absent(&apply, "log::info!(\"HR public application recorded: {}\", email", "no PII log");
    let public = read("botserver/crates/bothr/src/recruitment_public.rs");
    require_text(&public, "StatusCode::GONE", "stale link answers gone");
    require_text(&public, "x-robots-tag", "noindex header");
}

#[test]
fn issue_4442_locale_catalogs_cover_every_new_key() {
    let english = read("botlib/locales/en/ui-apps-runtime.ftl");
    let keys: BTreeSet<String> = catalog_keys(&english)
        .into_iter()
        .filter(|key| key.starts_with("hr-careers-") || key.starts_with("hr-vacancy-"))
        .collect();
    assert!(keys.len() > 40, "english catalog too small: {}", keys.len());
    for required in [
        "hr-vacancy-publish",
        "hr-vacancy-withdraw-public",
        "hr-vacancy-applications-derived-note",
        "hr-careers-open-positions",
        "hr-careers-apply-title",
        "hr-careers-privacy",
        "hr-careers-confirmation",
        "hr-careers-closed-message",
        "hr-careers-error-email",
    ] {
        assert!(keys.contains(required), "missing key {required}");
    }
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        let localized = catalog_keys(&catalog);
        for key in &keys {
            assert!(
                localized.contains(key),
                "locale {locale} missing key {key}"
            );
        }
    }
}

#[test]
fn issue_4442_ui_uses_catalog_keys_and_no_production_unwrap() {
    let js = read("botui/ui/suite/hr/modules/04_recruitment_public.js");
    require_text(&js, "gbT(", "UI uses translation helper");
    require_text(&js, "hr-vacancy-publish", "publish labels come from catalog");
    require_text(&js, "hr-vacancy-applications-restricted", "restricted applicant state");
    let html = read("botui/ui/suite/hr/hr.html");
    require_text(&html, "/suite/hr/modules/04_recruitment_public.js", "module loaded");
    require_text(&html, "/suite/hr/hr-public.css", "stylesheet loaded");
    for path in [
        "botserver/crates/bothr/src/recruitment_public.rs",
        "botserver/crates/bothr/src/recruitment_apply.rs",
        "botserver/crates/bothr/src/recruitment_publish.rs",
        "botserver/crates/bothr/src/recruitment_store.rs",
        "botserver/crates/bothr/src/recruitment_public_html.rs",
        "botserver/crates/bothr/src/recruitment_public_shell.rs",
        "botserver/crates/bothr/src/recruitment_public_pages.rs",
    ] {
        let source = read(path);
        require_absent(&source, concat!(".", "unwrap()"), path);
        require_absent(&source, concat!(".", "expect("), path);
        require_absent(&source, concat!("#[", "allow("), path);
    }
}

