//! Deterministic outline synthesis (#3095).
//!
//! Content is decided before any layout is chosen: a prompt becomes a
//! [`DeckSpec`] of plain words. Nothing here calls a model, so the same prompt
//! always produces the same deck and the generated text can never contain
//! markup. The numbers in a chart come from the prompt when the prompt has
//! them; otherwise the chart is marked illustrative instead of inventing
//! figures.

use super::parse::PromptBrief;
use super::spec::{
    bullet_line, sanitize_text, ChartKind, ChartSeriesSpec, ChartSpec, DeckSpec, PosterSpec,
    SlideLayout, SlideSpec, MAX_BULLETS, MAX_FACTS, MAX_SLIDES, MIN_SLIDES,
};
use crate::utils::theme_from_name;

/// How the audience reads the deck: the same structure, different words.
struct Lens {
    opener: &'static str,
    closing: &'static str,
    next_steps: &'static str,
}

fn lens_for(audience: &str) -> Lens {
    let audience = audience.to_ascii_lowercase();
    if audience.contains("board")
        || audience.contains("executive")
        || audience.contains("investor")
        || audience.contains("leader")
    {
        Lens {
            opener: "What this means for you",
            closing: "Decisions we need today",
            next_steps: "Approve the plan and name the owners",
        }
    } else if audience.contains("student") || audience.contains("teacher") {
        Lens {
            opener: "What you will learn",
            closing: "Where to read more",
            next_steps: "Work through the reading list",
        }
    } else if audience.contains("engineer") || audience.contains("developer") {
        Lens {
            opener: "How it works",
            closing: "Open questions",
            next_steps: "Pick the first integration to build",
        }
    } else if audience.contains("customer")
        || audience.contains("client")
        || audience.contains("partner")
    {
        Lens {
            opener: "What you get",
            closing: "Getting started",
            next_steps: "Book the first working session",
        }
    } else if audience.contains("team") || audience.contains("staff") || audience.contains("hire") {
        Lens {
            opener: "How we work",
            closing: "Your next steps",
            next_steps: "Take one action this week",
        }
    } else {
        Lens {
            opener: "The essentials",
            closing: "Next steps",
            next_steps: "Review and agree the next step",
        }
    }
}

/// "harbour logistics" becomes "Harbour Logistics" for a headline or poster.
fn titleize(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    let head = first.to_uppercase().collect::<String>();
                    format!("{head}{}", chars.as_str())
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn clamp(text: &str, max_chars: usize) -> String {
    sanitize_text(text, max_chars)
}

/// The sections every deck covers, in order.
fn sections(topic: &str) -> Vec<(String, Vec<String>)> {
    vec![
        (
            format!("What {topic} covers today"),
            vec![
                format!("The definition we use for {topic}"),
                format!("Why {topic} matters now"),
                "Who it affects inside the organization".to_string(),
            ],
        ),
        (
            format!("Where {topic} creates value"),
            vec![
                format!("The three moves that work for {topic}"),
                "What doing nothing costs us".to_string(),
                "The quick win we can start this month".to_string(),
            ],
        ),
        (
            format!("How we measure {topic}"),
            vec![
                "The numbers we watch every week".to_string(),
                "The reporting cadence we commit to".to_string(),
                "How to read the chart on the previous slide".to_string(),
            ],
        ),
        (
            "Risks we are watching".to_string(),
            vec![
                format!("The two risks that would stall {topic}"),
                "What we do about each of them".to_string(),
                "Who owns each mitigation".to_string(),
            ],
        ),
    ]
}

/// Chart data taken from the prompt, or a clearly-labelled planning shape.
fn chart_spec(topic: &str, numbers: &[f64], audience: &str) -> ChartSpec {
    let title = titleize(topic);
    if !numbers.is_empty() {
        let labels: Vec<String> = numbers
            .iter()
            .enumerate()
            .map(|(index, _)| format!("Point {}", index + 1))
            .collect();
        return ChartSpec {
            kind: ChartKind::Column,
            title: format!("{title}: figures from your brief"),
            labels,
            series: vec![ChartSeriesSpec {
                label: "Value".to_string(),
                values: numbers.to_vec(),
            }],
            illustrative: false,
        };
    }
    let labels = vec!["Now".to_string(), "Next".to_string(), "Later".to_string()];
    let values = vec![2.0, 4.0, 6.0];
    ChartSpec {
        kind: ChartKind::Column,
        title: format!("{title}: planning shape (illustrative)"),
        labels,
        series: vec![ChartSeriesSpec {
            label: if audience.is_empty() {
                "Focus".to_string()
            } else {
                format!("Focus for {audience}")
            },
            values,
        }],
        illustrative: true,
    }
}

fn slide(layout: SlideLayout, title: &str, bullets: Vec<String>, notes: &str) -> SlideSpec {
    let bullets: Vec<String> = bullets
        .into_iter()
        .take(MAX_BULLETS)
        .map(|bullet| bullet_line(&bullet))
        .collect();
    SlideSpec {
        layout,
        title: clamp(title, 96),
        bullets,
        notes: Some(sanitize_text(notes, 240)),
        chart: None,
    }
}

fn content(title: &str, bullets: Vec<String>) -> SlideSpec {
    slide(
        SlideLayout::Content,
        title,
        bullets,
        "Walk the points, then ask for a decision",
    )
}

fn two_column(title: &str, bullets: Vec<String>) -> SlideSpec {
    slide(
        SlideLayout::TwoColumn,
        title,
        bullets,
        "Left column is the situation, right column is the plan",
    )
}

/// The canonical plan: eight blocks a prompt of any size can be trimmed to.
fn plan(brief: &PromptBrief) -> Vec<SlideSpec> {
    let topic = clamp(&titleize(&brief.topic), 96);
    let audience = clamp(&brief.audience, 60);
    let lens = lens_for(&audience);
    let topic_lower = clamp(&brief.topic, 96);
    let sections = sections(&topic_lower);
    let audience_line = if audience.is_empty() {
        "Prepared from your brief".to_string()
    } else {
        format!("Prepared for {audience}")
    };
    let agenda: Vec<String> = std::iter::once(lens.opener.to_string())
        .chain(sections.iter().map(|(title, _)| title.clone()))
        .take(MAX_BULLETS)
        .collect();

    let mut chart_slide = content(
        "The numbers behind the plan",
        vec![
            "The series comes from your brief".to_string(),
            "Read the trend, not a single point".to_string(),
        ],
    );
    chart_slide.layout = SlideLayout::Chart;
    chart_slide.chart = Some(chart_spec(&brief.topic, &brief.numbers, &audience));
    chart_slide.notes = Some(sanitize_text(
        "Point at the shape of the series, then the next step",
        240,
    ));

    let mut slides = vec![
        SlideSpec {
            layout: SlideLayout::Title,
            title: topic.clone(),
            bullets: vec![bullet_line(&audience_line)],
            notes: Some(sanitize_text(
                "Open with the outcome, then walk the agenda",
                240,
            )),
            chart: None,
        },
        content("What we will cover", agenda),
        content(&sections[0].0, sections[0].1.clone()),
        two_column(&sections[1].0, sections[1].1.clone()),
        chart_slide,
        content(&sections[2].0, sections[2].1.clone()),
        content(&sections[3].0, sections[3].1.clone()),
    ];

    slides.push(SlideSpec {
        layout: SlideLayout::Closing,
        title: lens.closing.to_string(),
        bullets: vec![
            bullet_line(lens.next_steps),
            bullet_line("What we need from this room"),
            bullet_line("The date we review progress"),
        ],
        notes: Some(sanitize_text("Close on the ask, then the date", 240)),
        chart: None,
    });
    slides
}

/// The last slide that may be dropped to reach the requested page count.
///
/// The cover (index 0) and the chart are never dropped, so a smaller deck keeps
/// its structure. The closing slide goes last: it is only removed when the
/// request is too small for anything else to give way.
fn trimmable(slides: &[SlideSpec], closing_allowed: bool) -> Option<usize> {
    slides
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, slide)| slide.layout != SlideLayout::Chart)
        .filter(|(_, slide)| closing_allowed || slide.layout != SlideLayout::Closing)
        .map(|(index, _)| index)
        .last()
}

