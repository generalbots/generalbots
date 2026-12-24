//! Candidate verification: reopen independently, reconstruct allowed edits,
//! check intended values, identity bindings and required evidence.

use crate::edit::target::TargetSelector;
use crate::error::CoreError;
use crate::format::{DocumentFormat, EnvelopeKind};
use crate::input::detect_envelope;
use crate::limits::Limits;
use crate::opc::inventory::OpcPackage;
use crate::opc::relationships::verify_external_targets;
use crate::report::{CheckStatus, EvidenceItem, VerificationCheck, VerificationReport};
use crate::sha256::sha256;
use crate::xml::XmlSourceMap;

#[path = "verify_checks.rs"]
mod checks;

use self::checks::{
    allowed_parts_are_scoped, push_check, reconstruct_standalone, verify_evidence,
    verify_required_values, verify_untouched_package,
};

/// Semantic effect kinds in the allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectKind {
    ReplaceText,
    ReplaceAttribute,
    ReplacePartBytes,
}

impl EffectKind {
    /// Stable label used in reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReplaceText => "replace_text",
            Self::ReplaceAttribute => "replace_attribute",
            Self::ReplacePartBytes => "replace_part_bytes",
        }
    }
}

/// Semantic effect attached to one allowed byte-range change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticEffect {
    pub kind: EffectKind,
    pub target: String,
}

/// One allowlisted byte-range change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedChange {
    /// `None` for standalone XML; `Some(part)` for an OPC part.
    pub part: Option<String>,
    pub start: usize,
    pub end: usize,
    pub replacement: Vec<u8>,
    pub effect: SemanticEffect,
}

/// Expected semantic value that must be present in the reopened candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredValue {
    pub part: Option<String>,
    pub selector: TargetSelector,
    pub expected: String,
}

/// Everything needed to verify a candidate before storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationRequest {
    pub format: DocumentFormat,
    /// SHA-256 of the original bytes (identity binding).
    pub original_sha256: [u8; 32],
    pub allowed_changes: Vec<AllowedChange>,
    pub required_values: Vec<RequiredValue>,
    pub required_evidence: Vec<String>,
    pub evidence: Vec<EvidenceItem>,
}

/// Freshly reopened candidate returned with the report.
#[derive(Debug, Clone)]
pub enum ReopenedCandidate {
    Xml(Box<XmlSourceMap>),
    Opc(Box<OpcPackage>),
}

/// Verification report plus the independent cold reopen handle.
#[derive(Debug, Clone)]
pub struct VerificationOutcome {
    pub report: VerificationReport,
    pub reopened: Option<ReopenedCandidate>,
}

impl VerificationOutcome {
    /// Denies storage unless every required check passed.
    pub fn require_verified(&self) -> Result<(), CoreError> {
        self.report.require_verified()
    }
}

