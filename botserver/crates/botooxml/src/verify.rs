//! Candidate verification: reopen independently, reconstruct allowed edits,
//! check intended values, identity bindings and required evidence.

use crate::edit::splice::{apply_splices, Splice};
use crate::edit::target::{selector_value, TargetSelector};
use crate::error::CoreError;
use crate::format::{DocumentFormat, EnvelopeKind};
use crate::input::detect_envelope;
use crate::limits::Limits;
use crate::opc::inventory::OpcPackage;
use crate::opc::normalize_part_name;
use crate::opc::relationships::verify_external_targets;
use crate::report::{CheckStatus, EvidenceItem, VerificationCheck, VerificationReport};
use crate::sha256::sha256;
use crate::xml::XmlSourceMap;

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

fn allowed_parts_are_scoped(request: &VerificationRequest) -> bool {
    let is_xml = request.format == DocumentFormat::Xml;
    let changes_ok = request
        .allowed_changes
        .iter()
        .all(|change| change.part.is_none() == is_xml);
    let values_ok = request
        .required_values
        .iter()
        .all(|value| value.part.is_none() == is_xml);
    changes_ok && values_ok
}

fn reconstruct_standalone(
    request: &VerificationRequest,
    original: &[u8],
    limits: &Limits,
) -> Result<Vec<u8>, CoreError> {
    let mut splices: Vec<Splice> = Vec::with_capacity(request.allowed_changes.len());
    for change in &request.allowed_changes {
        if change.part.is_some() {
            return Err(CoreError::InvalidSplice(
                "package change in standalone XML request",
            ));
        }
        splices.push(Splice::raw(
            change.start,
            change.end,
            change.replacement.clone(),
        ));
    }
    apply_splices(original, &splices, limits)
}

fn verify_untouched_package(
    request: &VerificationRequest,
    original: &OpcPackage,
    candidate: &OpcPackage,
    limits: &Limits,
) -> Result<String, CoreError> {
    if original.members.len() != candidate.members.len() {
        return Err(CoreError::Verification("package member count changed"));
    }
    let mut changed_parts: Vec<String> = Vec::new();
    for change in &request.allowed_changes {
        let part = change
            .part
            .as_deref()
            .ok_or(CoreError::Verification("missing part for package change"))?;
        let normalized = normalize_part_name(part)?;
        if !changed_parts.contains(&normalized) {
            changed_parts.push(normalized);
        }
    }
    for (original_member, candidate_member) in
        original.members.iter().zip(candidate.members.iter())
    {
        if original_member.normalized_name != candidate_member.normalized_name
            || original_member.order != candidate_member.order
        {
            return Err(CoreError::Verification("package member order or names changed"));
        }
        if changed_parts.contains(&original_member.normalized_name) {
            continue;
        }
        if original_member.raw_sha256 != candidate_member.raw_sha256
            || original_member.compression != candidate_member.compression
            || original_member.compression_method != candidate_member.compression_method
            || original_member.crc32 != candidate_member.crc32
            || original_member.compressed_size != candidate_member.compressed_size
            || original_member.uncompressed_size != candidate_member.uncompressed_size
        {
            return Err(CoreError::Verification(
                "untouched package member bytes or metadata changed",
            ));
        }
    }
    if request.allowed_changes.is_empty() && original.bytes() != candidate.bytes() {
        return Err(CoreError::Verification(
            "no-op package candidate changed container bytes",
        ));
    }
    for part in &changed_parts {
        let original_bytes = original
            .read_normalized_part(part, limits)?
            .ok_or(CoreError::Verification("allowed part missing from original"))?;
        let candidate_bytes = candidate
            .read_normalized_part(part, limits)?
            .ok_or(CoreError::Verification("allowed part missing from candidate"))?;
        let mut splices: Vec<Splice> = Vec::new();
        for change in &request.allowed_changes {
            let change_part = change
                .part
                .as_deref()
                .ok_or(CoreError::Verification("missing part for package change"))?;
            let change_part = normalize_part_name(change_part)?;
            if change_part.as_str() == part.as_str() {
                splices.push(Splice::raw(
                    change.start,
                    change.end,
                    change.replacement.clone(),
                ));
            }
        }
        let expected = apply_splices(&original_bytes, &splices, limits)?;
        if expected != candidate_bytes {
            return Err(CoreError::Verification(
                "changed part has extra or missing bytes",
            ));
        }
    }
    Ok(format!(
        "{} changed part(s); untouched members preserved raw",
        changed_parts.len()
    ))
}

fn verify_required_values(
    request: &VerificationRequest,
    candidate_xml: Option<&XmlSourceMap>,
    candidate_pkg: Option<&OpcPackage>,
    limits: &Limits,
    checks: &mut Vec<VerificationCheck>,
) {
    for (index, required) in request.required_values.iter().enumerate() {
        let name = format!("intended_value[{index}]");
        let value_result: Result<String, CoreError> = match &required.part {
            None => match candidate_xml {
                Some(map) => selector_value(map, &required.selector),
                None => Err(CoreError::InvalidTarget(
                    "standalone required value has no XML candidate",
                )),
            },
            Some(part) => match candidate_pkg {
                Some(package) => match normalize_part_name(part) {
                    Ok(normalized) => match package.read_xml_part(&normalized, limits) {
                        Ok(Some(map)) => selector_value(&map, &required.selector),
                        Ok(None) => Err(CoreError::InvalidTarget("required part not found")),
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                },
                None => Err(CoreError::InvalidTarget(
                    "package required value has no OPC candidate",
                )),
            },
        };
        match value_result {
            Ok(actual) if actual == required.expected => push_check(
                checks,
                &name,
                true,
                CheckStatus::Passed,
                "intended semantic value verified".to_string(),
            ),
            Ok(_) => push_check(
                checks,
                &name,
                true,
                CheckStatus::Failed,
                "intended semantic value is not present".to_string(),
            ),
            Err(error) => push_check(
                checks,
                &name,
                true,
                CheckStatus::Failed,
                format!("intended semantic value could not be resolved: {}", error.code()),
            ),
        }
    }
}

fn verify_evidence(
    request: &VerificationRequest,
    checks: &mut Vec<VerificationCheck>,
    optional_unverified: &mut Vec<String>,
) {
    let mut present: Vec<&str> = Vec::new();
    for item in &request.evidence {
        present.push(item.name.as_str());
        let required = item.required || request.required_evidence.contains(&item.name);
        if !required && item.status == CheckStatus::Unverified {
            optional_unverified.push(item.name.clone());
        }
        push_check(
            checks,
            &format!("evidence:{}", item.name),
            required,
            item.status,
            item.detail.clone(),
        );
    }
    for required_name in &request.required_evidence {
        if !present.contains(&required_name.as_str()) {
            push_check(
                checks,
                &format!("evidence:{required_name}"),
                true,
                CheckStatus::Failed,
                "required evidence was not supplied".to_string(),
            );
        }
    }
}

fn push_check(
    checks: &mut Vec<VerificationCheck>,
    name: &str,
    required: bool,
    status: CheckStatus,
    detail: String,
) {
    checks.push(VerificationCheck {
        name: name.to_string(),
        required,
        status,
        detail,
    });
}
