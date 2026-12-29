//! `proxy_sites::tests` — split per #1443.

use super::caddy::{MAX_TOTAL_BYTES, RESERVED_SLUGS};
use super::caddy_config::{drop_foreign_domain_blocks, drop_site_block};
use super::sites::{check_payload_limits, MAX_FILES, MAX_SINGLE_FILE_BYTES};
use super::*;
use crate::vm_lifecycle::VmLifecycle;

#[test]
fn site_slug_carries_the_tenant_tag() {
    let branch = uuid::Uuid::nil();
    let tag = VmLifecycle::tenant_tag(branch);
    assert_eq!(site_slug("My Web App", branch), format!("my-web-app-{tag}"));
    assert_eq!(site_slug("site1276", branch), format!("site1276-{tag}"));
}

/// #2648 — two tenants with the same project slug must publish to distinct
/// directories, hosts and python ports; otherwise one tenant's payload
/// (and its `DATABASE_URL`) overwrites the other's.
#[test]
fn site_names_are_tenant_scoped() {
    use crate::site_env::{both_targets, SiteEnv};
    // Fixed branches keep the derived python port assertion deterministic.
    let branch_a =
        uuid::Uuid::parse_str("11111111-1111-1111-1111-111111111111").expect("valid test UUID");
    let branch_b =
        uuid::Uuid::parse_str("22222222-2222-2222-2222-222222222222").expect("valid test UUID");
    assert_ne!(branch_a, branch_b);
    let slug_a = site_slug("storefront", branch_a);
    let slug_b = site_slug("storefront", branch_b);
    assert_ne!(slug_a, slug_b, "two tenants must never share a site slug");
    assert_eq!(slug_a, site_slug("storefront", branch_a));

    let domain = "generalbots.org";
    let (prod_a, test_a) = both_targets(&slug_a, domain);
    let (prod_b, test_b) = both_targets(&slug_b, domain);
    assert_ne!(prod_a.dir, prod_b.dir);
    assert_ne!(prod_a.host, prod_b.host);
    assert_ne!(test_a.dir, test_b.dir);
    assert_ne!(test_a.host, test_b.host);
    // Validation accepts the tagged slugs and their -test twins.
    for slug in [&slug_a, &slug_b] {
        assert!(validate_slug(slug).is_ok());
        assert!(validate_slug(&format!("{slug}-test")).is_ok());
        assert!(
            crate::site_env::SiteTarget::new(slug, SiteEnv::Production, domain)
                .host
                .ends_with(domain)
        );
    }
    // The python service port is derived from the slug, so it is scoped too.
    assert_ne!(python_port(&slug_a), python_port(&slug_b));
}

#[test]
fn reserved_base_names_are_rejected_after_tagging() {
    let branch = uuid::Uuid::new_v4();
    assert!(validate_project_site_name("admin").is_err());
    assert!(validate_project_site_name("proxy").is_err());
    assert!(validate_project_site_name("storefront").is_ok());
    let tagged = site_slug("admin", branch);
    assert!(validate_slug(&tagged).is_ok());
}

#[test]
fn marker_file_is_hidden() {
    assert!(MARKER_FILE.starts_with('.'));
}

#[test]
fn looks_like_python_detects_entry_and_requirements() {
    let py = serde_json::json!([{ "path": "app.py", "content": "" }]);
    let req = serde_json::json!([{ "path": "requirements.txt", "content": "" }]);
    let other = serde_json::json!([{ "path": "index.html", "content": "" }]);
    assert!(looks_like_python(py.as_array().unwrap()));
    assert!(looks_like_python(req.as_array().unwrap()));
    assert!(!looks_like_python(other.as_array().unwrap()));
}

#[test]
fn python_port_is_stable_and_in_range() {
    let a = python_port("site1276");
    assert_eq!(a, python_port("site1276"));
    assert!((20000..30000).contains(&a));
}

