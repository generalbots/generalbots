#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub name: &'static str,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapRect {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct SnapBounds {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
    pub origin_left: i64,
    pub origin_top: i64,
}

pub fn snap_layouts() -> Vec<Layout> {
    vec![
        Layout { name: "left", x: 0.0, y: 0.0, w: 0.5, h: 1.0 },
        Layout { name: "right", x: 0.5, y: 0.0, w: 0.5, h: 1.0 },
        Layout { name: "top", x: 0.0, y: 0.0, w: 1.0, h: 0.5 },
        Layout { name: "bottom", x: 0.0, y: 0.5, w: 1.0, h: 0.5 },
        Layout { name: "top-left", x: 0.0, y: 0.0, w: 0.5, h: 0.5 },
        Layout { name: "top-right", x: 0.5, y: 0.0, w: 0.5, h: 0.5 },
        Layout { name: "bottom-left", x: 0.0, y: 0.5, w: 0.5, h: 0.5 },
        Layout { name: "bottom-right", x: 0.5, y: 0.5, w: 0.5, h: 0.5 },
        Layout { name: "third-left", x: 0.0, y: 0.0, w: 1.0 / 3.0, h: 1.0 },
        Layout { name: "two-thirds", x: 1.0 / 3.0, y: 0.0, w: 2.0 / 3.0, h: 1.0 },
        Layout { name: "third-right", x: 2.0 / 3.0, y: 0.0, w: 1.0 / 3.0, h: 1.0 },
        Layout { name: "full", x: 0.0, y: 0.0, w: 1.0, h: 1.0 },
    ]
}

pub fn layout(name: &str) -> Option<Layout> {
    snap_layouts().into_iter().find(|item| item.name == name)
}

fn js_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

pub fn resolve_snap_rect(
    name: &str,
    bounds: SnapBounds,
    min_width: i64,
    min_height: i64,
) -> Option<SnapRect> {
    let preset = layout(name)?;
    let gutter = 4i64;
    let min_width = min_width.max(320);
    let min_height = min_height.max(240);
    let width = bounds.width.max(0);
    let height = bounds.height.max(0);
    if width - 2 * gutter < min_width || height - 2 * gutter < min_height {
        return None;
    }
    let x1 = js_round(preset.x * width as f64) + gutter;
    let y1 = js_round(preset.y * height as f64) + gutter;
    let x2 = js_round((preset.x + preset.w) * width as f64) - gutter;
    let y2 = js_round((preset.y + preset.h) * height as f64) - gutter;
    let w = min_width.max(x2 - x1);
    let h = min_height.max(y2 - y1);
    if name == "third-right" && w >= width - js_round(width as f64 / 3.0) - 2 * gutter {
        return None;
    }
    let left = bounds.left + if preset.x > 0.0 { x2 - w } else { x1 };
    let top = bounds.top + if preset.y > 0.0 { y2 - h } else { y1 };
    Some(SnapRect { left, top, width: w, height: h })
}
