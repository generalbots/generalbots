//! Byte splices shared by the text patch and the structural patch (#3268).
//!
//! Every edit the preserve path writes into a slide part is a splice on the
//! original XML: `start..end` is replaced by `replacement`, and an insertion is
//! a splice whose `start` and `end` are the same offset. Nothing here parses or
//! re-serializes a part, so tags, attributes and everything the model does not
//! represent stay exactly as the author saved them.

const PX_TO_EMU: f64 = 12_700.0; // 914400 / 72
/// Guards the `as i64` conversion: no slide rectangle is ever this large.
const MAX_EMU: f64 = 1.0e12;

/// One byte splice.
pub(crate) struct Edit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
    /// Build order, so splices that land on the same offset keep the model's
    /// order (a stable sort alone would reverse consecutive insertions).
    pub seq: usize,
}

impl Edit {
    pub fn new(start: usize, end: usize, replacement: String, seq: usize) -> Self {
        Self {
            start,
            end,
            replacement,
            seq,
        }
    }

    pub fn insert(at: usize, replacement: String, seq: usize) -> Self {
        Self::new(at, at, replacement, seq)
    }
}

/// Applies splices from the end of the string backwards, so every offset stays
/// valid, and keeps model order for splices that share one position.
pub(crate) fn apply_edits(xml: &str, mut edits: Vec<Edit>) -> Result<String, String> {
    edits.sort_by(|a, b| {
        b.start
            .cmp(&a.start)
            .then(b.end.cmp(&a.end))
            .then(b.seq.cmp(&a.seq))
    });
    let mut result = xml.to_string();
    for edit in edits {
        if edit.start > edit.end || edit.end > xml.len() {
            return Err("patch offsets do not address the source slide".to_string());
        }
        result.replace_range(edit.start..edit.end, &edit.replacement);
    }
    Ok(result)
}

/// Editor pixels to EMU, or `None` when the value cannot be written.
pub(crate) fn emu_value(px: f64) -> Option<i64> {
    let value = (px * PX_TO_EMU).round();
    if value.is_finite() && value.abs() < MAX_EMU {
        Some(value as i64)
    } else {
        None
    }
}

/// A table cell holds one line of text: a line break would need a new
/// paragraph, which a cell patch does not write.
pub(crate) fn single_line(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\n' | '\r' => ' ',
            other => other,
        })
        .collect()
}