/// Trims or extends the plan so the deck carries exactly `page_count` slides.
fn fit_to_page_count(mut slides: Vec<SlideSpec>, page_count: usize) -> Vec<SlideSpec> {
    while slides.len() > page_count {
        let position = trimmable(&slides, false).or_else(|| trimmable(&slides, true));
        let Some(position) = position else {
            break;
        };
        slides.remove(position);
    }
    while slides.len() < page_count {
        let last = slides.len().saturating_sub(1);
        let extra = content(
            &format!("Detail {}", last),
            vec![
                "One more point from the same section".to_string(),
                "The evidence behind it".to_string(),
            ],
        );
        slides.insert(last, extra);
    }
    slides
}

/// Builds the full spec for one prompt: deck plus poster.
pub fn build_outline(brief: &PromptBrief, page_count: usize) -> DeckSpec {
    let page_count = page_count.clamp(MIN_SLIDES, MAX_SLIDES);
    let slides = fit_to_page_count(plan(brief), page_count);
    let topic = clamp(&titleize(&brief.topic), 96);
    let audience = clamp(&brief.audience, 60);
    let lens = lens_for(&audience);
    let mut facts: Vec<String> = slides
        .iter()
        .filter(|slide| slide.layout == SlideLayout::Content)
        .flat_map(|slide| slide.bullets.iter().cloned())
        .take(MAX_FACTS)
        .collect();
    while facts.len() < MAX_FACTS {
        facts.push(format!("Detail {}", facts.len() + 1));
    }
    let poster = PosterSpec {
        headline: topic,
        subhead: if audience.is_empty() {
            "A one page summary of the deck".to_string()
        } else {
            format!("Prepared for {audience}")
        },
        facts: facts
            .iter()
            .map(|fact| sanitize_text(fact.trim_start_matches("- "), 180))
            .collect(),
        call_to_action: lens.next_steps.to_string(),
    };

    DeckSpec {
        topic: clamp(&brief.topic, 120),
        audience,
        page_count,
        theme: theme_for(&brief.topic),
        slides,
        poster,
    }
}

/// Picks a theme preset from the words in the prompt, defaulting to the design
/// system palette. The theme still comes from the trusted preset table
/// (`crate::utils::theme_from_name`), never from the prompt text itself.
fn theme_for(topic: &str) -> String {
    let lowered = topic.to_ascii_lowercase();
    let preset = if lowered.contains("tech") || lowered.contains("software") {
        "minimal"
    } else if lowered.contains("invest") || lowered.contains("board") {
        "corporate"
    } else if lowered.contains("nature")
        || lowered.contains("energy")
        || lowered.contains("climate")
    {
        "nature"
    } else if lowered.contains("ocean") || lowered.contains("port") || lowered.contains("logistics")
    {
        "ocean"
    } else {
        "default"
    };
    let theme = theme_from_name(preset);
    theme.name
}

/// The theme a spec asks for, resolved through the trusted preset table.
pub fn spec_theme(spec: &DeckSpec) -> crate::types::PresentationTheme {
    theme_from_name(&spec.theme)
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
