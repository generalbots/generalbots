//! P03 — byte-preserving rename of exactly one MSPDI `Task/Name` text span.
//!
//! Project XML is standalone MSPDI XML. A rename must not regenerate the
//! document: the XML declaration, calendar exceptions, dependencies, dates,
//! resource assignments, custom attributes and baselines stay byte-for-byte
//! identical. Only the text inside the single matching `<Task>`'s direct
//! `<Name>` child changes, with XML escaping applied once.
//!
//! The patcher refuses MPP or other sources, missing/unreadable source bytes,
//! ambiguous task UIDs and ambiguous/mismatching name nodes. A no-op rename
//! returns the original candidate bytes unchanged.

use crate::import::ImportFormat;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchRefusal {
    UnsupportedSourceKind,
    MissingSource,
    InvalidUtf8,
    MalformedXml(String),
    TaskUidNotFound(i64),
    AmbiguousTaskUid(i64),
    AmbiguousNameNode(i64),
    CurrentNameMismatch { expected: String, found: String },
}

impl std::fmt::Display for PatchRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSourceKind => write!(
                formatter,
                "Only standalone Microsoft Project XML can be patched in place; MPP and other sources are refused."
            ),
            Self::MissingSource => write!(
                formatter,
                "The original source XML is missing, so a byte-preserving patch cannot be produced."
            ),
            Self::InvalidUtf8 => write!(formatter, "The source XML is not valid UTF-8."),
            Self::MalformedXml(reason) => write!(formatter, "Malformed Project XML: {reason}"),
            Self::TaskUidNotFound(uid) => {
                write!(formatter, "Task UID {uid} was not found in the source XML.")
            }
            Self::AmbiguousTaskUid(uid) => write!(
                formatter,
                "Task UID {uid} appears more than once in the source XML; refusing to guess which task to patch."
            ),
            Self::AmbiguousNameNode(uid) => write!(
                formatter,
                "Task UID {uid} does not have exactly one direct Name element; refusing to patch an ambiguous node."
            ),
            Self::CurrentNameMismatch { expected, found } => write!(
                formatter,
                "Task name mismatch: expected '{expected}' but the source contains '{found}'."
            ),
        }
    }
}

