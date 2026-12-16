//! Preset geometry shared by the importer and the exporter (#3812).
//!
//! The model speaks the editor's small shape vocabulary; the package speaks
//! OOXML preset names. Both directions live here so a shape imported as
//! `rounded` exports as `roundRect` again instead of collapsing to a rectangle.
//! A preset the editor cannot draw keeps the rectangle fallback — importing it
//! as a gray block was the bug; importing it as an unrenderable string would be
//! the same bug with a different name.

/// Editor `shape_type` for an `a:prstGeom/@prst` value.
pub(super) fn shape_type_from_preset(preset: &str) -> &'static str {
    match preset.trim() {
        "roundRect" => "rounded",
        "ellipse" | "oval" => "circle",
        "triangle" | "rtTriangle" => "triangle",
        "diamond" => "diamond",
        "line" | "straightConnector1" => "line",
        "star4" | "star5" | "star6" | "star8" | "star12" | "star16" | "star24" | "star32" => "star",
        "rightArrow" | "leftArrow" | "upArrow" | "downArrow" | "leftRightArrow"
        | "upDownArrow" | "quadArrow" => "arrow",
        "hexagon" => "hexagon",
        "pentagon" => "pentagon",
        "octagon" => "octagon",
        "parallelogram" => "parallelogram",
        "trapezoid" => "trapezoid",
        _ => "rectangle",
    }
}

/// `a:prstGeom/@prst` for an editor `shape_type`.
pub(super) fn preset_from_shape_type(shape_type: &str) -> &'static str {
    match shape_type.trim() {
        "rounded" | "roundrect" => "roundRect",
        "circle" | "ellipse" | "oval" => "ellipse",
        "triangle" => "triangle",
        "diamond" => "diamond",
        "line" => "line",
        "star" => "star5",
        "arrow" => "rightArrow",
        "hexagon" => "hexagon",
        "pentagon" => "pentagon",
        "octagon" => "octagon",
        "parallelogram" => "parallelogram",
        "trapezoid" => "trapezoid",
        _ => "rect",
    }
}

#[cfg(test)]
mod tests {
    use super::{preset_from_shape_type, shape_type_from_preset};

    #[test]
    fn presets_round_trip_through_the_editor_vocabulary() {
        for preset in ["rect", "roundRect", "ellipse", "triangle", "diamond", "line"] {
            let shape_type = shape_type_from_preset(preset);
            assert_eq!(
                preset_from_shape_type(shape_type),
                preset,
                "{preset} must survive the editor vocabulary"
            );
        }
    }

    #[test]
    fn an_unknown_preset_keeps_the_rectangle_fallback() {
        assert_eq!(shape_type_from_preset("chevron"), "rectangle");
        assert_eq!(preset_from_shape_type("chevron"), "rect");
    }
}
