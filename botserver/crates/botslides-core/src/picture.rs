//! Bounded PNG metadata and editor-point to EMU placement, shared with WASM.
use serde::{Deserialize, Serialize};

pub const MAX_PNG_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct PictureRequest {
    /// First 33 bytes only. A preview never authorizes the image bytes.
    pub header: Vec<u8>,
    pub byte_len: usize,
    pub slide_width: f64,
    pub slide_height: f64,
    pub bounds: Rect,
    #[serde(default)]
    pub exact: bool,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct PicturePlan {
    pub x: i64,
    pub y: i64,
    pub cx: i64,
    pub cy: i64,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub required_bytes: usize,
}

pub fn png_dimensions(header: &[u8], byte_len: usize) -> Result<(u32, u32), String> {
    if byte_len > MAX_PNG_BYTES {
        return Err("picture_byte_budget".into());
    }
    if byte_len < 45
        || header.len() != 33
        || &header[..8] != b"\x89PNG\r\n\x1a\n"
        || header[8..12] != [0, 0, 0, 13]
        || &header[12..16] != b"IHDR"
    {
        return Err("picture_invalid_png".into());
    }
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    if width == 0
        || height == 0
        || width > 32768
        || height > 32768
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err("picture_pixel_budget".into());
    }
    // Intentionally bounded slice: 8-bit, non-interlaced PNG. Other legal PNG
    // encodings require a decoder we do not currently ship on both targets.
    if header[24] != 8 || !matches!(header[25], 0 | 2 | 4 | 6) || header[26..29] != [0, 0, 0] {
        return Err("picture_unsupported_png".into());
    }
    Ok((width, height))
}

pub fn plan_picture_placement(input: &PictureRequest) -> Result<PicturePlan, String> {
    let (pw, ph) = png_dimensions(&input.header, input.byte_len)?;
    let r = input.bounds;
    let values = [
        r.x,
        r.y,
        r.width,
        r.height,
        input.slide_width,
        input.slide_height,
    ];
    if values
        .iter()
        .any(|v| !v.is_finite() || *v < 0.0 || *v > 20000.0)
        || r.width <= 0.0
        || r.height <= 0.0
        || input.slide_width <= 0.0
        || input.slide_height <= 0.0
        || r.x + r.width > input.slide_width
        || r.y + r.height > input.slide_height
    {
        return Err("picture_invalid_bounds".into());
    }
    let scale = (r.width / f64::from(pw)).min(r.height / f64::from(ph));
    let (w, h) = if input.exact {
        (r.width, r.height)
    } else {
        (f64::from(pw) * scale, f64::from(ph) * scale)
    };
    // Coordinates are editor points: 72 points/inch, 914400 EMU/inch.
    let emu = |v: f64| (v * 12700.0).round() as i64;
    Ok(PicturePlan {
        x: emu(r.x + (r.width - w) / 2.0),
        y: emu(r.y + (r.height - h) / 2.0),
        cx: emu(w),
        cy: emu(h),
        pixel_width: pw,
        pixel_height: ph,
        required_bytes: input.byte_len,
    })
}

pub fn dispatch(input: serde_json::Value) -> Result<serde_json::Value, String> {
    let request =
        serde_json::from_value(input).map_err(|_| "picture_invalid_request".to_string())?;
    serde_json::to_value(plan_picture_placement(&request)?).map_err(|_| "picture_encode".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PictureRequest {
        let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        header.extend_from_slice(&2u32.to_be_bytes());
        header.extend_from_slice(&1u32.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        PictureRequest {
            header,
            byte_len: 70,
            slide_width: 960.0,
            slide_height: 540.0,
            bounds: Rect {
                x: 0.0,
                y: 0.0,
                width: 200.0,
                height: 200.0,
            },
            exact: false,
        }
    }
    #[test]
    fn aspect_and_explicit_units() -> Result<(), String> {
        let p = plan_picture_placement(&fixture())?;
        assert_eq!((p.x, p.y, p.cx, p.cy), (0, 635000, 2540000, 1270000));
        Ok(())
    }
    #[test]
    fn rejects_invalid_bounds_and_budgets() {
        let mut r = fixture();
        r.bounds.x = f64::NAN;
        assert_eq!(
            plan_picture_placement(&r),
            Err("picture_invalid_bounds".into())
        );
        r = fixture();
        r.header[16..20].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(
            plan_picture_placement(&r),
            Err("picture_pixel_budget".into())
        );
        r = fixture();
        r.byte_len = MAX_PNG_BYTES + 1;
        assert_eq!(
            plan_picture_placement(&r),
            Err("picture_byte_budget".into())
        );
    }
}