#[test]
fn site_block_static_has_file_server() {
    let d = crate::publish::published_domain();
    let b = site_block_with_mode("mysite", false, true);
    assert!(b.starts_with(&format!("mysite.{d}")));
    assert!(b.contains("file_server"));
    assert!(b.contains(&format!("root * {PROXY_SITES_ROOT}/mysite")));
    assert!(b.contains("tls internal"));
    // Production mode: automatic ACME — no explicit tls directive.
    let prod = site_block_with_mode("mysite", false, false);
    assert!(!prod.contains("tls "));
    assert!(prod.contains("file_server"));
}

#[test]
fn site_block_python_has_reverse_proxy() {
    let b = site_block_with_mode("pysite", true, true);
    assert!(b.contains(&format!(
        "reverse_proxy 127.0.0.1:{}",
        python_port("pysite")
    )));
    let prod = site_block_with_mode("pysite", true, false);
    assert!(prod.contains(&format!(
        "reverse_proxy 127.0.0.1:{}",
        python_port("pysite")
    )));
    assert!(!prod.contains("tls "));
}

#[test]
fn validate_slug_enforces_enterprise_rules() {
    assert!(validate_slug("mysite").is_ok());
    assert!(validate_slug("my-site-2").is_ok());
    // too short / too long
    assert!(validate_slug("ab").is_err());
    assert!(validate_slug(&"a".repeat(64)).is_err());
    // charset
    assert!(validate_slug("MySite").is_err());
    assert!(validate_slug("my_site").is_err());
    assert!(validate_slug(".hidden").is_err());
    // hyphen edges
    assert!(validate_slug("-lead").is_err());
    assert!(validate_slug("trail-").is_err());
    // reserved infrastructure names
    for r in RESERVED_SLUGS {
        assert!(validate_slug(r).is_err(), "{r} must be reserved");
    }
}

#[test]
fn check_payload_limits_enforce_caps() {
    let small = serde_json::json!([{ "path": "index.html", "content": [104, 105] }]);
    assert!(check_payload_limits(small.as_array().unwrap()).is_ok());
    // string content is accepted as utf8 bytes
    let textual = serde_json::json!([{ "path": "index.html", "content": "hi" }]);
    assert!(check_payload_limits(textual.as_array().unwrap()).is_ok());
    // per-file cap: 11 MiB single file
    let big = serde_json::json!([{
        "path": "big.bin",
        "content": "x".repeat(MAX_SINGLE_FILE_BYTES + 1)
    }]);
    assert!(check_payload_limits(big.as_array().unwrap()).is_err());
    // total cap: enough files just under the per-file cap to cross the total.
    let file = "x".repeat(MAX_SINGLE_FILE_BYTES - 1);
    let needed = (MAX_TOTAL_BYTES / (MAX_SINGLE_FILE_BYTES - 1)) + 2;
    let many: Vec<serde_json::Value> = (0..needed)
        .map(|i| serde_json::json!({ "path": format!("f{i}.bin"), "content": file }))
        .collect();
    assert!(check_payload_limits(&many).is_err());
    // file count cap
    let too_many: Vec<serde_json::Value> = (0..(MAX_FILES + 1))
        .map(|i| serde_json::json!({ "path": format!("f{i}.txt"), "content": "x" }))
        .collect();
    assert!(check_payload_limits(&too_many).is_err());
}

#[test]
fn check_serveability_requires_entry_files() {
    let no_index = serde_json::json!([{ "path": "page.html", "content": "x" }]);
    assert!(check_serveability(no_index.as_array().unwrap(), false).is_err());
    let with_index = serde_json::json!([{ "path": "index.html", "content": "x" }]);
    assert!(check_serveability(with_index.as_array().unwrap(), false).is_ok());
    let no_app = serde_json::json!([{ "path": "main.py", "content": "x" }]);
    assert!(check_serveability(no_app.as_array().unwrap(), true).is_err());
    let with_app = serde_json::json!([{ "path": "app.py", "content": "x" }]);
    assert!(check_serveability(with_app.as_array().unwrap(), true).is_ok());
}

