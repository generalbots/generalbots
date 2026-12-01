//! Word scanning for a deck prompt (#3095).
//!
//! A prompt is one sentence that carries a topic, an audience, a page count and
//! sometimes numbers. These helpers read those clauses out of the words without
//! a regular expression, so the topic keeps its capitalisation and the deck size
//! never lands in a heading.

use super::parse::erase_page_count;
use super::spec::{MAX_POINTS, MAX_SLIDES, MAX_TEXT_CHARS, MIN_SLIDES, sanitize_text};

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

pub(super) fn normalized(text: &str) -> String {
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
pub(super) fn page_count_from(text: &str) -> Option<usize> {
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

pub(super) fn numbers_from(text: &str) -> Vec<f64> {
    let mut numbers: Vec<f64> = text
        .split(|ch: char| ch.is_whitespace() || ch == ',')
        .filter_map(numeric_token)
        .collect();
    numbers.truncate(MAX_POINTS);
    numbers
}

/// The audience a prompt names: an explicit field first, then a marker clause.
pub(super) fn audience_of(cleaned: &str, lowered: &str) -> Option<String> {
    explicit_audience(cleaned).or_else(|| {
        AUDIENCE_MARKERS
            .iter()
            .find(|(marker, _)| lowered.contains(marker))
            .map(|(_, audience)| (*audience).to_string())
    })
}

/// The topic of a prompt: the sentence without the lead-in, the audience clause
/// and the page-count clause, so the numbers never reach the heading.
pub(super) fn topic_of(cleaned: &str, lowered: &str) -> String {
    let mut topic = erase(cleaned, lowered, LEAD_INS);
    if let Some((marker, _)) = AUDIENCE_MARKERS
        .iter()
        .find(|(marker, _)| lowered.contains(marker))
    {
        topic = erase(&topic, &topic.to_ascii_lowercase(), &[marker]);
    }
    let topic = erase_page_count(&topic, &topic.to_ascii_lowercase());
    let topic = sanitize_text(&topic, 120);
    if topic.is_empty() {
        "untitled topic".to_string()
    } else {
        topic
    }
}

/// Word boundaries with their byte offsets, so a clause can be cut out of the
/// original text without disturbing its capitalisation.
pub(super) fn words_with_offsets(text: &str) -> Vec<(usize, &str)> {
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
pub(super) fn erase_page_count(text: &str, lowered: &str) -> String {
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
