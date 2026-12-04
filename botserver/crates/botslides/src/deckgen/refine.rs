//! Iterative refinement (#3095).
//!
//! "Make slide 3 a chart", "shorter title", "regenerate slide 5" and their
//! siblings become a [`Refinement`] that names exactly one slide. Every
//! operation here re-typesets that slide with the trusted components, never by
//! editing markup: the deck stays renderable and the presenter keeps working
//! after a refinement.

use super::parse::{parse_refinement, PromptBrief, Refinement};
use super::spec::{sanitize_text, ChartKind, ChartSeriesSpec, ChartSpec, MAX_TITLE_CHARS};
use crate::layouts::create_chart_slide;
use crate::types::{Presentation, Slide, SlideElement};

/// What one refinement command did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefineOutcome {
    /// Typed action name recorded in the deck history.
    pub action: &'static str,
    /// Human-readable summary of what changed.
    pub summary: String,
    /// The slide the command touched, when it touched one.
    pub slide_index: Option<usize>,
    /// False when the command could not be applied; the deck is unchanged.
    pub applied: bool,
}

fn title_element(slide: &Slide) -> Option<&SlideElement> {
    slide.elements.first()
}

fn body_element(slide: &Slide) -> Option<&SlideElement> {
    slide.elements.get(1)
}

/// The heading words of a slide, read back as plain text.
fn heading_text(slide: &Slide) -> Option<String> {
    title_element(slide)
        .and_then(|element| element.content.text.clone())
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            body_element(slide)
                .and_then(|element| element.content.text.clone())
                .filter(|text| !text.trim().is_empty())
        })
}

