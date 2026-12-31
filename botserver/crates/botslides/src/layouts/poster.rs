//! Poster layout — trusted components only (#3095).
//!
//! A poster is one slide with a headline, a subhead, three supporting facts and
//! a call to action. Every box, colour and font comes from this builder; a
//! prompt-to-poster request only supplies the words through
//! [`apply_poster_text`], so no generated markup can reach a slide.

use super::page::POSTER_WIDTH;
use crate::identity::{contrast_ink, with_alpha};
use crate::types::{
    ElementContent, ElementStyle, PresentationTheme, ShadowStyle, Slide, SlideBackground,
    SlideElement,
};

const ROLE_BAND: &str = "poster-band";
const ROLE_HEADLINE: &str = "poster-headline";
const ROLE_SUBHEAD: &str = "poster-subhead";
const ROLE_RULE: &str = "poster-rule";
const ROLE_FACT: &str = "poster-fact-";
const ROLE_CALL: &str = "poster-call";
const ROLE_CALL_TEXT: &str = "poster-call-text";

const CANVAS_WIDTH: f64 = POSTER_WIDTH;
const FACT_COUNT: usize = 3;

/// Words a poster carries. `facts` shorter than the layout leaves the remaining
/// placeholders empty; longer is truncated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PosterText<'a> {
    pub headline: &'a str,
    pub subhead: &'a str,
    pub facts: &'a [String],
    pub call_to_action: &'a str,
}

fn shape(
    id: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    fill: &str,
    index: i32,
) -> SlideElement {
    SlideElement {
        id: id.to_string(),
        element_type: "shape".to_string(),
        x,
        y,
        width,
        height,
        rotation: 0.0,
        content: ElementContent {
            alt: None,
            text: None,
            html: None,
            src: None,
            crop: None,
            shape_type: Some("rectangle".to_string()),
            chart_data: None,
            table_data: None,
            text_run: None,
            paragraphs: Vec::new(),
        },
        style: ElementStyle {
            fill: Some(fill.to_string()),
            stroke: None,
            stroke_width: None,
            opacity: None,
            shadow: None,
            font_family: None,
            font_size: None,
            font_weight: None,
            font_style: None,
            text_align: None,
            vertical_align: None,
            color: None,
            line_height: None,
            border_radius: None,
            rtl: None,
            bullet: None,
            font_scale: None,
        },
        animations: vec![],
        z_index: index,
        locked: false,
    }
}

/// The geometry and type of one poster text box.
struct TextBox<'a> {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    font_size: f64,
    bold: bool,
    align: &'a str,
    vertical_align: &'a str,
    /// `None` keeps the theme text colour.
    color: Option<&'a str>,
    font: &'a str,
}

fn text_box(
    id: &str,
    placeholder: &str,
    tag: &str,
    box_spec: &TextBox<'_>,
    theme: &PresentationTheme,
    index: i32,
) -> SlideElement {
    SlideElement {
        id: id.to_string(),
        element_type: "text".to_string(),
        x: box_spec.x,
        y: box_spec.y,
        width: box_spec.width,
        height: box_spec.height,
        rotation: 0.0,
        content: ElementContent {
            alt: None,
            text: Some(placeholder.to_string()),
            html: Some(crate::utils::tagged_html(placeholder, tag)),
            src: None,
            crop: None,
            shape_type: None,
            chart_data: None,
            table_data: None,
            text_run: None,
            paragraphs: Vec::new(),
        },
        style: ElementStyle {
            fill: None,
            stroke: None,
            stroke_width: None,
            opacity: None,
            shadow: None,
            font_family: Some(box_spec.font.to_string()),
            font_size: Some(box_spec.font_size),
            font_weight: if box_spec.bold {
                Some("bold".to_string())
            } else {
                None
            },
            font_style: None,
            text_align: Some(box_spec.align.to_string()),
            vertical_align: Some(box_spec.vertical_align.to_string()),
            color: Some(box_spec.color.unwrap_or(&theme.colors.text).to_string()),
            line_height: Some(1.3),
            border_radius: None,
            rtl: None,
            bullet: None,
            font_scale: None,
        },
        animations: vec![],
        z_index: index,
        locked: false,
    }
}

