//! Picture-frame scan helpers split from `scan.rs` (#3268).

use super::scan::{attribute_text, block_ranges, find_open, shape_rotation};

/// Authored rotation of every picture (`p:pic`) in a slide, in document order.
pub fn scan_picture_rotations(xml: &str) -> Vec<f64> {
    block_ranges(xml, "<p:pic", "</p:pic>")
        .into_iter()
        .map(|(start, end)| shape_rotation(&xml[start..end]))
        .collect()
}

/// Authored rotation of every chart frame (`p:graphicFrame` with `c:chart`) in
/// a slide, in document order.
pub fn scan_chart_rotations(xml: &str) -> Vec<f64> {
    block_ranges(xml, "<p:graphicFrame", "</p:graphicFrame>")
        .into_iter()
        .map(|(start, end)| &xml[start..end])
        .filter(|block| block.contains("<c:chart"))
        .map(shape_rotation)
        .collect()
}

/// Authored frames of every picture (`p:pic`) in a slide, in document order.
pub fn scan_picture_frames(xml: &str) -> Vec<crate::ooxml::GeometryPx> {
    let mut frames = Vec::new();
    for (start, end) in block_ranges(xml, "<p:pic", "</p:pic>") {
        let block = &xml[start..end];
        let Some(x) = picture_coord(block, "<a:off", "x") else {
            continue;
        };
        let Some(y) = picture_coord(block, "<a:off", "y") else {
            continue;
        };
        let Some(cx) = picture_coord(block, "<a:ext", "cx") else {
            continue;
        };
        let Some(cy) = picture_coord(block, "<a:ext", "cy") else {
            continue;
        };
        frames.push(crate::ooxml::GeometryPx {
            x: x / crate::ooxml::EMU_PER_PX,
            y: y / crate::ooxml::EMU_PER_PX,
            width: extent_px(cx),
            height: extent_px(cy),
        });
    }
    frames
}

/// One `a:off`/`a:ext` coordinate of a picture, in raw EMU. Callers convert
/// offsets to pixels and extents through `extent_px` once, never twice.
fn picture_coord(block: &str, tag: &str, attr: &str) -> Option<f64> {
    let start = find_open(block, 0, tag)?;
    let tag_end = block[start..].find('>')?;
    let value = attribute_text(&block[start..start + tag_end + 1], attr)?
        .trim()
        .parse::<f64>()
        .ok()?;
    Some(value)
}

fn extent_px(emu: f64) -> f64 {
    let px = emu / crate::ooxml::EMU_PER_PX;
    if px > 0.0 {
        px
    } else {
        crate::ooxml::MIN_EXTENT_PX
    }
}
