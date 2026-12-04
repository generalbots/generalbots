//! Documented identity defaults (#3169).
//!
//! Every literal here is the `:root` value of
//! `botui/ui/suite/identity/tokens.css`. They are used when a deck request
//! carries no identity snapshot, so a generated deck still looks like General
//! Bots instead of a vendor palette. Change a value here only when the same
//! token changes in `tokens.css`.

use super::DeckIdentity;

/// Accent default (`--id-accent`).
pub const DEFAULT_ACCENT: &str = "#FFA65B";
/// Readable accent for text (`--id-accent-text`).
pub const DEFAULT_ACCENT_TEXT: &str = "#A15304";
/// Page default (`--id-paper`).
pub const DEFAULT_PAPER: &str = "#fafafa";
/// Surface default (`--id-surface-solid`).
pub const DEFAULT_SURFACE: &str = "#ffffff";
/// Ink default (`--id-ink`).
pub const DEFAULT_INK: &str = "#171717";
/// Body text default (`--id-text`).
pub const DEFAULT_TEXT: &str = "#4d4d4d";
/// Muted default (`--id-muted`).
pub const DEFAULT_MUTED: &str = "#737373";
/// Hairline default (`--id-line`).
pub const DEFAULT_LINE: &str = "#e8e8e8";
/// Primary typeface of the default stack (`--id-font-heading`).
pub const DEFAULT_FAMILY: &str = "Geist";
/// Heading and body stack (`--id-font-heading` / `--id-font-sans`).
pub const DEFAULT_FONT: &str = "\"Geist\", system-ui, \"Segoe UI\", sans-serif";
/// Type scale (`--id-text-xs`, `--id-text-sm`, `--id-text-base`, `--id-text-lg`).
pub const DEFAULT_TEXT_XS: f64 = 10.0;
pub const DEFAULT_TEXT_SM: f64 = 12.0;
pub const DEFAULT_TEXT_BASE: f64 = 14.0;
pub const DEFAULT_TEXT_LG: f64 = 16.0;

/// Name a generated deck carries while it follows the identity.
pub const IDENTITY_THEME_NAME: &str = "Default";

impl Default for DeckIdentity {
    fn default() -> Self {
        Self {
            accent: DEFAULT_ACCENT.to_string(),
            accent_text: DEFAULT_ACCENT_TEXT.to_string(),
            paper: DEFAULT_PAPER.to_string(),
            surface: DEFAULT_SURFACE.to_string(),
            ink: DEFAULT_INK.to_string(),
            text: DEFAULT_TEXT.to_string(),
            muted: DEFAULT_MUTED.to_string(),
            line: DEFAULT_LINE.to_string(),
            heading: DEFAULT_FONT.to_string(),
            body: DEFAULT_FONT.to_string(),
            text_xs: DEFAULT_TEXT_XS,
            text_sm: DEFAULT_TEXT_SM,
            text_base: DEFAULT_TEXT_BASE,
            text_lg: DEFAULT_TEXT_LG,
            series: Vec::new(),
        }
    }
}
