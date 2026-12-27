//! Slide-wide persisted `p:cNvPr/@id` validation (#4695).
//!
//! Successful shape or structural addressing requires one unambiguous numeric
//! id per drawing object on a slide.

/// Why a slide's persisted drawing-object identity cannot be addressed safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeIdentityIssue {
    /// A numeric `p:cNvPr/@id` occurs on more than one drawing object.
    Duplicate(u32),
    /// A `p:cNvPr` element has a missing or non-u32 persisted id.
    Malformed(String),
}

impl ShapeIdentityIssue {
    /// The legacy warning field: the duplicated id, or zero for malformed ids.
    pub fn warning_shape(&self) -> usize {
        match self {
            Self::Duplicate(id) => usize::try_from(*id).unwrap_or(usize::MAX),
            Self::Malformed(_) => 0,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Duplicate(id) => format!(
                "duplicate p:cNvPr/@id {id} is ambiguous because it appears more than once"
            ),
            Self::Malformed(detail) => format!("malformed p:cNvPr/@id: {detail}"),
        }
    }
}

/// Validates every drawing object's `p:cNvPr/@id` on one slide (shapes,
/// pictures, charts, groups, connectors and graphic frames). Duplicate ids and
/// malformed/missing persisted ids make shape or structural addressing unsafe.
pub fn shape_identity_issue(xml: &str) -> Option<ShapeIdentityIssue> {
    let document = super::xml::Document::parse(xml).ok()?;
    let mut seen = std::collections::HashSet::new();
    for element in &document.elements {
        if !super::xml::element_matches(element, "cNvPr", super::xml::PRESENTATION_NS) {
            continue;
        }
        let Some(raw) = super::xml::attr_unprefixed(element, "id")
            .or_else(|| super::xml::attr_any_local(element, "id"))
        else {
            return Some(ShapeIdentityIssue::Malformed(
                "drawing object has no id attribute".to_string(),
            ));
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() || !trimmed.chars().all(|character| character.is_ascii_digit()) {
            return Some(ShapeIdentityIssue::Malformed(format!(
                "{raw:?} is not a non-negative 32-bit integer"
            )));
        }
        let Ok(id) = trimmed.parse::<u32>() else {
            return Some(ShapeIdentityIssue::Malformed(format!(
                "{raw:?} is outside the non-negative 32-bit integer range"
            )));
        };
        if !seen.insert(id) {
            return Some(ShapeIdentityIssue::Duplicate(id));
        }
    }
    None
}

/// The first repeated numeric `p:cNvPr/@id` in a slide part, or `None` when
/// every id is unique. Kept for callers that only need the duplicate token.
pub fn duplicate_shape_id(xml: &str) -> Option<u32> {
    match shape_identity_issue(xml) {
        Some(ShapeIdentityIssue::Duplicate(id)) => Some(id),
        _ => None,
    }
}
