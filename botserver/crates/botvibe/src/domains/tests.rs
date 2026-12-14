//! `domains::tests` — split per #1443.

use super::ownership::{platform_label_is_owned, PlatformLabelFacts, RESERVED_PLATFORM_LABELS};
use super::*;

#[test]
fn domain_validation_accepts_fqdns() {
    assert_eq!(
        ProjectDomains::validate_domain("Chat.Example.com"),
        Ok("chat.example.com".to_string())
    );
    assert_eq!(
        ProjectDomains::validate_domain("shop.example.co.uk"),
        Ok("shop.example.co.uk".to_string())
    );
}

#[test]
fn domain_validation_rejects_bad_input() {
    assert!(ProjectDomains::validate_domain("").is_err());
    assert!(ProjectDomains::validate_domain("https://x.com").is_err());
    assert!(ProjectDomains::validate_domain("no-dot").is_err());
    assert!(ProjectDomains::validate_domain("bad space.com").is_err());
    assert!(ProjectDomains::validate_domain("bad!chars.com").is_err());
}

#[test]
fn verify_name_prefixes_dns_record() {
    assert_eq!(
        ProjectDomains::verify_name("app.example.com"),
        "_gb-verify.app.example.com"
    );
}

/// Builder for [`PlatformLabelFacts`] so each ownership case reads as a table.
struct LabelCase<'a> {
    label: &'a str,
    project_type: &'a str,
    project_slug: &'a str,
    project_base_slug: &'a str,
    bot_slug: &'a str,
    owned_bot_labels: Vec<String>,
    name_unique_across_branches: bool,
    foreign_site_slug_owns_label: bool,
    foreign_project_named_label: bool,
    foreign_bot_owns_label: bool,
}

impl LabelCase<'_> {
    fn check(&self) -> bool {
        let facts = PlatformLabelFacts {
            label: self.label,
            project_type: self.project_type,
            project_slug: self.project_slug,
            project_base_slug: self.project_base_slug,
            bot_slug: self.bot_slug,
            owned_bot_labels: &self.owned_bot_labels,
            name_unique_across_branches: self.name_unique_across_branches,
            foreign_site_slug_owns_label: self.foreign_site_slug_owns_label,
            foreign_project_named_label: self.foreign_project_named_label,
            foreign_bot_owns_label: self.foreign_bot_owns_label,
        };
        platform_label_is_owned(&facts)
    }
}

fn app_case(label: &str) -> LabelCase<'_> {
    LabelCase {
        label,
        project_type: "apps",
        project_slug: "shop-1a2b3c4d",
        project_base_slug: "shop",
        bot_slug: "shop",
        owned_bot_labels: Vec::new(),
        name_unique_across_branches: true,
        foreign_site_slug_owns_label: false,
        foreign_project_named_label: false,
        foreign_bot_owns_label: false,
    }
}

fn bot_case(label: &str) -> LabelCase<'_> {
    LabelCase {
        label,
        project_type: "bot",
        project_slug: "victim-1a2b3c4d",
        project_base_slug: "victim",
        bot_slug: "victim",
        owned_bot_labels: Vec::new(),
        name_unique_across_branches: true,
        foreign_site_slug_owns_label: false,
        foreign_project_named_label: false,
        foreign_bot_owns_label: false,
    }
}

#[test]
fn app_owns_tagged_slug_unconditionally() {
    assert!(app_case("shop-1a2b3c4d").check());
    assert!(app_case("shop-1a2b3c4d-test").check());
}

#[test]
fn app_untagged_slug_requires_an_unambiguous_name() {
    assert!(app_case("shop").check());
    assert!(app_case("shop-test").check());
    let mut shared = app_case("shop");
    shared.name_unique_across_branches = false;
    assert!(!shared.check());
}

#[test]
fn app_cannot_take_another_branchs_slug() {
    assert!(!app_case("shop-ffffffff").check());
    assert!(!app_case("shop-ffffffff-test").check());
}

#[test]
fn bot_project_owns_its_bots_rows_even_when_name_is_shared() {
    let mut prod = bot_case("victim");
    prod.owned_bot_labels = vec!["victim".to_string(), "victim-test".to_string()];
    prod.name_unique_across_branches = false;
    assert!(prod.check());

    let mut test = bot_case("victim-test");
    test.owned_bot_labels = vec!["victim".to_string(), "victim-test".to_string()];
    test.name_unique_across_branches = false;
    assert!(test.check());
}

