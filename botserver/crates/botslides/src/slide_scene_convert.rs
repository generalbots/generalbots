//! Model-to-scene record conversion helpers for the slide scene adapter.

use botooxml::display_list::{Color, ImageCrop, Rect};
use botooxml::scene::{
    PlaceholderRef, ShapeRecord, TextBox, TextFormat, UnsupportedFeature, UnsupportedKind,
};

use crate::pptx::{
    InheritedElement, InheritedElementKind, ResolvedPlaceholder, ResolvedTextStyle,
};
use crate::types::{ElementStyle, Slide, SlideElement};

pub(super) fn inherited_key(element: &InheritedElement, index: usize) -> String {
    let ident = element
        .id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            element
                .name
                .as_deref()
                .filter(|value| !value.trim().is_empty())
        })
        .map(str::to_string)
        .unwrap_or_else(|| format!("idx-{index}"));
    format!("inherited:{}:{}:{ident}", element.origin.as_str(), element.part)
}

pub(super) fn slide_element_key(slide: &Slide, element: &SlideElement, index: usize) -> String {
    let ident = if element.id.trim().is_empty() {
        format!("idx-{index}")
    } else {
        element.id.trim().to_string()
    };
    format!("slide:{}:{ident}", slide.id)
}

pub(super) fn placeholder_ref(placeholder: &ResolvedPlaceholder) -> PlaceholderRef {
    PlaceholderRef {
        kind: placeholder.ph_type.clone(),
        idx: placeholder
            .ph_idx
            .as_deref()
            .and_then(|value| value.trim().parse::<u32>().ok()),
    }
}

pub(super) fn inherited_record(element: &InheritedElement, uid: u32) -> ShapeRecord {
    let frame = &element.frame;
    let bounds = Rect::new(frame.x, frame.y, frame.width, frame.height);
    let name = element
        .name
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| match element.kind {
            InheritedElementKind::Picture => "Inherited picture".to_string(),
            InheritedElementKind::Shape => "Inherited shape".to_string(),
        });
    let mut record = ShapeRecord::new(uid, &name, bounds);
    record.rotation_deg = if element.rotation != 0.0 {
        element.rotation
    } else {
        frame.rotation
    };
    record.fill = parse_color(element.fill.as_deref());
    record.text_box = inherited_text_box(element);
    if matches!(element.kind, InheritedElementKind::Picture)
        || element.image_src.is_some()
        || element.media_part.is_some()
    {
        record.unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::EmbeddedMedia,
            &format!("inherited-picture:{name}"),
        ));
    }
    record
}

pub(super) fn slide_element_record(
    element: &SlideElement,
    uid: u32,
    placeholder: Option<PlaceholderRef>,
) -> ShapeRecord {
    let bounds = Rect::new(element.x, element.y, element.width, element.height);
    let mut record = ShapeRecord::new(uid, &slide_element_name(element), bounds);
    record.placeholder = placeholder;
    record.rotation_deg = element.rotation;
    record.z_index = element.z_index;
    record.fill = parse_color(element.style.fill.as_deref());
    record.crop = element.content.crop.map(|crop| ImageCrop {
        left: crop.left,
        top: crop.top,
        right: crop.right,
        bottom: crop.bottom,
    });
    record.text_box = slide_text_box(element);

    for animation in &element.animations {
        record.unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::Animation,
            &format!("element-animation:{}", animation.animation_type),
        ));
    }
    if element.style.shadow.is_some() {
        record.unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::Effect,
            "element-shadow",
        ));
    }
    match element.element_type.as_str() {
        "image" | "media" => record.unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::EmbeddedMedia,
            &format!("element-{}", element.element_type),
        )),
        "unsupported" => {
            let kind = unsupported_kind_for_text(element.content.text.as_deref());
            record.unsupported.push(UnsupportedFeature::preserved(
                kind,
                element
                    .content
                    .text
                    .as_deref()
                    .unwrap_or("unsupported-graphic"),
            ));
        }
        "chart" => record.unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::Unknown,
            "element-chart",
        )),
        "table" => record.unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::Unknown,
            "element-table",
        )),
        _ => {}
    }
    if element
        .content
        .shape_type
        .as_deref()
        .is_some_and(|value| value.to_ascii_lowercase().contains("smartart"))
    {
        record.unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::SmartArt,
            "shape-smartart",
        ));
    }
    record
}

fn unsupported_kind_for_text(text: Option<&str>) -> UnsupportedKind {
    let lower = text.unwrap_or("").to_ascii_lowercase();
    if lower.contains("smartart") || lower.contains("diagram") {
        UnsupportedKind::SmartArt
    } else if lower.contains("embedded") || lower.contains("ole") {
        UnsupportedKind::EmbeddedMedia
    } else {
        UnsupportedKind::Unknown
    }
}

fn slide_element_name(element: &SlideElement) -> String {
    if let Some(line) = element
        .content
        .text
        .as_deref()
        .and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty()))
    {
        return line.to_string();
    }
    if let Some(shape_type) = element.content.shape_type.as_deref() {
        if !shape_type.trim().is_empty() {
            return shape_type.to_string();
        }
    }
    if !element.id.trim().is_empty() {
        return element.id.clone();
    }
    element.element_type.clone()
}

fn paragraphs(text: &str) -> Vec<String> {
    text.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn slide_text_box(element: &SlideElement) -> Option<TextBox> {
    let text = element.content.text.as_deref()?;
    let paragraphs = paragraphs(text);
    if paragraphs.is_empty() {
        return None;
    }
    Some(TextBox {
        paragraphs,
        format: text_format_from_style(&element.style),
    })
}

fn inherited_text_box(element: &InheritedElement) -> Option<TextBox> {
    let text = element.text.as_deref()?;
    let paragraphs = paragraphs(text);
    if paragraphs.is_empty() {
        return None;
    }
    Some(TextBox {
        paragraphs,
        format: text_format_from_resolved(&element.style),
    })
}

fn text_format_from_style(style: &ElementStyle) -> TextFormat {
    TextFormat {
        font_family: style
            .font_family
            .clone()
            .filter(|family| !family.trim().is_empty()),
        font_size_css_px: style
            .font_size
            .filter(|size| size.is_finite() && *size > 0.0),
        bold: style
            .font_weight
            .as_deref()
            .is_some_and(|weight| weight.eq_ignore_ascii_case("bold")),
        italic: style
            .font_style
            .as_deref()
            .is_some_and(|slant| slant.eq_ignore_ascii_case("italic")),
        color: parse_color(style.color.as_deref()),
        direction: None,
    }
}

fn text_format_from_resolved(style: &ResolvedTextStyle) -> TextFormat {
    TextFormat {
        font_family: style
            .font_family
            .clone()
            .filter(|family| !family.trim().is_empty()),
        font_size_css_px: style
            .font_size
            .filter(|size| size.is_finite() && *size > 0.0),
        bold: style.bold.unwrap_or(false),
        italic: style.italic.unwrap_or(false),
        color: parse_color(style.color.as_deref()),
        direction: None,
    }
}

fn parse_color(value: Option<&str>) -> Option<Color> {
    let value = value?.trim();
    let hex = value.strip_prefix('#').unwrap_or(value);
    let (r, g, b) = if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        )
    } else if hex.len() == 3 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        (
            u8::from_str_radix(&hex[0..1], 16).ok()? * 17,
            u8::from_str_radix(&hex[1..2], 16).ok()? * 17,
            u8::from_str_radix(&hex[2..3], 16).ok()? * 17,
        )
    } else {
        return None;
    };
    Some(Color { r, g, b, a: 255 })
}
