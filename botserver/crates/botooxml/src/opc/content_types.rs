//! `[Content_Types].xml` defaults and overrides.

use crate::error::CoreError;
use crate::opc::normalize_part_name;
use crate::xml::XmlSourceMap;

/// OPC content-types namespace.
pub const CONTENT_TYPES_NAMESPACE: &str =
    "http://schemas.openxmlformats.org/package/2006/content-types";

/// Parsed content-type defaults and overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentTypes {
    defaults: Vec<(String, String)>,
    overrides: Vec<(String, String)>,
}

impl ContentTypes {
    /// Parses the `[Content_Types].xml` source map.
    pub fn parse(map: &XmlSourceMap) -> Result<Self, CoreError> {
        let root = map
            .element(map.root)
            .ok_or(CoreError::InvalidXml("missing content-types root"))?;
        if root.local != "Types" || root.namespace_uri.as_deref() != Some(CONTENT_TYPES_NAMESPACE) {
            return Err(CoreError::InvalidXml("invalid content-types root element"));
        }
        let mut defaults: Vec<(String, String)> = Vec::new();
        let mut overrides: Vec<(String, String)> = Vec::new();
        for &child_index in &root.children {
            let child = map
                .element(child_index)
                .ok_or(CoreError::InvalidXml("missing content-types child"))?;
            if child.namespace_uri.as_deref() != Some(CONTENT_TYPES_NAMESPACE) {
                return Err(CoreError::InvalidXml(
                    "content-types child has wrong namespace",
                ));
            }
            match child.local.as_str() {
                "Default" => {
                    let extension = attribute(child, "Extension")
                        .ok_or(CoreError::InvalidXml("Default missing Extension"))?;
                    let content_type = attribute(child, "ContentType")
                        .ok_or(CoreError::InvalidXml("Default missing ContentType"))?;
                    if extension.is_empty() || content_type.is_empty() || extension.contains('/') {
                        return Err(CoreError::InvalidXml("invalid Default entry"));
                    }
                    let extension = extension.trim_start_matches('.').to_ascii_lowercase();
                    if extension.is_empty() {
                        return Err(CoreError::InvalidXml("invalid Default extension"));
                    }
                    if defaults.iter().any(|(existing, _)| existing == &extension) {
                        return Err(CoreError::InvalidXml(
                            "duplicate content-type Default extension",
                        ));
                    }
                    defaults.push((extension, content_type.to_string()));
                }
                "Override" => {
                    let part_name = attribute(child, "PartName")
                        .ok_or(CoreError::InvalidXml("Override missing PartName"))?;
                    let content_type = attribute(child, "ContentType")
                        .ok_or(CoreError::InvalidXml("Override missing ContentType"))?;
                    if content_type.is_empty() {
                        return Err(CoreError::InvalidXml("Override with empty ContentType"));
                    }
                    let normalized = normalize_part_name(part_name)?;
                    if overrides.iter().any(|(existing, _)| existing == &normalized) {
                        return Err(CoreError::InvalidXml(
                            "duplicate content-type Override part name",
                        ));
                    }
                    overrides.push((normalized, content_type.to_string()));
                }
                _ => {
                    return Err(CoreError::InvalidXml(
                        "unexpected element in content types",
                    ))
                }
            }
        }
        Ok(Self {
            defaults,
            overrides,
        })
    }

    /// Resolves the content type of a normalized package part name.
    #[must_use]
    pub fn resolve(&self, normalized_part: &str) -> Option<&str> {
        if let Some((_, content_type)) = self
            .overrides
            .iter()
            .find(|(part, _)| part == normalized_part)
        {
            return Some(content_type);
        }
        let file_name = normalized_part.rsplit('/').next().unwrap_or(normalized_part);
        let extension = file_name.rsplit_once('.').map(|(_, extension)| extension)?;
        self.defaults
            .iter()
            .find(|(candidate, _)| candidate.as_str() == extension)
            .map(|(_, content_type)| content_type.as_str())
    }

    /// Parsed `Default` entries (lowercase extension, content type).
    #[must_use]
    pub fn defaults(&self) -> &[(String, String)] {
        &self.defaults
    }

    /// Parsed `Override` entries (normalized part, content type).
    #[must_use]
    pub fn overrides(&self) -> &[(String, String)] {
        &self.overrides
    }
}

fn attribute<'a>(
    element: &'a crate::xml::XmlElement,
    name: &str,
) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| !attribute.is_namespace_decl && attribute.namespace_uri.is_none() && attribute.local == name)
        .map(|attribute| attribute.value.as_str())
}
