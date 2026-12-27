//! Signature and certificate endpoints moved to focused modules; kept as a
//! compatibility re-export for callers of the original `documents` module.

pub use crate::certificates::{
    create_certificate, get_certificate, list_certificates, renew_certificate,
    revoke_certificate, verify_certificate, Certificate, CertificateVerification,
    CreateCertificate, RenewCertificate,
};
pub use crate::signatures::{
    create_signature, decline_signature, get_signature, list_signatures, CreateSignature,
    Signature,
};
pub use crate::signing::{sign_document, SignRequest};
