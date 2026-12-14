use super::*;
use serde_json::Value;
use std::collections::HashSet;

const SCHEMA: &str = include_str!("../schemas/audit-boundary.schema.json");
const EXAMPLE: &str = include_str!("../schemas/audit-boundary.example.json");
const MATRIX: &str = include_str!("../../../.product.matrix");
const CLOUD_PROFILE: &str = include_str!("../../../.product");
const DESKTOP_PROFILE: &str = include_str!("../../../.product.gblite");
const OS_PROFILE: &str = include_str!("../../../.product.desktop-local");

static BLANK_SYSTEM: [&str; 1] = [""];
static INTERNAL_ONLY: [Responsibility; 1] = [responsibility(
    "internal only",
    ResponsibilityParty::Operator,
    "test evidence",
)];
static MISMATCHED_OWNER: [Responsibility; 2] = [
    Responsibility {
        area: "operator area",
        party: ResponsibilityParty::Operator,
        owner: ResponsibilityOwner::Supplier,
        evidence: "test evidence",
    },
    responsibility(
        "supplier area",
        ResponsibilityParty::Supplier,
        "test evidence",
    ),
];

fn profile_text(path: &str) -> &'static str {
    match path {
        ".product" => CLOUD_PROFILE,
        ".product.gblite" => DESKTOP_PROFILE,
        ".product.desktop-local" => OS_PROFILE,
        other => panic!("unexpected product profile {other}"),
    }
}

fn matrix_section(tier: &str) -> Option<&'static str> {
    let marker = format!("[tier {tier}]");
    let start = MATRIX.find(&marker)? + marker.len();
    let rest = &MATRIX[start..];
    let end = rest.find("\n[tier ").unwrap_or(rest.len());
    Some(&rest[..end])
}

fn example_document() -> Value {
    serde_json::from_str(EXAMPLE).expect("example export must parse")
}

#[test]
fn every_edition_validates_and_has_a_named_owner_and_a_claim() {
    for boundary in all() {
        assert!(boundary.is_valid(), "{:?}", boundary.validate());
        assert!(!boundary.edition.is_empty());
        assert!(!boundary.audit_owner.is_empty(), "{}", boundary.edition);
        assert!(!boundary.reviewer.is_empty(), "{}", boundary.edition);
        assert!(!boundary.owner_role.is_empty(), "{}", boundary.edition);
        assert!(!boundary.claim.is_empty(), "{}", boundary.edition);
        assert!(boundary.retention_days > 0, "{}", boundary.edition);
    }
    assert!(validate_all().is_empty(), "{:?}", validate_all());
}

#[test]
fn in_scope_and_out_of_scope_never_overlap() {
    for boundary in all() {
        let inside: HashSet<_> = boundary.in_scope.iter().copied().collect();
        for outside in boundary.out_of_scope {
            assert!(
                !inside.contains(outside),
                "{} claims and excludes the same event: {outside}",
                boundary.edition
            );
        }
    }
}

#[test]
fn the_cloud_edition_claims_tenant_audit_and_excludes_content() {
    let boundary = for_edition(Edition::Cloud);
    assert!(boundary
        .in_scope
        .iter()
        .any(|entry| entry.contains("tenant-scoped administrative")));
    assert!(boundary
        .out_of_scope
        .iter()
        .any(|entry| entry.contains("content of documents")));
    assert!(boundary.claim.contains("does not store the content"));
}

#[test]
fn the_desktop_edition_does_not_claim_cross_tenant_administration() {
    let boundary = for_edition(Edition::Desktop);
    assert!(boundary
        .out_of_scope
        .iter()
        .any(|entry| entry.contains("cross-tenant")));
    assert!(!boundary
        .in_scope
        .iter()
        .any(|entry| entry.contains("tenant signup")));
}

#[test]
fn the_os_edition_does_not_claim_central_collection() {
    let boundary = for_edition(Edition::Os);
    assert!(boundary
        .out_of_scope
        .iter()
        .any(|entry| entry.contains("central collection")));
    assert!(boundary.claim.contains("does not provide a hosted"));
}

#[test]
fn every_edition_declares_systems_and_both_responsibility_kinds() {
    for boundary in all() {
        assert!(!boundary.systems.is_empty(), "{}", boundary.edition);
        assert!(
            boundary
                .responsibilities
                .iter()
                .any(|entry| entry.owner == ResponsibilityOwner::Internal),
            "{} has no internal responsibility",
            boundary.edition
        );
        assert!(
            boundary
                .responsibilities
                .iter()
                .any(|entry| entry.owner == ResponsibilityOwner::Supplier),
            "{} has no supplier responsibility",
            boundary.edition
        );
        assert!(
            !boundary.release_inventory.is_empty(),
            "{}",
            boundary.edition
        );
    }
}

#[test]
fn responsibility_owner_is_derived_from_the_party() {
    for boundary in all() {
        for entry in boundary.responsibilities {
            assert_eq!(
                entry.owner,
                ResponsibilityOwner::for_party(entry.party),
                "{} responsibility '{}'",
                boundary.edition,
                entry.area
            );
        }
    }
}

