//! Page geometry for one slide (#3095).
//!
//! A deck slide is a 16:9 box; a poster is a single A-series sheet held to the
//! 1:√2 print ratio, so a printed poster fills the paper instead of leaving two
//! bands of white. The exporters read the page from the slide's layout through
//! [`page_for_slide`], so the PDF, PNG, HTML, SVG and PPTX writers all agree on
//! how big a page is instead of each carrying its own 960 × 540 literal.
//!
//! The numbers are device-independent pixels at 72 per inch: 960 × 540 is the
//! deck box the editor draws, and 960 × 1358 is the A-series sheet in portrait.

use crate::types::{Presentation, Slide, SlideSize};

/// Deck canvas width, in pixels at 72 per inch.
pub const WIDE_WIDTH: f64 = 960.0;
/// Deck canvas height (16:9), in pixels at 72 per inch.
pub const WIDE_HEIGHT: f64 = 540.0;
/// Poster canvas width: the same manageable width as a deck slide.
pub const POSTER_WIDTH: f64 = 960.0;
/// Poster canvas height: an A-series sheet in portrait (√2 ≈ 1.41421…).
pub const POSTER_HEIGHT: f64 = 1358.0;
/// The A-series paper ratio (height ÷ width) a print poster must match.
pub const A_SERIES_RATIO: f64 = 1.414_213_562_373_095;
/// How far a ratio may drift from √2 and still be a print sheet.
const RATIO_TOLERANCE: f64 = 0.01;
/// OOXML English Metric Units per pixel at 72 per inch.
const EMU_PER_PX: f64 = 12_700.0;

/// The page a slide is drawn on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlidePage {
    pub width: f64,
    pub height: f64,
}

impl SlidePage {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    /// Width ÷ height, the ratio a printer and an exporter care about.
    pub fn aspect_ratio(self) -> f64 {
        if self.height == 0.0 {
            0.0
        } else {
            self.width / self.height
        }
    }

    /// True when this page is an A-series portrait sheet (1:√2).
    pub fn is_print_ratio(self) -> bool {
        let portrait = self.aspect_ratio();
        (portrait - 1.0 / A_SERIES_RATIO).abs() <= RATIO_TOLERANCE
    }

    /// The page in OOXML English Metric Units, what the PPTX writer needs.
    pub fn emu(self) -> (i64, i64) {
        let emu = |pixels: f64| (pixels * EMU_PER_PX).round() as i64;
        (emu(self.width), emu(self.height))
    }
}

/// The standard deck page (16:9).
pub const WIDE_PAGE: SlidePage = SlidePage::new(WIDE_WIDTH, WIDE_HEIGHT);
/// The single-page poster sheet (A-series portrait).
pub const POSTER_PAGE: SlidePage = SlidePage::new(POSTER_WIDTH, POSTER_HEIGHT);

/// The page a layout name is drawn on.
pub fn page_for_layout(layout: &str) -> SlidePage {
    if layout.trim().eq_ignore_ascii_case("poster") {
        POSTER_PAGE
    } else {
        WIDE_PAGE
    }
}

/// The page a slide is drawn on, resolved from its layout.
pub fn page_for_slide(slide: &Slide) -> SlidePage {
    page_for_layout(&slide.layout)
}

/// The deck's authored page (`p:sldSz`) as a printable page. A missing or
/// invalid authored size keeps the standard 16:9 page so a corrupt deck can
/// never produce a zero-width canvas or a division by zero.
pub fn page_for_size(size: SlideSize) -> SlidePage {
    if size.width.is_finite()
        && size.height.is_finite()
        && size.width > 0.0
        && size.height > 0.0
    {
        SlidePage::new(size.width, size.height)
    } else {
        WIDE_PAGE
    }
}

/// The page a slide is drawn on when its deck's authored size is known. A
/// poster layout keeps its print sheet; otherwise the deck size wins over the
/// 16:9 default (#4192).
pub fn page_for_slide_in(presentation: &Presentation, slide: &Slide) -> SlidePage {
    if slide.layout.trim().eq_ignore_ascii_case("poster") {
        return POSTER_PAGE;
    }
    presentation
        .slide_size
        .map(page_for_size)
        .unwrap_or_else(|| page_for_slide(slide))
}

/// The page a presentation is written on.
///
/// A deck is 16:9. A poster presentation is a single poster slide, so the whole
/// package takes the print sheet — a PPTX with one poster slide must not
/// letterbox the sheet inside a 16:9 frame. A deck that merely contains a poster
/// page stays a deck: only the single-page poster artifact switches.
pub fn page_for_presentation(presentation: &Presentation) -> SlidePage {
    match presentation.slides.as_slice() {
        [only] if page_for_slide_in(presentation, only) == POSTER_PAGE => POSTER_PAGE,
        _ => presentation
            .slide_size
            .map(page_for_size)
            .unwrap_or(WIDE_PAGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deck_page_is_sixteen_by_nine() {
        assert!((WIDE_PAGE.aspect_ratio() - 16.0 / 9.0).abs() < 1e-9);
        assert!(!WIDE_PAGE.is_print_ratio());
    }

    #[test]
    fn a_poster_page_is_an_a_series_sheet() {
        assert!(POSTER_PAGE.is_print_ratio());
        assert!(
            (POSTER_PAGE.height / POSTER_PAGE.width - A_SERIES_RATIO).abs() < 0.001,
            "the poster holds the 1:√2 print ratio"
        );
    }

    #[test]
    fn a_poster_layout_resolves_to_the_print_sheet() {
        assert_eq!(page_for_layout("poster"), POSTER_PAGE);
        assert_eq!(page_for_layout("POSTER"), POSTER_PAGE);
        assert_eq!(page_for_layout("content"), WIDE_PAGE);
        assert_eq!(page_for_layout("chart"), WIDE_PAGE);
    }

    #[test]
    fn the_poster_page_maps_to_a_portrait_emu_box() {
        let (width, height) = POSTER_PAGE.emu();
        assert_eq!(width, 12_192_000, "the poster keeps the deck width");
        assert!(height > width, "the print sheet is portrait");
        let (deck_width, deck_height) = WIDE_PAGE.emu();
        assert_eq!((deck_width, deck_height), (12_192_000, 6_858_000));
    }

    fn presentation(slides: Vec<Slide>) -> Presentation {
        let theme = crate::utils::create_default_theme();
        Presentation {
            id: "p".to_string(),
            name: "p".to_string(),
            owner_id: "o".to_string(),
            slides,
            theme,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            source_bucket: None,
            source_path: None,
            slide_size: None,
            classification: None,
            sections: Vec::new(),
        }
    }

    #[test]
    fn a_single_poster_presentation_takes_the_print_sheet() {
        let theme = crate::utils::create_default_theme();
        let poster = crate::layouts::create_poster_slide(&theme);
        assert_eq!(
            page_for_presentation(&presentation(vec![poster])),
            POSTER_PAGE
        );
    }

    #[test]
    fn a_deck_that_contains_a_poster_page_stays_wide() {
        let theme = crate::utils::create_default_theme();
        let slides = vec![
            crate::utils::create_content_slide(&theme),
            crate::layouts::create_poster_slide(&theme),
        ];
        assert_eq!(page_for_presentation(&presentation(slides)), WIDE_PAGE);
    }
}
