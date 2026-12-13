use chrono::NaiveDate;

use super::*;

const EXAMPLE: &str = include_str!("../../schemas/supplier-register.example.json");
const SCHEMA: &str = include_str!("../../schemas/supplier-register.schema.json");

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("test date is valid")
}

fn example() -> SupplierRegister {
    serde_json::from_str(EXAMPLE).expect("example register must deserialize")
}

fn first_mut(register: &mut SupplierRegister) -> &mut SupplierRecord {
    register
        .suppliers
        .first_mut()
        .expect("example register has suppliers")
}

#[test]
fn the_example_register_satisfies_its_validation_rules() {
    let register = example();
    assert!(register.is_valid(), "{:?}", register.validate());
    assert_eq!(register.suppliers.len(), SupplierCategory::REQUIRED.len());
}

#[test]
fn the_shipped_schema_is_valid_and_the_example_covers_required_fields() {
    let schema: serde_json::Value = serde_json::from_str(SCHEMA).expect("schema parses");
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let required = schema["required"]
        .as_array()
        .expect("register schema declares required fields");
    let document: serde_json::Value = serde_json::from_str(EXAMPLE).expect("example parses");
    for field in required {
        let name = field.as_str().expect("required entries are strings");
        assert!(
            document.get(name).is_some(),
            "example is missing required field {name}"
        );
    }
}

#[test]
fn every_required_category_needs_a_representative() {
    let mut register = example();
    register
        .suppliers
        .retain(|supplier| supplier.category != SupplierCategory::Identity);
    let defects = register.validate();
    assert!(
        defects
            .iter()
            .any(|defect| { defect.field == "suppliers" && defect.message.contains("identity") })
    );
}

#[test]
fn a_blank_purpose_is_rejected() {
    let mut register = example();
    first_mut(&mut register).purpose = "   ".to_string();
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "purpose")
    );
}

#[test]
fn allowed_data_must_be_declared_and_non_blank() {
    let mut register = example();
    first_mut(&mut register).allowed_data.clear();
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "allowed_data")
    );

    let mut register = example();
    first_mut(&mut register).allowed_data = vec!["  ".to_string()];
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "allowed_data")
    );
}

#[test]
fn subprocessor_review_needs_a_date_and_evidence() {
    let mut register = example();
    first_mut(&mut register).subprocessor_review.reviewed = false;
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| { defect.field == "subprocessor_review.reviewed" })
    );

    let mut register = example();
    first_mut(&mut register).subprocessor_review.reviewed_on = None;
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "subprocessor_review.reviewed_on")
    );

    let mut register = example();
    first_mut(&mut register).subprocessor_review.evidence_ref = None;
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| { defect.field == "subprocessor_review.evidence_ref" })
    );
}

#[test]
fn assurance_dates_must_be_present_and_ordered() {
    let mut register = example();
    first_mut(&mut register).assurance.expires_on = None;
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "assurance.expires_on")
    );

    let mut register = example();
    first_mut(&mut register).assurance.expires_on = Some(date(2026, 1, 1));
    first_mut(&mut register).assurance.assured_on = Some(date(2026, 12, 1));
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "assurance.expires_on")
    );
}

#[test]
fn duplicate_aliases_are_rejected() {
    let mut register = example();
    let duplicate = register
        .suppliers
        .first()
        .expect("example has a supplier")
        .clone();
    register.suppliers.push(duplicate);
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "id" && defect.message.contains("unique"))
    );
}

#[test]
fn supplier_ids_must_be_internal_aliases() {
    let mut register = example();
    first_mut(&mut register).id = "Acme Corp".to_string();
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "id" && defect.message.contains("alias"))
    );
}

#[test]
fn an_approved_register_records_its_last_review_date() {
    let mut register = example();
    register.status = RegisterStatus::Approved;
    register.last_reviewed_on = None;
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "last_reviewed_on")
    );
}

#[test]
fn the_review_period_is_bounded() {
    let mut register = example();
    register.review_period_days = 10;
    assert!(
        register
            .validate()
            .iter()
            .any(|defect| defect.field == "review_period_days")
    );
}

#[test]
fn public_summary_omits_private_register_content() {
    let summary = example().summarize(date(2026, 12, 13));
    let rendered = serde_json::to_string(&summary).expect("summary serializes");

    for private in [
        "identity-a",
        "Example Org",
        "directory.read",
        "restricted/supplier",
        "Workforce single sign-on",
        "EU",
    ] {
        assert!(
            !rendered.contains(private),
            "public summary leaked {private}: {rendered}"
        );
    }

    assert_eq!(summary.total_suppliers, 6);
    assert_eq!(summary.by_category.get("identity"), Some(&1));
    assert!(summary.restricted_evidence_recorded);
    assert_eq!(summary.defect_count, 0);
}

#[test]
fn assurance_and_register_reviews_become_due_at_their_dates() {
    let mut register = example();
    first_mut(&mut register).assurance.expires_on = Some(date(2026, 12, 1));
    assert!(register.suppliers[0].is_renewal_due(date(2026, 12, 13)));
    assert!(!register.suppliers[0].is_renewal_due(date(2026, 11, 30)));

    register.last_reviewed_on = Some(date(2026, 1, 1));
    assert!(register.is_review_due(date(2026, 12, 13)));
    register.last_reviewed_on = Some(date(2026, 11, 1));
    assert!(!register.is_review_due(date(2026, 12, 13)));
}

#[test]
fn offboarding_requires_a_synthetic_dated_decision_and_evidence() {
    let mut register = example();
    let exercise = register
        .offboarding
        .as_mut()
        .expect("example has an offboarding exercise");
    exercise.synthetic = false;
    exercise.decided_on = None;
    exercise.decision = None;
    exercise.retained_copies_plan.clear();
    exercise.provider_review_evidence_ref.clear();

    let defects = register.validate();
    for field in [
        "synthetic",
        "decided_on",
        "decision",
        "retained_copies_plan",
        "provider_review_evidence_ref",
    ] {
        assert!(
            defects.iter().any(|defect| defect.field == field),
            "missing offboarding defect for {field}: {defects:?}"
        );
    }
}

#[test]
fn offboarding_decision_maps_to_the_resulting_status() {
    let register = example();
    let exercise = register
        .offboarding
        .as_ref()
        .expect("example has an offboarding exercise");
    assert_eq!(
        exercise.resulting_status(),
        Some(SupplierStatus::Restricted)
    );
    assert_eq!(
        OffboardingDecision::Remove.resulting_status(),
        SupplierStatus::Removed
    );
    assert_eq!(
        OffboardingDecision::Renew.resulting_status(),
        SupplierStatus::Active
    );
}

#[test]
fn category_and_status_keys_accept_human_labels() {
    assert_eq!(
        SupplierCategory::from_key("llm"),
        Some(SupplierCategory::Model)
    );
    assert_eq!(
        SupplierCategory::from_key("monitoring"),
        Some(SupplierCategory::Telemetry)
    );
    assert_eq!(
        SupplierStatus::from_key("under review"),
        Some(SupplierStatus::UnderReview)
    );
    assert_eq!(
        DataClassification::from_key("RESTRICTED"),
        Some(DataClassification::Restricted)
    );
    assert_eq!(
        RegisterStatus::from_key("approved"),
        Some(RegisterStatus::Approved)
    );
}
