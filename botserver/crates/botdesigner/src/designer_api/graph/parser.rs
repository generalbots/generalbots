//! Legacy BASIC script import for the Designer graph (#4737).

use super::{DesignerGraph, GraphConnection, GraphNode};
use serde_json::Value;
use std::collections::BTreeMap;

fn next_line_node(
    id: &str,
    node_type: &str,
    fields: Vec<(&str, String)>,
    x: f64,
    y: f64,
) -> GraphNode {
    let mut map = BTreeMap::new();
    for (key, value) in fields {
        map.insert(key.to_string(), Value::String(value));
    }
    GraphNode {
        id: id.to_string(),
        node_type: node_type.to_string(),
        x,
        y,
        w: None,
        h: None,
        locked: false,
        fields: map,
    }
}

fn strip_quotes(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn after_equals(trimmed: &str) -> Option<(&str, &str)> {
    let index = trimmed.find('=')?;
    let left = trimmed[..index].trim();
    let left = if left
        .get(..4)
        .map(|prefix| prefix.eq_ignore_ascii_case("SET "))
        .unwrap_or(false)
    {
        left[4..].trim()
    } else {
        left
    };
    let right = trimmed[index + 1..].trim();
    if left.is_empty() || left.contains(' ') {
        return None;
    }
    Some((left, right))
}

fn split_ci<'a>(text: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
    let haystack = text.to_ascii_uppercase();
    let needle_upper = needle.to_ascii_uppercase();
    let index = haystack.find(&needle_upper)?;
    Some((&text[..index], &text[index + needle.len()..]))
}

fn parse_hear(trimmed: &str) -> Option<(&str, &str)> {
    let rest = trimmed[4..].trim();
    if let Some((variable, kind)) = split_ci(rest, " AS ") {
        Some((variable.trim(), kind.trim()))
    } else {
        Some((rest, "STRING"))
    }
}

fn parse_get(trimmed: &str) -> Option<(&str, &str)> {
    let rest = trimmed[3..].trim();
    split_ci(rest, " TO ").map(|(left, right)| (left.trim(), right.trim()))
}

fn parse_post(trimmed: &str) -> (String, String, String) {
    let rest = trimmed[4..].trim();
    if let Some((url, remainder)) = split_ci(rest, " WITH ") {
        if let Some((body, variable)) = split_ci(remainder, " TO ") {
            return (
                url.trim().to_string(),
                body.trim().to_string(),
                variable.trim().to_string(),
            );
        }
        return (
            url.trim().to_string(),
            remainder.trim().to_string(),
            "result".to_string(),
        );
    }
    (rest.to_string(), String::new(), "result".to_string())
}

fn quoted_after(text: &str, marker: &str) -> Option<(String, String)> {
    let rest = text.strip_prefix(marker)?;
    let start = rest.find('"')?;
    let tail = &rest[start + 1..];
    let end = tail.find('"')?;
    Some((tail[..end].to_string(), tail[end + 1..].trim().to_string()))
}

fn parse_mail(trimmed: &str) -> (String, String, String) {
    let rest = trimmed[9..].trim();
    let mut to = String::new();
    let mut subject = String::new();
    let mut body = String::new();
    let mut cursor = rest.to_string();
    if let Some((value, next)) = quoted_after(&cursor, "TO ") {
        to = value;
        cursor = next;
    }
    if let Some((value, next)) = quoted_after(&cursor, "SUBJECT ") {
        subject = value;
        cursor = next;
    }
    if let Some((value, _)) = quoted_after(&cursor, "BODY ") {
        body = value;
    }
    (to, subject, body)
}

fn parse_memory(trimmed: &str, upper: &str) -> Option<(&'static str, Vec<(&'static str, String)>)> {
    let (node_type, prefix_len, setter) = if upper.starts_with("SET BOT MEMORY ") {
        ("SET BOT MEMORY", 15, true)
    } else if upper.starts_with("SET USER MEMORY ") {
        ("SET USER MEMORY", 16, true)
    } else if upper.starts_with("GET BOT MEMORY ") {
        ("GET BOT MEMORY", 15, false)
    } else if upper.starts_with("GET USER MEMORY ") {
        ("GET USER MEMORY", 16, false)
    } else {
        return None;
    };
    let rest = trimmed[prefix_len..].trim();
    if setter {
        let (key, value) = match rest.split_once(',') {
            Some((left, right)) => (strip_quotes(left), right.trim().to_string()),
            None => (strip_quotes(rest), String::new()),
        };
        return Some((
            node_type,
            vec![("key", key), ("value", value)],
        ));
    }
    let (key, variable) = match split_ci(rest, " TO ") {
        Some((left, right)) => (strip_quotes(left), right.trim().to_string()),
        None => (strip_quotes(rest), "value".to_string()),
    };
    Some((node_type, vec![("key", key), ("variable", variable)]))
}

