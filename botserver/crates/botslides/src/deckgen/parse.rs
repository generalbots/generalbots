//! Prompt and refinement parsing (#3095).
//!
//! The parser turns free text into a [`PromptBrief`]: the topic, the audience,
//! the requested page count and any numbers the prompt carries. It also turns a
//! refinement sentence into a typed [`Refinement`] that names the slide it
//! applies to, so "make slide 3 a chart" can never touch slide 4.

use super::spec::{sanitize_text, ChartKind, MAX_SLIDES, MAX_TEXT_CHARS, MIN_SLIDES};

/// What the prompt asked for, in the words the request carried.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PromptBrief {
    pub topic: String,
    pub audience: String,
    pub page_count: Option<usize>,
    /// Numbers found in the prompt, in order; they seed chart data so a deck
    /// never invents figures the user did not give.
    pub numbers: Vec<f64>,
}

/// Lead-ins that introduce a request and carry no topic of their own.
const LEAD_INS: &[&str] = &[
    "create a slide deck about",
    "create a presentation about",
    "create a deck about",
    "make a slide deck about",
    "make a presentation about",
    "make a deck about",
    "build a slide deck about",
    "build a presentation about",
    "build a deck about",
    "generate a deck about",
    "generate a presentation about",
    "a slide deck about",
    "a presentation about",
    "a deck about",
    "slide deck about",
    "presentation about",
    "deck about",
];

/// Audience markers; the first hit names the audience.
const AUDIENCE_MARKERS: &[(&str, &str)] = &[
    ("for the board", "the board"),
    ("for the executive team", "executives"),
    ("for executives", "executives"),
    ("for investors", "investors"),
    ("for customers", "customers"),
    ("for clients", "clients"),
    ("for students", "students"),
    ("for teachers", "teachers"),
    ("for engineers", "engineers"),
    ("for developers", "developers"),
    ("for the team", "the team"),
    ("for staff", "staff"),
    ("for partners", "partners"),
    ("for new hires", "new hires"),
];

fn normalized(text: &str) -> String {
    sanitize_text(text, MAX_TEXT_CHARS).to_ascii_lowercase()
}

/// Removes every occurrence of `needle` from `text` using the ranges found in
/// `lowered`, so the original casing of the topic survives.
fn erase(text: &str, lowered: &str, needles: &[&str]) -> String {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for needle in needles {
        let mut from = 0;
        while let Some(position) = lowered[from..].find(needle) {
            let start = from + position;
            ranges.push((start, start + needle.len()));
            from = start + needle.len();
        }
    }
    if ranges.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end) in ranges {
        if start < cursor {
            continue;
        }
        out.push_str(&text[cursor..start]);
        out.push(' ');
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Extracts the page count from "6 slides", "6-slide deck", "in 6 pages".
fn page_count_from(text: &str) -> Option<usize> {
    let words: Vec<&str> = text.split_whitespace().collect();
    for (index, word) in words.iter().enumerate() {
        let digits: String = word.chars().filter(|ch| ch.is_ascii_digit()).collect();
        if digits.is_empty() {
            continue;
        }
        let unit: String = word
            .chars()
            .filter(|ch| !ch.is_ascii_digit())
            .collect::<String>()
            .trim_matches(|ch: char| !ch.is_ascii_alphabetic())
            .to_string();
        let mut carries_unit = unit.starts_with("slide") || unit.starts_with("page");
        if !carries_unit {
            let next: String = words
                .iter()
                .skip(index + 1)
                .take(2)
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
            carries_unit = next.starts_with("slide") || next.starts_with("page");
        }
        if !carries_unit {
            continue;
        }
        if let Ok(count) = digits.parse::<usize>() {
            if count > 0 {
                return Some(count.clamp(MIN_SLIDES, MAX_SLIDES));
            }
        }
    }
    None
}

/// Reads the leading "audience: X" clause of a structured prompt.
fn explicit_audience(text: &str) -> Option<String> {
    let lowered = text.to_ascii_lowercase();
    let position = lowered.find("audience")?;
    let rest = lowered[position + "audience".len()..].trim_start();
    let rest = rest.strip_prefix(':').unwrap_or(rest).trim();
    let audience: String = rest
        .chars()
        .take_while(|ch| *ch != ',' && *ch != '.' && *ch != ';')
        .collect();
    let audience = sanitize_text(&audience, MAX_TEXT_CHARS);
    if audience.is_empty() {
        None
    } else {
        Some(audience)
    }
}

/// Numbers a token starts with ("12%", "1.5k" is not a number we can read).
fn numeric_token(token: &str) -> Option<f64> {
    let first = token.chars().next()?;
    if !(first.is_ascii_digit() || first == '-' || first == '+' || first == '.') {
        return None;
    }
    let trimmed = token.trim_matches(|ch: char| !ch.is_ascii_digit() && ch != '.' && ch != '-');
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn numbers_from(text: &str) -> Vec<f64> {
    let mut numbers: Vec<f64> = text
        .split(|ch: char| ch.is_whitespace() || ch == ',')
        .filter_map(numeric_token)
        .collect();
    numbers.truncate(super::spec::MAX_POINTS);
    numbers
}

/// Parses a deck request. A prompt without a recognisable topic still yields a
/// brief with a neutral topic, so the caller can answer instead of failing.
pub fn parse_prompt(raw: &str) -> PromptBrief {
    let cleaned = sanitize_text(raw, MAX_TEXT_CHARS);
    let lowered = normalized(&cleaned);
    let audience = explicit_audience(&cleaned).or_else(|| {
        AUDIENCE_MARKERS
            .iter()
            .find(|(marker, _)| lowered.contains(marker))
            .map(|(_, audience)| (*audience).to_string())
    });
    let page_count = page_count_from(&lowered);
    let numbers = numbers_from(&cleaned);

    let mut topic = erase(&cleaned, &lowered, LEAD_INS);
    if let Some((marker, _)) = AUDIENCE_MARKERS
        .iter()
        .find(|(marker, _)| lowered.contains(marker))
    {
        topic = erase(&topic, &topic.to_ascii_lowercase(), &[marker]);
    }
    let topic = sanitize_text(&topic, 120);
    let topic = if topic.is_empty() {
        "untitled topic".to_string()
    } else {
        topic
    };

    PromptBrief {
        topic,
        audience: audience.unwrap_or_default(),
        page_count,
        numbers,
    }
}

/// A refinement request, already targeted at one slide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refinement {
    /// Turn the slide into a chart slide.
    AddChart { slide: usize },
    /// Re-typeset the slide with the trusted components.
    Regenerate { slide: usize },
    /// Shorten the slide title.
    ShortenTitle { slide: Option<usize> },
    /// Duplicate the slide.
    Duplicate { slide: usize },
    /// Remove the slide.
    Delete { slide: usize },
    /// Append a new slide.
    AddSlide,
    /// The command was not understood; nothing is changed.
    Unknown { command: String },
}

impl Refinement {
    /// The slide the command targets, when it targets one.
    pub fn slide(&self) -> Option<usize> {
        match self {
            Self::AddChart { slide }
            | Self::Regenerate { slide }
            | Self::Duplicate { slide }
            | Self::Delete { slide } => Some(*slide),
            Self::ShortenTitle { slide } => *slide,
            Self::AddSlide | Self::Unknown { .. } => None,
        }
    }

    /// Stable name recorded in the deck history.
    pub fn action(&self) -> &'static str {
        match self {
            Self::AddChart { .. } => "slides.slide.chart",
            Self::Regenerate { .. } => "slides.slide.regenerate",
            Self::ShortenTitle { .. } => "slides.slide.shorten_title",
            Self::Duplicate { .. } => "slides.slide.duplicate",
            Self::Delete { .. } => "slides.slide.delete",
            Self::AddSlide => "slides.slide.add",
            Self::Unknown { .. } => "slides.refine.unknown",
        }
    }
}

