//! OOXML run-property toggle parsing shared by the field and source models.

use super::qualified;
use crate::docx_fidelity::rich::CharStyle;
use crate::math_omml_scan::{next_tag, tag_attr};

/// Explicit state of one OOXML toggle property such as `<w:b>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToggleState {
    /// The property element is absent; the value is inherited from styles.
    #[default]
    Missing,
    /// The property is explicitly enabled (`<w:b/>`, `<w:b w:val="1"/>`).
    On,
    /// The property is explicitly disabled (`<w:b w:val="0"/>`).
    Off,
}

impl ToggleState {
    /// Parses one toggle element body, distinguishing off from a missing element.
    pub fn from_tag_body(tag_body: &str) -> Self {
        match tag_attr(tag_body, "w:val") {
            Some(value) => {
                if matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "0" | "false" | "off" | "none"
                ) {
                    ToggleState::Off
                } else {
                    ToggleState::On
                }
            }
            None => ToggleState::On,
        }
    }

    /// Applies an explicit toggle over an inherited value.
    pub fn apply(self, inherited: bool) -> bool {
        match self {
            ToggleState::Missing => inherited,
            ToggleState::On => true,
            ToggleState::Off => false,
        }
    }
}

/// Returns the direct child toggle state of one `rPr` property, refusing
/// duplicate/conflicting property elements and unknown revision markup.
pub(crate) fn rpr_toggle_state(rpr: &str, property: &str) -> Result<ToggleState, String> {
    let local_property = property
        .rsplit_once(':')
        .map(|(_, local)| local)
        .unwrap_or(property);
    let mut state = ToggleState::Missing;
    let mut seen = false;
    let mut depth = 0usize;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if tag.closing {
            depth = depth.saturating_sub(1);
            continue;
        }
        if depth == 1 && tag.local == local_property {
            let next = ToggleState::from_tag_body(tag.body);
            if seen {
                return Err(format!("duplicate {property} property in rPr"));
            }
            seen = true;
            state = next;
        }
        if !tag.self_closing {
            depth += 1;
        }
    }
    Ok(state)
}

/// Rejects revision-history markup that a simple formatting toggle must not
/// silently rewrite (`w:rPrChange`, `w:pPrChange`, ...).
pub(crate) fn rpr_has_unsupported_revision(rpr: &str) -> bool {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if !tag.closing
            && (tag.local == "rPrChange"
                || tag.local == "pPrChange"
                || tag.local.ends_with("PrChange")
                || matches!(tag.local, "ins" | "del" | "moveFrom" | "moveTo"))
        {
            return true;
        }
    }
    false
}

/// Validates direct run properties before a formatting toggle touches them.
pub(crate) fn validate_rpr_toggles(rpr: &str) -> Result<(), String> {
    if rpr_has_unsupported_revision(rpr) {
        return Err("unsupported revision markup in rPr".to_string());
    }
    for property in ["w:b", "w:i", "w:u"] {
        rpr_toggle_state(rpr, property)?;
    }
    Ok(())
}

pub(crate) fn toggle_on(tag_body: &str) -> bool {
    ToggleState::from_tag_body(tag_body) != ToggleState::Off
}

pub(crate) fn parse_rpr_properties(rpr: &str) -> (CharStyle, bool) {
    let mut style = CharStyle::default();
    let mut hidden = false;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        let name = qualified(tag.body);
        if name == "w:rPr" {
            continue;
        }
        match name {
            "w:b" => style.bold = toggle_on(tag.body),
            "w:i" => style.italic = toggle_on(tag.body),
            "w:u" => style.underline = toggle_on(tag.body),
            "w:vanish" | "w:webHidden" | "w:specVanish" => hidden |= toggle_on(tag.body),
            _ => {}
        }
    }
    (style, hidden)
}
