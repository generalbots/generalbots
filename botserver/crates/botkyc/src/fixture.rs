//! Deterministic, idempotent KYC sample fixture.
//!
//! `seed` writes two synthetic profiles, their workflows, documents with
//! valid/expired/missing states, face liveness scores, one rejection decision,
//! one signed signature, one pending signature request, a signed-document hash
//! and one certificate. Every row has a fixed UUID derived from a private
//! namespace and is inserted with `ON CONFLICT (id) DO NOTHING`, scoped to the
//! caller's sample branch/bot, so rerunning never duplicates or widens scope.
//! The referenced evidence files are static synthetic SVGs shipped by the KYC
//! suite app; no real PII, secrets or external calls are involved.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid};
use uuid::Uuid;

use crate::storage::ensure_schema_with_conn;

const FIXTURE_NAMESPACE: Uuid = Uuid::from_u128(0x4b59_4300_0000_0000_0000_0000_0000_4749);

/// Synthetic sample evidence files shipped under `botui/ui/suite/kyc/samples`.
pub const SAMPLE_EVIDENCE_FILES: &[&str] = &[
    "/suite/kyc/samples/sample-id-card.svg",
    "/suite/kyc/samples/sample-proof-of-address.svg",
    "/suite/kyc/samples/sample-selfie.svg",
    "/suite/kyc/samples/sample-agreement.svg",
];

/// Scope supplied by the sample-tenant seeder (never a real tenant).
#[derive(Debug, Clone, Copy)]
pub struct FixtureScope {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub user_id: Uuid,
}

/// Stable UUID for one fixture row (`kind` + `name` identify it uniquely).
pub fn fixture_id(kind: &str, name: &str) -> Uuid {
    Uuid::new_v5(
        &FIXTURE_NAMESPACE,
        format!("kyc-fixture:{kind}:{name}").as_bytes(),
    )
}

/// The branch ledger tracks each row, including dependent evidence.
impl FixtureScope {
    fn id(&self, kind: &str, name: &str) -> Uuid {
        Uuid::new_v5(&self.branch_id, fixture_id(kind, name).as_bytes())
    }

