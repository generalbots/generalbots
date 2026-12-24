//! Verification helper checks for reconstruction, untouched parts and evidence.

use super::VerificationRequest;
use crate::edit::splice::{apply_splices, Splice};
use crate::edit::target::selector_value;
use crate::error::CoreError;
use crate::format::DocumentFormat;
use crate::limits::Limits;
use crate::opc::inventory::OpcPackage;
use crate::opc::normalize_part_name;
use crate::report::{CheckStatus, VerificationCheck};
use crate::xml::XmlSourceMap;

pub(super) fn allowed_parts_are_scoped(request: &VerificationRequest) -> bool {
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

pub(super) fn reconstruct_standalone(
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

pub(super) fn verify_untouched_package(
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

pub(super) fn verify_required_values(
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

pub(super) fn verify_evidence(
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

pub(super) fn push_check(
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
