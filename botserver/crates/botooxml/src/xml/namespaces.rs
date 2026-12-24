//! XML namespace stack and qualified-name validation.

use crate::error::CoreError;

/// The predefined `xml` namespace URI.
pub const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
/// The `xmlns` declaration namespace URI.
pub const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";

/// A scoped set of prefix bindings. `None` is the default namespace.
#[derive(Debug, Clone, Default)]
pub struct NamespaceStack {
    scopes: Vec<Vec<(Option<String>, String)>>,
}

impl NamespaceStack {
    /// Creates an empty stack.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes the declarations found on one start tag.
    ///
    /// Duplicate declarations in the same tag, rebinding `xml`, declaring
    /// `xmlns`, binding the `xmlns` namespace URI, and undeclaring a prefixed
    /// binding are rejected.
    pub fn push(&mut self, declarations: &[(Option<String>, String)]) -> Result<(), CoreError> {
        let mut scope: Vec<(Option<String>, String)> = Vec::with_capacity(declarations.len());
        for (prefix, uri) in declarations {
            if scope.iter().any(|(existing, _)| existing == prefix) {
                return Err(CoreError::InvalidXml(
                    "duplicate namespace declaration on one element",
                ));
            }
            if let Some(name) = prefix {
                if name.is_empty() {
                    return Err(CoreError::InvalidXml("empty namespace prefix"));
                }
                if name == "xmlns" {
                    return Err(CoreError::InvalidXml("xmlns prefix cannot be declared"));
                }
                if name == "xml" && uri != XML_NAMESPACE {
                    return Err(CoreError::InvalidXml(
                        "xml prefix must bind to the XML namespace",
                    ));
                }
                if uri.is_empty() {
                    return Err(CoreError::InvalidXml(
                        "prefixed namespace binding cannot be empty",
                    ));
                }
            }
            if uri == XMLNS_NAMESPACE {
                return Err(CoreError::InvalidXml(
                    "XMLNS namespace URI cannot be bound",
                ));
            }
            scope.push((prefix.clone(), uri.clone()));
        }
        self.scopes.push(scope);
        Ok(())
    }

    /// True when no element scope is open.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scopes.is_empty()
    }

    /// Pops the most recent element scope.
    pub fn pop(&mut self) -> Result<(), CoreError> {
        if self.scopes.pop().is_none() {
            return Err(CoreError::InvalidXml("namespace stack underflow"));
        }
        Ok(())
    }

    /// Resolves an element prefix (using the default namespace when absent).
    pub fn resolve_element(&self, prefix: Option<&str>) -> Result<Option<String>, CoreError> {
        match prefix {
            Some("xml") => Ok(Some(XML_NAMESPACE.to_string())),
            Some("xmlns") => Err(CoreError::InvalidXml(
                "xmlns prefix cannot name an element",
            )),
            Some(name) => self
                .lookup(Some(name))
                .ok_or(CoreError::InvalidXml("undeclared namespace prefix"))
                .map(Some),
            None => match self.lookup(None) {
                Some(uri) if !uri.is_empty() => Ok(Some(uri)),
                _ => Ok(None),
            },
        }
    }

    /// Resolves an attribute prefix. An unprefixed attribute has no namespace.
    pub fn resolve_attribute(&self, prefix: Option<&str>) -> Result<Option<String>, CoreError> {
        match prefix {
            None => Ok(None),
            Some("xml") => Ok(Some(XML_NAMESPACE.to_string())),
            Some("xmlns") => Ok(Some(XMLNS_NAMESPACE.to_string())),
            Some(name) => self
                .lookup(Some(name))
                .ok_or(CoreError::InvalidXml("undeclared namespace prefix"))
                .map(Some),
        }
    }

    fn lookup(&self, prefix: Option<&str>) -> Option<String> {
        for scope in self.scopes.iter().rev() {
            for (bound, uri) in scope.iter().rev() {
                if bound.as_deref() == prefix {
                    return Some(uri.clone());
                }
            }
        }
        None
    }
}

/// True for a legal XML name start character (ASCII subset plus non-ASCII).
#[must_use]
pub fn is_name_start(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphabetic() || (ch as u32) >= 0x80
}

/// True for a legal XML name character (ASCII subset plus non-ASCII).
#[must_use]
pub fn is_name_char(ch: char) -> bool {
    is_name_start(ch) || ch.is_ascii_digit() || ch == '-' || ch == '.'
}

/// Validates a qualified name and splits it into `(prefix, local)`.
pub fn validate_qname(name: &str) -> Result<(Option<&str>, &str), CoreError> {
    if name.is_empty() {
        return Err(CoreError::InvalidXml("empty qualified name"));
    }
    let mut parts = name.split(':');
    let first = parts
        .next()
        .ok_or(CoreError::InvalidXml("empty qualified name"))?;
    let second = parts.next();
    if parts.next().is_some() {
        return Err(CoreError::InvalidXml("multiple colons in qualified name"));
    }
    let (prefix, local) = match second {
        Some(local) => (Some(first), local),
        None => (None, first),
    };
    if prefix == Some("") || local.is_empty() {
        return Err(CoreError::InvalidXml("empty qualified name part"));
    }
    for segment in [prefix, Some(local)].into_iter().flatten() {
        let mut chars = segment.chars();
        let Some(start) = chars.next() else {
            return Err(CoreError::InvalidXml("empty qualified name part"));
        };
        if !is_name_start(start) {
            return Err(CoreError::InvalidXml("invalid name start character"));
        }
        if !chars.all(is_name_char) {
            return Err(CoreError::InvalidXml("invalid name character"));
        }
    }
    Ok((prefix, local))
}