/// Reads "slide 3", "slide #3", "3rd slide", "page 3" and "slide3".
///
/// The returned index is zero-based; the sentence carries a one-based number.
fn slide_number_from(text: &str) -> Option<usize> {
    let mut digits = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (index, ch) in chars.iter().enumerate() {
        if ch.is_ascii_digit() {
            digits.push(*ch);
            continue;
        }
        if digits.is_empty() {
            continue;
        }
        let rest: String = chars[index..].iter().collect();
        let rest = rest.trim_start();
        if rest.starts_with("slide") || rest.starts_with("page") {
            return digits.parse().ok().filter(|value: &usize| *value > 0);
        }
        digits.clear();
    }
    None
}

/// Parses a refinement sentence into a typed command.
///
/// `current_slide` is the slide the editor has open, used when the sentence
/// does not name one ("make this a chart").
pub fn parse_refinement(command: &str, current_slide: Option<usize>) -> Refinement {
    let cleaned = sanitize_text(command, MAX_TEXT_CHARS);
    let lowered = normalized(&cleaned);
    let unknown = || Refinement::Unknown {
        command: cleaned.clone(),
    };
    if lowered.is_empty() {
        return unknown();
    }
    let named = slide_number_from(&lowered).map(|value| value - 1);
    let wants_delete = lowered.contains("delete") || lowered.contains("remove slide");
    let wants_duplicate = lowered.contains("duplicate") || lowered.contains("copy slide");
    let wants_add_slide = lowered.contains("add slide") || lowered.contains("new slide");

    if wants_delete && !wants_duplicate {
        let Some(slide) = named.or(current_slide) else {
            return unknown();
        };
        return Refinement::Delete { slide };
    }
    if wants_duplicate {
        let Some(slide) = named.or(current_slide) else {
            return unknown();
        };
        return Refinement::Duplicate { slide };
    }
    if wants_add_slide {
        return Refinement::AddSlide;
    }
    let wants_chart = lowered.contains("chart")
        || lowered.contains("graph")
        || lowered.contains("plot")
        || (ChartKind::from_words(&lowered).is_some() && lowered.contains("as a"));
    if wants_chart {
        let Some(slide) = named.or(current_slide) else {
            return unknown();
        };
        return Refinement::AddChart { slide };
    }
    let wants_regenerate = lowered.contains("regenerate")
        || lowered.contains("redo")
        || lowered.contains("rebuild")
        || lowered.contains("retypeset");
    if wants_regenerate {
        let Some(slide) = named.or(current_slide) else {
            return unknown();
        };
        return Refinement::Regenerate { slide };
    }
    let wants_short_title = lowered.contains("shorter title")
        || lowered.contains("shorten")
        || lowered.contains("condense")
        || lowered.contains("tighter title");
    if wants_short_title {
        return Refinement::ShortenTitle {
            slide: named.or(current_slide),
        };
    }
    unknown()
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
