use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlideElement {
    pub id: String,
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Canvas {
    pub index: i64,
    pub elements: Vec<SlideElement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlideSnapshot {
    pub deck_id: String,
    pub index: i64,
    pub identity: String,
    pub title: String,
    pub content: String,
    pub key: String,
}

pub fn clean_text(value: &str) -> String {
    let stripped: String = value
        .chars()
        .map(|ch| {
            if ch.is_control() || ('\u{202a}'..='\u{202e}').contains(&ch) {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let collapsed = match Regex::new(r"\s+") {
        Ok(regex) => regex.replace_all(&stripped, " ").to_string(),
        Err(_) => stripped,
    };
    collapsed.trim().to_string()
}

fn slide_text(canvas: &Canvas) -> String {
    let mut fallback = String::new();
    for element in &canvas.elements {
        let text: String = clean_text(&element.text).chars().take(160).collect();
        if text.is_empty() {
            continue;
        }
        if element.kind == "title" {
            return text;
        }
        if fallback.is_empty() {
            fallback = text;
        }
    }
    fallback
}

fn slide_content(canvas: &Canvas) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut size = 0usize;
    for element in &canvas.elements {
        let text: String = clean_text(&element.text).chars().take(240).collect();
        if text.is_empty() {
            continue;
        }
        let kind = if element.kind.is_empty() {
            "text".to_string()
        } else {
            element.kind.clone()
        };
        let line = format!("{kind}: {text}");
        if size + line.chars().count() > 2000 {
            break;
        }
        size += line.chars().count() + 1;
        lines.push(line);
    }
    lines.join("\n")
}

pub fn active_slide(canvas: &Canvas, deck_id: &str) -> Option<SlideSnapshot> {
    if canvas.index < 0 {
        return None;
    }
    let identity = if canvas.elements.is_empty() {
        canvas.index.to_string()
    } else {
        canvas
            .elements
            .iter()
            .filter(|element| !element.id.is_empty())
            .map(|element| element.id.clone())
            .collect::<Vec<String>>()
            .join(",")
    };
    let index = canvas.index;
    Some(SlideSnapshot {
        deck_id: deck_id.to_string(),
        index,
        identity: identity.clone(),
        title: slide_text(canvas),
        content: slide_content(canvas),
        key: format!("{index}|{identity}"),
    })
}

pub fn normalize_deck(raw: &str) -> String {
    let id = raw.trim();
    if id == "current" || id == "new" {
        String::new()
    } else {
        id.to_string()
    }
}

pub fn stale_reason(
    live_deck: &str,
    canvas: &Canvas,
    snapshot: &SlideSnapshot,
) -> Option<String> {
    if normalize_deck(live_deck) != snapshot.deck_id {
        return Some(
            "The deck or slide changed. Check the selection and try again.".to_string(),
        );
    }
    match active_slide(canvas, &snapshot.deck_id) {
        Some(live) if live.key == snapshot.key => None,
        _ => Some(
            "The deck or slide changed. Check the selection and try again.".to_string(),
        ),
    }
}
