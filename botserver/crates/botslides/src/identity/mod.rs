//! Deck identity — the only palette a generated deck may use (#3169).
//!
//! The Slides shell resolves the active `--id-*` custom properties from
//! `:root` (`botui/ui/suite/slides/modules/00_identity.js`) and posts that
//! snapshot as `identity` on `POST /api/slides/generate` and
//! `POST /api/slides/refine`. [`DeckIdentity`] is the typed form of that
//! snapshot: the deck generator maps it to [`PresentationTheme`] and every
//! colour and font in a generated deck comes from it.
//!
//! When the snapshot is absent (an older client, a direct API call) the
//! documented identity defaults below are used. They are the literal `:root`
//! values of `botui/ui/suite/identity/tokens.css`, not a vendor palette, so a
//! deck generated without a shell still looks like General Bots.
//!
//! Snapshot values arrive over the wire, so every value is validated before it
//! reaches a slide: a colour is a hex/rgb/hsl literal or the default, a font is
//! a plain family stack, and a type step is a bounded number.

use crate::types::{PresentationTheme, Slide, ThemeColors, ThemeFonts};
use serde::{Deserialize, Serialize};

mod defaults;
mod sanitize;

pub use defaults::{
    DEFAULT_ACCENT, DEFAULT_ACCENT_TEXT, DEFAULT_FAMILY, DEFAULT_FONT, DEFAULT_INK, DEFAULT_LINE,
    DEFAULT_MUTED, DEFAULT_PAPER, DEFAULT_SURFACE, DEFAULT_TEXT, DEFAULT_TEXT_BASE,
    DEFAULT_TEXT_LG, DEFAULT_TEXT_SM, DEFAULT_TEXT_XS, IDENTITY_THEME_NAME,
};
use sanitize::{clean_color, clean_font, clean_series, clean_step, parse_rgb};

const MAX_SERIES: usize = 6;
const MAX_COLOR_CHARS: usize = 40;
const MAX_FONT_CHARS: usize = 120;
const MIN_TYPE_STEP: f64 = 6.0;
const MAX_TYPE_STEP: f64 = 96.0;
const MIN_TYPE_SCALE: f64 = 0.5;
const MAX_TYPE_SCALE: f64 = 2.0;

/// The `--id-*` snapshot the Slides shell sends with a deck request.
///
/// Field names match `GBIdentityTokens.snapshot()` exactly. Missing fields fall
/// back to the documented identity defaults, so `{}` and an absent snapshot
/// both mean "the default identity".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeckIdentity {
    /// `--id-accent`: the one colour a theme may change.
    pub accent: String,
    /// `--id-accent-text`: readable accent for type and chart series.
    pub accent_text: String,
    /// `--id-paper`: the page behind a surface.
    pub paper: String,
    /// `--id-surface-solid`: the deck background.
    pub surface: String,
    /// `--id-ink`: primary text.
    pub ink: String,
    /// `--id-text`: body text.
    pub text: String,
    /// `--id-muted`: secondary text and the last series colour.
    pub muted: String,
    /// `--id-line`: hairlines and rules.
    pub line: String,
    /// Heading stack (`--id-font-heading`).
    pub heading: String,
    /// Body stack (`--id-font-sans`).
    pub body: String,
    /// Type steps in px, resolved against the root font size by the shell.
    #[serde(deserialize_with = "sanitize::de_f64")]
    pub text_xs: f64,
    #[serde(deserialize_with = "sanitize::de_f64")]
    pub text_sm: f64,
    #[serde(deserialize_with = "sanitize::de_f64")]
    pub text_base: f64,
    #[serde(deserialize_with = "sanitize::de_f64")]
    pub text_lg: f64,
    /// Accent-derived series ladder (`GBIdentityTokens.series()`).
    pub series: Vec<String>,
}

