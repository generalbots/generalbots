//! Data-only generation spec (#3095).
//!
//! A prompt produces this spec and nothing else. Every field is a value: a
//! layout *name* from [`SlideLayout`], a chart *kind* from [`ChartKind`], plain
//! text for every word. No field can carry markup, so a model answer can never
//! author HTML or JavaScript — it only chooses which trusted component is used
//! and what text goes inside it. [`validate_deck_spec`] is the gate that keeps
//! that promise for payloads that arrive over the wire.

use serde::{Deserialize, Serialize};

/// Smallest deck a prompt may ask for: a single-slide deck is a poster sheet,
/// and a prompt that names one page must not be rejected.
pub const MIN_SLIDES: usize = 1;
/// Largest deck a prompt may ask for; a bigger ask is clamped, not rejected.
pub const MAX_SLIDES: usize = 30;
/// Default deck size when the prompt does not say.
pub const DEFAULT_PAGES: usize = 6;

pub const MAX_TITLE_CHARS: usize = 96;
pub const MAX_BULLET_CHARS: usize = 180;
pub const MAX_BULLETS: usize = 6;
pub const MAX_FACTS: usize = 3;
pub const MAX_SERIES: usize = 4;
pub const MAX_POINTS: usize = 12;
pub const MAX_LABEL_CHARS: usize = 32;
pub const MAX_TEXT_CHARS: usize = 600;

/// Reads an optional count sent either as a number or as a string ("6").
pub(crate) fn de_opt_usize<'de, D>(deserializer: D) -> Result<Option<usize>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(number)) => number.as_u64().map(|value| value as usize),
        Some(serde_json::Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    })
}

/// Reads an optional seed sent either as a number or as a string ("42"), so a
/// shell that keeps the seed in a text field still gets a deterministic deck.
pub(crate) fn de_opt_u64<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(number)) => number.as_u64(),
        Some(serde_json::Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    })
}

/// Layouts a generated slide may request. The name is the trusted component,
/// never a template: [`crate::deckgen::layout`] resolves it to a builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideLayout {
    Title,
    Section,
    Content,
    TwoColumn,
    Chart,
    Closing,
}

impl SlideLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Section => "section",
            Self::Content => "content",
            Self::TwoColumn => "two_column",
            Self::Chart => "chart",
            Self::Closing => "closing",
        }
    }

    /// Reads a layout name from an outline written by a model.
    ///
    /// A model writes "two-column", "Two Columns" or "cover"; the name is
    /// normalised and resolved against this closed list, so an unknown name is
    /// a refusal rather than a fall-through to some default layout.
    pub fn from_name(name: &str) -> Option<Self> {
        let normalised = name.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match normalised.as_str() {
            "title" | "cover" | "opening" => Some(Self::Title),
            "section" | "chapter" => Some(Self::Section),
            "content" | "bullet" | "bullets" | "body" => Some(Self::Content),
            "two_column" | "two_columns" | "twocolumn" | "columns" => Some(Self::TwoColumn),
            "chart" | "graph" | "data" => Some(Self::Chart),
            "closing" | "end" | "summary" => Some(Self::Closing),
            _ => None,
        }
    }
}

/// Chart shapes the chart component draws. Every value maps to a chart type the
/// PPTX writer already understands (`crate::pptx::chart`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    Column,
    Bar,
    Line,
    Pie,
    Doughnut,
    Area,
}

