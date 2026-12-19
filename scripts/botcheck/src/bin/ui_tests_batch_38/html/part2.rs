use super::*;

pub(super) fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = start + 1;
    while i < bytes.len() {
        let byte = bytes[i];
        if let Some(q) = quote {
            if byte == q {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(super) fn parse_attrs(source: &str, node: &mut Node) {
    let bytes = source.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'/' {
            i += 1;
            continue;
        }
        let name_start = i;
        while i < bytes.len()
            && !(bytes[i] as char).is_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let name = source[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
        let value = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && (bytes[i] as char).is_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let value = decode_entities(&source[start..i.min(source.len())]);
                if i < bytes.len() {
                    i += 1;
                }
                value
            } else {
                let start = i;
                while i < bytes.len()
                    && !(bytes[i] as char).is_whitespace()
                    && bytes[i] != b'>'
                {
                    i += 1;
                }
                decode_entities(&source[start..i.min(source.len())])
            }
        } else {
            String::new()
        };
        node.attrs.insert(name, value);
    }
}

pub(super) fn decode_entities(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

pub fn matches_selector(doc: &Document, node: usize, selector: &str) -> bool {
    selector
        .split(',')
        .any(|part| matches_complex(doc, node, part.trim()))
}

pub(super) fn matches_complex(doc: &Document, node: usize, selector: &str) -> bool {
    let tokens: Vec<&str> = selector
        .split_whitespace()
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return false;
    }
    let last = tokens.len() - 1;
    if !matches_compound(doc, node, tokens[last]) {
        return false;
    }
    let mut cursor = doc.nodes[node].parent;
    let mut index = last;
    while index > 0 {
        index -= 1;
        let mut current = cursor;
        while let Some(id) = current {
            if matches_compound(doc, id, tokens[index]) {
                break;
            }
            current = doc.nodes[id].parent;
        }
        match current {
            Some(id) => cursor = doc.nodes[id].parent,
            None => return false,
        }
    }
    true
}

pub(super) fn matches_compound(doc: &Document, node: usize, compound: &str) -> bool {
    let bytes = compound.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && (bytes[i] as char).is_ascii_alphabetic() {
        let start = i;
        while i < bytes.len()
            && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
        {
            i += 1;
        }
        if doc.nodes[node].tag != compound[start..i].to_ascii_lowercase() {
            return false;
        }
    }
    while i < bytes.len() {
        match bytes[i] as char {
            '.' => {
                let start = i + 1;
                i = start;
                while i < bytes.len()
                    && ((bytes[i] as char).is_ascii_alphanumeric()
                        || bytes[i] == b'-'
                        || bytes[i] == b'_')
                {
                    i += 1;
                }
                if !doc.has_class(node, &compound[start..i]) {
                    return false;
                }
            }
            '#' => {
                let start = i + 1;
                i = start;
                while i < bytes.len()
                    && ((bytes[i] as char).is_ascii_alphanumeric()
                        || bytes[i] == b'-'
                        || bytes[i] == b'_')
                {
                    i += 1;
                }
                if doc.id(node) != &compound[start..i] {
                    return false;
                }
            }
            '[' => {
                let end = match compound[i..].find(']') {
                    Some(offset) => i + offset,
                    None => return false,
                };
                let body = &compound[i + 1..end];
                i = end + 1;
                let (name, op, value) = if let Some(pos) = body.find('=') {
                    (&body[..pos], Some("="), Some(&body[pos + 1..]))
                } else {
                    (body, None, None)
                };
                let actual = doc.attr(node, name.trim());
                match actual {
                    None => return false,
                    Some(actual) if op == Some("=") => {
                        let expected = value
                            .unwrap_or("")
                            .trim_matches(|ch| ch == '"' || ch == '\'');
                        if actual != expected {
                            return false;
                        }
                    }
                    Some(_) => {}
                }
            }
            _ => return false,
        }
    }
    true
}
