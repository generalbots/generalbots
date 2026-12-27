//! Shared native/WASM rule for replacing a UTF-16 range across adjacent
//! formatted text runs (#4845).
//!
//! The caller supplies the ordered runs with stable IDs, opaque style IDs,
//! protected markers (field, link, line break) and a UTF-16 selection in the
//! paragraph's text. The function converts the UTF-16 coordinates to checked
//! UTF-8 byte boundaries, rejects a split surrogate or stale selection, and
//! returns the ordered text fragments carrying their original style IDs:
//!
//! * the untouched prefix stays in the leading run style;
//! * the replacement text is appended to that prefix in the leading style;
//! * the untouched suffix stays in the trailing run style;
//! * every other run is returned unchanged.
//!
//! The OOXML/XML writers stay format-specific; this module only plans text.

pub const MAX_FORMATTED_RANGE_BYTES: usize = 1 << 20;
pub const MAX_FORMATTED_RANGE_RUNS: usize = 512;

/// One ordinary or protected text run of a paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedRun {
    /// Stable run identity inside the paragraph (source run ordinal).
    pub run_id: usize,
    /// Opaque style identity returned on every fragment.
    pub style_id: String,
    /// Run text in UTF-8.
    pub text: String,
    /// `a:fld` cached text: never rewritten.
    pub field: bool,
    /// Run carries a hyperlink that would cross the selection.
    pub link: bool,
    /// An `a:br` precedes this run inside the paragraph.
    pub line_break_before: bool,
}

/// One cross-run (or explicit single-run) selection replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedRangeRequest {
    pub runs: Vec<FormattedRun>,
    pub start_run: usize,
    pub end_run: usize,
    /// UTF-16 code-unit offsets in the concatenated paragraph text.
    pub start_utf16: usize,
    pub end_utf16: usize,
    pub replacement: String,
    /// Revision the editor selected against; when both revisions are present
    /// and differ the selection is stale.
    pub expected_revision: Option<u64>,
    pub current_revision: Option<u64>,
}

/// One output fragment carrying its original style identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedFragment {
    pub run_id: usize,
    pub style_id: String,
    pub text: String,
}

/// Ordered fragments and the resulting combined paragraph text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedRangeResult {
    pub fragments: Vec<FormattedFragment>,
    pub combined_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormattedRangeError {
    InvalidEncoding,
    TooLarge,
    NoRuns,
    InvalidRunId,
    NonAdjacentRuns,
    SelectionOutOfRange,
    SplitSurrogate,
    RunMismatch,
    StaleRevision,
    ProtectedField,
    ProtectedLink,
    ProtectedLineBreak,
}

impl FormattedRangeError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidEncoding => "invalid-encoding",
            Self::TooLarge => "too-large",
            Self::NoRuns => "no-runs",
            Self::InvalidRunId => "invalid-run-id",
            Self::NonAdjacentRuns => "non-adjacent-runs",
            Self::SelectionOutOfRange => "selection-out-of-range",
            Self::SplitSurrogate => "split-surrogate",
            Self::RunMismatch => "run-mismatch",
            Self::StaleRevision => "stale-revision",
            Self::ProtectedField => "protected-field",
            Self::ProtectedLink => "protected-link",
            Self::ProtectedLineBreak => "protected-line-break",
        }
    }
}

impl std::fmt::Display for FormattedRangeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}

/// Converts a UTF-16 code-unit offset into a checked UTF-8 byte boundary.
/// A position inside a surrogate pair is refused instead of rounding.
pub fn utf16_offset_to_byte(
    text: &str,
    offset: usize,
) -> Result<usize, FormattedRangeError> {
    let mut utf16 = 0usize;
    for (byte, ch) in text.char_indices() {
        if utf16 == offset {
            return Ok(byte);
        }
        let next = utf16
            .checked_add(ch.len_utf16())
            .ok_or(FormattedRangeError::TooLarge)?;
        if offset > utf16 && offset < next {
            return Err(FormattedRangeError::SplitSurrogate);
        }
        utf16 = next;
    }
    if utf16 == offset {
        Ok(text.len())
    } else {
        Err(FormattedRangeError::SelectionOutOfRange)
    }
}

/// Converts a checked UTF-8 byte boundary into a UTF-16 code-unit offset.
pub fn byte_to_utf16_offset(
    text: &str,
    byte: usize,
) -> Result<usize, FormattedRangeError> {
    let prefix = text.get(..byte).ok_or(FormattedRangeError::InvalidEncoding)?;
    Ok(prefix.encode_utf16().count())
}