impl std::error::Error for PatchRefusal {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlPatchOutcome {
    pub bytes: Vec<u8>,
    pub changed: bool,
    pub escaped_name: String,
}

#[derive(Debug, Clone)]
struct Tag {
    start: usize,
    end: usize,
    name: String,
    closing: bool,
    self_closing: bool,
}

#[derive(Debug, Clone)]
struct DirectChild {
    name: String,
    inner_start: usize,
    inner_end: usize,
    self_closing: bool,
}

#[derive(Debug, Clone)]
struct TaskSpan {
    uid: Option<i64>,
    name_nodes: Vec<DirectChild>,
}

fn parse_tag(raw: &str, start: usize, end: usize) -> Option<Tag> {
    if raw.len() < 3 || !raw.starts_with('<') || !raw.ends_with('>') {
        return None;
    }
    let mut inner = raw[1..raw.len() - 1].trim();
    let closing = inner.starts_with('/');
    if closing {
        inner = inner[1..].trim_start();
    }
    let self_closing = !closing && inner.ends_with('/');
    if self_closing {
        inner = inner[..inner.len() - 1].trim_end();
    }
    let raw_name = inner.split_whitespace().next()?;
    let local_name = raw_name.split(':').next().unwrap_or(raw_name);
    if local_name.is_empty() {
        return None;
    }
    Some(Tag {
        start,
        end,
        name: local_name.to_string(),
        closing,
        self_closing,
    })
}

fn tokenize_tags(text: &str) -> Result<Vec<Tag>, PatchRefusal> {
    let mut tags = Vec::new();
    let mut cursor = 0_usize;
    while cursor < text.len() {
        let Some(relative) = text[cursor..].find('<') else {
            break;
        };
        let start = cursor + relative;
        let rest = &text[start..];
        if rest.starts_with("<!--") {
            let Some(close) = rest.find("-->") else {
                return Err(PatchRefusal::MalformedXml("unterminated comment".to_string()));
            };
            cursor = start + close + 3;
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let Some(close) = rest.find("]]>") else {
                return Err(PatchRefusal::MalformedXml("unterminated CDATA".to_string()));
            };
            cursor = start + close + 3;
            continue;
        }
        if rest.starts_with("<?") {
            let Some(close) = rest.find("?>") else {
                return Err(PatchRefusal::MalformedXml(
                    "unterminated processing instruction".to_string(),
                ));
            };
            cursor = start + close + 2;
            continue;
        }
        if rest.starts_with("<!") {
            let Some(close) = rest.find('>') else {
                return Err(PatchRefusal::MalformedXml("unterminated declaration".to_string()));
            };
            cursor = start + close + 1;
            continue;
        }
        let Some(close) = rest.find('>') else {
            return Err(PatchRefusal::MalformedXml("unterminated tag".to_string()));
        };
        let end = start + close + 1;
        if let Some(tag) = parse_tag(&text[start..end], start, end) {
            tags.push(tag);
        }
        cursor = end;
    }
    Ok(tags)
}

fn matching_close(tags: &[Tag], open_index: usize, limit: usize) -> Result<usize, PatchRefusal> {
    let mut depth = 1_usize;
    let mut index = open_index + 1;
    while index < limit {
        let tag = &tags[index];
        if !tag.closing && !tag.self_closing {
            depth += 1;
        } else if tag.closing {
            depth -= 1;
            if depth == 0 {
                return Ok(index);
            }
        }
        index += 1;
    }
    Err(PatchRefusal::MalformedXml(format!(
        "unclosed <{}> element",
        tags[open_index].name
    )))
}

fn direct_children(
    tags: &[Tag],
    open_index: usize,
    close_index: usize,
) -> Result<Vec<DirectChild>, PatchRefusal> {
    let mut children = Vec::new();
    let mut index = open_index + 1;
    while index < close_index {
        let tag = &tags[index];
        if tag.closing {
            index += 1;
            continue;
        }
        if tag.self_closing {
            children.push(DirectChild {
                name: tag.name.clone(),
                inner_start: tag.end,
                inner_end: tag.end,
                self_closing: true,
            });
            index += 1;
            continue;
        }
        let close = matching_close(tags, index, close_index)?;
        children.push(DirectChild {
            name: tag.name.clone(),
            inner_start: tag.end,
            inner_end: tags[close].start,
            self_closing: false,
        });
        index = close + 1;
    }
    Ok(children)
}

fn decode_xml_text(raw: &str) -> String {
    let mut decoded = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(position) = rest.find('&') {
        decoded.push_str(&rest[..position]);
        let after = &rest[position..];
        let Some(end) = after.find(';') else {
            decoded.push_str(after);
            return decoded;
        };
        let entity = &after[1..end];
        let replacement = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => entity[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32),
            _ => None,
        };
        match replacement {
            Some(character) => decoded.push(character),
            None => decoded.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    decoded.push_str(rest);
    decoded
}

pub fn escape_xml_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn task_spans(text: &str, tags: &[Tag]) -> Result<Vec<TaskSpan>, PatchRefusal> {
    let Some(first) = tags.iter().find(|tag| !tag.closing) else {
        return Err(PatchRefusal::MalformedXml(
            "no root element found".to_string(),
        ));
    };
    if first.name != "Project" {
        return Err(PatchRefusal::MalformedXml(format!(
            "root element is <{}>, expected <Project>",
            first.name
        )));
    }
    let mut spans = Vec::new();
    let mut index = 0_usize;
    while index < tags.len() {
        let tag = &tags[index];
        if !tag.closing && tag.name == "Task" {
            if tag.self_closing {
                spans.push(TaskSpan {
                    uid: None,
                    name_nodes: Vec::new(),
                });
                index += 1;
                continue;
            }
            let close_index = matching_close(tags, index, tags.len())?;
            let children = direct_children(tags, index, close_index)?;
            let uid_texts: Vec<&DirectChild> = children
                .iter()
                .filter(|child| child.name == "UID")
                .collect();
            if uid_texts.len() > 1 {
                return Err(PatchRefusal::MalformedXml(
                    "Task has more than one direct UID element".to_string(),
                ));
            }
            let uid = uid_texts.first().and_then(|child| {
                if child.self_closing {
                    None
                } else {
                    decode_xml_text(&text[child.inner_start..child.inner_end])
                        .trim()
                        .parse::<i64>()
                        .ok()
                }
            });
            let name_nodes = children
                .into_iter()
                .filter(|child| child.name == "Name")
                .collect();
            spans.push(TaskSpan { uid, name_nodes });
            index = close_index + 1;
            continue;
        }
        index += 1;
    }
    Ok(spans)
}

/// Patch one `<Task><Name>` text span while preserving every other byte.
pub fn patch_task_name(
    source: Option<&[u8]>,
    source_kind: ImportFormat,
    task_uid: i64,
    current_name: &str,
    new_name: &str,
) -> Result<XmlPatchOutcome, PatchRefusal> {
    if source_kind != ImportFormat::MsProjectXml {
        return Err(PatchRefusal::UnsupportedSourceKind);
    }
    let source = source.ok_or(PatchRefusal::MissingSource)?;
    let text = std::str::from_utf8(source).map_err(|_| PatchRefusal::InvalidUtf8)?;
    let escaped_name = escape_xml_text(new_name);
    if new_name == current_name {
        return Ok(XmlPatchOutcome {
            bytes: source.to_vec(),
            changed: false,
            escaped_name,
        });
    }
    let tags = tokenize_tags(text)?;
    let spans = task_spans(text, &tags)?;
    let matching: Vec<&TaskSpan> = spans
        .iter()
        .filter(|span| span.uid == Some(task_uid))
        .collect();
    match matching.len() {
        0 => return Err(PatchRefusal::TaskUidNotFound(task_uid)),
        1 => {}
        _ => return Err(PatchRefusal::AmbiguousTaskUid(task_uid)),
    }
    let task = matching[0];
    if task.name_nodes.len() != 1 {
        return Err(PatchRefusal::AmbiguousNameNode(task_uid));
    }
    let node = &task.name_nodes[0];
    if node.self_closing {
        return Err(PatchRefusal::MalformedXml(format!(
            "Task UID {task_uid} has a self-closing Name element"
        )));
    }
    let inner = &text[node.inner_start..node.inner_end];
    let trimmed = inner.trim();
    let decoded = decode_xml_text(trimmed);
    if decoded != current_name {
        return Err(PatchRefusal::CurrentNameMismatch {
            expected: current_name.to_string(),
            found: decoded,
        });
    }
    let leading = inner.len() - inner.trim_start().len();
    let trailing = inner.len() - inner.trim_end().len();
    let replace_start = node.inner_start + leading;
    let replace_end = node.inner_end - trailing;
    let mut bytes = Vec::with_capacity(source.len() + escaped_name.len());
    bytes.extend_from_slice(&source[..replace_start]);
    bytes.extend_from_slice(escaped_name.as_bytes());
    bytes.extend_from_slice(&source[replace_end..]);
    Ok(XmlPatchOutcome {
        bytes,
        changed: true,
        escaped_name,
    })
}

#[cfg(test)]
#[path = "project_xml_patch_tests.rs"]
mod project_xml_patch_tests;
