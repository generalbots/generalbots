//! Parsing a model-authored outline into a [`DeckSpec`] (#3095).
//!
//! A model answers with data, never with a deck: a JSON outline carrying a
//! topic and a list of slides. This module is the only place that answer becomes
//! a spec, and it does so in one step — it reads the whole answer, sanitises
//! every word, builds the whole spec and validates it. If anything does not fit
//! it returns a typed [`DeckError`] and the caller has no partial deck to save.
//!
//! The outline is untrusted input. Every text field is cut at `<`/`>`, every
//! count is bounded by the spec limits and every layout name is resolved against
//! [`SlideLayout::from_name`], so an answer can choose a trusted component and
//! its words and nothing else. A fenced answer (```` ```json … ``` ````) is
//! accepted, because that is how a model usually writes it.

use super::refusal::DeckError;
use super::spec::{
    bullet_line, sanitize_text, validate_deck_spec, ChartKind, ChartSeriesSpec, ChartSpec,
    DeckSpec, PosterSpec, SlideLayout, SlideSpec, MAX_BULLETS, MAX_FACTS, MAX_LABEL_CHARS,
    MAX_POINTS, MAX_SERIES, MAX_SLIDES, MAX_TEXT_CHARS, MAX_TITLE_CHARS,
};
use serde::Deserialize;

const DEFAULT_CHART_KIND: &str = "column";
const MAX_LAYOUT_NAME_CHARS: usize = 32;
const MAX_THEME_NAME_CHARS: usize = 32;

/// A fenced answer carries the JSON inside the fence.
fn strip_code_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    // Drop the language tag on the opening fence line.
    let body = match rest.find('\n') {
        Some(newline) => &rest[newline + 1..],
        None => rest,
    };
    body.trim_end().strip_suffix("```").unwrap_or(body).trim()
}

#[derive(Debug, Deserialize)]
struct ModelOutline {
    #[serde(default)]
    topic: String,
    #[serde(default)]
    audience: String,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    slides: Vec<ModelSlide>,
    #[serde(default)]
    poster: Option<ModelPoster>,
}

#[derive(Debug, Deserialize)]
struct ModelSlide {
    #[serde(default)]
    layout: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    bullets: Vec<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    chart: Option<ModelChart>,
}

#[derive(Debug, Deserialize)]
struct ModelChart {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    series: Vec<ModelSeries>,
}

#[derive(Debug, Deserialize)]
struct ModelSeries {
    #[serde(default)]
    label: String,
    #[serde(default)]
    values: Vec<f64>,
}

#[derive(Debug, Deserialize)]
struct ModelPoster {
    #[serde(default)]
    headline: String,
    #[serde(default)]
    subhead: String,
    #[serde(default)]
    facts: Vec<String>,
    #[serde(default, alias = "callToAction", alias = "cta")]
    call_to_action: String,
}

/// Reads a slide title, falling back to its position so a title-less slide is
/// still a slide rather than a refusal.
fn slide_title(raw: &str, index: usize) -> String {
    let title = sanitize_text(raw, MAX_TITLE_CHARS);
    if title.is_empty() {
        format!("Slide {}", index + 1)
    } else {
        title
    }
}

/// Reads a body line as one bullet, dropping a list marker the model wrote.
fn model_bullet(raw: &str) -> String {
    let text = raw.trim().trim_start_matches(['-', '*', '•']).trim();
    bullet_line(text)
}

fn model_chart(chart: &ModelChart, title: &str, index: usize) -> Result<ChartSpec, DeckError> {
    let labels: Vec<String> = chart
        .labels
        .iter()
        .take(MAX_POINTS)
        .map(|label| sanitize_text(label, MAX_LABEL_CHARS))
        .collect();
    if labels.is_empty() {
        return Err(DeckError::unparseable(&format!(
            "slide {} is a chart without labels",
            index + 1
        )));
    }
    if chart.series.is_empty() || chart.series.len() > MAX_SERIES {
        return Err(DeckError::unparseable(&format!(
            "slide {} carries {} chart series, expected 1 to {MAX_SERIES}",
            index + 1,
            chart.series.len()
        )));
    }
    let mut series = Vec::with_capacity(chart.series.len());
    for item in &chart.series {
        let values: Vec<f64> = item.values.iter().copied().take(MAX_POINTS).collect();
        if values.len() != labels.len() {
            return Err(DeckError::unparseable(&format!(
                "slide {} carries {} values for {} labels",
                index + 1,
                values.len(),
                labels.len()
            )));
        }
        if values.iter().any(|value| !value.is_finite()) {
            return Err(DeckError::unparseable(&format!(
                "slide {} carries a chart value that is not a finite number",
                index + 1
            )));
        }
        series.push(ChartSeriesSpec {
            label: sanitize_text(&item.label, MAX_LABEL_CHARS),
            values,
        });
    }
    let kind = chart
        .kind
        .as_deref()
        .and_then(ChartKind::from_words)
        .unwrap_or_else(|| ChartKind::from_words(DEFAULT_CHART_KIND).unwrap_or(ChartKind::Column));
    let chart_title = sanitize_text(&chart.title, MAX_TITLE_CHARS);
    Ok(ChartSpec {
        kind,
        title: if chart_title.is_empty() {
            title.to_string()
        } else {
            chart_title
        },
        labels,
        series,
        illustrative: false,
    })
}

