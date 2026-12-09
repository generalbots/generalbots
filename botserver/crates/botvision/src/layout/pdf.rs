//! PDF reading for the layout parser (#3091).
//!
//! The page tree comes from the vendored `pdf-extract` crate (already wired in
//! the workspace); the text layer is captured through its public `OutputDev`
//! hook, so every glyph carries the position the PDF itself declares instead
//! of a guess. A page that cannot be read — including a panic inside the
//! third-party parser — is recorded as a failed page and never takes the
//! process down.

use pdf_extract::{output_doc_page, Document, MediaBox, OutputDev, OutputError, Transform};

use super::errors::LayoutError;
use super::images::NOMINAL_PAGE_SIZE;
use super::pdf_images;
use super::raw::{PageImage, RawPage, RawWord};

/// Reads every page of `data` (up to `max_pages`) as raw words in the page's
/// unrotated, `y`-down user space. A scanned page also carries its embedded
/// JPEG, which is what the OCR engine can actually read.
pub fn read_pages(data: &[u8], max_pages: usize) -> Result<Vec<RawPage>, LayoutError> {
    // The vendored parser can panic on a few malformed structures; a corrupt
    // upload must become a sanitized error, never a dead process.
    let doc = match catch_panic(|| Document::load_mem(data)) {
        Ok(Ok(doc)) => doc,
        Ok(Err(error)) => {
            log::warn!("layout parser: PDF could not be loaded: {error}");
            return Err(LayoutError::CorruptFile);
        }
        Err(()) => return Err(LayoutError::CorruptFile),
    };
    if doc.is_encrypted() {
        return Err(LayoutError::EncryptedFile);
    }

    let mut pages = Vec::new();
    for (page_num, object_id) in doc.get_pages() {
        if pages.len() >= max_pages {
            log::warn!(
                "layout parser: document has more than {max_pages} pages; extra pages skipped"
            );
            break;
        }
        let rotation_deg = page_rotation(&doc, object_id);
        let mut collector = TextLayerCollector::default();
        let outcome = catch_panic(|| output_doc_page(&doc, &mut collector, page_num));
        let image = if collector.words.is_empty() {
            catch_panic(|| pdf_images::page_image(&doc, object_id))
                .ok()
                .flatten()
        } else {
            None
        };
        let page = match outcome {
            Ok(Ok(())) => collector.into_page(page_num, rotation_deg, image),
            Ok(Err(error)) => {
                log::warn!("layout parser: page {page_num} failed: {error}");
                failed_page(&collector, page_num, rotation_deg, image)
            }
            Err(()) => failed_page(&collector, page_num, rotation_deg, image),
        };
        pages.push(page);
    }

    if pages.is_empty() {
        return Err(LayoutError::CorruptFile);
    }
    Ok(pages)
}

/// A page whose text layer could not be read. The words stay empty so the
/// caller can decide whether OCR can still recover the page.
fn failed_page(
    collector: &TextLayerCollector,
    page: u32,
    rotation_deg: u32,
    image: Option<PageImage>,
) -> RawPage {
    RawPage {
        page,
        width: collector.page_width,
        height: collector.page_height,
        rotation_deg,
        words: Vec::new(),
        error: Some("page content could not be read".to_string()),
        image,
    }
}

/// Turns a third-party panic into a per-page failure. The vendored parser
/// aborts on a few malformed structures; a corrupt file must sanitize, not
/// kill the session.
fn catch_panic<T, F: FnOnce() -> T>(operation: F) -> Result<T, ()> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation)) {
        Ok(value) => Ok(value),
        Err(_) => {
            log::error!("layout parser: page parse panicked; the page is recorded as failed");
            Err(())
        }
    }
}

/// `/Rotate` of a page, normalised to a multiple of 90 degrees.
fn page_rotation(doc: &Document, object_id: pdf_extract::ObjectId) -> u32 {
    let rotation = doc
        .get_dictionary(object_id)
        .ok()
        .and_then(|dict| dict.get(b"Rotate").ok())
        .and_then(|value| value.as_i64().ok());
    match rotation {
        Some(value) => {
            let degrees = value.rem_euclid(360) as u32;
            (degrees / 90) * 90
        }
        None => 0,
    }
}

#[derive(Default)]
struct WordBuilder {
    text: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    font_size: f32,
}

/// `OutputDev` implementation that collects words instead of writing text.
#[derive(Default)]
struct TextLayerCollector {
    page_width: f32,
    page_height: f32,
    origin_x: f32,
    top_y: f32,
    words: Vec<RawWord>,
    current: Option<WordBuilder>,
    pending_line_break: bool,
}

impl TextLayerCollector {
    fn push_word(&mut self, builder: WordBuilder) {
        if builder.text.trim().is_empty() {
            return;
        }
        self.words.push(RawWord {
            text: builder.text,
            x0: builder.x0,
            y0: builder.y0,
            x1: builder.x1,
            y1: builder.y1,
            font_size: builder.font_size,
            starts_line: self.pending_line_break,
        });
        self.pending_line_break = false;
    }

    fn into_page(mut self, page: u32, rotation_deg: u32, image: Option<PageImage>) -> RawPage {
        if let Some(builder) = self.current.take() {
            self.push_word(builder);
        }
        let width = if self.page_width > 0.0 {
            self.page_width
        } else {
            NOMINAL_PAGE_SIZE
        };
        let height = if self.page_height > 0.0 {
            self.page_height
        } else {
            NOMINAL_PAGE_SIZE
        };
        RawPage {
            page,
            width,
            height,
            rotation_deg,
            words: self.words,
            error: None,
            image,
        }
    }
}

impl OutputDev for TextLayerCollector {
    fn begin_page(
        &mut self,
        _page_num: u32,
        media_box: &MediaBox,
        _art_box: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.page_width = (media_box.urx - media_box.llx).max(1.0) as f32;
        self.page_height = (media_box.ury - media_box.lly).max(1.0) as f32;
        self.origin_x = media_box.llx as f32;
        self.top_y = media_box.ury as f32;
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &Transform,
        width: f64,
        _spacing: f64,
        font_size: f64,
        char: &str,
    ) -> Result<(), OutputError> {
        let x = trm.m31 as f32 - self.origin_x;
        let baseline = self.top_y - trm.m32 as f32;
        let advance = (width * font_size).max(0.0) as f32;
        let glyph_height = (font_size.abs()).max(1.0) as f32;
        let x1 = x + advance.min(self.page_width.max(1.0));
        let y0 = baseline - glyph_height * 0.75;
        let y1 = baseline + glyph_height * 0.25;

        let builder = self.current.get_or_insert_with(|| WordBuilder {
            text: String::new(),
            x0: x,
            y0,
            x1,
            y1,
            font_size: glyph_height,
        });
        builder.text.push_str(char);
        builder.x0 = builder.x0.min(x);
        builder.y0 = builder.y0.min(y0);
        builder.y1 = builder.y1.max(y1);
        builder.x1 = builder.x1.max(x1);
        Ok(())
    }

    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn end_word(&mut self) -> Result<(), OutputError> {
        if let Some(builder) = self.current.take() {
            self.push_word(builder);
        }
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), OutputError> {
        self.pending_line_break = true;
        Ok(())
    }
}
