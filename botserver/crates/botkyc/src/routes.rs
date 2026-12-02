use axum::routing::{get, post, put};
use axum::Router;

use crate::{documents, handlers, pack};

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/kyc/verifications", get(handlers::list_verifications))
        .route("/api/kyc/verifications/:id", put(handlers::update_verification))
        // #3080 — a decision needs an explicit confirmation; the row-level
        // verbs keep their shape but now accept the confirmation body.
        .route("/api/kyc/verifications/:id/verify", post(handlers::verify_user))
        .route("/api/kyc/verifications/:id/reject", post(handlers::reject_user))
        .route("/api/kyc/verifications/:id/decisions", get(pack::handle_decisions))
        // #3080 — the customer's KYC pack, opened from the CRM contact.
        .route("/api/kyc/contacts/:contact_id", get(pack::handle_contact_pack))
        .route("/api/kyc/contacts/:contact_id/request", post(pack::handle_request_check))
        .route("/api/kyc/signatures", get(documents::list_signatures))
        .route("/api/kyc/signatures/:id/sign", post(documents::sign_document))
        .route("/api/kyc/certificates", get(documents::list_certificates))
        .route("/api/kyc/certificates/:id/renew", post(documents::renew_certificate))
}
