//! Geometry helpers for the layout parser (#3091): rotation normalisation,
//! clustering and column detection.
//!
//! Inputs and outputs are in the page's visual frame (`x` right, `y` down,
//! origin at the top-left), except for [`unrotated_box_to_visual`], whose input
//! is the frame the OCR engine saw before `/Rotate`.

use super::types::BoundingBox;

/// Visual frame size of a page carrying `rotation_deg` (`/Rotate`, clockwise).
pub fn visual_page_size(rotation_deg: u32, width: f32, height: f32) -> (f32, f32) {
    match rotation_deg {
        90 | 270 => (height, width),
        _ => (width, height),
    }
}

/// Maps a point of the unrotated PDF user space (flipped to `y` down) into the
/// visual frame the reader sees.
pub fn visual_point(x: f32, y: f32, rotation_deg: u32, width: f32, height: f32) -> (f32, f32) {
    match rotation_deg {
        90 => (height - y, x),
        180 => (width - x, height - y),
        270 => (y, width - x),
        _ => (x, y),
    }
}

/// Maps a rectangle of the unrotated frame into the visual frame, returning
/// `(x0, y0, x1, y1)` and the visual frame size.
pub fn visual_rect(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rotation_deg: u32,
    width: f32,
    height: f32,
) -> ((f32, f32, f32, f32), f32, f32) {
    let corners = [
        visual_point(x0, y0, rotation_deg, width, height),
        visual_point(x1, y0, rotation_deg, width, height),
        visual_point(x0, y1, rotation_deg, width, height),
        visual_point(x1, y1, rotation_deg, width, height),
    ];
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for (x, y) in corners {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let (visual_width, visual_height) = visual_page_size(rotation_deg, width, height);
    ((min_x, min_y, max_x, max_y), visual_width, visual_height)
}

/// Maps a box normalised in the page's **unrotated** frame into the visual
/// frame. The OCR engine reads the page image as it is stored (before
/// `/Rotate`), so its boxes need the same rotation the text layer gets; a page
/// without rotation is returned unchanged.
pub fn unrotated_box_to_visual(
    box_: BoundingBox,
    rotation_deg: u32,
    visual_width: f32,
    visual_height: f32,
) -> BoundingBox {
    if rotation_deg % 360 == 0 || visual_width <= 0.0 || visual_height <= 0.0 {
        return box_;
    }
    // The unrotated frame is what the engine saw; for 90/270 it is the visual
    // frame with its sides swapped.
    let (raw_width, raw_height) = visual_page_size(rotation_deg, visual_width, visual_height);
    let (rect, _, _) = visual_rect(
        box_.x * raw_width,
        box_.y * raw_height,
        box_.right() * raw_width,
        box_.bottom() * raw_height,
        rotation_deg,
        raw_width,
        raw_height,
    );
    BoundingBox::from_corners(
        rect.0 / visual_width,
        rect.1 / visual_height,
        rect.2 / visual_width,
        rect.3 / visual_height,
    )
}

/// Groups `values` into clusters whose members stay within `tolerance` of each
/// other; returns one centre per cluster, sorted ascending.
pub fn cluster_centres(values: &[f32], tolerance: f32) -> Vec<f32> {
    let mut sorted: Vec<f32> = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    if sorted.is_empty() {
        return Vec::new();
    }
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut centres: Vec<f32> = Vec::new();
    let mut start = 0usize;
    while start < sorted.len() {
        let mut end = start + 1;
        while end < sorted.len() && (sorted[end] - sorted[end - 1]).abs() <= tolerance {
            end += 1;
        }
        let window = &sorted[start..end];
        let mean = window.iter().sum::<f32>() / window.len() as f32;
        centres.push(mean);
        start = end;
    }
    centres
}

/// Gaps of `[0.0, 1.0]` not covered by any of the `intervals`, keeping only
/// those at least `min_gap` wide.
pub fn uncovered_gaps(intervals: &[(f32, f32)], min_gap: f32) -> Vec<(f32, f32)> {
    let mut covered: Vec<(f32, f32)> = intervals
        .iter()
        .filter(|(start, end)| end > start)
        .map(|(start, end)| (start.clamp(0.0, 1.0), end.clamp(0.0, 1.0)))
        .collect();
    covered.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut gaps = Vec::new();
    let mut cursor = 0.0f32;
    for (start, end) in covered {
        if start > cursor && start - cursor >= min_gap {
            gaps.push((cursor, start));
        }
        cursor = cursor.max(end);
    }
    if 1.0 - cursor >= min_gap {
        gaps.push((cursor, 1.0));
    }
    gaps
}

/// Median of `values`, or `0.0` when empty. Non-finite values are ignored.
pub fn median(values: &[f32]) -> f32 {
    let mut sorted: Vec<f32> = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    if sorted.is_empty() {
        return 0.0;
    }
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    }
}