fn call_to_action_elements(theme: &PresentationTheme) -> Vec<SlideElement> {
    let mut band = shape(
        ROLE_CALL,
        72.0,
        1130.0,
        720.0,
        104.0,
        &theme.colors.primary,
        4,
    );
    band.style.border_radius = Some(16.0);
    band.style.shadow = Some(ShadowStyle {
        color: with_alpha(&theme.colors.text, 0x1a),
        blur: 22.0,
        offset_x: 0.0,
        offset_y: 8.0,
    });
    let ink = contrast_ink(&theme.colors.primary, theme);
    let caption = text_box(
        ROLE_CALL_TEXT,
        "Call to action",
        "p",
        &TextBox {
            x: 104.0,
            y: 1158.0,
            width: 656.0,
            height: 48.0,
            font_size: 24.0,
            bold: true,
            align: "left",
            vertical_align: "middle",
            color: Some(ink.as_str()),
            font: &theme.fonts.heading,
        },
        theme,
        5,
    );
    vec![band, caption]
}

/// Builds a poster slide whose roles stay stable across regenerations.
///
/// The geometry is the A-series print sheet ([`POSTER_PAGE`]): a top band, a
/// headline block, the audience line, three supporting facts and the call to
/// action near the foot of the page. Sizes are fixed here, never taken from a
/// spec, so a prompt can only supply words.
pub fn create_poster_slide(theme: &PresentationTheme) -> Slide {
    let mut elements = vec![
        shape(
            ROLE_BAND,
            0.0,
            0.0,
            CANVAS_WIDTH,
            18.0,
            &theme.colors.primary,
            1,
        ),
        shape(
            ROLE_RULE,
            72.0,
            470.0,
            220.0,
            8.0,
            &theme.colors.secondary,
            1,
        ),
        text_box(
            ROLE_HEADLINE,
            "Poster headline",
            "h1",
            &TextBox {
                x: 72.0,
                y: 140.0,
                width: 816.0,
                height: 300.0,
                font_size: 64.0,
                bold: true,
                align: "left",
                vertical_align: "top",
                color: None,
                font: &theme.fonts.heading,
            },
            theme,
            3,
        ),
        text_box(
            ROLE_SUBHEAD,
            "One line that says who this is for",
            "p",
            &TextBox {
                x: 72.0,
                y: 510.0,
                width: 816.0,
                height: 150.0,
                font_size: 28.0,
                bold: false,
                align: "left",
                vertical_align: "top",
                color: Some(&theme.colors.text_light),
                font: &theme.fonts.body,
            },
            theme,
            2,
        ),
    ];
    for position in 0..FACT_COUNT {
        let y = 720.0 + position as f64 * 76.0;
        elements.push(text_box(
            &format!("{ROLE_FACT}{position}"),
            &format!("Supporting fact {}", position + 1),
            "p",
            &TextBox {
                x: 72.0,
                y,
                width: 816.0,
                height: 56.0,
                font_size: 22.0,
                bold: false,
                align: "left",
                vertical_align: "middle",
                color: None,
                font: &theme.fonts.body,
            },
            theme,
            2,
        ));
    }
    elements.extend(call_to_action_elements(theme));
    Slide {
        id: uuid::Uuid::new_v4().to_string(),
        layout: "poster".to_string(),
        elements,
        background: SlideBackground {
            bg_type: "solid".to_string(),
            color: Some(theme.colors.background.clone()),
            gradient: None,
            image_url: None,
            image_fit: None,
            inherited_elements: Vec::new(),
        },
        hidden: false,
        notes: None,
        transition: None,
        transition_config: None,
        media: None,
        diagrams: Vec::new(),
        groups: Vec::new(),
        connectors: Vec::new(),
    }
}

fn set_text(slide: &mut Slide, role: &str, text: &str, tag: &str) {
    if let Some(element) = slide.elements.iter_mut().find(|item| item.id == role) {
        element.content.text = Some(text.to_string());
        element.content.html = Some(crate::utils::tagged_html(text, tag));
    }
}

