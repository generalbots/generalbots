//! Immutable byte splices with checked arithmetic, escaping and bounds.

use crate::error::CoreError;
use crate::limits::Limits;
use crate::xml::is_xml_char;

/// Context used to XML-escape a replacement exactly once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeContext {
    Text,
    Attribute,
}

/// One immutable `[start, end)` byte replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Splice {
    start: usize,
    end: usize,
    replacement: Vec<u8>,
}

impl Splice {
    /// Builds a splice from untrusted text, escaping it once for the context.
    pub fn text(
        start: usize,
        end: usize,
        value: &str,
        context: EscapeContext,
    ) -> Result<Self, CoreError> {
        let escaped = escape_xml(value, context)?;
        Ok(Self {
            start,
            end,
            replacement: escaped.into_bytes(),
        })
    }

    /// Internal constructor for verifier reconstruction of already-allowed
    /// replacement bytes. Not part of the editing API.
    pub(crate) fn raw(start: usize, end: usize, replacement: Vec<u8>) -> Self {
        Self {
            start,
            end,
            replacement,
        }
    }

    /// Half-open byte range in the source.
    #[must_use]
    pub fn range(&self) -> (usize, usize) {
        (self.start, self.end)
    }

    /// Exact replacement bytes.
    #[must_use]
    pub fn replacement(&self) -> &[u8] {
        &self.replacement
    }
}

/// Escapes XML special characters and rejects illegal XML characters.
pub fn escape_xml(value: &str, context: EscapeContext) -> Result<String, CoreError> {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if !is_xml_char(ch) {
            return Err(CoreError::InvalidSplice(
                "illegal XML character in replacement text",
            ));
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if context == EscapeContext::Attribute => out.push_str("&quot;"),
            '\'' if context == EscapeContext::Attribute => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    Ok(out)
}

/// Applies non-overlapping splices in any request order into a bounded
/// candidate. Intervening bytes and line endings are copied verbatim.
pub fn apply_splices(
    source: &[u8],
    splices: &[Splice],
    limits: &Limits,
) -> Result<Vec<u8>, CoreError> {
    limits.check_input_len(source.len())?;
    limits.check_splices(splices.len())?;
    let source_text = std::str::from_utf8(source)
        .map_err(|_| CoreError::InvalidSplice("source is not valid UTF-8"))?;

    for splice in splices {
        if splice.start > splice.end {
            return Err(CoreError::InvalidSplice("splice start exceeds end"));
        }
        validate_offset(source, source_text, splice.start)?;
        validate_offset(source, source_text, splice.end)?;
        validate_replacement(&splice.replacement)?;
    }

    let mut ordered: Vec<&Splice> = splices.iter().collect();
    ordered.sort_by_key(|splice| (splice.start, splice.end));

    let mut previous_end: Option<usize> = None;
    let mut previous_start: Option<usize> = None;
    for splice in &ordered {
        if let Some(prev_end) = previous_end {
            if splice.start < prev_end {
                return Err(CoreError::InvalidSplice("overlapping splices"));
            }
            if splice.start == prev_end
                && (splice.start == splice.end || previous_start == Some(prev_end))
            {
                return Err(CoreError::InvalidSplice(
                    "ambiguous insertion at replacement boundary",
                ));
            }
        }
        previous_end = Some(splice.end);
        previous_start = Some(splice.start);
    }

    let mut total: u64 = 0;
    let mut cursor = 0usize;
    for splice in &ordered {
        total = total
            .checked_add((splice.start - cursor) as u64)
            .ok_or(CoreError::UnsafeSize("candidate length overflow"))?;
        total = total
            .checked_add(splice.replacement.len() as u64)
            .ok_or(CoreError::UnsafeSize("candidate length overflow"))?;
        limits.check_candidate_len(total)?;
        cursor = splice.end;
    }
    total = total
        .checked_add((source.len() - cursor) as u64)
        .ok_or(CoreError::UnsafeSize("candidate length overflow"))?;
    limits.check_candidate_len(total)?;
    let total_usize = usize::try_from(total)
        .map_err(|_| CoreError::UnsafeSize("candidate length does not fit memory"))?;

    let mut candidate: Vec<u8> = Vec::with_capacity(total_usize);
    let mut cursor = 0usize;
    for splice in &ordered {
        candidate.extend_from_slice(&source[cursor..splice.start]);
        candidate.extend_from_slice(&splice.replacement);
        cursor = splice.end;
    }
    candidate.extend_from_slice(&source[cursor..]);
    Ok(candidate)
}

/// Applies splices to XML, reparses the candidate from scratch and returns the
/// rebuilt source map. Any failure discards the entire candidate.
pub fn apply_xml_splices(
    source: &[u8],
    splices: &[Splice],
    limits: &Limits,
) -> Result<(Vec<u8>, crate::xml::XmlSourceMap), CoreError> {
    let source_map = crate::xml::XmlSourceMap::parse(source, limits)?;
    let candidate = apply_splices(source_map.bytes(), splices, limits)?;
    let rebuilt = crate::xml::XmlSourceMap::parse(&candidate, limits)?;
    Ok((candidate, rebuilt))
}

fn validate_offset(source: &[u8], source_text: &str, offset: usize) -> Result<(), CoreError> {
    if offset > source.len() || !source_text.is_char_boundary(offset) {
        return Err(CoreError::InvalidSplice(
            "offset is out of bounds or inside a UTF-8 sequence",
        ));
    }
    if inside_entity(source, offset) {
        return Err(CoreError::InvalidSplice("offset is inside an entity reference"));
    }
    Ok(())
}

fn inside_entity(source: &[u8], offset: usize) -> bool {
    let start = offset.saturating_sub(64);
    let mut last_amp: Option<usize> = None;
    for (index, &byte) in source.iter().enumerate().take(offset).skip(start) {
        match byte {
            b';' => last_amp = None,
            b'&' => last_amp = Some(index),
            b'<' => last_amp = None,
            _ => {}
        }
    }
    last_amp.is_some()
}

fn validate_replacement(replacement: &[u8]) -> Result<(), CoreError> {
    let text = std::str::from_utf8(replacement)
        .map_err(|_| CoreError::InvalidSplice("replacement is not valid UTF-8"))?;
    for ch in text.chars() {
        if !is_xml_char(ch) {
            return Err(CoreError::InvalidSplice(
                "illegal XML character in replacement",
            ));
        }
    }
    Ok(())
}
