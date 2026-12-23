//! Shared resource limits enforced while streaming untrusted input.

use crate::error::CoreError;

/// Every counter used by the shared reader.
///
/// Application adapters may pass stricter values by constructing `Limits`
/// explicitly; the core never raises a caller-supplied limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Largest accepted input container/document in bytes.
    pub max_input_bytes: u64,
    /// Largest accepted ZIP member count.
    pub max_entries: usize,
    /// Largest accepted member name in bytes.
    pub max_name_bytes: usize,
    /// Largest accepted uncompressed size for one member.
    pub max_part_uncompressed_bytes: u64,
    /// Largest accepted sum of declared uncompressed sizes.
    pub max_total_uncompressed_bytes: u64,
    /// Largest allowed uncompressed/compressed ratio for large members.
    pub max_compression_ratio: u64,
    /// Largest XML element nesting depth.
    pub max_xml_depth: usize,
    /// Largest XML attribute count on one element (namespace declarations included).
    pub max_xml_attributes: usize,
    /// Largest XML node count (elements, text, CDATA, comments and PIs).
    pub max_xml_nodes: usize,
    /// Largest XML parser work budget (bytes and node operations).
    pub max_xml_work_units: u64,
    /// Largest number of splices accepted in one transaction.
    pub max_splices: usize,
    /// Largest candidate output produced by splices.
    pub max_candidate_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_entries: 4_096,
            max_name_bytes: 1_024,
            max_part_uncompressed_bytes: 64 * 1024 * 1024,
            max_total_uncompressed_bytes: 256 * 1024 * 1024,
            max_compression_ratio: 100,
            max_xml_depth: 256,
            max_xml_attributes: 256,
            max_xml_nodes: 1_000_000,
            max_xml_work_units: 64 * 1024 * 1024,
            max_splices: 10_000,
            max_candidate_bytes: 128 * 1024 * 1024,
        }
    }
}

impl Limits {
    fn check(counter: &'static str, found: u64, limit: u64) -> Result<(), CoreError> {
        if found > limit {
            Err(CoreError::Limit {
                counter,
                limit,
                found,
            })
        } else {
            Ok(())
        }
    }

    /// Validates the total input length before parsing.
    pub fn check_input_len(&self, len: usize) -> Result<(), CoreError> {
        Self::check("input_bytes", len as u64, self.max_input_bytes)
    }

    /// Validates a member count.
    pub fn check_entries(&self, count: usize) -> Result<(), CoreError> {
        Self::check("entries", count as u64, self.max_entries as u64)
    }

    /// Validates a member name length.
    pub fn check_name_len(&self, len: usize) -> Result<(), CoreError> {
        Self::check("name_bytes", len as u64, self.max_name_bytes as u64)
    }

    /// Validates one member's uncompressed length.
    pub fn check_part_uncompressed(&self, len: u64) -> Result<(), CoreError> {
        Self::check(
            "part_uncompressed_bytes",
            len,
            self.max_part_uncompressed_bytes,
        )
    }

    /// Validates the accumulated uncompressed length.
    pub fn check_total_uncompressed(&self, len: u64) -> Result<(), CoreError> {
        Self::check(
            "total_uncompressed_bytes",
            len,
            self.max_total_uncompressed_bytes,
        )
    }

    /// Validates that a compressed member cannot expand beyond the ratio cap.
    ///
    /// The ratio applies to members larger than 64 KiB so ordinary tiny XML
    /// parts are not rejected for having a high numeric ratio.
    pub fn check_compression(&self, compressed: u64, uncompressed: u64) -> Result<(), CoreError> {
        if uncompressed == 0 {
            return Ok(());
        }
        if uncompressed <= 64 * 1024 {
            return Ok(());
        }
        if self.max_compression_ratio == 0 {
            return Err(CoreError::UnsafeSize("compression ratio limit is zero"));
        }
        let allowed = compressed.saturating_mul(self.max_compression_ratio);
        if uncompressed > allowed {
            return Err(CoreError::UnsafeSize("compression ratio exceeded"));
        }
        Ok(())
    }

    /// Validates a splice count.
    pub fn check_splices(&self, count: usize) -> Result<(), CoreError> {
        Self::check("splices", count as u64, self.max_splices as u64)
    }

    /// Validates the candidate output length.
    pub fn check_candidate_len(&self, len: u64) -> Result<(), CoreError> {
        Self::check("candidate_bytes", len, self.max_candidate_bytes)
    }
}