/// Reopens candidate bytes with a fresh reader and produces a report.
#[must_use]
pub fn verify_candidate(
    request: &VerificationRequest,
    original: &[u8],
    candidate: &[u8],
    limits: &Limits,
) -> VerificationOutcome {
    let mut checks: Vec<VerificationCheck> = Vec::new();
    let mut optional_unverified: Vec<String> = Vec::new();
    let mut reopened: Option<ReopenedCandidate> = None;

    let identity_ok = sha256(original) == request.original_sha256;
    push_check(
        &mut checks,
        "identity_binding",
        true,
        if identity_ok {
            CheckStatus::Passed
        } else {
            CheckStatus::Failed
        },
        if identity_ok {
            "original bytes match the expected SHA-256".to_string()
        } else {
            "original bytes do not match the identity binding".to_string()
        },
    );

    let mut candidate_xml: Option<XmlSourceMap> = None;
    let mut candidate_pkg: Option<OpcPackage> = None;
    let mut original_pkg: Option<OpcPackage> = None;

    match request.format {
        DocumentFormat::Xml => {
            let detected = detect_envelope(candidate);
            if detected != EnvelopeKind::Xml {
                push_check(
                    &mut checks,
                    "cold_reopen",
                    true,
                    CheckStatus::Failed,
                    format!("candidate envelope is {}, expected xml", detected.as_str()),
                );
            } else {
                match XmlSourceMap::parse(candidate, limits) {
                    Ok(map) => {
                        candidate_xml = Some(map.clone());
                        reopened = Some(ReopenedCandidate::Xml(Box::new(map)));
                        push_check(
                            &mut checks,
                            "cold_reopen",
                            true,
                            CheckStatus::Passed,
                            "candidate XML reopened from fresh bytes".to_string(),
                        );
                    }
                    Err(error) => push_check(
                        &mut checks,
                        "cold_reopen",
                        true,
                        CheckStatus::Failed,
                        format!("candidate XML failed to reopen: {}", error.code()),
                    ),
                }
            }
        }
        DocumentFormat::Docx | DocumentFormat::Xlsx | DocumentFormat::Pptx => {
            let detected = detect_envelope(candidate);
            if detected != EnvelopeKind::OpcZip {
                push_check(
                    &mut checks,
                    "cold_reopen",
                    true,
                    CheckStatus::Failed,
                    format!("candidate envelope is {}, expected opc_zip", detected.as_str()),
                );
            } else {
                match OpcPackage::parse(candidate.to_vec(), limits) {
                    Ok(package) => {
                        let format_ok = package.document_format == request.format;
                        let profile_ok = package.preservation_allowed();
                        push_check(
                            &mut checks,
                            "cold_reopen",
                            true,
                            if format_ok {
                                CheckStatus::Passed
                            } else {
                                CheckStatus::Failed
                            },
                            if format_ok {
                                "candidate OPC package reopened at the expected format".to_string()
                            } else {
                                format!(
                                    "candidate format {} does not match {}",
                                    package.document_format.as_str(),
                                    request.format.as_str()
                                )
                            },
                        );
                        push_check(
                            &mut checks,
                            "opc_profile",
                            true,
                            if profile_ok {
                                CheckStatus::Passed
                            } else {
                                CheckStatus::Failed
                            },
                            format!("package profile is {}", package.profile.label()),
                        );
                        candidate_pkg = Some(package.clone());
                        reopened = Some(ReopenedCandidate::Opc(Box::new(package)));
                    }
                    Err(error) => push_check(
                        &mut checks,
                        "cold_reopen",
                        true,
                        CheckStatus::Failed,
                        format!("candidate OPC package failed to reopen: {}", error.code()),
                    ),
                }
                if let Ok(package) = OpcPackage::parse(original.to_vec(), limits) {
                    original_pkg = Some(package);
                }
            }
        }
    }

    let part_scoping_ok = allowed_parts_are_scoped(request);
    push_check(
        &mut checks,
        "effect_allowlist",
        true,
        if part_scoping_ok {
            CheckStatus::Passed
        } else {
            CheckStatus::Failed
        },
        if part_scoping_ok {
            format!("{} allowed change(s) are scoped to the envelope", request.allowed_changes.len())
        } else {
            "allowed change or required value part does not match the envelope".to_string()
        },
    );

    let mut expected_match = false;
    let mut expected_detail = String::new();
    match request.format {
        DocumentFormat::Xml => match reconstruct_standalone(request, original, limits) {
            Ok(expected) => {
                expected_match = expected.as_slice() == candidate;
                expected_detail = if expected_match {
                    "candidate equals the allowlisted edits over original bytes".to_string()
                } else {
                    "candidate differs from the allowlisted edits or has extra edits".to_string()
                };
            }
            Err(error) => {
                expected_detail = format!("allowed standalone edits are invalid: {}", error.code());
            }
        },
        DocumentFormat::Docx | DocumentFormat::Xlsx | DocumentFormat::Pptx => {
            match (&original_pkg, &candidate_pkg) {
                (Some(original_pkg), Some(candidate_pkg)) => {
                    match verify_untouched_package(request, original_pkg, candidate_pkg, limits) {
                        Ok(detail) => {
                            expected_match = true;
                            expected_detail = detail;
                        }
                        Err(error) => {
                            expected_detail =
                                format!("package edits failed verification: {}", error.code());
                        }
                    }
                    let identity_ok = original_pkg.main_part == candidate_pkg.main_part
                        && original_pkg.document_format == candidate_pkg.document_format
                        && original_pkg.content_types == candidate_pkg.content_types
                        && verify_external_targets(
                            &original_pkg.relationships,
                            &candidate_pkg.relationships,
                        )
                        .is_ok();
                    push_check(
                        &mut checks,
                        "opc_identity_bindings",
                        true,
                        if identity_ok {
                            CheckStatus::Passed
                        } else {
                            CheckStatus::Failed
                        },
                        if identity_ok {
                            "main part, content types and external relationships unchanged"
                                .to_string()
                        } else {
                            "main part, content types or external relationships changed"
                                .to_string()
                        },
                    );
                }
                _ => {
                    expected_detail =
                        "original or candidate package could not be reopened for comparison"
                            .to_string();
                }
            }
        }
    }
    push_check(
        &mut checks,
        "intended_byte_ranges",
        true,
        if expected_match {
            CheckStatus::Passed
        } else {
            CheckStatus::Failed
        },
        expected_detail,
    );

    verify_required_values(
        request,
        candidate_xml.as_ref(),
        candidate_pkg.as_ref(),
        limits,
        &mut checks,
    );

    verify_evidence(request, &mut checks, &mut optional_unverified);

    let report = VerificationReport::new(checks, optional_unverified);
    VerificationOutcome { report, reopened }
}

/// Runs verification and denies storage on any failed required check.
pub fn verify_and_require(
    request: &VerificationRequest,
    original: &[u8],
    candidate: &[u8],
    limits: &Limits,
) -> Result<VerificationOutcome, CoreError> {
    let outcome = verify_candidate(request, original, candidate, limits);
    outcome.require_verified()?;
    Ok(outcome)
}