/// Replaces the placeholder words with the generated poster copy. The layout
/// itself never changes, so a poster always typesets the same way.
pub fn apply_poster_text(slide: &mut Slide, text: &PosterText<'_>) {
    set_text(slide, ROLE_HEADLINE, text.headline, "h1");
    set_text(slide, ROLE_SUBHEAD, text.subhead, "p");
    for position in 0..FACT_COUNT {
        let fact = text.facts.get(position).map(String::as_str).unwrap_or("");
        set_text(slide, &format!("{ROLE_FACT}{position}"), fact, "p");
    }
    set_text(slide, ROLE_CALL_TEXT, text.call_to_action, "p");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::create_default_theme;

    fn text_of(slide: &Slide, role: &str) -> String {
        slide
            .elements
            .iter()
            .find(|element| element.id == role)
            .and_then(|element| element.content.text.clone())
            .unwrap_or_default()
    }

    #[test]
    fn the_poster_layout_has_a_headline_facts_and_a_call_to_action() {
        let slide = create_poster_slide(&create_default_theme());
        assert_eq!(slide.layout, "poster");
        assert!(!text_of(&slide, ROLE_HEADLINE).is_empty());
        assert!(!text_of(&slide, ROLE_SUBHEAD).is_empty());
        for position in 0..FACT_COUNT {
            assert!(!text_of(&slide, &format!("{ROLE_FACT}{position}")).is_empty());
        }
        assert!(!text_of(&slide, ROLE_CALL_TEXT).is_empty());
    }

    #[test]
    fn applying_text_never_retypesets_the_poster() {
        let mut slide = create_poster_slide(&create_default_theme());
        let before: Vec<(String, f64, f64)> = slide
            .elements
            .iter()
            .map(|element| {
                (
                    element.id.clone(),
                    element.x,
                    element.style.font_size.unwrap_or(0.0),
                )
            })
            .collect();
        let facts = vec!["First".to_string(), "Second".to_string()];
        apply_poster_text(
            &mut slide,
            &PosterText {
                headline: "Harbour Atlas",
                subhead: "A field guide",
                facts: &facts,
                call_to_action: "Book a demo",
            },
        );
        assert_eq!(text_of(&slide, ROLE_HEADLINE), "Harbour Atlas");
        assert_eq!(text_of(&slide, &format!("{ROLE_FACT}0")), "First");
        assert_eq!(text_of(&slide, &format!("{ROLE_FACT}1")), "Second");
        assert_eq!(text_of(&slide, &format!("{ROLE_FACT}2")), "");
        assert_eq!(text_of(&slide, ROLE_CALL_TEXT), "Book a demo");
        for (index, element) in slide.elements.iter().enumerate() {
            assert_eq!(element.id, before[index].0);
            assert_eq!(element.x, before[index].1);
            assert_eq!(element.style.font_size.unwrap_or(0.0), before[index].2);
        }
    }

    #[test]
    fn the_band_ink_comes_from_the_theme() {
        let theme = create_default_theme();
        // A dark band takes the lightest theme neutral; a light band the ink.
        assert_eq!(contrast_ink("#171717", &theme), theme.colors.background);
        assert_eq!(contrast_ink("#ffffff", &theme), theme.colors.text);
        assert_eq!(
            contrast_ink(&theme.colors.primary, &theme),
            theme.colors.text,
            "the identity accent takes the identity ink"
        );
    }

    #[test]
    fn the_poster_fills_a_print_sheet() {
        let slide = create_poster_slide(&create_default_theme());
        assert!(
            crate::layouts::page_for_slide(&slide).is_print_ratio(),
            "a poster page is an A-series sheet"
        );
        let height = crate::layouts::POSTER_HEIGHT;
        assert!((height / CANVAS_WIDTH - crate::layouts::A_SERIES_RATIO).abs() < 0.001);
        for element in &slide.elements {
            assert!(
                element.x >= 0.0 && element.y >= 0.0,
                "{} starts outside the sheet",
                element.id
            );
            assert!(
                element.x + element.width <= CANVAS_WIDTH + 0.001,
                "{} runs past the right edge",
                element.id
            );
            assert!(
                element.y + element.height <= height + 0.001,
                "{} runs past the bottom edge",
                element.id
            );
        }
    }
}
