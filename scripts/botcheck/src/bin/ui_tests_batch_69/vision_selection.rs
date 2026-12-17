use std::collections::BTreeMap;

pub const MIN_EDGE: f64 = 0.01;
pub const EPSILON: f64 = 0.000001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

pub const DEFAULT_REGION: Region = Region {
    left: 0.2,
    top: 0.2,
    width: 0.6,
    height: 0.6,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChangeEvent {
    pub region: Option<Region>,
    pub valid: bool,
    pub signature: String,
    pub source: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Crop {
    pub pixels: Vec<Vec<i64>>,
    pub data_url: String,
    pub blob_type: String,
    pub width: i64,
    pub height: i64,
    pub region: Region,
    pub signature: String,
}

fn round4(value: f64) -> f64 {
    (value * 10000.0).round() / 10000.0
}

fn clamp(value: f64, low: f64, high: f64) -> f64 {
    if !value.is_finite() {
        return low;
    }
    high.min(low.max(value))
}

pub fn normalize_region(raw: Option<Region>) -> Option<Region> {
    let raw = raw?;
    if ![raw.left, raw.top, raw.width, raw.height]
        .iter()
        .all(|value| value.is_finite())
    {
        return None;
    }
    let mut left = raw.left;
    let mut top = raw.top;
    let mut width = raw.width;
    let mut height = raw.height;
    if width < 0.0 {
        left += width;
        width = -width;
    }
    if height < 0.0 {
        top += height;
        height = -height;
    }
    Some(Region {
        left: round4(left),
        top: round4(top),
        width: round4(width),
        height: round4(height),
    })
}

pub fn valid_region(region: Option<Region>) -> bool {
    match region {
        None => false,
        Some(r) => {
            r.width >= MIN_EDGE - EPSILON
                && r.height >= MIN_EDGE - EPSILON
                && r.left >= -EPSILON
                && r.top >= -EPSILON
                && r.left + r.width <= 1.0 + EPSILON
                && r.top + r.height <= 1.0 + EPSILON
        }
    }
}

pub fn region_from_points(ax: f64, ay: f64, bx: f64, by: f64) -> Option<Region> {
    let x1 = clamp(ax.min(bx), 0.0, 1.0);
    let y1 = clamp(ay.min(by), 0.0, 1.0);
    let x2 = clamp(ax.max(bx), 0.0, 1.0);
    let y2 = clamp(ay.max(by), 0.0, 1.0);
    normalize_region(Some(Region {
        left: x1,
        top: y1,
        width: x2 - x1,
        height: y2 - y1,
    }))
}

pub fn signature(region: Option<Region>) -> String {
    match normalize_region(region) {
        None => String::new(),
        Some(r) => format!("{:.4},{:.4},{:.4},{:.4}", r.left, r.top, r.width, r.height),
    }
}

pub fn pixel_rect(region: Option<Region>, width: f64, height: f64) -> Option<PixelRect> {
    let normal = normalize_region(region)?;
    if !valid_region(Some(normal)) {
        return None;
    }
    if !(width > 0.0 && width.is_finite()) || !(height > 0.0 && height.is_finite()) {
        return None;
    }
    let x1 = clamp((normal.left * width).floor(), 0.0, width);
    let y1 = clamp((normal.top * height).floor(), 0.0, height);
    let x2 = clamp(
        ((normal.left + normal.width) * width - 0.000001).ceil(),
        0.0,
        width,
    );
    let y2 = clamp(
        ((normal.top + normal.height) * height - 0.000001).ceil(),
        0.0,
        height,
    );
    if x2 - x1 < 1.0 || y2 - y1 < 1.0 {
        return None;
    }
    Some(PixelRect {
        left: x1 as i64,
        top: y1 as i64,
        width: (x2 - x1) as i64,
        height: (y2 - y1) as i64,
    })
}

pub fn crop_to_canvas(pixels: &[Vec<i64>], region: Option<Region>) -> Option<(PixelRect, Vec<Vec<i64>>)> {
    let height = pixels.len() as f64;
    let width = match pixels.first() {
        Some(row) => row.len() as f64,
        None => 0.0,
    };
    let rect = pixel_rect(region, width, height)?;
    let mut output = Vec::new();
    for y in 0..rect.height {
        let sy = rect.top + y;
        let row = pixels.get(sy as usize)?;
        let mut copied = Vec::new();
        for x in 0..rect.width {
            let sx = rect.left + x;
            copied.push(*row.get(sx as usize)?);
        }
        output.push(copied);
    }
    Some((rect, output))
}

fn base64_encode(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::new();
    let mut index = 0;
    while index < input.len() {
        let b0 = input[index] as u32;
        let b1 = if index + 1 < input.len() {
            input[index + 1] as u32
        } else {
            0
        };
        let b2 = if index + 2 < input.len() {
            input[index + 2] as u32
        } else {
            0
        };
        let chunk = (b0 << 16) | (b1 << 8) | b2;
        let first = ((chunk >> 18) & 63) as usize;
        let second = ((chunk >> 12) & 63) as usize;
        let third = ((chunk >> 6) & 63) as usize;
        let fourth = (chunk & 63) as usize;
        output.push(ALPHABET[first] as char);
        output.push(ALPHABET[second] as char);
        if index + 1 < input.len() {
            output.push(ALPHABET[third] as char);
        } else {
            output.push('=');
        }
        if index + 2 < input.len() {
            output.push(ALPHABET[fourth] as char);
        } else {
            output.push('=');
        }
        index += 3;
    }
    output
}

fn invalid_area_message() -> String {
    "The area must stay inside the image and be at least 1% wide and tall.".to_string()
}

pub fn crop_file(pixels: &[Vec<i64>], region: Option<Region>) -> Result<Crop, String> {
    let normal = match normalize_region(region) {
        Some(value) => value,
        None => return Err(invalid_area_message()),
    };
    if !valid_region(Some(normal)) {
        return Err(invalid_area_message());
    }
    let (rect, selected) = match crop_to_canvas(pixels, Some(normal)) {
        Some(value) => value,
        None => return Err(invalid_area_message()),
    };
    let json = match serde_json::to_string(&selected) {
        Ok(text) => text,
        Err(_) => return Err(invalid_area_message()),
    };
    let data_url = format!("data:image/png;base64,{}", base64_encode(json.as_bytes()));
    Ok(Crop {
        pixels: selected,
        data_url,
        blob_type: "image/png".to_string(),
        width: rect.width,
        height: rect.height,
        region: normal,
        signature: signature(Some(normal)),
    })
}

#[derive(Clone, Debug)]
struct Drag {
    kind: String,
    anchor_x: f64,
    anchor_y: f64,
    handle: String,
    grab_x: f64,
    grab_y: f64,
}

#[derive(Clone, Debug)]
pub struct SelectionController {
    pub enabled: bool,
    pub region: Option<Region>,
    pub valid: bool,
    pub controls_hidden: bool,
    pub read_disabled: bool,
    pub reset_disabled: bool,
    pub layer_hidden: bool,
    pub status_text: String,
    pub status_tone: Option<String>,
    pub inputs: BTreeMap<String, String>,
    pub read_calls: Vec<Region>,
    pub events: Vec<ChangeEvent>,
    drag: Option<Drag>,
    drag_origin: Option<Region>,
}

fn percent(value: f64) -> f64 {
    (value * 1000.0).round() / 10.0
}

fn resized(handle: &str, origin: Region, point_x: f64, point_y: f64) -> Region {
    let mut left = origin.left;
    let mut top = origin.top;
    let mut right = origin.left + origin.width;
    let mut bottom = origin.top + origin.height;
    if handle.contains('w') {
        left = clamp(point_x, 0.0, right - MIN_EDGE);
    }
    if handle.contains('e') {
        right = clamp(point_x, left + MIN_EDGE, 1.0);
    }
    if handle.contains('n') {
        top = clamp(point_y, 0.0, bottom - MIN_EDGE);
    }
    if handle.contains('s') {
        bottom = clamp(point_y, top + MIN_EDGE, 1.0);
    }
    Region {
        left,
        top,
        width: right - left,
        height: bottom - top,
    }
}


#[path = "vision_selection_part2.rs"]
mod vision_selection_part2;