/// Bullets already typeset on a slide, read back as plain words.
fn slide_bullets(slide: &Slide) -> Vec<String> {
    body_element(slide)
        .and_then(|element| element.content.text.clone())
        .unwrap_or_else(Default::default)
        .lines()
        .map(|line| line.trim().trim_start_matches('-').trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

fn set_text(element: &mut SlideElement, text: &str, tag: &str) {
    element.content.text = Some(text.to_string());
    element.content.html = Some(crate::utils::tagged_html(text, tag));
}

/// The heading tag an element already uses, so a re-typeset title keeps its rank.
fn heading_tag(element: &SlideElement) -> &'static str {
    match element.style.font_size.unwrap_or(0.0) {
        size if size >= 36.0 => "h1",
        _ => "h2",
    }
}

fn chart_for(topic: &str, brief: &PromptBrief, kind: ChartKind) -> ChartSpec {
    let values: Vec<f64> = if brief.numbers.is_empty() {
        vec![2.0, 4.0, 6.0]
    } else {
        brief.numbers.iter().copied().take(3).collect()
    };
    ChartSpec {
        kind,
        title: sanitize_text(topic, 96),
        labels: vec!["Now".to_string(), "Next".to_string(), "Later".to_string()],
        series: vec![ChartSeriesSpec {
            label: sanitize_text(topic, 32),
            values,
        }],
        illustrative: brief.numbers.is_empty(),
    }
}

/// Turns a slide into a chart page: the heading and bullets stay, the layout is
/// rebuilt by the trusted chart builder.
fn apply_chart(
    deck: &mut Presentation,
    slide_index: usize,
    brief: &PromptBrief,
    kind: ChartKind,
) -> Option<String> {
    let slide = deck.slides.get(slide_index)?;
    let title = heading_text(slide).unwrap_or_else(|| "By the numbers".to_string());
    let bullets = slide_bullets(slide);
    let notes = slide.notes.clone();
    // New content follows the palette the deck already carries: a refined chart
    // in an identity-themed deck stays on the person's accent (#3169).
    let theme = deck.theme.clone();
    let chart = chart_for(&title, brief, kind);
    let mut rebuilt = create_chart_slide(&theme, &chart);
    if let Some(element) = rebuilt.elements.get_mut(0) {
        set_text(element, &title, "h2");
    }
    if let Some(element) = rebuilt.elements.get_mut(1) {
        set_text(element, &bullets.join("\n"), "p");
    }
    rebuilt.notes = notes;
    deck.slides[slide_index] = rebuilt;
    Some(format!(
        "slide {} is now a {} chart",
        slide_index + 1,
        kind.as_str()
    ))
}

/// Re-typesets a slide: the same words, a fresh layout from the trusted
/// components, so a regenerated slide never drifts from the deck's typography.
fn apply_regenerate(deck: &mut Presentation, slide_index: usize) -> Option<String> {
    let slide = deck.slides.get(slide_index)?;
    let title = heading_text(slide).unwrap_or_else(|| "Slide".to_string());
    let bullets = slide_bullets(slide);
    let notes = slide.notes.clone();
    // A chart element already on the slide is carried over, so regenerating a
    // chart slide re-typesets it instead of dropping the chart.
    let chart = slide
        .elements
        .iter()
        .find(|element| element.element_type == "chart")
        .cloned();
    let layout = if bullets.len() > 2 {
        "two_column"
    } else {
        "content"
    };
    let theme = deck.theme.clone();
    let mut rebuilt = crate::storage::create_slide_with_layout(layout, &theme);
    if let Some(element) = rebuilt.elements.get_mut(0) {
        set_text(element, &title, "h2");
    }
    if let Some(element) = rebuilt.elements.get_mut(1) {
        set_text(element, &bullets.join("\n"), "p");
    }
    if let Some(chart) = chart {
        rebuilt.layout = "chart".to_string();
        rebuilt.elements.push(chart);
    }
    rebuilt.notes = notes;
    deck.slides[slide_index] = rebuilt;
    Some(format!(
        "slide {} regenerated with the {layout} layout",
        slide_index + 1
    ))
}

/// Shortens a title to its leading clause, capped at half a line.
fn shorten_title(title: &str) -> String {
    let first_clause = title
        .split([':', '-', ',', '('])
        .next()
        .unwrap_or(title)
        .trim();
    let shortened: String = first_clause
        .chars()
        .take(MAX_TITLE_CHARS / 2)
        .collect::<String>()
        .trim()
        .to_string();
    if shortened.is_empty() {
        title.trim().to_string()
    } else {
        shortened
    }
}

fn apply_shorten_title(deck: &mut Presentation, slide_index: usize) -> Option<String> {
    let slide = deck.slides.get_mut(slide_index)?;
    let current = heading_text(slide)?;
    let shortened = shorten_title(&current);
    if shortened == current {
        return None;
    }
    let element = slide.elements.first_mut()?;
    let tag = heading_tag(element);
    set_text(element, &shortened, tag);
    Some(format!(
        "slide {} title shortened to \"{}\"",
        slide_index + 1,
        shortened
    ))
}

fn apply_duplicate(deck: &mut Presentation, slide_index: usize) -> Option<String> {
    let slide = deck.slides.get(slide_index)?.clone();
    let mut copy = slide;
    copy.id = uuid::Uuid::new_v4().to_string();
    for element in &mut copy.elements {
        element.id = uuid::Uuid::new_v4().to_string();
    }
    let insert_at = (slide_index + 1).min(deck.slides.len());
    deck.slides.insert(insert_at, copy);
    Some(format!(
        "slide {} duplicated right after it",
        slide_index + 1
    ))
}

fn apply_delete(deck: &mut Presentation, slide_index: usize) -> Option<String> {
    if slide_index >= deck.slides.len() || deck.slides.len() <= 1 {
        return None;
    }
    deck.slides.remove(slide_index);
    Some(format!("slide {} deleted", slide_index + 1))
}

fn apply_add_slide(deck: &mut Presentation) -> Option<String> {
    let theme = deck.theme.clone();
    let mut slide = crate::storage::create_slide_with_layout("content", &theme);
    let index = deck.slides.len();
    if let Some(element) = slide.elements.get_mut(0) {
        set_text(element, &format!("Slide {}", index + 1), "h2");
    }
    if let Some(element) = slide.elements.get_mut(1) {
        set_text(element, "- Add your point here", "p");
    }
    deck.slides.push(slide);
    Some(format!("slide {} added", index + 1))
}

/// Applies one typed refinement to `deck`.
pub fn apply_refinement(
    deck: &mut Presentation,
    command: &str,
    current_slide: Option<usize>,
    brief: &PromptBrief,
) -> RefineOutcome {
    let refinement = parse_refinement(command, current_slide);
    let action = refinement.action();
    let named = refinement.slide();
    let unchanged = |summary: String, slide_index: Option<usize>| RefineOutcome {
        action,
        summary,
        slide_index,
        applied: false,
    };
    let out_of_range = || {
        unchanged(
            format!(
                "slide {} is not in this deck; nothing changed",
                named.map(|index| index + 1).unwrap_or(0)
            ),
            named,
        )
    };
    match refinement {
        Refinement::AddChart { slide } => {
            if slide >= deck.slides.len() {
                return out_of_range();
            }
            let kind = ChartKind::from_words(command).unwrap_or(ChartKind::Column);
            match apply_chart(deck, slide, brief, kind) {
                Some(summary) => RefineOutcome {
                    action,
                    summary,
                    slide_index: Some(slide),
                    applied: true,
                },
                None => out_of_range(),
            }
        }
        Refinement::Regenerate { slide } => {
            if slide >= deck.slides.len() {
                return out_of_range();
            }
            match apply_regenerate(deck, slide) {
                Some(summary) => RefineOutcome {
                    action,
                    summary,
                    slide_index: Some(slide),
                    applied: true,
                },
                None => out_of_range(),
            }
        }
        Refinement::ShortenTitle { slide } => match slide {
            Some(slide) if slide < deck.slides.len() => match apply_shorten_title(deck, slide) {
                Some(summary) => RefineOutcome {
                    action,
                    summary,
                    slide_index: Some(slide),
                    applied: true,
                },
                None => unchanged(
                    format!("slide {} already has a short title", slide + 1),
                    Some(slide),
                ),
            },
            _ => unchanged(
                "no slide was selected; the title is unchanged".to_string(),
                named,
            ),
        },
        Refinement::Duplicate { slide } => {
            if slide >= deck.slides.len() {
                return out_of_range();
            }
            match apply_duplicate(deck, slide) {
                Some(summary) => RefineOutcome {
                    action,
                    summary,
                    slide_index: Some(slide),
                    applied: true,
                },
                None => out_of_range(),
            }
        }
        Refinement::Delete { slide } => {
            if slide >= deck.slides.len() {
                return out_of_range();
            }
            match apply_delete(deck, slide) {
                Some(summary) => RefineOutcome {
                    action,
                    summary,
                    slide_index: Some(slide),
                    applied: true,
                },
                None => unchanged(
                    "a deck keeps at least one slide; nothing deleted".to_string(),
                    Some(slide),
                ),
            }
        }
        Refinement::AddSlide => match apply_add_slide(deck) {
            Some(summary) => RefineOutcome {
                action,
                summary,
                slide_index: None,
                applied: true,
            },
            None => unchanged(
                "no slide matched that command; the deck is unchanged".to_string(),
                None,
            ),
        },
        Refinement::Unknown { .. } => unchanged(
            "no slide matched that command; the deck is unchanged".to_string(),
            None,
        ),
    }
}

#[cfg(test)]
#[path = "refine_tests.rs"]
mod tests;
