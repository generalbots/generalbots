//! Revision-bound typed targets resolved through the XML source map.

use crate::edit::splice::{EscapeContext, Splice};
use crate::error::CoreError;
use crate::format::DocumentFormat;
use crate::sha256::sha256;
use crate::xml::XmlSourceMap;

/// One step in a semantic element path, starting at the document root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementStep {
    pub namespace: Option<String>,
    pub local: String,
    /// `Some(i)` selects the i-th matching sibling (zero based). `None`
    /// requires exactly one matching sibling.
    pub occurrence: Option<usize>,
}

/// Typed target selector; no raw offsets cross the API boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetSelector {
    Text {
        path: Vec<ElementStep>,
        text_index: usize,
    },
    Attribute {
        path: Vec<ElementStep>,
        namespace: Option<String>,
        local: String,
    },
}

/// Revision-bound edit operation with expected semantic value and context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditOperation {
    pub format: DocumentFormat,
    /// SHA-256 of the source revision this operation was authored against.
    pub revision: [u8; 32],
    pub selector: TargetSelector,
    pub expected_original: String,
    pub replacement: String,
    /// Optional caller context (paragraph/sheet/slide identifiers); never
    /// used as a global text-search fallback.
    pub context: Vec<String>,
}

/// Resolves an operation to exactly one splice against the current source.
pub fn resolve_operation(
    map: &XmlSourceMap,
    operation: &EditOperation,
    document_format: DocumentFormat,
) -> Result<Splice, CoreError> {
    if operation.format != document_format {
        return Err(CoreError::CrossAppOperation(
            "operation format does not match document format",
        ));
    }
    if sha256(map.bytes()) != operation.revision {
        return Err(CoreError::StaleRevision);
    }
    match &operation.selector {
        TargetSelector::Text { path, text_index } => {
            let element_index = resolve_path(map, path)?;
            let element = map
                .element(element_index)
                .ok_or(CoreError::InvalidTarget("element disappeared"))?;
            let text_index = *element
                .text_nodes
                .get(*text_index)
                .ok_or(CoreError::InvalidTarget("text node index out of range"))?;
            let node = map
                .text(text_index)
                .ok_or(CoreError::InvalidTarget("unknown text node"))?;
            if node.value != operation.expected_original {
                return Err(CoreError::StaleValue(
                    "resolved text differs from expected original",
                ));
            }
            Splice::text(
                node.start,
                node.end,
                &operation.replacement,
                EscapeContext::Text,
            )
        }
        TargetSelector::Attribute {
            path,
            namespace,
            local,
        } => {
            let element_index = resolve_path(map, path)?;
            let element = map
                .element(element_index)
                .ok_or(CoreError::InvalidTarget("element disappeared"))?;
            let mut matches = element.attributes.iter().filter(|attribute| {
                !attribute.is_namespace_decl
                    && attribute.local == *local
                    && attribute.namespace_uri.as_deref() == namespace.as_deref()
            });
            let attribute = matches
                .next()
                .ok_or(CoreError::InvalidTarget("attribute not found"))?;
            if matches.next().is_some() {
                return Err(CoreError::AmbiguousTarget(
                    "attribute selector matches more than one attribute",
                ));
            }
            if attribute.value != operation.expected_original {
                return Err(CoreError::StaleValue(
                    "resolved attribute differs from expected original",
                ));
            }
            Splice::text(
                attribute.raw_value_start,
                attribute.raw_value_end,
                &operation.replacement,
                EscapeContext::Attribute,
            )
        }
    }
}

/// Reads the current semantic value for a selector (used by verification).
pub fn selector_value(
    map: &XmlSourceMap,
    selector: &TargetSelector,
) -> Result<String, CoreError> {
    match selector {
        TargetSelector::Text { path, text_index } => {
            let element_index = resolve_path(map, path)?;
            let element = map
                .element(element_index)
                .ok_or(CoreError::InvalidTarget("element disappeared"))?;
            let text_index = *element
                .text_nodes
                .get(*text_index)
                .ok_or(CoreError::InvalidTarget("text node index out of range"))?;
            let node = map
                .text(text_index)
                .ok_or(CoreError::InvalidTarget("unknown text node"))?;
            Ok(node.value.clone())
        }
        TargetSelector::Attribute {
            path,
            namespace,
            local,
        } => {
            let element_index = resolve_path(map, path)?;
            let element = map
                .element(element_index)
                .ok_or(CoreError::InvalidTarget("element disappeared"))?;
            let mut matches = element.attributes.iter().filter(|attribute| {
                !attribute.is_namespace_decl
                    && attribute.local == *local
                    && attribute.namespace_uri.as_deref() == namespace.as_deref()
            });
            let attribute = matches
                .next()
                .ok_or(CoreError::InvalidTarget("attribute not found"))?;
            if matches.next().is_some() {
                return Err(CoreError::AmbiguousTarget(
                    "attribute selector matches more than one attribute",
                ));
            }
            Ok(attribute.value.clone())
        }
    }
}

fn resolve_path(map: &XmlSourceMap, path: &[ElementStep]) -> Result<usize, CoreError> {
    let first = path
        .first()
        .ok_or(CoreError::InvalidTarget("empty element path"))?;
    let root = map
        .element(map.root)
        .ok_or(CoreError::InvalidTarget("missing root element"))?;
    if !step_matches(root, first) {
        return Err(CoreError::InvalidTarget(
            "first path step does not match the root element",
        ));
    }
    if let Some(occurrence) = first.occurrence {
        if occurrence != 0 {
            return Err(CoreError::InvalidTarget(
                "root occurrence must be zero or omitted",
            ));
        }
    }
    let mut current = map.root;
    for step in &path[1..] {
        let element = map
            .element(current)
            .ok_or(CoreError::InvalidTarget("unknown parent element"))?;
        let matches: Vec<usize> = element
            .children
            .iter()
            .copied()
            .filter(|child| {
                map.element(*child)
                    .is_some_and(|candidate| step_matches(candidate, step))
            })
            .collect();
        current = match step.occurrence {
            Some(index) => *matches
                .get(index)
                .ok_or(CoreError::InvalidTarget("element occurrence out of range"))?,
            None => {
                if matches.len() != 1 {
                    return Err(CoreError::AmbiguousTarget(
                        "element path does not match exactly one element",
                    ));
                }
                matches[0]
            }
        };
    }
    Ok(current)
}

fn step_matches(element: &crate::xml::XmlElement, step: &ElementStep) -> bool {
    element.local == step.local && element.namespace_uri.as_deref() == step.namespace.as_deref()
}
