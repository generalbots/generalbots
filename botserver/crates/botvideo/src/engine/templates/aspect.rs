//! Aspect ratio, validated selection and refusal vocabulary of the motion
//! catalog (#3098). Split out of `templates.rs` so the catalog file stays under
//! the size gate; these are the types the request path and the renderer share.

/// One aspect ratio a template can produce, written `W:H` in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AspectRatio {
    pub width: i32,
    pub height: i32,
}

impl AspectRatio {
    /// Parses a `W:H` label; the request surface and the catalog share this
    /// parser so a malformed label is a typed refusal in both places.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let (width_text, height_text) = trimmed
            .split_once(':')
            .ok_or_else(|| format!("aspect '{trimmed}' must be written as W:H"))?;
        let width: i32 = width_text
            .trim()
            .parse()
            .map_err(|_| format!("aspect '{trimmed}' has a non-numeric width"))?;
        let height: i32 = height_text
            .trim()
            .parse()
            .map_err(|_| format!("aspect '{trimmed}' has a non-numeric height"))?;
        if width <= 0 || height <= 0 {
            return Err(format!("aspect '{trimmed}' must be positive"));
        }
        Ok(Self { width, height })
    }

    /// `W:H` label used in responses, timeline frames and refusals.
    pub fn label(&self) -> String {
        format!("{}:{}", self.width, self.height)
    }
}

/// A validated `(template, duration, aspect)` selection: the parameters one
/// render run needs, after the catalog has accepted them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateSelection {
    pub duration_ms: i64,
    pub aspect: AspectRatio,
}

/// Why a template request is refused. Every variant carries only safe,
/// user-facing text; the HTTP surface turns it into a `400` body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateRefusal {
    /// No catalog entry with that id.
    UnknownTemplate(String),
    /// An explicit duration outside the template's declared bounds.
    DurationOutOfRange {
        requested_ms: i64,
        min_ms: i64,
        max_ms: i64,
    },
    /// A duration that is zero, negative or not a number.
    InvalidDuration(String),
    /// A well-formed aspect the template does not declare.
    UnsupportedAspect {
        requested: String,
        supported: Vec<String>,
    },
    /// An aspect label that is not `W:H`.
    InvalidAspect(String),
}

impl std::fmt::Display for TemplateRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownTemplate(id) => write!(f, "Unknown motion template '{id}'"),
            Self::DurationOutOfRange {
                requested_ms,
                min_ms,
                max_ms,
            } => write!(
                f,
                "duration_ms {requested_ms} is outside the {min_ms}..{max_ms} range of this template"
            ),
            Self::InvalidDuration(message) => write!(f, "{message}"),
            Self::UnsupportedAspect {
                requested,
                supported,
            } => write!(
                f,
                "aspect '{requested}' is not supported by this template (supported: {})",
                supported.join(", ")
            ),
            Self::InvalidAspect(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for TemplateRefusal {}