#[test]
fn the_declared_profile_and_tier_exist_in_the_product_matrix() {
    for boundary in all() {
        let section = matrix_section(boundary.matrix_tier).unwrap_or_else(|| {
            panic!(
                "{} names matrix tier '{}' that .product.matrix does not declare",
                boundary.edition, boundary.matrix_tier
            )
        });
        let expected_product = format!("product={}", boundary.product_profile);
        assert!(
            section
                .lines()
                .any(|line| line.trim() == expected_product.as_str()),
            "{} declares {} but the matrix tier says otherwise",
            boundary.edition,
            boundary.product_profile
        );
        let expected_edition = format!("edition={}", boundary.edition);
        assert!(
            profile_text(boundary.product_profile)
                .lines()
                .any(|line| line.trim() == expected_edition.as_str()),
            "{} declares edition={} but {} says otherwise",
            boundary.edition,
            boundary.edition,
            boundary.product_profile
        );
    }
}

#[test]
fn edition_names_parse_from_the_product_configuration_vocabulary() {
    assert_eq!(Edition::parse(" Cloud "), Some(Edition::Cloud));
    assert_eq!(Edition::parse("desktop"), Some(Edition::Desktop));
    assert_eq!(Edition::parse("gblite"), Some(Edition::Desktop));
    assert_eq!(Edition::parse("gbgov"), Some(Edition::Desktop));
    assert_eq!(Edition::parse("OS"), Some(Edition::Os));
    assert_eq!(Edition::parse("appliance"), Some(Edition::Os));
    assert_eq!(Edition::parse("desktop-local"), Some(Edition::Os));
    assert_eq!(Edition::parse("unknown"), None);
}

#[test]
fn a_filter_selects_one_boundary_and_an_unknown_filter_is_refused() {
    let one = resolve(Some("desktop")).expect("known edition");
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].edition, "desktop");

    let everything = resolve(None).expect("no filter lists every edition");
    assert_eq!(everything.len(), Edition::ALL.len());

    assert!(resolve(Some("kubernetes")).is_none());
}

#[test]
fn a_missing_system_or_supplier_responsibility_is_a_defect() {
    let mut boundary = for_edition(Edition::Cloud).clone();
    boundary.systems = &BLANK_SYSTEM;
    assert!(boundary
        .validate()
        .iter()
        .any(|defect| defect.field == "systems"));

    let mut boundary = for_edition(Edition::Cloud).clone();
    boundary.responsibilities = &INTERNAL_ONLY;
    assert!(boundary
        .validate()
        .iter()
        .any(|defect| defect.field == "responsibilities"));
}

#[test]
fn a_responsibility_whose_owner_disagrees_with_its_party_is_a_defect() {
    let mut boundary = for_edition(Edition::Cloud).clone();
    boundary.responsibilities = &MISMATCHED_OWNER;
    assert!(boundary
        .validate()
        .iter()
        .any(|defect| defect.field == "responsibilities.owner"));
}

#[test]
fn governance_fields_are_bounded_and_restricted() {
    let mut boundary = for_edition(Edition::Cloud).clone();
    boundary.review_period_days = 10;
    assert!(boundary
        .validate()
        .iter()
        .any(|defect| defect.field == "review_period_days"));

    let mut boundary = for_edition(Edition::Cloud).clone();
    boundary.restricted_evidence_ref = "https://example.test/report";
    assert!(boundary
        .validate()
        .iter()
        .any(|defect| defect.field == "restricted_evidence_ref"));

    let mut boundary = for_edition(Edition::Cloud).clone();
    boundary.retention_days = 0;
    assert!(boundary
        .validate()
        .iter()
        .any(|defect| defect.field == "retention_days"));
}

#[test]
fn the_shipped_schema_is_valid_and_requires_the_declared_fields() {
    let schema: Value = serde_json::from_str(SCHEMA).expect("schema parses");
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let document = example_document();

    for field in schema["required"]
        .as_array()
        .expect("top-level required fields are declared")
    {
        let name = field.as_str().expect("required entries are strings");
        assert!(
            document.get(name).is_some(),
            "example is missing required field {name}"
        );
    }

    let edition_required = schema["$defs"]["edition"]["required"]
        .as_array()
        .expect("edition required fields are declared");
    let editions = document["editions"]
        .as_array()
        .expect("example declares editions");
    assert_eq!(editions.len(), Edition::ALL.len());
    for boundary in all() {
        let declared = editions
            .iter()
            .find(|entry| entry["edition"] == boundary.edition)
            .unwrap_or_else(|| panic!("example does not declare {}", boundary.edition));
        for field in edition_required {
            let name = field.as_str().expect("required entries are strings");
            assert!(
                declared.get(name).is_some(),
                "{} is missing required field {name}",
                boundary.edition
            );
        }
    }
}

#[test]
fn the_example_export_mirrors_the_declared_boundaries() {
    let document = example_document();
    let rendered = serde_json::to_value(all()).expect("boundaries serialize");
    assert_eq!(rendered, document["editions"]);
    assert_eq!(
        document["review_triggers"],
        serde_json::to_value(REVIEW_TRIGGERS).expect("review triggers serialize")
    );
}
