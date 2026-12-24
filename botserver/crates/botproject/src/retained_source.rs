//! P01/P08 — retain the exact uploaded Project source bytes for honest
//! original-byte download. A retained record is bound to its project,
//! organization and project revision, and stores a length/checksum so a
//! corrupt snapshot is refused instead of served as if it were the original.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// P03 — a byte-preserving edited candidate derived from the retained source.
/// It is kept beside the immutable original upload so `format=original` stays
/// exact and `format=preserved` only serves an edit when it matches the
/// current project revision.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RetainedSourceCandidate {
    pub revision: u64,
    pub byte_len: usize,
    pub checksum: String,
    #[serde(default)]
    pub bytes_base64: String,
}

impl RetainedSourceCandidate {
    pub fn from_bytes(bytes: &[u8], revision: u64) -> Self {
        Self {
            revision,
            byte_len: bytes.len(),
            checksum: source_checksum(bytes),
            bytes_base64: encode_source_bytes(bytes),
        }
    }

    pub fn decode_bytes(&self) -> Result<Vec<u8>, String> {
        let bytes = decode_source_bytes(&self.bytes_base64)?;
        if bytes.len() != self.byte_len {
            return Err("retained candidate length does not match its metadata".to_string());
        }
        if source_checksum(&bytes) != self.checksum {
            return Err("retained candidate checksum does not match its metadata".to_string());
        }
        Ok(bytes)
    }
}

