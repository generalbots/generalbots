//! Embedded page images of a scanned PDF (#3091).
//!
//! The OCR component registered in the stack reads *images*, not PDFs: it
//! opens the upload with an image decoder. A scanned PDF therefore has to hand
//! over the page's own image, and that image is already inside the file — a
//! full-page `/XObject` with a `/DCTDecode` filter is a complete JPEG stream.
//! Lifting it needs no rasteriser, no new dependency and no external binary.
//!
//! Only the stored JPEG is supported: a page encoded as `/CCITTFaxDecode`,
//! `/JBIG2Decode` or `/JPXDecode` stays without an image, and the caller
//! reports the page as failed instead of pretending it was read.

use pdf_extract::{Dictionary, Document, Object, ObjectId};

use super::raw::PageImage;

/// Smallest page image accepted, in pixels per side. Anything smaller is a
/// logo, an icon or a mask, not the scan itself.
const MIN_IMAGE_SIDE: i64 = 200;

/// The page's full-page JPEG, when it has one.
pub fn page_image(doc: &Document, page_id: ObjectId) -> Option<PageImage> {
    let (inline, referenced) = doc.get_page_resources(page_id).ok()?;
    let mut best: Option<(i64, PageImage)> = None;

    if let Some(dict) = inline {
        consider(doc, dict, &mut best);
    }
    for resource_id in referenced {
        if let Ok(object) = doc.get_object(resource_id) {
            if let Ok(dict) = object.as_dict() {
                consider(doc, dict, &mut best);
            }
        }
    }

    best.map(|(_, image)| image)
}

/// Keeps the largest image of one resource dictionary.
fn consider(doc: &Document, resources: &Dictionary, best: &mut Option<(i64, PageImage)>) {
    let Ok(xobjects) = resources.get_deref(b"XObject", doc) else {
        return;
    };
    let Ok(xobjects) = xobjects.as_dict() else {
        return;
    };
    for (_, value) in xobjects.iter() {
        let Ok((_, object)) = doc.dereference(value) else {
            continue;
        };
        let Ok(stream) = object.as_stream() else {
            continue;
        };
        let Some((area, image)) = jpeg_of(stream) else {
            continue;
        };
        let better = match best.as_ref() {
            Some((current, _)) => area > *current,
            None => true,
        };
        if better {
            *best = Some((area, image));
        }
    }
}

/// A stream as a JPEG, when it is an image stored with `/DCTDecode`.
fn jpeg_of(stream: &pdf_extract::Stream) -> Option<(i64, PageImage)> {
    let subtype = match stream.dict.get(b"Subtype") {
        Ok(value) => value.as_name().ok(),
        Err(_) => None,
    };
    if subtype != Some(&b"Image"[..]) {
        return None;
    }
    let masked = stream
        .dict
        .get(b"ImageMask")
        .ok()
        .and_then(|value| value.as_bool().ok())
        .unwrap_or(false);
    if masked {
        return None;
    }
    let width = stream
        .dict
        .get(b"Width")
        .ok()
        .and_then(|v| v.as_i64().ok())?;
    let height = stream
        .dict
        .get(b"Height")
        .ok()
        .and_then(|v| v.as_i64().ok())?;
    if width < MIN_IMAGE_SIDE || height < MIN_IMAGE_SIDE {
        return None;
    }
    if !has_jpeg_filter(&stream.dict) {
        return None;
    }
    // `/DCTDecode` stores the JPEG stream verbatim, so the content already is a
    // complete file that the engine can decode. Reject anything that is not.
    if !stream.content.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    Some((
        width * height,
        PageImage {
            data: stream.content.clone(),
            mime_type: "image/jpeg",
        },
    ))
}

/// True when `/Filter` names `/DCTDecode`, alone or inside an array.
fn has_jpeg_filter(dict: &Dictionary) -> bool {
    let Ok(filter) = dict.get(b"Filter") else {
        return false;
    };
    let names = |object: &Object| -> bool {
        object
            .as_name()
            .map(|name| name == &b"DCTDecode"[..])
            .unwrap_or(false)
    };
    match filter {
        Object::Array(filters) => filters.iter().any(names),
        other => names(other),
    }
}
