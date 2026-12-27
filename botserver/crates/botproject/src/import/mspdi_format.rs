//! P01 — content-based MSPDI classification.
//!
//! Project XML is standalone MSPDI XML: its root element is `Project` and,
//! when a namespace is declared, it is the Microsoft Project namespace. The
//! importer must not trust a filename or extension: a renamed XML payload or
//! an unrelated XML document is refused before any project is built.

pub(super) const MSPDI_NAMESPACE: &str = "http://schemas.microsoft.com/project";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MspdiDocument {
    pub namespace: Option<String>,
}

fn skip_markup_prefix(xml: &str) -> Result<&str, String> {
    let mut rest = xml.trim_start_matches('\u{feff}').trim_start();
    loop {
        if rest.starts_with("<?") {
            let Some(end) = rest.find("?>") else {
                return Err("unterminated XML declaration".to_string());
            };
            rest = rest[end + 2..].trim_start();
        } else if rest.starts_with("<!--") {
            let Some(end) = rest.find("-->") else {
                return Err("unterminated XML comment".to_string());
            };
            rest = rest[end + 3..].trim_start();
        } else if rest.starts_with("<!") {
            let Some(end) = rest.find('>') else {
                return Err("unterminated XML declaration".to_string());
            };
            rest = rest[end + 1..].trim_start();
        } else {
            return Ok(rest);
        }
    }
}

fn attribute_value(raw: &str, attribute: &str) -> Option<String> {
    let pattern = format!("{attribute}=");
    let mut rest = raw;
    while let Some(position) = rest.find(&pattern) {
        let before = rest[..position].chars().next_back();
        let boundary = match before {
            None => true,
            Some(character) => character.is_whitespace() || character == '<',
        };
        if !boundary {
            rest = &rest[position + pattern.len()..];
            continue;
        }
        let after = rest[position + pattern.len()..].trim_start();
        let quote = after.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let body = &after[1..];
        let end = body.find(quote)?;
        return Some(body[..end].to_string());
    }
    None
}

fn is_supported_namespace(namespace: &str) -> bool {
    let trimmed = namespace.trim();
    trimmed.is_empty()
        || trimmed == MSPDI_NAMESPACE
        || trimmed.starts_with("http://schemas.microsoft.com/project")
}

pub(super) fn validate_mspdi_document(xml: &str) -> Result<MspdiDocument, String> {
    let rest = skip_markup_prefix(xml)?;
    if !rest.starts_with('<') || rest.starts_with("</") {
        return Err("no XML root element found".to_string());
    }
    let Some(end) = rest.find('>') else {
        return Err("unterminated root element".to_string());
    };
    let raw_tag = &rest[..=end];
    let inner = raw_tag[1..raw_tag.len() - 1].trim();
    let name_part = inner
        .split(|character: char| character.is_whitespace() || character == '/')
        .next()
        .unwrap_or("");
    let local_name = name_part.split(':').next().unwrap_or(name_part);
    if local_name != "Project" {
        return Err(format!(
            "root element is <{local_name}>, expected the MSPDI <Project> root"
        ));
    }
    let namespace = if name_part.contains(':') {
        let prefix = name_part.split(':').next().unwrap_or("Project");
        attribute_value(raw_tag, &format!("xmlns:{prefix}"))
    } else {
        attribute_value(raw_tag, "xmlns")
    };
    if let Some(value) = namespace.as_deref() {
        if !is_supported_namespace(value) {
            return Err(format!(
                "namespace '{value}' is not the Microsoft Project MSPDI namespace"
            ));
        }
    }
    Ok(MspdiDocument {
        namespace: namespace.filter(|value| !value.trim().is_empty()),
    })
}

#[cfg(test)]
#[path = "mspdi_format_tests.rs"]
mod mspdi_format_tests;