fn model_slide(raw: &ModelSlide, index: usize) -> Result<SlideSpec, DeckError> {
    let layout = match SlideLayout::from_name(&raw.layout) {
        Some(layout) => layout,
        None => {
            return Err(DeckError::unparseable(&format!(
                "slide {} names an unknown layout \"{}\"",
                index + 1,
                sanitize_text(&raw.layout, MAX_LAYOUT_NAME_CHARS)
            )))
        }
    };
    let title = slide_title(&raw.title, index);
    let bullets: Vec<String> = raw
        .bullets
        .iter()
        .take(MAX_BULLETS)
        .map(|bullet| model_bullet(bullet))
        .filter(|bullet| bullet.as_str() != "- ")
        .collect();
    let notes = raw
        .notes
        .as_deref()
        .map(|notes| sanitize_text(notes, MAX_TEXT_CHARS))
        .filter(|notes| !notes.is_empty());
    let chart = match (&raw.chart, layout) {
        (Some(chart), SlideLayout::Chart) => Some(model_chart(chart, &title, index)?),
        (None, SlideLayout::Chart) => {
            return Err(DeckError::unparseable(&format!(
                "slide {} is a chart slide without chart data",
                index + 1
            )))
        }
        _ => None,
    };
    Ok(SlideSpec {
        layout,
        title,
        bullets,
        notes,
        chart,
    })
}

fn model_topic(outline: &ModelOutline, slides: &[SlideSpec]) -> Result<String, DeckError> {
    let topic = sanitize_text(&outline.topic, 120);
    if !topic.is_empty() {
        return Ok(topic);
    }
    // A model may omit the topic and let the cover slide carry it.
    let first = slides
        .first()
        .map(|slide| sanitize_text(&slide.title, 120))
        .unwrap_or_default();
    if first.is_empty() {
        return Err(DeckError::unparseable(
            "the outline carries neither a topic nor a slide title",
        ));
    }
    Ok(first)
}

fn poster_facts(slides: &[SlideSpec]) -> Vec<String> {
    slides
        .iter()
        .filter(|slide| slide.layout == SlideLayout::Content)
        .flat_map(|slide| slide.bullets.iter().cloned())
        .take(MAX_FACTS)
        .map(|fact| sanitize_text(fact.trim_start_matches("- "), 180))
        .collect()
}

fn model_poster(outline: &ModelOutline, slides: &[SlideSpec], topic: &str) -> PosterSpec {
    let audience = sanitize_text(&outline.audience, 60);
    let subhead_default = if audience.is_empty() {
        "A one page summary of the deck".to_string()
    } else {
        format!("Prepared for {audience}")
    };
    let Some(poster) = &outline.poster else {
        // No poster section: the poster repeats the deck's own opening facts.
        return PosterSpec {
            headline: topic.to_string(),
            subhead: subhead_default,
            facts: poster_facts(slides),
            call_to_action: "Review and agree the next step".to_string(),
        };
    };
    let headline = sanitize_text(&poster.headline, MAX_TITLE_CHARS);
    let subhead = sanitize_text(&poster.subhead, MAX_TEXT_CHARS);
    let call_to_action = sanitize_text(&poster.call_to_action, MAX_TEXT_CHARS);
    let facts: Vec<String> = poster
        .facts
        .iter()
        .take(MAX_FACTS)
        .map(|fact| sanitize_text(fact.trim_start_matches(['-', '*', '•']).trim(), 180))
        .collect();
    PosterSpec {
        headline: if headline.is_empty() {
            topic.to_string()
        } else {
            headline
        },
        subhead: if subhead.is_empty() {
            subhead_default
        } else {
            subhead
        },
        facts: if facts.is_empty() {
            poster_facts(slides)
        } else {
            facts
        },
        call_to_action: if call_to_action.is_empty() {
            "Review and agree the next step".to_string()
        } else {
            call_to_action
        },
    }
}

fn build_spec(outline: ModelOutline) -> Result<DeckSpec, DeckError> {
    if outline.slides.is_empty() {
        return Err(DeckError::NoSlides);
    }
    if outline.slides.len() > MAX_SLIDES {
        return Err(DeckError::TooManySlides {
            found: outline.slides.len(),
            max: MAX_SLIDES,
        });
    }
    let mut slides = Vec::with_capacity(outline.slides.len());
    for (index, raw) in outline.slides.iter().enumerate() {
        slides.push(model_slide(raw, index)?);
    }
    let topic = model_topic(&outline, &slides)?;
    let audience = sanitize_text(&outline.audience, 60);
    let theme = outline
        .theme
        .as_deref()
        .map(|theme| sanitize_text(theme, MAX_THEME_NAME_CHARS))
        .filter(|theme| !theme.is_empty())
        .unwrap_or_else(|| crate::identity::IDENTITY_THEME_NAME.to_string());
    let poster = model_poster(&outline, &slides, &topic);
    let spec = DeckSpec {
        topic,
        audience,
        page_count: slides.len(),
        theme,
        slides,
        poster,
    };
    match validate_deck_spec(&spec) {
        Ok(()) => Ok(spec),
        Err(detail) => Err(DeckError::invalid_spec(&detail)),
    }
}

/// Parses a model answer into the whole deck spec, or refuses it whole.
///
/// The returned spec is ready for the layout engine and has passed
/// [`validate_deck_spec`]; there is no partially valid value to leak.
pub fn parse_model_outline(raw: &str) -> Result<DeckSpec, DeckError> {
    let body = strip_code_fence(raw);
    if body.is_empty() {
        return Err(DeckError::unparseable("the answer was empty"));
    }
    let outline: ModelOutline = match serde_json::from_str(body) {
        Ok(outline) => outline,
        Err(error) => {
            return Err(DeckError::unparseable(&format!(
                "the answer is not a slide outline ({error})"
            )))
        }
    };
    build_spec(outline)
}

#[cfg(test)]
#[path = "model_output_tests.rs"]
mod tests;
