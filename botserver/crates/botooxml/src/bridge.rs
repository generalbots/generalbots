//! Bounded pure-Rust bridge protocol for native and browser WASM renderers.
//!
//! Only the pure model/layout subset crosses this boundary. Commands carry an
//! opaque id, document revision, sequence, memory budget and an operation.
//! IME, selection, keyboard, clipboard and accessibility remain host-owned:
//! the bridge echoes the host focus unchanged. Cancellation, stale sequence
//! refusal, idempotent composition commit, undo and server-side revalidation
//! are pure functions tested in both native and WASM builds.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::text::{shape_text, FontRegistry, TextStyle};

#[path = "bridge_ops.rs"]
mod ops;
#[path = "bridge_codec.rs"]
mod codec;

pub const BRIDGE_PROTOCOL_VERSION: u32 = 1;
pub const MAX_BRIDGE_MESSAGE_BYTES: usize = 1 << 20;
pub const MAX_DOCUMENT_BYTES: usize = 1 << 20;
pub const MAX_BRIDGE_MEMORY_BYTES: usize = 8 << 20;
pub const MAX_HISTORY_ENTRIES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OpaqueId(pub [u8; 16]);

impl OpaqueId {
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn to_hex(self) -> String {
        hex_encode(&self.0)
    }

    pub fn from_hex(hex: &str) -> Result<Self, BridgeError> {
        let bytes = hex_decode(hex)?;
        if bytes.len() != 16 {
            return Err(BridgeError::InvalidOpaqueId);
        }
        let mut out = [0u8; 16];
        out.copy_from_slice(&bytes);
        Ok(Self(out))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeError {
    UnsupportedProtocol(u32),
    UnsupportedOperation,
    MalformedEncoding,
    InvalidOpaqueId,
    InvalidMemoryBudget,
    MemoryLimit { requested: usize, budget: usize },
    TooLarge,
    InvalidTextRange { start: usize, end: usize },
    NotACharBoundary { offset: usize },
    StaleSequence { expected_at_least: u64, got: u64 },
    StaleRevision { expected: u64, got: u64 },
    StaleResponse,
    NothingToUndo,
    RevalidationFailed,
    WorkerUnavailable,
}

impl BridgeError {
    pub const fn code(&self) -> &'static str {
        match self {
            BridgeError::UnsupportedProtocol(_) => "unsupported-protocol",
            BridgeError::UnsupportedOperation => "unsupported-operation",
            BridgeError::MalformedEncoding => "malformed-encoding",
            BridgeError::InvalidOpaqueId => "invalid-opaque-id",
            BridgeError::InvalidMemoryBudget => "invalid-memory-budget",
            BridgeError::MemoryLimit { .. } => "memory-limit",
            BridgeError::TooLarge => "too-large",
            BridgeError::InvalidTextRange { .. } => "invalid-text-range",
            BridgeError::NotACharBoundary { .. } => "not-a-char-boundary",
            BridgeError::StaleSequence { .. } => "stale-sequence",
            BridgeError::StaleRevision { .. } => "stale-revision",
            BridgeError::StaleResponse => "stale-response",
            BridgeError::NothingToUndo => "nothing-to-undo",
            BridgeError::RevalidationFailed => "revalidation-failed",
            BridgeError::WorkerUnavailable => "worker-unavailable",
        }
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeOperation {
    ApplyTextEdit {
        start_byte: usize,
        end_byte: usize,
        replacement: String,
        composition_id: Option<u64>,
    },
    Undo,
    Rerender,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeEnvelope {
    pub protocol_version: u32,
    pub opaque_id: OpaqueId,
    pub document_revision: u64,
    pub sequence: u64,
    pub max_memory_bytes: usize,
    pub operation: BridgeOperation,
}

impl BridgeEnvelope {
    pub fn new(
        opaque_id: OpaqueId,
        document_revision: u64,
        sequence: u64,
        operation: BridgeOperation,
    ) -> Self {
        Self {
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            opaque_id,
            document_revision,
            sequence,
            max_memory_bytes: MAX_BRIDGE_MESSAGE_BYTES,
            operation,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostFocus {
    pub node_id: u32,
    pub selection_start: usize,
    pub selection_end: usize,
    pub ime_composing: bool,
}

impl Default for HostFocus {
    fn default() -> Self {
        Self {
            node_id: 0,
            selection_start: 0,
            selection_end: 0,
            ime_composing: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStatus {
    NotSaved,
    SavedVerified { revision: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeOutcome {
    Applied { changed: bool },
    Rendered { glyph_count: usize },
    Duplicate { already_applied: bool },
    DuplicateComposition { composition_id: u64 },
    Cancelled,
    Rejected(BridgeError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeResponse {
    pub protocol_version: u32,
    pub opaque_id: OpaqueId,
    pub sequence: u64,
    pub document_revision: u64,
    pub outcome: BridgeOutcome,
    pub save_status: SaveStatus,
    pub host_focus: HostFocus,
    pub text: String,
}

impl BridgeResponse {
    pub fn rejected(
        opaque_id: OpaqueId,
        sequence: u64,
        document_revision: u64,
        error: BridgeError,
        host_focus: HostFocus,
        text: &str,
    ) -> Self {
        Self {
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            opaque_id,
            sequence,
            document_revision,
            outcome: BridgeOutcome::Rejected(error),
            save_status: SaveStatus::NotSaved,
            host_focus,
            text: text.to_string(),
        }
    }
}

pub struct BridgeEngine {
    text: String,
    revision: u64,
    history: Vec<(String, u64)>,
    last_sequence: BTreeMap<OpaqueId, u64>,
    processed: BTreeMap<(OpaqueId, u64), BridgeOutcome>,
    cancelled: BTreeSet<OpaqueId>,
    committed_compositions: BTreeSet<u64>,
}

impl BridgeEngine {
    pub fn new(text: &str, revision: u64) -> Self {
        let mut end = text.len().min(MAX_DOCUMENT_BYTES);
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        Self {
            text: text.get(..end).unwrap_or("").to_string(),
            revision,
            history: Vec::new(),
            last_sequence: BTreeMap::new(),
            processed: BTreeMap::new(),
            cancelled: BTreeSet::new(),
            committed_compositions: BTreeSet::new(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Marks an in-flight opaque command as cancelled before its response is
    /// applied. Cancellation never mutates the document.
    pub fn request_cancel(&mut self, opaque_id: OpaqueId) {
        self.cancelled.insert(opaque_id);
    }

    pub fn process(&mut self, envelope: &BridgeEnvelope, host_focus: HostFocus) -> BridgeResponse {
        if envelope.protocol_version != BRIDGE_PROTOCOL_VERSION {
            return BridgeResponse::rejected(
                envelope.opaque_id,
                envelope.sequence,
                self.revision,
                BridgeError::UnsupportedProtocol(envelope.protocol_version),
                host_focus,
                &self.text,
            );
        }
        if envelope.max_memory_bytes == 0 {
            return BridgeResponse::rejected(
                envelope.opaque_id,
                envelope.sequence,
                self.revision,
                BridgeError::InvalidMemoryBudget,
                host_focus,
                &self.text,
            );
        }
        if self.cancelled.contains(&envelope.opaque_id) {
            self.last_sequence.insert(envelope.opaque_id, envelope.sequence);
            return self.response(envelope, BridgeOutcome::Cancelled, host_focus);
        }
        if let Some(last) = self.last_sequence.get(&envelope.opaque_id) {
            if envelope.sequence < *last {
                return BridgeResponse::rejected(
                    envelope.opaque_id,
                    envelope.sequence,
                    self.revision,
                    BridgeError::StaleSequence {
                        expected_at_least: *last,
                        got: envelope.sequence,
                    },
                    host_focus,
                    &self.text,
                );
            }
        }
        if let Some(previous) = self.processed.get(&(envelope.opaque_id, envelope.sequence)).cloned() {
            let already_applied = matches!(previous, BridgeOutcome::Applied { changed: true });
            return self.response(envelope, BridgeOutcome::Duplicate { already_applied }, host_focus);
        }
        if envelope.document_revision != self.revision {
            return BridgeResponse::rejected(
                envelope.opaque_id,
                envelope.sequence,
                self.revision,
                BridgeError::StaleRevision {
                    expected: self.revision,
                    got: envelope.document_revision,
                },
                host_focus,
                &self.text,
            );
        }
        let budget = envelope.max_memory_bytes.min(MAX_BRIDGE_MEMORY_BYTES);
        let outcome = match &envelope.operation {
            BridgeOperation::ApplyTextEdit {
                start_byte,
                end_byte,
                replacement,
                composition_id,
            } => self.apply_edit(envelope, *start_byte, *end_byte, replacement, *composition_id, budget),
            BridgeOperation::Undo => self.apply_undo(envelope, budget),
            BridgeOperation::Rerender => self.render(envelope, budget),
        };
        let mut last = self.last_sequence.get(&envelope.opaque_id).copied().unwrap_or(0);
        last = last.max(envelope.sequence);
        self.last_sequence.insert(envelope.opaque_id, last);
        self.processed
            .insert((envelope.opaque_id, envelope.sequence), outcome.clone());
        self.response(envelope, outcome, host_focus)
    }

    fn apply_edit(
        &mut self,
        envelope: &BridgeEnvelope,
        start_byte: usize,
        end_byte: usize,
        replacement: &str,
        composition_id: Option<u64>,
        budget: usize,
    ) -> BridgeOutcome {
        if let Some(composition_id) = composition_id {
            if self.committed_compositions.contains(&composition_id) {
                return BridgeOutcome::DuplicateComposition { composition_id };
            }
        }
        let candidate = match apply_text_edit_to_text(&self.text, start_byte, end_byte, replacement) {
            Ok(text) => text,
            Err(error) => return BridgeOutcome::Rejected(error),
        };
        if candidate.len() > MAX_DOCUMENT_BYTES {
            return BridgeOutcome::Rejected(BridgeError::TooLarge);
        }
        let history_bytes = self
            .history
            .iter()
            .fold(0usize, |total, (text, _)| total.saturating_add(text.len()));
        let estimate = self
            .text
            .len()
            .saturating_add(replacement.len())
            .saturating_add(history_bytes)
            .saturating_add(1024);
        if estimate > budget {
            return BridgeOutcome::Rejected(BridgeError::MemoryLimit {
                requested: estimate,
                budget,
            });
        }
        if self.text == candidate {
            return BridgeOutcome::Applied { changed: false };
        }
        self.history.push((self.text.clone(), self.revision));
        if self.history.len() > MAX_HISTORY_ENTRIES {
            self.history.remove(0);
        }
        self.text = candidate;
        self.revision = envelope.document_revision.max(self.revision) + 1;
        if let Some(composition_id) = composition_id {
            self.committed_compositions.insert(composition_id);
        }
        BridgeOutcome::Applied { changed: true }
    }

    fn apply_undo(&mut self, envelope: &BridgeEnvelope, budget: usize) -> BridgeOutcome {
        let history_bytes = self
            .history
            .iter()
            .fold(0usize, |total, (text, _)| total.saturating_add(text.len()));
        let estimate = self
            .text
            .len()
            .saturating_add(history_bytes)
            .saturating_add(1024);
        if estimate > budget {
            return BridgeOutcome::Rejected(BridgeError::MemoryLimit {
                requested: estimate,
                budget,
            });
        }
        match self.history.pop() {
            Some((previous_text, _previous_revision)) => {
                self.text = previous_text;
                self.revision = envelope.document_revision.max(self.revision) + 1;
                BridgeOutcome::Applied { changed: true }
            }
            None => BridgeOutcome::Rejected(BridgeError::NothingToUndo),
        }
    }

    fn render(&self, envelope: &BridgeEnvelope, budget: usize) -> BridgeOutcome {
        let estimate = self.text.len().saturating_add(4096);
        if estimate > budget {
            return BridgeOutcome::Rejected(BridgeError::MemoryLimit {
                requested: estimate,
                budget,
            });
        }
        let registry = FontRegistry::pinned_defaults();
        let style = TextStyle::new("Helvetica", 12.0);
        match shape_text(&self.text, &style, &registry) {
            Ok(shaped) => {
                let _ = envelope.document_revision;
                BridgeOutcome::Rendered {
                    glyph_count: shaped.glyphs.len(),
                }
            }
            Err(_) => BridgeOutcome::Rejected(BridgeError::UnsupportedOperation),
        }
    }

    fn response(
        &self,
        envelope: &BridgeEnvelope,
        outcome: BridgeOutcome,
        host_focus: HostFocus,
    ) -> BridgeResponse {
        BridgeResponse {
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            opaque_id: envelope.opaque_id,
            sequence: envelope.sequence,
            document_revision: self.revision,
            outcome,
            save_status: SaveStatus::NotSaved,
            host_focus,
            text: self.text.clone(),
        }
    }
}

pub use codec::{
    decode_envelope, encode_envelope, hex_decode, hex_encode, normalize_response,
    parity_fixture_request, process_bridge_request_bytes, run_parity_fixture,
};
pub use ops::{apply_text_edit_to_text, server_revalidate_response, worker_unavailable_response};


#[cfg(test)]
#[path = "bridge_tests.rs"]
mod tests;