impl DeckIdentity {
    /// The same identity with every wire value validated against the token
    /// contract. Invalid values fall back to the documented default instead of
    /// being rejected, so one odd key cannot break deck generation.
    pub fn normalized(&self) -> Self {
        let accent = clean_color(&self.accent, DEFAULT_ACCENT);
        let ink = clean_color(&self.ink, DEFAULT_INK);
        let muted = clean_color(&self.muted, DEFAULT_MUTED);
        let series = clean_series(&self.series, &accent, &ink, &muted);
        Self {
            accent,
            accent_text: clean_color(&self.accent_text, DEFAULT_ACCENT_TEXT),
            paper: clean_color(&self.paper, DEFAULT_PAPER),
            surface: clean_color(&self.surface, DEFAULT_SURFACE),
            ink,
            text: clean_color(&self.text, DEFAULT_TEXT),
            muted: muted.clone(),
            line: clean_color(&self.line, DEFAULT_LINE),
            heading: clean_font(&self.heading, DEFAULT_FONT),
            body: clean_font(&self.body, DEFAULT_FONT),
            text_xs: clean_step(self.text_xs, DEFAULT_TEXT_XS),
            text_sm: clean_step(self.text_sm, DEFAULT_TEXT_SM),
            text_base: clean_step(self.text_base, DEFAULT_TEXT_BASE),
            text_lg: clean_step(self.text_lg, DEFAULT_TEXT_LG),
            series,
        }
    }

    /// Maps the snapshot to the deck theme.
    ///
    /// Semantic roles are fixed by the layout engine: `primary` fills bands and
    /// chart series 1, `secondary` is series 2, `accent` is series 3,
    /// `background` is the surface, `text` is the ink and `text_light` is the
    /// muted neutral.
    pub fn theme(&self) -> PresentationTheme {
        let identity = self.normalized();
        let pick = |index: usize, fallback: &str| -> String {
            identity
                .series
                .get(index)
                .cloned()
                .unwrap_or_else(|| fallback.to_string())
        };
        PresentationTheme {
            name: IDENTITY_THEME_NAME.to_string(),
            colors: ThemeColors {
                primary: pick(0, &identity.accent),
                secondary: pick(1, &identity.accent_text),
                accent: pick(2, &identity.accent_text),
                background: identity.surface.clone(),
                text: identity.ink.clone(),
                text_light: identity.muted.clone(),
            },
            fonts: ThemeFonts {
                heading: identity.heading.clone(),
                body: identity.body.clone(),
            },
        }
    }

    /// How much the generated type grows or shrinks for the person's text-size
    /// preference, relative to `--id-text-base`.
    pub fn type_scale(&self) -> f64 {
        let base = clean_step(self.text_base, DEFAULT_TEXT_BASE);
        (base / DEFAULT_TEXT_BASE).clamp(MIN_TYPE_SCALE, MAX_TYPE_SCALE)
    }
}

/// True when a theme name means "follow the identity".
pub fn is_identity_theme(name: &str) -> bool {
    let name = name.trim();
    name.is_empty()
        || name.eq_ignore_ascii_case(IDENTITY_THEME_NAME)
        || name.eq_ignore_ascii_case("identity")
}

/// Applies the type-scale preference to a built slide. Sizes are points, not
/// the px steps themselves, so the same factor keeps the layout's proportions.
pub fn scale_slide_type(slide: &mut Slide, scale: f64) {
    let valid = scale.is_finite() && (MIN_TYPE_SCALE..=MAX_TYPE_SCALE).contains(&scale);
    if !valid {
        return;
    }
    for element in &mut slide.elements {
        if let Some(size) = element.style.font_size.as_mut() {
            *size = (*size * scale * 10.0).round() / 10.0;
        }
    }
}

/// Readable ink for a filled band: the theme neutral with the highest contrast
/// against the band, so a poster call to action stays legible without a colour
/// from outside the identity.
pub fn contrast_ink(background: &str, theme: &PresentationTheme) -> String {
    let band = luminance(background);
    let mut best = theme.colors.text.clone();
    let mut best_ratio = 0.0;
    for candidate in [
        &theme.colors.text,
        &theme.colors.background,
        &theme.colors.text_light,
    ] {
        let Some(ratio) = band
            .zip(luminance(candidate))
            .map(|(band, ink)| (band.max(ink) + 0.05) / (band.min(ink) + 0.05))
        else {
            continue;
        };
        if ratio > best_ratio {
            best_ratio = ratio;
            best = candidate.clone();
        }
    }
    best
}

/// Adds an alpha channel to a `#rrggbb` colour; anything else is returned as is.
pub fn with_alpha(color: &str, alpha: u8) -> String {
    let value = color.trim();
    let hex = value.strip_prefix('#');
    match hex {
        Some(hex) if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
            format!("{value}{alpha:02x}")
        }
        _ => value.to_string(),
    }
}

