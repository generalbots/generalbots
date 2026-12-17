use super::conditional_render_model::*;
use std::collections::HashMap;
use super::support::require_text;
use regex::Regex;

#[test]
fn conditional_render_exports_hooks_and_zero_delay_wire() {
    let src = super::support::suite(RENDER);
    require_text(&src, "window.SheetConditionalRender = {", "renderer export block");
    require_text(&src, "apply: applyRules,", "exports apply");
    require_text(&src, "wire: wire,", "exports wire");
    require_text(&src, "window.SheetCore.conditionalRender = applyRules;", "conditionalRender hook");
    require_text(&src, "window.SheetCore.validateEdit = validateEdit;", "validateEdit hook");
    require_text(&src, "window.SheetCore.validationForCell = validationForCell;", "validationForCell hook");
    require_text(&src, "setTimeout(wire, 0);", "load-time wire scheduled on zero-delay timer");
    let delayed = match Regex::new(r"setTimeout\(wire,\s*0\);") {
        Ok(rx) => rx.is_match(&src),
        Err(error) => {
            assert!(false, "bad wire timer regex: {error}");
            false
        }
    };
    assert!(delayed);
}