    pub fn rows(&self) -> [(&'static str, Uuid); 16] {
        [
            ("identity_profiles", self.id("profile", "one")),
            ("identity_profiles", self.id("profile", "two")),
            ("identity_kyc_workflows", self.id("workflow", "one")),
            ("identity_kyc_workflows", self.id("workflow", "two")),
            ("identity_documents", self.id("document", "id-card")),
            ("identity_documents", self.id("document", "proof-of-address")),
            ("identity_documents", self.id("document", "agreement")),
            ("identity_documents", self.id("document", "signature-request")),
            ("identity_documents", self.id("document", "selfie-missing")),
            ("identity_faces", self.id("face", "one")),
            ("identity_faces", self.id("face", "two")),
            ("identity_kyc_decisions", self.id("decision", "rejected")),
            ("identity_signatures", self.id("signature", "signed")),
            ("identity_signatures", self.id("signature", "pending")),
            ("identity_signed_documents", self.id("signed-document", "agreement")),
            ("identity_certificates", self.id("certificate", "one")),
        ]
    }
}

fn seed_profiles(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    sql_query(
        "INSERT INTO identity_profiles \
         (id, bot_id, person_id, branch_id, legal_name, tax_id, email, phone, \
          risk_score, kyc_status, created_at, updated_at) \
         VALUES \
         ($1, $2, $3, $4, 'Sample Customer One', 'SAMPLE-TAX-0001', \
          'sample.customer.one@example.test', NULL, 45, 'under_review', \
          NOW() - INTERVAL '2 days', NOW() - INTERVAL '1 day'), \
         ($5, $2, $6, $4, 'Sample Customer Two', 'SAMPLE-TAX-0002', \
          'sample.customer.two@example.test', NULL, 75, 'rejected', \
          NOW() - INTERVAL '10 days', NOW() - INTERVAL '8 days') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("profile", "one"))
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.id("person", "one"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.id("profile", "two"))
    .bind::<SqlUuid, _>(scope.id("person", "two"))
    .execute(conn)
    .map_err(|e| format!("kyc fixture profiles: {e}"))?;
    Ok(())
}

fn seed_workflows(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    let steps_one = serde_json::json!([
        "SAMPLE-ID-0001",
        "SAMPLE-POA-0002",
        "SAMPLE-AGREEMENT-0003",
        "SAMPLE-SIGNATURE-0005"
    ]);
    let steps_two = serde_json::json!(["SAMPLE-SELFIE-0004"]);
    sql_query(
        "INSERT INTO identity_kyc_workflows \
         (id, bot_id, profile_id, branch_id, workflow_name, current_step, \
          steps_completed, total_steps, status, started_at, completed_at) \
         VALUES \
         ($1, $2, $3, $4, 'Identity and risk check', 'document_review', \
          $5, 4, 'under_review', NOW() - INTERVAL '2 days', NULL), \
         ($6, $2, $7, $4, 'Identity and risk check', 'decision', \
          $8, 3, 'rejected', NOW() - INTERVAL '10 days', NOW() - INTERVAL '8 days') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("workflow", "one"))
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.id("profile", "one"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Jsonb, _>(steps_one)
    .bind::<SqlUuid, _>(scope.id("workflow", "two"))
    .bind::<SqlUuid, _>(scope.id("profile", "two"))
    .bind::<Jsonb, _>(steps_two)
    .execute(conn)
    .map_err(|e| format!("kyc fixture workflows: {e}"))?;
    Ok(())
}

fn seed_documents(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    let ocr = serde_json::json!({ "sample": true, "source": "kyc-fixture" });
    sql_query(
        "INSERT INTO identity_documents \
         (id, bot_id, profile_id, branch_id, document_type, document_number, \
          issuing_country, issue_date, expiry_date, front_image_url, ocr_data, \
          verification_status, created_at) \
         VALUES \
         ($1, $2, $3, $4, 'passport', 'SAMPLE-ID-0001', 'BR', \
          CURRENT_DATE - 730, CURRENT_DATE + 1095, $5, $6, 'verified', \
          NOW() - INTERVAL '2 days'), \
         ($7, $2, $3, $4, 'proof_of_address', 'SAMPLE-POA-0002', 'BR', \
          CURRENT_DATE - 40, CURRENT_DATE - 10, $8, $6, 'expired', \
          NOW() - INTERVAL '2 days'), \
         ($9, $2, $3, $4, 'other', 'SAMPLE-AGREEMENT-0003', NULL, \
          NULL, NULL, $10, $6, 'verified', NOW() - INTERVAL '1 day'), \
         ($11, $2, $3, $4, 'other', 'SAMPLE-SIGNATURE-0005', NULL, \
          NULL, CURRENT_DATE + 365, $10, $6, 'verified', \
          NOW() - INTERVAL '6 hours'), \
         ($12, $2, $13, $4, 'selfie', 'SAMPLE-SELFIE-0004', NULL, \
          NULL, NULL, NULL, $6, 'missing', NOW() - INTERVAL '10 days') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("document", "id-card"))
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.id("profile", "one"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(SAMPLE_EVIDENCE_FILES[0])
    .bind::<Jsonb, _>(ocr)
    .bind::<SqlUuid, _>(scope.id("document", "proof-of-address"))
    .bind::<Text, _>(SAMPLE_EVIDENCE_FILES[1])
    .bind::<SqlUuid, _>(scope.id("document", "agreement"))
    .bind::<Text, _>(SAMPLE_EVIDENCE_FILES[3])
    .bind::<SqlUuid, _>(scope.id("document", "signature-request"))
    .bind::<SqlUuid, _>(scope.id("document", "selfie-missing"))
    .bind::<SqlUuid, _>(scope.id("profile", "two"))
    .execute(conn)
    .map_err(|e| format!("kyc fixture documents: {e}"))?;
    Ok(())
}

fn seed_faces(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    sql_query(
        "INSERT INTO identity_faces \
         (id, bot_id, profile_id, branch_id, photo_url, quality_score, is_primary, created_at) \
         VALUES \
         ($1, $2, $3, $4, $5, 0.9200, true, NOW() - INTERVAL '2 days'), \
         ($6, $2, $7, $4, $5, 0.4100, true, NOW() - INTERVAL '10 days') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("face", "one"))
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.id("profile", "one"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(SAMPLE_EVIDENCE_FILES[2])
    .bind::<SqlUuid, _>(scope.id("face", "two"))
    .bind::<SqlUuid, _>(scope.id("profile", "two"))
    .execute(conn)
    .map_err(|e| format!("kyc fixture faces: {e}"))?;
    Ok(())
}

fn seed_decision(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    sql_query(
        "INSERT INTO identity_kyc_decisions \
         (id, case_id, branch_id, actor, from_status, to_status, reason, risk_score, decided_at) \
         VALUES ($1, $2, $3, 'sample.reviewer@example.test', 'under_review', \
                 'rejected', 'SAMPLE-SELFIE-0004: missing', 75, \
                 NOW() - INTERVAL '8 days') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("decision", "rejected"))
    .bind::<SqlUuid, _>(scope.id("workflow", "two"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|e| format!("kyc fixture decision: {e}"))?;
    Ok(())
}

fn seed_signatures(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    sql_query(
        "INSERT INTO identity_signatures \
         (id, bot_id, profile_id, document_id, branch_id, signature_data, \
          signer_name, signer_email, status, signed_at, created_at) \
         VALUES \
         ($1, $2, $3, $4, $5, 'sample-signature-strokes-v1', \
          'Sample Customer One', 'sample.customer.one@example.test', 'signed', \
          NOW() - INTERVAL '1 day', NOW() - INTERVAL '1 day'), \
         ($6, $2, $3, $7, $5, '', 'Sample Customer One', \
          'sample.customer.one@example.test', 'pending', NULL, \
          NOW() - INTERVAL '6 hours') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("signature", "signed"))
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.id("profile", "one"))
    .bind::<SqlUuid, _>(scope.id("document", "agreement"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.id("signature", "pending"))
    .bind::<SqlUuid, _>(scope.id("document", "signature-request"))
    .execute(conn)
    .map_err(|e| format!("kyc fixture signatures: {e}"))?;
    sql_query(
        "INSERT INTO identity_signed_documents \
         (id, bot_id, signature_id, branch_id, document_hash, document_name, \
          signature_algorithm, signed_at) \
         VALUES ($1, $2, $3, $4, \
                 'c57cb72796dd8d28fbb855e95841976bc5bc02089cf225bad8011514309a469b', \
                 'SAMPLE-AGREEMENT-0003', 'canvas-v1:draw', \
                 NOW() - INTERVAL '1 day') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("signed-document", "agreement"))
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.id("signature", "signed"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|e| format!("kyc fixture signed documents: {e}"))?;
    Ok(())
}

fn seed_certificate(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    sql_query(
        "INSERT INTO identity_certificates \
         (id, subject, issuer, serial, valid_from, valid_until, status, branch_id) \
         VALUES ($1, 'Sample Customer One', 'General Bots Sample CA', \
                 'GB-KYC-SAMPLE-0001', NOW() - INTERVAL '30 days', \
                 NOW() + INTERVAL '335 days', 'valid', $2) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(scope.id("certificate", "one"))
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|e| format!("kyc fixture certificate: {e}"))?;
    Ok(())
}

/// Seeds the complete KYC fixture for one sample scope.
pub fn seed(conn: &mut PgConnection, scope: &FixtureScope) -> Result<(), String> {
    ensure_schema_with_conn(conn).map_err(|(_, message)| message)?;
    seed_profiles(conn, scope)?;
    seed_workflows(conn, scope)?;
    seed_documents(conn, scope)?;
    seed_faces(conn, scope)?;
    seed_decision(conn, scope)?;
    seed_signatures(conn, scope)?;
    seed_certificate(conn, scope)?;
    Ok(())
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;