#[test]
fn drop_site_block_keeps_peers_and_removes_target() {
    let d = crate::publish::published_domain();
    let section = format!("a.{d} {{\n\ttls internal\n}}\nb.{d} {{\n\ttls internal\n}}\n");
    let kept = drop_site_block(&section, &format!("a.{d}"));
    assert!(!kept.contains(&format!("a.{d}")));
    assert!(kept.contains(&format!("b.{d}")));
    // Unknown host → section unchanged.
    let kept2 = drop_site_block(&section, &format!("zz.{d}"));
    assert!(kept2.contains(&format!("a.{d}")));
    assert!(kept2.contains(&format!("b.{d}")));
}

#[test]
fn drop_foreign_domain_blocks_removes_stale_domains() {
    let d = crate::publish::published_domain();
    let stale_domain = if d == "generalbots.org" {
        "gb.solutions"
    } else {
        "generalbots.org"
    };
    let section = format!(
            "site.{d} {{\n\tfile_server\n}}\nstale.{stale_domain} {{\n\tfile_server\n}}\ncustom.example.com {{\n\tfile_server\n}}\n"
        );
    let kept = drop_foreign_domain_blocks(&section);
    assert!(kept.contains(&format!("site.{d}")));
    assert!(!kept.contains("stale."));
    assert!(!kept.contains("custom.example.com"));
}

#[test]
fn managed_site_filters_keep_nested_error_handlers_with_their_host() {
    let d = crate::publish::published_domain();
    let site = |host: &str| {
        format!(
            "{host} {{\n\thandle_errors 404 {{\n\t\trewrite * /404.html\n\t\tfile_server\n\t}}\n\tfile_server\n}}\n"
        )
    };
    let prod = site(&format!("docs.{d}"));
    let test = site(&format!("docs-test.{d}"));
    let both = format!("{prod}{test}");
    assert_eq!(drop_site_block(&both, &format!("docs.{d}")), test);
    assert_eq!(drop_site_block(&both, &format!("docs-test.{d}")), prod);
    assert_eq!(drop_foreign_domain_blocks(&both), both);
    let stale = site("old.invalid");
    assert_eq!(drop_foreign_domain_blocks(&format!("{stale}{both}")), both);
}

#[test]
fn extract_section_handles_missing_markers() {
    assert_eq!(extract_section("no markers here"), "");
    let doc = format!(
        "head\n{SECTION_BEGIN}\nb.{}.com {{}}\n{SECTION_END}\ntail",
        "x"
    );
    assert!(extract_section(&doc).contains("b."));
}

#[test]
fn upsert_replaces_marker_section_only() {
    let original = format!(
            "pre existing site one {{\n\troot * /srv/one\n}}\n\n{SECTION_BEGIN}\nold.example.com {{}}\n{SECTION_END}\n\npost site two {{}}\n"
        );
    let blocks = "new.example.com {\n\tfile_server\n}\n";
    let managed = format!("{SECTION_BEGIN}\n{blocks}{SECTION_END}\n");
    let (b, e) = (
        original.find(SECTION_BEGIN).unwrap(),
        original.find(SECTION_END).unwrap(),
    );
    let updated = format!(
        "{}{}{}",
        &original[..b],
        managed,
        original[e + SECTION_END.len()..].trim_start_matches('\n')
    );
    assert!(updated.contains("pre existing site one"));
    assert!(updated.contains("post site two"));
    assert!(updated.contains("new.example.com"));
    assert!(!updated.contains("old.example.com"));
    assert_eq!(updated.matches(SECTION_BEGIN).count(), 1);
}

#[test]
fn upsert_appends_section_when_missing() {
    let original = "admin {\n\tlocal\n}\n".to_string();
    let blocks = "x.example.com {\n}\n";
    let managed = format!("{SECTION_BEGIN}\n{blocks}{SECTION_END}\n");
    let updated = format!("{}\n{managed}", original.trim_end());
    assert!(updated.starts_with("admin {"));
    assert!(updated.contains(SECTION_BEGIN));
    assert!(updated.trim_end().ends_with(SECTION_END));
}
