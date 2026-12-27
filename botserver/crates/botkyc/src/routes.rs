use axum::routing::{get, post, put};
use axum::Router;

use crate::{case_review, cases, certificates, handlers, pack, signing, signatures};

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route(
            "/api/kyc/verifications",
            get(handlers::list_verifications).post(cases::create_verification),
        )
        .route("/api/kyc/verifications/:id", put(handlers::update_verification))
        .route(
            "/api/kyc/verifications/:id",
            get(case_review::get_verification),
        )
        .route(
            "/api/kyc/verifications/:id/documents",
            post(cases::add_document),
        )
        .route(
            "/api/kyc/verifications/:id/flag",
            post(case_review::flag_verification),
        )
        .route(
            "/api/kyc/verifications/:id/timeline",
            get(case_review::case_timeline),
        )
        // #3080 — a decision needs an explicit confirmation; the row-level
        // verbs keep their shape but now accept the confirmation body.
        .route("/api/kyc/verifications/:id/verify", post(handlers::verify_user))
        .route("/api/kyc/verifications/:id/reject", post(handlers::reject_user))
        .route("/api/kyc/verifications/:id/decisions", get(pack::handle_decisions))
        // #3080 — the customer's KYC pack, opened from the XRM contact.
        .route("/api/kyc/contacts/:contact_id", get(pack::handle_contact_pack))
        .route("/api/kyc/contacts/:contact_id/request", post(pack::handle_request_check))
        .route(
            "/api/kyc/signatures",
            get(signatures::list_signatures).post(signatures::create_signature),
        )
        .route("/api/kyc/signatures/:id", get(signatures::get_signature))
        .route("/api/kyc/signatures/:id/sign", post(signing::sign_document))
        .route("/api/kyc/signatures/:id/decline", post(signatures::decline_signature))
        .route(
            "/api/kyc/certificates",
            get(certificates::list_certificates).post(certificates::create_certificate),
        )
        .route("/api/kyc/certificates/:id", get(certificates::get_certificate))
        .route(
            "/api/kyc/certificates/:id/verify",
            post(certificates::verify_certificate),
        )
        .route(
            "/api/kyc/certificates/:id/revoke",
            post(certificates::revoke_certificate),
        )
        .route(
            "/api/kyc/certificates/:id/renew",
            post(certificates::renew_certificate),
        )
}
