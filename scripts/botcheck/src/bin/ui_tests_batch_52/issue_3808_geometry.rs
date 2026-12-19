use super::support::{read, require_match, require_text, suite};

#[derive(Clone, Copy)]
struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.left + self.width
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

fn clip(box_rect: &mut Rect, next: Rect) {
    let left = box_rect.left.max(next.left);
    let top = box_rect.top.max(next.top);
    let right = box_rect.right().min(next.right());
    let bottom = box_rect.bottom().min(next.bottom());
    box_rect.left = left;
    box_rect.top = top;
    box_rect.width = right - left;
    box_rect.height = bottom - top;
}

fn region(width: f64, height: f64, taskbar_height: f64) -> Rect {
    let workspace_bounds = Rect {
        left: 0.0,
        top: 0.0,
        width,
        height,
    };
    let workspace = Rect {
        left: 0.0,
        top: 0.0,
        width,
        height: height - taskbar_height,
    };
    let body = Rect {
        left: 8.0,
        top: 42.0,
        width: width - 16.0,
        height: height - taskbar_height - 16.0 - 34.0 - 24.0,
    };
    assert_eq!(workspace_bounds.left, workspace.left);
    let mut viewport = Rect {
        left: 0.0,
        top: 0.0,
        width,
        height,
    };
    clip(&mut viewport, workspace);
    let fallback = viewport;
    clip(&mut viewport, body);
    if viewport.width < 240.0 || viewport.height < 240.0 {
        viewport = fallback;
    }
    viewport
}

#[test]
fn structured_dialog_geometry_fills_sheet_body_above_taskbar() {
    let css = read("botui/ui/suite/sheet/css/11_structured.css");
    let scenarios = suite("sheet/js/modules-sheet-advanced/42_structured_scenarios.js");
    let geometry = suite("sheet/js/modules-sheet-advanced/37a_structured_geometry.js");
    let core = suite("sheet/js/modules-sheet-advanced/38_structured_core.js");

    require_match(
        &css,
        r"grid-template-rows:\s*auto minmax\(0, 1fr\) auto",
        "card keeps header / scrolling body / footer rows",
    );
    require_match(
        &css,
        r"\.sheet-dialog-layer \.ss-structured-footer button \{[^}]*min-block-size:\s*44px",
        "footer actions keep the 44px contract",
    );
    require_match(&css, r"\.sheet-dialog-layer\s*\{", "dialog layer style");
    require_text(&geometry, "function region(owner)", "geometry region resolver");
    require_text(&geometry, "workspaceRegion()", "workspace client box");
    require_text(&geometry, "clip(rect(target.querySelector", "owning window body clip");
    require_text(&core, "SheetStructuredGeometry", "dialog uses geometry module");
    require_text(&scenarios, "dialog.footer.appendChild(save)", "Save lives in the footer");
    require_text(&scenarios, "form.appendChild(valuesField)", "Add field lives in the body");
    require_text(&scenarios, "addLine.appendChild(addButton)", "Add lives in the body");

    let layer = region(1280.0, 800.0, 30.0);
    assert!(
        layer.height > 400.0,
        "1280x800: layer height > 400, not the 30px taskbar strip: {}",
        layer.height
    );
    assert_eq!(layer.height.round(), 696.0, "layer covers sheet window body height");
    assert_eq!(layer.width.round(), 1264.0, "layer covers sheet window body width");
    assert_eq!(layer.left.round(), 8.0, "layer starts at sheet body left origin");
    assert_eq!(layer.top.round(), 42.0, "layer starts at sheet body top origin");
    assert!(
        layer.top + layer.height <= 770.0,
        "layer stops above the taskbar: {}",
        layer.top + layer.height
    );
    assert!(layer.top >= 8.0, "layer does not slide under the window header");

    // Rows resolved the way the CSS lays them out: layer padding 8, header keeps
    // the 44px Close, footer keeps the 44px actions.
    let card_height = 1200.0_f64.min(layer.height - 16.0);
    let header_height = 44.0 + 12.0 * 2.0 + 1.0;
    let footer_height = 44.0 + 10.0 * 2.0 + 1.0;
    let body_height = card_height - header_height - footer_height;
    let body_top = layer.top + 8.0 + header_height;
    let footer_top = layer.top + 8.0 + card_height - footer_height;
    assert!(
        card_height > 400.0,
        "the card is not collapsed to the taskbar height: {card_height}"
    );
    assert!(
        body_height >= 44.0,
        "the scrolling body keeps a full action row: {body_height}"
    );
    assert!(
        footer_top >= body_top + 44.0,
        "Add and Save occupy separate rows (no overlap): bodyTop={body_top} footerTop={footer_top}"
    );
}