/// The newest retained source view: the verified edited candidate when present,
/// otherwise the verified original upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedCurrentSource {
    pub bytes: Vec<u8>,
    pub revision: u64,
    pub edited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RetainedProjectSource {
    pub project_id: Uuid,
    pub organization_id: Uuid,
    /// Project revision at the moment the original source was imported/applied.
    pub revision: u64,
    /// Canonical source kind (`ms_project_xml`, `ms_project_mpp`, `csv`, `json`).
    pub source_kind: String,
    /// Sanitized upload filename; used verbatim for Content-Disposition.
    pub filename: String,
    pub content_type: String,
    pub byte_len: usize,
    pub checksum: String,
    #[serde(default)]
    pub bytes_base64: String,
    /// Byte-preserving edited XML candidate at `candidate.revision`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<RetainedSourceCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedSourceInput {
    pub source_kind: String,
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl RetainedProjectSource {
    pub fn from_input(
        project_id: Uuid,
        organization_id: Uuid,
        revision: u64,
        input: RetainedSourceInput,
    ) -> Self {
        Self {
            project_id,
            organization_id,
            revision,
            source_kind: input.source_kind,
            filename: input.filename,
            content_type: input.content_type,
            byte_len: input.bytes.len(),
            checksum: source_checksum(&input.bytes),
            bytes_base64: encode_source_bytes(&input.bytes),
            candidate: None,
        }
    }

    /// Decode and verify the exact original bytes. Any length or checksum
    /// mismatch is an error; the caller must refuse the download.
    pub fn decode_bytes(&self) -> Result<Vec<u8>, String> {
        let bytes = decode_source_bytes(&self.bytes_base64)?;
        if bytes.len() != self.byte_len {
            return Err("retained source length does not match its metadata".to_string());
        }
        if source_checksum(&bytes) != self.checksum {
            return Err("retained source checksum does not match its metadata".to_string());
        }
        Ok(bytes)
    }

    /// Decode and verify the byte-preserving edited candidate when one exists.
    pub fn candidate_bytes(&self) -> Result<Option<Vec<u8>>, String> {
        match &self.candidate {
            Some(candidate) => Ok(Some(candidate.decode_bytes()?)),
            None => Ok(None),
        }
    }

    /// Latest retained source view: the candidate if edited, else the original.
    pub fn current_source_snapshot(&self) -> Result<RetainedCurrentSource, String> {
        match &self.candidate {
            Some(candidate) => Ok(RetainedCurrentSource {
                bytes: candidate.decode_bytes()?,
                revision: candidate.revision,
                edited: true,
            }),
            None => Ok(RetainedCurrentSource {
                bytes: self.decode_bytes()?,
                revision: self.revision,
                edited: false,
            }),
        }
    }

    /// Return a copy with the immutable original preserved and the patched XML
    /// candidate bound to the new project revision.
    pub fn with_patched_candidate(&self, bytes: Vec<u8>, revision: u64) -> Self {
        let mut next = self.clone();
        next.candidate = Some(RetainedSourceCandidate::from_bytes(&bytes, revision));
        next
    }

    pub fn bound_to(&self, project_id: Uuid, organization_id: Uuid) -> bool {
        self.project_id == project_id && self.organization_id == organization_id
    }

    pub fn metadata_json(&self) -> serde_json::Value {
        let candidate = match &self.candidate {
            Some(candidate) => serde_json::json!({
                "available": candidate.decode_bytes().is_ok(),
                "revision": candidate.revision,
                "byte_len": candidate.byte_len,
                "checksum": candidate.checksum,
            }),
            None => serde_json::json!({ "available": false }),
        };
        serde_json::json!({
            "available": true,
            "edited": self.candidate.is_some(),
            "project_id": self.project_id,
            "revision": self.revision,
            "source_kind": self.source_kind,
            "filename": self.filename,
            "content_type": self.content_type,
            "byte_len": self.byte_len,
            "checksum": self.checksum,
            "candidate": candidate,
        })
    }
}

pub fn canonical_content_type(source_kind: &str) -> &'static str {
    match source_kind {
        "ms_project_mpp" => "application/vnd.ms-project",
        "ms_project_xml" => "application/xml",
        "csv" => "text/csv; charset=utf-8",
        "json" | "jira" | "asana" | "trello" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub fn extension_for_source_kind(source_kind: &str) -> &'static str {
    match source_kind {
        "ms_project_mpp" => "mpp",
        "ms_project_xml" => "xml",
        "csv" => "csv",
        "json" | "jira" | "asana" | "trello" => "json",
        _ => "bin",
    }
}

pub fn source_checksum(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub fn encode_source_bytes(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied();
        let third = chunk.get(2).copied();
        encoded.push(BASE64_ALPHABET[(first >> 2) as usize] as char);
        encoded.push(
            BASE64_ALPHABET[(((first & 0b11) << 4) | (second.unwrap_or(0) >> 4)) as usize] as char,
        );
        if let Some(second) = second {
            encoded.push(
                BASE64_ALPHABET[(((second & 0b1111) << 2) | (third.unwrap_or(0) >> 6)) as usize]
                    as char,
            );
        } else {
            encoded.push('=');
        }
        if let Some(third) = third {
            encoded.push(BASE64_ALPHABET[(third & 0b11_1111) as usize] as char);
        } else {
            encoded.push('=');
        }
    }
    encoded
}

pub fn decode_source_bytes(encoded: &str) -> Result<Vec<u8>, String> {
    let cleaned: Vec<u8> = encoded
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    if cleaned.len() % 4 != 0 {
        return Err("retained source base64 length is invalid".to_string());
    }
    let chunk_count = cleaned.len() / 4;
    let mut decoded = Vec::with_capacity(chunk_count * 3);
    for (index, chunk) in cleaned.chunks(4).enumerate() {
        let last = index + 1 == chunk_count;
        let padding = chunk.iter().filter(|byte| **byte == b'=').count();
        if padding > 2 || (padding > 0 && !last) {
            return Err("retained source base64 padding is invalid".to_string());
        }
        let value = |position: usize| -> Result<u8, String> {
            chunk
                .get(position)
                .and_then(|byte| base64_value(*byte))
                .ok_or_else(|| "retained source base64 contains an invalid character".to_string())
        };
        let first = value(0)?;
        let second = value(1)?;
        decoded.push((first << 2) | (second >> 4));
        if padding < 2 {
            let third = value(2)?;
            decoded.push((second << 4) | (third >> 2));
            if padding == 0 {
                let fourth = value(3)?;
                decoded.push((third << 6) | fourth);
            }
        }
        if padding > 0 {
            if chunk[3] != b'=' {
                return Err("retained source base64 padding is invalid".to_string());
            }
            if padding == 2 && chunk[2] != b'=' {
                return Err("retained source base64 padding is invalid".to_string());
            }
        }
    }
    Ok(decoded)
}

#[cfg(test)]
#[path = "retained_source_tests.rs"]
mod retained_source_tests;