impl ChartKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Column => "column",
            Self::Bar => "horizontal",
            Self::Line => "line",
            Self::Pie => "pie",
            Self::Doughnut => "doughnut",
            Self::Area => "area",
        }
    }

    /// Resolves the words a refinement command uses ("bar chart", "pie").
    pub fn from_words(words: &str) -> Option<Self> {
        let lowered = words.to_ascii_lowercase();
        if lowered.contains("doughnut") || lowered.contains("donut") {
            Some(Self::Doughnut)
        } else if lowered.contains("pie") {
            Some(Self::Pie)
        } else if lowered.contains("line") || lowered.contains("trend") {
            Some(Self::Line)
        } else if lowered.contains("area") {
            Some(Self::Area)
        } else if lowered.contains("horizontal") || lowered.contains("bar") {
            Some(Self::Bar)
        } else if lowered.contains("column") || lowered.contains("vertical") {
            Some(Self::Column)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSeriesSpec {
    pub label: String,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSpec {
    pub kind: ChartKind,
    pub title: String,
    pub labels: Vec<String>,
    pub series: Vec<ChartSeriesSpec>,
    /// True when the numbers were shaped by the generator rather than taken
    /// from the prompt, so the chart title can say so.
    #[serde(default)]
    pub illustrative: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlideSpec {
    pub layout: SlideLayout,
    pub title: String,
    pub bullets: Vec<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub chart: Option<ChartSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PosterSpec {
    pub headline: String,
    pub subhead: String,
    pub facts: Vec<String>,
    pub call_to_action: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckSpec {
    pub topic: String,
    pub audience: String,
    pub page_count: usize,
    pub theme: String,
    pub slides: Vec<SlideSpec>,
    pub poster: PosterSpec,
}

/// Strips control characters, collapses runs of whitespace and drops markup.
///
/// The `<`/`>` rejection is what makes "no inline HTML" structural instead of
/// a best effort: text that would open a tag is shortened at that point.
pub(crate) fn sanitize_text(text: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max_chars));
    let mut pending_space = false;
    for ch in text.chars() {
        if ch == '<' || ch == '>' {
            break;
        }
        // Whitespace — a space, a tab or a line break — becomes one space; any
        // other control character is dropped rather than spliced into the text.
        if ch.is_whitespace() || ch.is_control() {
            pending_space = !out.is_empty();
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        if out.chars().count() >= max_chars {
            break;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

/// One line of body text with a leading list marker the exporters understand.
pub(crate) fn bullet_line(text: &str) -> String {
    format!("- {}", sanitize_text(text, MAX_BULLET_CHARS))
}

fn validate_chart(chart: &ChartSpec) -> Result<(), String> {
    let labels = chart.labels.len();
    if labels == 0 || labels > MAX_POINTS {
        return Err(format!(
            "a chart needs between 1 and {MAX_POINTS} labels, got {labels}"
        ));
    }
    if chart.series.is_empty() || chart.series.len() > MAX_SERIES {
        return Err(format!(
            "a chart needs between 1 and {MAX_SERIES} series, got {}",
            chart.series.len()
        ));
    }
    for series in &chart.series {
        if series.values.len() != labels {
            return Err("every series must carry one value per label".to_string());
        }
        if series.values.iter().any(|value| !value.is_finite()) {
            return Err("chart values must be finite numbers".to_string());
        }
    }
    Ok(())
}

/// Rejects a spec that would ask for something the layout engine cannot build.
///
/// The checks are also the security boundary: no text field may carry `<` or
/// `>`, so no payload can smuggle markup, attributes or a script into a slide.
pub fn validate_deck_spec(spec: &DeckSpec) -> Result<(), String> {
    let reject_markup = |field: &str, value: &str| {
        if value.contains('<') || value.contains('>') {
            Err(format!("{field} carries markup in its text"))
        } else {
            Ok(())
        }
    };
    if spec.topic.trim().is_empty() {
        return Err("a deck spec needs a topic".to_string());
    }
    for (field, value) in [
        ("topic", spec.topic.as_str()),
        ("audience", spec.audience.as_str()),
        ("theme", spec.theme.as_str()),
        ("poster headline", spec.poster.headline.as_str()),
        ("poster subhead", spec.poster.subhead.as_str()),
        ("poster call_to_action", spec.poster.call_to_action.as_str()),
    ] {
        reject_markup(field, value)?;
    }
    for (index, fact) in spec.poster.facts.iter().enumerate() {
        reject_markup(&format!("poster fact {index}"), fact)?;
    }
    if spec.page_count < MIN_SLIDES || spec.page_count > MAX_SLIDES {
        return Err(format!(
            "page_count must be between {MIN_SLIDES} and {MAX_SLIDES}, got {}",
            spec.page_count
        ));
    }
    if spec.slides.len() != spec.page_count {
        return Err(format!(
            "a {}-page spec must carry {} slides, got {}",
            spec.page_count,
            spec.page_count,
            spec.slides.len()
        ));
    }
    for (index, slide) in spec.slides.iter().enumerate() {
        if slide.title.trim().is_empty() {
            return Err(format!("slide {index} has no title"));
        }
        if slide.bullets.len() > MAX_BULLETS {
            return Err(format!(
                "slide {index} carries {} bullets, the maximum is {MAX_BULLETS}",
                slide.bullets.len()
            ));
        }
        for text in std::iter::once(&slide.title).chain(slide.bullets.iter()) {
            reject_markup(&format!("slide {index}"), text)?;
        }
        if let Some(notes) = &slide.notes {
            reject_markup(&format!("slide {index} notes"), notes)?;
        }
        match &slide.chart {
            Some(chart) => {
                reject_markup(&format!("slide {index} chart title"), &chart.title)?;
                for label in &chart.labels {
                    reject_markup(&format!("slide {index} chart label"), label)?;
                }
                for series in &chart.series {
                    reject_markup(&format!("slide {index} chart series label"), &series.label)?;
                }
                validate_chart(chart)?
            }
            None if slide.layout == SlideLayout::Chart => {
                return Err(format!("slide {index} is a chart slide without a chart"))
            }
            None => {}
        }
        if let Some(notes) = &slide.notes {
            if notes.contains('<') || notes.contains('>') {
                return Err(format!("slide {index} carries markup in its notes"));
            }
        }
    }
    for text in [
        &spec.poster.headline,
        &spec.poster.subhead,
        &spec.poster.call_to_action,
    ]
    .into_iter()
    .chain(spec.poster.facts.iter())
    {
        if text.contains('<') || text.contains('>') {
            return Err("the poster carries markup in its text".to_string());
        }
    }
    if spec.poster.facts.len() > MAX_FACTS {
        return Err(format!(
            "the poster carries {} facts, the maximum is {MAX_FACTS}",
            spec.poster.facts.len()
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
