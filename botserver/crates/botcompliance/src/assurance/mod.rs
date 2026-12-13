//! ISO/IEC 27001 assurance mapping: risk register → Statement of Applicability
//! (SoA) and control evidence maturity.
//!
//! This module is database-free on purpose. The HTTP handlers load framework
//! controls, evidence and risk rows, map them into the plain records below and
//! call [`statement_of_applicability`]. Keeping the rules pure means the mapping
//! is regression-tested offline, with no database and no running server.
//!
//! The three concepts the module keeps separate:
//!
//! * **Risk register** ([`risk_register`]) — every identified risk, its owner,
//!   treatment option and the Annex A controls the treatment selects.
//! * **Statement of Applicability** ([`soa`]) — one entry per framework
//!   control, with applicability, justification, implementation status and
//!   linked risks.
//! * **Evidence maturity** ([`evidence`]) — whether each control is merely
//!   documented, has been tested, and is operating today.
//!
//! The JSON Schemas shipped next to the crate (`schemas/`) are the portable
//! contract for both exports; the constants below embed them so a unit test can
//! prove they parse without touching the filesystem.

pub mod evidence;
pub mod risk_register;
pub mod soa;

pub use evidence::{
    classify_control, AssurancePolicy, AssuranceStage, ControlAssurance, EvidenceItem, EvidenceKind,
};
pub use risk_register::{
    RiskLifecycle, RiskRecord, RiskRegister, RiskRegisterDefect, TreatmentStrategy,
};
pub use soa::{
    statement_of_applicability, ControlRecord, LinkedRisk, MissingControl, SoaApplicability,
    SoaEntry, SoaSummary, StatementOfApplicability,
};

/// Portable JSON Schema for the risk register contract.
pub const RISK_REGISTER_SCHEMA: &str = include_str!("../../schemas/risk-register.schema.json");
/// Portable JSON Schema for the generated Statement of Applicability.
pub const SOA_SCHEMA: &str = include_str!("../../schemas/soa.schema.json");

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_schema(raw: &str) {
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("shipped schema must be valid JSON");
        assert_eq!(
            parsed["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "schemas must use JSON Schema 2020-12"
        );
        assert!(parsed["title"].as_str().is_some_and(|title| !title.is_empty()));
    }

    #[test]
    fn the_risk_register_schema_is_valid_json_schema() {
        assert_schema(RISK_REGISTER_SCHEMA);
    }

    #[test]
    fn the_soa_schema_is_valid_json_schema() {
        assert_schema(SOA_SCHEMA);
    }

    #[test]
    fn the_example_register_satisfies_its_own_schema_contract() {
        let raw = include_str!("../../schemas/risk-register.example.json");
        let register: RiskRegister = serde_json::from_str(raw).expect("example must deserialize");
        assert!(register.is_valid(), "{:?}", register.validate());
        let schema: serde_json::Value =
            serde_json::from_str(RISK_REGISTER_SCHEMA).expect("schema parses");
        let required = schema["required"]
            .as_array()
            .expect("risk register schema declares required fields");
        for field in required {
            let name = field.as_str().expect("required entries are strings");
            assert!(
                serde_json::from_str::<serde_json::Value>(raw)
                    .expect("example parses")
                    .get(name)
                    .is_some(),
                "example register is missing required field {name}"
            );
        }
    }
}