#[test]
fn bot_name_only_match_requires_cross_branch_uniqueness() {
    assert!(bot_case("victim").check());
    let mut shared = bot_case("victim");
    shared.name_unique_across_branches = false;
    assert!(!shared.check());
}

#[test]
fn foreign_bot_owner_blocks_the_label() {
    let mut owned = bot_case("victim");
    owned.foreign_bot_owns_label = true;
    assert!(!owned.check());
    let mut app = app_case("shop");
    app.foreign_bot_owns_label = true;
    assert!(!app.check());
}

#[test]
fn bot_project_cannot_take_another_bot_in_its_branch() {
    let mut case = bot_case("sales");
    case.owned_bot_labels = vec!["sales".to_string()];
    assert!(!case.check());
}

#[test]
fn untagged_label_cannot_shadow_another_branchs_project() {
    let mut app = app_case("shop");
    app.foreign_project_named_label = true;
    assert!(!app.check());
    let mut bot = bot_case("victim");
    bot.foreign_project_named_label = true;
    assert!(!bot.check());
    // The bot's own `bots` row still wins for its host: `bots.slug` is
    // globally unique and is the bot's real hostname.
    let mut owned = bot_case("victim");
    owned.foreign_project_named_label = true;
    owned.owned_bot_labels = vec!["victim".to_string()];
    assert!(owned.check());
}

#[test]
fn bot_label_cannot_shadow_another_branchs_site_slug() {
    let mut shadow = bot_case("victim-ffffffff");
    shadow.bot_slug = "victim-ffffffff";
    shadow.owned_bot_labels = vec!["victim-ffffffff".to_string()];
    shadow.name_unique_across_branches = false;
    shadow.foreign_site_slug_owns_label = true;
    assert!(!shadow.check());

    // Same label without a foreign site owner stays the bot's own host.
    let mut own = bot_case("victim-ffffffff");
    own.bot_slug = "victim-ffffffff";
    own.owned_bot_labels = vec!["victim-ffffffff".to_string()];
    own.name_unique_across_branches = false;
    assert!(own.check());
}

#[test]
fn empty_bot_slug_never_matches() {
    let mut case = bot_case("-test");
    case.bot_slug = "";
    assert!(!case.check());
}

/// A [`ProjectDomains`] whose pool is never dialed: the cases below all return
/// before `self.conn()`. r2d2 builds lazily with `build_unchecked`, so no
/// database — not even a TCP attempt — is involved.
fn unconnected_domains() -> ProjectDomains {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://127.0.0.1:1/nonexistent",
    );
    ProjectDomains::new(diesel::r2d2::Pool::builder().build_unchecked(manager))
}

fn project_named(name: &str) -> ProjectRow {
    ProjectRow {
        org_id: Uuid::nil(),
        branch_id: Uuid::new_v4(),
        name: name.to_string(),
        project_type: "apps".to_string(),
        deploy_target: None,
    }
}

/// Reserved platform labels stay unownable even for a project whose own name
/// normalizes to that label: `require_owned_platform_label` refuses them before
/// any ownership lookup, so the branch-tagged fast path never runs.
#[test]
fn reserved_platform_labels_are_never_owned() {
    for reserved in ["www", "auth", "api", "admin", "status"] {
        assert!(
            RESERVED_PLATFORM_LABELS.contains(&reserved),
            "{reserved} must stay reserved"
        );
    }
    let domains = unconnected_domains();
    let api_project = project_named("api");
    for label in ["www", "api", "Admin"] {
        let err = domains
            .require_owned_platform_label(&api_project, label)
            .expect_err("reserved labels must be rejected");
        assert!(
            err.contains("reserved platform label"),
            "{label} must be refused as reserved, got: {err}"
        );
    }
}

/// The same entry point rejects a non-single-label before touching the DB, and
/// still accepts the project's own branch-tagged slug/twin without one.
#[test]
fn platform_label_entry_point_checks_shape_and_tagged_slug() {
    let domains = unconnected_domains();
    let project = project_named("Shop");
    assert!(domains.require_owned_platform_label(&project, "").is_err());
    assert!(domains
        .require_owned_platform_label(&project, "shop.example")
        .is_err());

    let slug = crate::proxy_sites::site_slug(&project.name, project.branch_id);
    assert!(domains
        .require_owned_platform_label(&project, &slug)
        .is_ok());
    assert!(domains
        .require_owned_platform_label(&project, &format!("{slug}-test"))
        .is_ok());
}
