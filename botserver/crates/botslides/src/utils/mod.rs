use crate::identity::{DeckIdentity, DEFAULT_FONT, IDENTITY_THEME_NAME};
use crate::types::{
    ElementContent, ElementStyle, PresentationTheme, SlideElement, ThemeColors, ThemeFonts,
};
use uuid::Uuid;

pub(crate) struct TextElementParams {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) font_size: f64,
    pub(crate) bold: bool,
}

/// Resolves a theme-picker preset id to a full theme. The picker posts only
/// the preset name, while the API expects a theme object.
///
/// The presets are explicit choices a person makes in the picker. A generated
/// deck does not use them: without a pick, it follows the active identity
/// ([`DeckIdentity`]) and an unknown or empty name resolves to the documented
/// identity defaults — never a vendor palette (#3169).
pub fn theme_from_name(name: &str) -> PresentationTheme {
    let preset = match name {
        "corporate" => Some(("#1e40af", "#0891b2", "#475569", "#f1f5f9", "#0f172a")),
        "creative" => Some(("#ec4899", "#8b5cf6", "#6b7280", "#fff7ed", "#1f2937")),
        "minimal" => Some(("#475569", "#94a3b8", "#64748b", "#fafafa", "#111827")),
        "dark" => Some(("#0f172a", "#3b82f6", "#94a3b8", "#0f172a", "#f8fafc")),
        "warm" => Some(("#dc2626", "#f59e0b", "#92400e", "#fef3c7", "#7c2d12")),
        "nature" => Some(("#16a34a", "#65a30d", "#166534", "#f0fdf4", "#14532d")),
        "ocean" => Some(("#0369a1", "#0ea5e9", "#075985", "#e0f2fe", "#0c4a6e")),
        "sunset" => Some(("#ea580c", "#facc15", "#9a3412", "#fffbeb", "#7c2d12")),
        "midnight" => Some(("#1e1b4b", "#6366f1", "#4338ca", "#e0e7ff", "#1e1b4b")),
        _ => None,
    };
    match preset {
        Some((primary, secondary, text_light, background, text)) => PresentationTheme {
            name: name.to_string(),
            colors: ThemeColors {
                primary: primary.to_string(),
                secondary: secondary.to_string(),
                accent: secondary.to_string(),
                background: background.to_string(),
                text: text.to_string(),
                text_light: text_light.to_string(),
            },
            fonts: ThemeFonts {
                heading: DEFAULT_FONT.to_string(),
                body: DEFAULT_FONT.to_string(),
            },
        },
        None => {
            let mut theme = DeckIdentity::default().theme();
            theme.name = if name.trim().is_empty() {
                IDENTITY_THEME_NAME.to_string()
            } else {
                name.to_string()
            };
            theme
        }
    }
}

/// The theme a deck starts with: the documented identity defaults from
/// `identity/tokens.css`, not a vendor palette.
pub fn create_default_theme() -> PresentationTheme {
    DeckIdentity::default().theme()
}

pub(crate) fn create_text_element(
    text: &str,
    params: &TextElementParams,
    theme: &PresentationTheme,
) -> SlideElement {
    SlideElement {
        id: Uuid::new_v4().to_string(),
        element_type: "text".to_string(),
        x: params.x,
        y: params.y,
        width: params.width,
        height: params.height,
        rotation: 0.0,
        content: ElementContent {
            alt: None,
            text: Some(text.to_string()),
            html: Some(format!("<p>{text}</p>")),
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
            font_family: Some(theme.fonts.body.clone()),
            font_size: Some(params.font_size),
            font_weight: if params.bold {
                Some("bold".to_string())
            } else {
                None
            },
            font_style: None,
            text_align: Some("left".to_string()),
            vertical_align: Some("top".to_string()),
            color: Some(theme.colors.text.clone()),
            line_height: None,
            border_radius: None,
            rtl: None,
            bullet: None,
            font_scale: None,
        },
        animations: vec![],
        z_index: 0,
        locked: false,
    }
}

mod builders;
mod markdown;

pub use builders::{create_blank_slide, create_content_slide, create_title_slide};
pub use markdown::slides_from_markdown;

/// Wraps escaped text in one fixed tag.
///
/// Generated slides only ever carry `<p>`/`<h1>`/`<h2>` markup built here, so a
/// prompt or a model answer cannot inject attributes, scripts or any other
/// element into a deck (#3095).
pub(crate) fn tagged_html(text: &str, tag: &str) -> String {
    let mut escaped = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            // Each entity is assembled from parts, so the escape is total: no
            // character that could open markup survives into the tag.
            '&' => {
                escaped.push('&');
                escaped.push_str("amp;");
            }
            '<' => {
                escaped.push('&');
                escaped.push_str("lt;");
            }
            '>' => {
                escaped.push('&');
                escaped.push_str("gt;");
            }
            other => escaped.push(other),
        }
    }
    format!("<{tag}>{escaped}</{tag}>")
}

pub fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

#[cfg(test)]
mod tests;
