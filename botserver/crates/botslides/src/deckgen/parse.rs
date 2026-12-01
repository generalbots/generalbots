//! Prompt and refinement parsing (#3095).
//!
//! The parser turns free text into a [`PromptBrief`]: the topic, the audience,
//! the requested page count and any numbers the prompt carries. It also turns a
//! refinement sentence into a typed [`Refinement`] that names the slide it
//! applies to, so "make slide 3 a chart" can never touch slide 4.
//! `prompt_scan` owns the word scanning the prompt half needs.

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

use super::prompt_scan::{audience_of, normalized, numbers_from, page_count_from, topic_of};
use super::spec::{sanitize_text, ChartKind, MAX_TEXT_CHARS};

pub fn parse_prompt(raw: &str) -> PromptBrief {
    let cleaned = sanitize_text(raw, MAX_TEXT_CHARS);
    let lowered = normalized(&cleaned);
    PromptBrief {
        topic: topic_of(&cleaned, &lowered),
        audience: audience_of(&cleaned, &lowered).unwrap_or_default(),
        page_count: page_count_from(&lowered),
        numbers: numbers_from(&cleaned),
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

/// Word boundaries with their byte offsets, so a clause can be cut out of the
/// original text without disturbing its capitalisation.
fn words_with_offsets(text: &str) -> Vec<(usize, &str)> {
    let mut words: Vec<(usize, &str)> = Vec::new();
    let mut start: Option<usize> = None;
    for (index, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(begin) = start.take() {
                words.push((begin, &text[begin..index]));
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start {
        words.push((begin, &text[begin..]));
    }
    words
}

/// Removes the page-count clause from a topic.
///
/// "harbour logistics, 6 slides" is a topic plus a deck size, not a topic that
/// happens to mention six, so the numbers never end up in the heading.
pub(crate) fn erase_page_count(text: &str, lowered: &str) -> String {
    let words = words_with_offsets(lowered);
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (index, (start, word)) in words.iter().enumerate() {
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
        let mut end = start + word.len();
        if unit.starts_with("slide") || unit.starts_with("page") {
            // "6-slide deck" carries the unit inside the number word.
        } else {
            match words.get(index + 1) {
                Some((_, next)) if next.starts_with("slide") || next.starts_with("page") => {
                    end = words[index + 1].0 + words[index + 1].1.len();
                }
                _ => continue,
            }
        }
        // A comma or preposition that introduced the clause goes with it.
        let mut begin = *start;
        if let Some((previous_start, previous)) = index
            .checked_sub(1)
            .and_then(|previous| words.get(previous))
        {
            if matches!(*previous, "in" | "with" | "of" | "for" | "across" | ",") {
                begin = *previous_start;
            }
        }
        ranges.push((begin, end));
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
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out.trim_matches(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';' || ch == ':')
        .to_string()
}

/// Reads the slide a refinement sentence names: "slide 3", "slide #3",
/// "slide3", "page 4", "3 slide" and "3rd slide".
///
/// The returned index is zero-based; the sentence carries a one-based number,
/// so the caller subtracts one. A number of zero names no slide at all.
fn slide_number_from(text: &str) -> Option<usize> {
    let value = number_after_word(text, "slide")
        .or_else(|| number_after_word(text, "page"))
        .or_else(|| number_before_word(text, "slide"))
        .or_else(|| number_before_word(text, "page"))?;
    (value > 0).then_some(value)
}

/// A one-based number that directly follows `word` ("slide 3", "page 3").
fn number_after_word(text: &str, word: &str) -> Option<usize> {
    let mut from = 0usize;
    while let Some(found) = text[from..].find(word) {
        let start = from + found;
        let rest = text[start + word.len()..].trim_start();
        let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        if let Ok(value) = digits.parse::<usize>() {
            return Some(value);
        }
        from = start + word.len();
    }
    None
}

/// A one-based number that directly precedes `word` ("3 slide", "3rd slide").
/// An ordinal suffix belongs to the number, so it is stripped before reading.
fn number_before_word(text: &str, word: &str) -> Option<usize> {
    let mut from = 0usize;
    while let Some(found) = text[from..].find(word) {
        let start = from + found;
        let mut before = text[..start].trim_end();
        for suffix in ["st", "nd", "rd", "th"] {
            if let Some(stripped) = before.strip_suffix(suffix) {
                before = stripped;
                break;
            }
        }
        let reversed: String = before
            .chars()
            .rev()
            .take_while(|ch| ch.is_ascii_digit())
            .collect();
        let digits: String = reversed.chars().rev().collect();
        if let Ok(value) = digits.parse::<usize>() {
            return Some(value);
        }
        from = start + word.len();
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
