//! Poster layout — trusted components only (#3095).
//!
//! A poster is one slide with a headline, a subhead, three supporting facts and
//! a call to action. Every box, colour and font comes from this builder; a
//! prompt-to-poster request only supplies the words through
//! [`apply_poster_text`], so no generated markup can reach a slide.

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

const CANVAS_WIDTH: f64 = 960.0;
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

/// Readable ink for a filled band: a dark band takes white, a light band takes
/// near-black. Keeps the call to action legible in every theme without adding
/// a colour outside the theme palette.
fn contrast_ink(background: &str) -> String {
    let hex = background.trim_start_matches('#');
    let channel = |index: usize| -> f64 {
        hex.get(index * 2..index * 2 + 2)
            .and_then(|part| u8::from_str_radix(part, 16).ok())
            .map_or(0.0, f64::from)
    };
    let luminance = (0.299 * channel(0) + 0.587 * channel(1) + 0.114 * channel(2)) / 255.0;
    if luminance < 0.5 {
        "#ffffff".to_string()
    } else {
        "#111827".to_string()
    }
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
            text: None,
            html: None,
            src: None,
            shape_type: Some("rectangle".to_string()),
            chart_data: None,
            table_data: None,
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
            text: Some(placeholder.to_string()),
            html: Some(crate::utils::tagged_html(placeholder, tag)),
            src: None,
            shape_type: None,
            chart_data: None,
            table_data: None,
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
        },
        animations: vec![],
        z_index: index,
        locked: false,
    }
}

fn call_to_action_elements(theme: &PresentationTheme) -> Vec<SlideElement> {
    let mut band = shape(
        ROLE_CALL,
        60.0,
        452.0,
        560.0,
        64.0,
        &theme.colors.primary,
        4,
    );
    band.style.border_radius = Some(12.0);
    band.style.shadow = Some(ShadowStyle {
        color: "#0f172a1a".to_string(),
        blur: 18.0,
        offset_x: 0.0,
        offset_y: 6.0,
    });
    let ink = contrast_ink(&theme.colors.primary);
    let caption = text_box(
        ROLE_CALL_TEXT,
        "Call to action",
        "p",
        &TextBox {
            x: 84.0,
            y: 470.0,
            width: 512.0,
            height: 30.0,
            font_size: 20.0,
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
pub fn create_poster_slide(theme: &PresentationTheme) -> Slide {
    let mut elements = vec![
        shape(
            ROLE_BAND,
            0.0,
            0.0,
            CANVAS_WIDTH,
            14.0,
            &theme.colors.primary,
            1,
        ),
        shape(
            ROLE_RULE,
            60.0,
            206.0,
            180.0,
            6.0,
            &theme.colors.secondary,
            1,
        ),
        text_box(
            ROLE_HEADLINE,
            "Poster headline",
            "h1",
            &TextBox {
                x: 60.0,
                y: 76.0,
                width: 840.0,
                height: 120.0,
                font_size: 52.0,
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
                x: 60.0,
                y: 226.0,
                width: 760.0,
                height: 70.0,
                font_size: 22.0,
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
        let y = 310.0 + position as f64 * 42.0;
        elements.push(text_box(
            &format!("{ROLE_FACT}{position}"),
            &format!("Supporting fact {}", position + 1),
            "p",
            &TextBox {
                x: 60.0,
                y,
                width: 620.0,
                height: 34.0,
                font_size: 18.0,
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
        },
        notes: None,
        transition: None,
        transition_config: None,
        media: None,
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
    fn a_dark_band_keeps_white_ink() {
        assert_eq!(contrast_ink("#0f172a"), "#ffffff");
        assert_eq!(contrast_ink("#ffffff"), "#111827");
    }
}