fn parse_line(trimmed: &str, upper: &str) -> Option<(&'static str, Vec<(&'static str, String)>)> {
    if let Some(found) = parse_memory(trimmed, upper) {
        return Some(found);
    }
    if upper.starts_with("TALK ") {
        return Some((
            "TALK",
            vec![("message", strip_quotes(trimmed[5..].trim()))],
        ));
    }
    if upper.starts_with("HEAR ") {
        let (variable, kind) = parse_hear(trimmed)?;
        return Some((
            "HEAR",
            vec![
                ("variable", variable.to_string()),
                ("type", kind.to_string()),
            ],
        ));
    }
    if upper.starts_with("IF ") {
        let rest = trimmed[3..].trim();
        let condition = rest
            .strip_suffix(" THEN")
            .or_else(|| rest.strip_suffix(" then"))
            .unwrap_or(rest);
        return Some(("IF", vec![("condition", condition.to_string())]));
    }
    if upper.starts_with("FOR ") {
        let rest = trimmed[4..].trim();
        let rest = if rest
            .get(..5)
            .map(|prefix| prefix.eq_ignore_ascii_case("EACH "))
            .unwrap_or(false)
        {
            rest[5..].trim()
        } else {
            rest
        };
        let mut fields = Vec::new();
        if let Some((variable, collection)) = split_ci(rest, " IN ") {
            fields.push(("variable", variable.trim().to_string()));
            fields.push(("collection", collection.trim().to_string()));
        } else if let Some(index) = rest.find('=') {
            fields.push(("variable", rest[..index].trim().to_string()));
            fields.push(("collection", rest[index + 1..].trim().to_string()));
        }
        return Some(("FOR", fields));
    }
    if upper.starts_with("SWITCH ") {
        return Some((
            "SWITCH",
            vec![("expression", trimmed[7..].trim().to_string())],
        ));
    }
    if upper.starts_with("CALL ") {
        let rest = trimmed[5..].trim();
        let (procedure, arguments) = match rest.find('(') {
            Some(index) if rest.ends_with(')') => (
                rest[..index].trim().to_string(),
                rest[index + 1..rest.len() - 1].to_string(),
            ),
            _ => (rest.to_string(), String::new()),
        };
        return Some((
            "CALL",
            vec![("procedure", procedure), ("arguments", arguments)],
        ));
    }
    if upper.starts_with("SEND MAIL ") {
        let (to, subject, body) = parse_mail(trimmed);
        return Some((
            "SEND MAIL",
            vec![("to", to), ("subject", subject), ("body", body)],
        ));
    }
    if upper.starts_with("GET ") {
        let (url, variable) = parse_get(trimmed)?;
        return Some((
            "GET",
            vec![
                ("url", url.to_string()),
                ("variable", variable.to_string()),
            ],
        ));
    }
    if upper.starts_with("POST ") {
        let (url, body, variable) = parse_post(trimmed);
        return Some((
            "POST",
            vec![
                ("url", url),
                ("body", body),
                ("variable", variable),
            ],
        ));
    }
    if upper.starts_with("SAVE ") {
        let rest = trimmed[5..].trim();
        let mut fields = Vec::new();
        if let Some((data, filename)) = split_ci(rest, " TO ") {
            fields.push(("data", data.trim().to_string()));
            fields.push(("filename", strip_quotes(filename.trim())));
        } else {
            fields.push(("data", strip_quotes(rest)));
        }
        return Some(("SAVE", fields));
    }
    if upper.starts_with("WAIT ") {
        return Some((
            "WAIT",
            vec![("duration", trimmed[5..].trim().to_string())],
        ));
    }
    if upper.starts_with("SET ") {
        let mut fields = Vec::new();
        if let Some((variable, expression)) = after_equals(trimmed) {
            fields.push(("variable", variable.to_string()));
            fields.push(("expression", expression.to_string()));
        } else {
            let rest = trimmed[4..].trim();
            fields.push(("variable", rest.to_string()));
            fields.push(("expression", String::new()));
        }
        return Some(("SET", fields));
    }
    if upper.contains(" = ") && !upper.starts_with("END ") {
        let (variable, expression) = after_equals(trimmed)?;
        return Some((
            "SET",
            vec![
                ("variable", variable.to_string()),
                ("expression", expression.to_string()),
            ],
        ));
    }
    None
}

/// Parses a legacy BASIC script into a graph. Consecutive statements are
/// joined with an output connection so the editor can show a flow.
pub fn parse_basic_to_graph(name: &str, content: &str) -> DesignerGraph {
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut y = 100.0;
    let mut counter = 1usize;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('\'') || trimmed.starts_with("REM ") {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        let Some((node_type, fields)) = parse_line(trimmed, &upper) else {
            continue;
        };
        nodes.push(next_line_node(
            &format!("node-{counter}"),
            node_type,
            fields,
            400.0,
            y,
        ));
        counter += 1;
        y += 100.0;
    }
    let connections = if nodes.len() > 1 {
        nodes
            .windows(2)
            .map(|pair| GraphConnection {
                from: pair[0].id.clone(),
                from_port: Some("output".to_string()),
                to: pair[1].id.clone(),
                to_port: Some("input".to_string()),
            })
            .collect()
    } else {
        Vec::new()
    };
    DesignerGraph::new(name, nodes, connections)
}
