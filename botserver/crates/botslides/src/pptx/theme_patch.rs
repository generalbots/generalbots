//! Bounded surgical theme edits: change only the selected RGB attribute bytes.
use crate::ooxml::xml::{element_matches, Document, DRAWING_NS};
use botslides_core::theme::{normalized_color, validate_token, ThemeAccentEdit};

pub fn patch_theme_xml(xml: &str, token: &str, color: &str) -> Result<String, String> {
    validate_token(token).map_err(|_| "unsupported_token")?;
    let color = normalized_color(color).map_err(|_| "invalid_color")?;
    if xml.len() > 1024 * 1024 {
        return Err("theme_budget_exceeded".to_string());
    }
    let doc = Document::parse(xml).map_err(|_| "invalid_theme_xml")?;
    let schemes: Vec<_> = doc
        .elements
        .iter()
        .enumerate()
        .filter(|(_, node)| element_matches(node, "clrScheme", DRAWING_NS))
        .collect();
    if schemes.len() != 1 {
        return Err("invalid_theme_xml".to_string());
    }
    let (scheme_id, _) = schemes[0];
    let targets: Vec<_> = doc
        .elements
        .iter()
        .filter(|node| node.parent == Some(scheme_id) && element_matches(node, token, DRAWING_NS))
        .collect();
    if targets.len() != 1 || targets[0].children.len() != 1 {
        return Err("unsupported_color_representation".to_string());
    }
    let rgb = &doc.elements[targets[0].children[0]];
    if !element_matches(rgb, "srgbClr", DRAWING_NS) || !rgb.children.is_empty() {
        return Err("unsupported_color_representation".to_string());
    }
    let val = rgb
        .attrs
        .iter()
        .find(|attr| attr.local == "val" && attr.prefix.is_empty())
        .ok_or("invalid_theme_xml")?;
    normalized_color(&val.value).map_err(|_| "invalid_color")?;
    let mut out = xml.to_string();
    out.replace_range(val.value_start..val.value_end, &color[1..]);
    Ok(out)
}

/// Apply pending owning-theme edits to an already-preserved package. Call only
/// after native resolution and authorization against the stored source graph.
pub fn patch_theme_package(bytes: &[u8], edits: &[ThemeAccentEdit]) -> Result<Vec<u8>, String> {
    if edits.len() > 128 {
        return Err("theme_budget_exceeded".to_string());
    }
    let mut targets: Vec<String> = edits.iter().map(|edit| edit.theme_id.clone()).collect();
    if targets.iter().any(|part| {
        !part.starts_with("ppt/theme/") || !part.ends_with(".xml") || part.contains("..")
    }) {
        return Err("unresolved_theme_link".to_string());
    }
    for edit in edits {
        if let Some(slide) = &edit.clear_slide_override {
            if !slide.starts_with("ppt/slides/") || !slide.ends_with(".xml") || slide.contains("..")
            {
                return Err("unresolved_theme_link".to_string());
            }
            targets.push(slide.clone());
        }
    }
    targets.sort();
    targets.dedup();
    let mut seen = std::collections::BTreeSet::new();
    let out = crate::ooxml::rewrite_package(bytes, &targets, |name, content| {
        if content.len() > 1024 * 1024 {
            return Err("theme_budget_exceeded".to_string());
        }
        let mut xml = std::str::from_utf8(content)
            .map_err(|_| "invalid_theme_xml")?
            .to_string();
        for edit in edits.iter().filter(|edit| edit.theme_id == name) {
            xml = patch_theme_xml(&xml, &edit.token, &edit.color)?;
        }
        for edit in edits
            .iter()
            .filter(|edit| edit.clear_slide_override.as_deref() == Some(name))
        {
            xml = clear_slide_override(&xml, &edit.token)?;
        }
        seen.insert(name.to_string());
        Ok(Some(xml.into_bytes()))
    })?;
    if targets.iter().any(|part| !seen.contains(part)) {
        return Err("unresolved_theme_link".to_string());
    }
    Ok(out)
}

fn clear_slide_override(xml: &str, token: &str) -> Result<String, String> {
    validate_token(token).map_err(|_| "unsupported_token")?;
    let doc = Document::parse(xml).map_err(|_| "invalid_theme_xml")?;
    let mut ranges = Vec::new();
    for node in &doc.elements {
        if !element_matches(node, "srgbClr", DRAWING_NS) {
            continue;
        }
        let Some(fill) = node.parent.map(|id| &doc.elements[id]) else {
            continue;
        };
        let Some(properties) = fill.parent.map(|id| &doc.elements[id]) else {
            continue;
        };
        if !element_matches(fill, "solidFill", DRAWING_NS)
            || !element_matches(properties, "spPr", crate::ooxml::xml::PRESENTATION_NS)
        {
            continue;
        }
        if !node.children.is_empty() || fill.children.len() != 1 {
            return Err("unsupported_color_representation".to_string());
        }
        let prefix = if node.prefix.is_empty() {
            String::new()
        } else {
            format!("{}:", node.prefix)
        };
        ranges.push((
            node.start..node.end,
            format!("<{prefix}schemeClr val=\"{token}\"/>"),
        ));
    }
    if ranges.is_empty() {
        return Err("theme_override_not_found".to_string());
    }
    let mut output = xml.to_string();
    for (range, value) in ranges.into_iter().rev() {
        output.replace_range(range, &value);
    }
    Ok(output)
}

#[cfg(test)]
#[path = "theme_patch_tests.rs"]
mod tests;
