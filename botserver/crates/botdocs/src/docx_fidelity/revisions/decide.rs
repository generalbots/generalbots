//! Single accept/reject rewrite for one tracked text revision (#4830).

use botooxml::text_revision::{RevisionDecision, RevisionKind};

use super::{RevisionError, RevisionSpan};

fn delete_text_to_plain(inner: &str) -> String {
    inner
        .replace("<w:delText", "<w:t")
        .replace("</w:delText>", "</w:t>")
}

pub(super) fn rewrite_decision(
    xml: &str,
    span: &RevisionSpan,
    decision: RevisionDecision,
) -> Result<String, RevisionError> {
    if span.unsupported {
        return Err(RevisionError::UnsupportedMarkup);
    }
    if span.contains_field {
        return Err(RevisionError::ProtectedField);
    }
    if span.start >= span.end
        || span.close_start < span.content_start
        || span.end > xml.len()
        || !xml.is_char_boundary(span.start)
        || !xml.is_char_boundary(span.end)
    {
        return Err(RevisionError::InvalidSelection);
    }
    let keep_text = matches!(
        (span.kind, decision),
        (RevisionKind::Insert, RevisionDecision::Accept)
            | (RevisionKind::Delete, RevisionDecision::Reject)
    );
    let replacement = if keep_text {
        let inner = &xml[span.content_start..span.close_start];
        if span.kind == RevisionKind::Delete {
            delete_text_to_plain(inner)
        } else {
            inner.to_string()
        }
    } else {
        String::new()
    };
    let mut staged = String::with_capacity(xml.len().saturating_add(replacement.len()));
    staged.push_str(&xml[..span.start]);
    staged.push_str(&replacement);
    staged.push_str(&xml[span.end..]);
    Ok(staged)
}