/// The first family of a CSS font stack — what a PPTX `<a:latin>` wants.
pub fn first_family(stack: &str) -> String {
    stack
        .split(',')
        .map(|family| family.trim().trim_matches('"').trim_matches('\''))
        .find(|family| !family.is_empty())
        .unwrap_or(DEFAULT_FAMILY)
        .to_string()
}

/// Typeface for a PPTX run: the deck's own family, else the identity default.
pub fn ppt_font(stack: Option<&str>) -> String {
    match stack {
        Some(stack) if !stack.trim().is_empty() => first_family(stack),
        _ => DEFAULT_FAMILY.to_string(),
    }
}

/// CSS font stack that keeps an authored typeface but adds local metric
/// fallbacks. A source deck naming `Arial` or `Calibri` must not drift to an
/// unrelated UI font when the original face is absent (#4186).
pub fn css_font_stack(value: Option<&str>) -> String {
    let raw = value.map(str::trim).unwrap_or("");
    if raw.is_empty() {
        return DEFAULT_FONT.to_string();
    }
    if raw.contains("var(") {
        let safe: String = raw
            .chars()
            .filter(|ch| !matches!(ch, ';' | '{' | '}' | '<' | '>' | '\\') && !ch.is_control())
            .collect();
        return safe.trim().to_string();
    }
    let mapped = match first_family(raw).to_ascii_lowercase().as_str() {
        "arial" => Some("Arial, \"Liberation Sans\", \"Helvetica Neue\", Helvetica, sans-serif"),
        "helvetica" => Some("Helvetica, Arial, \"Liberation Sans\", sans-serif"),
        "calibri" => Some("Calibri, Carlito, \"Segoe UI\", Arial, \"Liberation Sans\", sans-serif"),
        "aptos" => Some("Aptos, Carlito, Calibri, \"Segoe UI\", sans-serif"),
        "aptos display" => Some("Aptos Display, Carlito, Calibri, \"Segoe UI\", sans-serif"),
        "cambria" => Some("Cambria, Caladea, Georgia, \"Liberation Serif\", serif"),
        "times new roman" => Some("\"Times New Roman\", \"Liberation Serif\", Times, serif"),
        "georgia" => Some("Georgia, \"Liberation Serif\", Times, serif"),
        "courier new" => Some("\"Courier New\", \"Liberation Mono\", Courier, monospace"),
        "consolas" => Some("Consolas, \"Liberation Mono\", Menlo, monospace"),
        "verdana" => Some("Verdana, \"DejaVu Sans\", \"Liberation Sans\", sans-serif"),
        "tahoma" => Some("Tahoma, \"DejaVu Sans\", \"Liberation Sans\", sans-serif"),
        "trebuchet ms" => Some("\"Trebuchet MS\", \"DejaVu Sans\", \"Liberation Sans\", sans-serif"),
        "segoe ui" => Some("\"Segoe UI\", Carlito, Arial, \"Liberation Sans\", sans-serif"),
        _ => None,
    };
    if let Some(stack) = mapped {
        return stack.to_string();
    }
    let cleaned: Vec<String> = raw
        .split(',')
        .filter_map(|part| {
            let family: String = part
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .chars()
                .filter(|ch| {
                    !matches!(ch, ';' | '{' | '}' | '<' | '>' | '\\') && !ch.is_control()
                })
                .collect();
            let family = family.trim();
            if family.is_empty() {
                None
            } else if family.contains(' ') {
                Some(format!("\"{family}\""))
            } else {
                Some(family.to_string())
            }
        })
        .collect();
    if cleaned.is_empty() {
        return DEFAULT_FONT.to_string();
    }
    let mut stack = cleaned.join(", ");
    let lower = stack.to_ascii_lowercase();
    if !["sans-serif", "serif", "monospace", "system-ui", "cursive", "fantasy"]
        .iter()
        .any(|generic| lower.ends_with(generic))
    {
        stack.push_str(", sans-serif");
    }
    stack
}

/// WCAG relative luminance of a colour the identity can express.
pub fn luminance(color: &str) -> Option<f64> {
    parse_rgb(color).map(|channels| {
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(channels[0]) + 0.7152 * linear(channels[1]) + 0.0722 * linear(channels[2])
    })
}

#[cfg(test)]
mod tests;