/// Plans a replacement across at most two adjacent runs by stable run ID.
pub fn replace_formatted_range(
    request: &FormattedRangeRequest,
) -> Result<FormattedRangeResult, FormattedRangeError> {
    if request.runs.is_empty() {
        return Err(FormattedRangeError::NoRuns);
    }
    if request.runs.len() > MAX_FORMATTED_RANGE_RUNS {
        return Err(FormattedRangeError::TooLarge);
    }
    if let (Some(expected), Some(current)) =
        (request.expected_revision, request.current_revision)
    {
        if expected != current {
            return Err(FormattedRangeError::StaleRevision);
        }
    }
    let mut total_bytes = request.replacement.len();
    let mut combined = String::new();
    for run in &request.runs {
        total_bytes = total_bytes
            .checked_add(run.text.len())
            .ok_or(FormattedRangeError::TooLarge)?;
        if total_bytes > MAX_FORMATTED_RANGE_BYTES {
            return Err(FormattedRangeError::TooLarge);
        }
        combined.push_str(&run.text);
    }
    for (index, run) in request.runs.iter().enumerate() {
        if request.runs[..index]
            .iter()
            .any(|other| other.run_id == run.run_id)
        {
            return Err(FormattedRangeError::InvalidRunId);
        }
    }
    let start_index = request
        .runs
        .iter()
        .position(|run| run.run_id == request.start_run)
        .ok_or(FormattedRangeError::InvalidRunId)?;
    let end_index = request
        .runs
        .iter()
        .position(|run| run.run_id == request.end_run)
        .ok_or(FormattedRangeError::InvalidRunId)?;
    if end_index < start_index {
        return Err(FormattedRangeError::RunMismatch);
    }
    if end_index > start_index + 1 {
        return Err(FormattedRangeError::NonAdjacentRuns);
    }
    if request.start_utf16 > request.end_utf16 {
        return Err(FormattedRangeError::SelectionOutOfRange);
    }
    let start_byte = utf16_offset_to_byte(&combined, request.start_utf16)?;
    let end_byte = utf16_offset_to_byte(&combined, request.end_utf16)?;
    if start_byte > end_byte {
        return Err(FormattedRangeError::RunMismatch);
    }

    let mut ranges = Vec::with_capacity(request.runs.len());
    let mut cursor = 0usize;
    for run in &request.runs {
        let next = cursor + run.text.len();
        ranges.push((cursor, next));
        cursor = next;
    }
    let (start_begin, start_end) = ranges[start_index];
    let (end_begin, end_end) = ranges[end_index];
    let selected = &request.runs[start_index..=end_index];
    if selected.iter().any(|run| run.field) {
        return Err(FormattedRangeError::ProtectedField);
    }
    let crosses = end_index > start_index;
    if crosses {
        if selected.iter().any(|run| run.link) {
            return Err(FormattedRangeError::ProtectedLink);
        }
        if selected.iter().any(|run| run.line_break_before) {
            return Err(FormattedRangeError::ProtectedLineBreak);
        }
        if start_byte < start_begin || start_byte >= start_end {
            return Err(FormattedRangeError::RunMismatch);
        }
        if end_byte <= end_begin || end_byte > end_end {
            return Err(FormattedRangeError::RunMismatch);
        }
    } else {
        if start_byte < start_begin || end_byte > start_end {
            return Err(FormattedRangeError::RunMismatch);
        }
    }

    let mut fragments: Vec<FormattedFragment> = request
        .runs
        .iter()
        .map(|run| FormattedFragment {
            run_id: run.run_id,
            style_id: run.style_id.clone(),
            text: run.text.clone(),
        })
        .collect();
    if crosses {
        let leading = &request.runs[start_index];
        let trailing = &request.runs[end_index];
        let leading_text = leading
            .text
            .get(..start_byte - start_begin)
            .ok_or(FormattedRangeError::InvalidEncoding)?;
        let trailing_text = trailing
            .text
            .get(end_byte - end_begin..)
            .ok_or(FormattedRangeError::InvalidEncoding)?;
        if let Some(fragment) = fragments.get_mut(start_index) {
            fragment.text = format!("{leading_text}{}", request.replacement);
        }
        if let Some(fragment) = fragments.get_mut(end_index) {
            fragment.text = trailing_text.to_string();
        }
    } else {
        let run = &request.runs[start_index];
        let text = run.text.as_str();
        let prefix = text
            .get(..start_byte - start_begin)
            .ok_or(FormattedRangeError::InvalidEncoding)?;
        let suffix = text
            .get(end_byte - start_begin..)
            .ok_or(FormattedRangeError::InvalidEncoding)?;
        if let Some(fragment) = fragments.get_mut(start_index) {
            fragment.text = format!("{prefix}{}{suffix}", request.replacement);
        }
    }
    let mut combined_text = String::new();
    for fragment in &fragments {
        combined_text.push_str(&fragment.text);
    }
    Ok(FormattedRangeResult {
        fragments,
        combined_text,
    })
}

pub use crate::formatted_range_codec::{
    decode_formatted_range_request, encode_formatted_range_error,
    encode_formatted_range_request, encode_formatted_range_result,
    plan_formatted_range_text,
};

#[cfg(test)]
#[path = "formatted_range_tests.rs"]
mod tests;
