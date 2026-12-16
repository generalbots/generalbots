use super::docs_eq_model::{esc_s, parse_command, LIMIT_DEPTH, LIMIT_INPUT, LIMIT_NODES};
pub(super) struct State {
    pub(super) count: usize,
}

pub(super) struct Parsed {
    pub(super) xml: String,
    pub(super) next: usize,
    pub(super) large: bool,
}

pub(super) fn budget(state: &mut State) -> bool {
    state.count += 1;
    state.count <= LIMIT_NODES
}

pub(super) fn chars_of(text: &str) -> Vec<char> {
    text.chars().collect()
}

pub(super) fn slice_text(tex: &[char], start: usize, end: usize) -> String {
    tex[start..end].iter().collect()
}

pub(super) fn parse_sequence(
    tex: &[char],
    mut i: usize,
    depth: usize,
    state: &mut State,
    stop_at: Option<char>,
) -> Parsed {
    let mut out = String::new();
    while i < tex.len() && state.count <= LIMIT_NODES {
        let ch = tex[i];
        if stop_at == Some(ch) {
            i += 1;
            break;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        let atom = parse_atom(tex, i, depth, state);
        if atom.next <= i {
            i += 1;
            continue;
        }
        i = atom.next;
        let mut sup = String::new();
        let mut sub = String::new();
        while i < tex.len() && (tex[i] == '^' || tex[i] == '_') {
            let is_sup = tex[i] == '^';
            let script = read_arg(tex, i + 1, depth, state);
            if is_sup {
                sup.push_str(&script.xml);
            } else {
                sub.push_str(&script.xml);
            }
            i = script.next;
        }
        if !sup.is_empty() && !sub.is_empty() {
            let (open, close) = if atom.large {
                ("<munderover>", "</munderover>")
            } else {
                ("<msubsup>", "</msubsup>")
            };
            out.push_str(open);
            out.push_str(&atom.xml);
            out.push_str(&sub);
            out.push_str(&sup);
            out.push_str(close);
        } else if !sup.is_empty() {
            let (open, close) = if atom.large {
                ("<mover>", "</mover>")
            } else {
                ("<msup>", "</msup>")
            };
            out.push_str(open);
            out.push_str(&atom.xml);
            out.push_str(&sup);
            out.push_str(close);
        } else if !sub.is_empty() {
            let (open, close) = if atom.large {
                ("<munder>", "</munder>")
            } else {
                ("<msub>", "</msub>")
            };
            out.push_str(open);
            out.push_str(&atom.xml);
            out.push_str(&sub);
            out.push_str(close);
        } else {
            out.push_str(&atom.xml);
        }
    }
    Parsed {
        xml: out,
        next: i,
        large: false,
    }
}

pub(super) fn read_group(tex: &[char], i: usize, depth: usize, state: &mut State) -> Parsed {
    if tex.get(i) != Some(&'{') {
        return Parsed {
            xml: String::new(),
            next: i,
            large: false,
        };
    }
    let inner = parse_sequence(tex, i + 1, depth + 1, state, Some('}'));
    Parsed {
        xml: format!("<mrow>{}</mrow>", inner.xml),
        next: inner.next,
        large: false,
    }
}

pub(super) fn read_arg(tex: &[char], i: usize, depth: usize, state: &mut State) -> Parsed {
    if i >= tex.len() {
        return Parsed {
            xml: String::new(),
            next: i,
            large: false,
        };
    }
    if tex[i] == '{' {
        return read_group(tex, i, depth, state);
    }
    parse_atom(tex, i, depth, state)
}

pub(super) fn parse_atom(tex: &[char], i: usize, depth: usize, state: &mut State) -> Parsed {
    if !budget(state) || depth > LIMIT_DEPTH {
        return Parsed {
            xml: String::new(),
            next: std::cmp::min(tex.len(), i + 1),
            large: false,
        };
    }
    let ch = match tex.get(i) {
        Some(ch) => *ch,
        None => {
            return Parsed {
                xml: String::new(),
                next: i,
                large: false,
            }
        }
    };
    if ch == '{' {
        return read_group(tex, i, depth, state);
    }
    if ch == '\\' {
        return parse_command(tex, i, depth, state);
    }
    if ch.is_ascii_digit() {
        let mut num = String::new();
        let mut pos = i;
        while pos < tex.len()
            && (tex[pos].is_ascii_digit() || tex[pos] == '.')
            && num.chars().count() < 32
        {
            num.push(tex[pos]);
            pos += 1;
        }
        return Parsed {
            xml: format!("<mn>{}</mn>", esc_s(&num)),
            next: pos,
            large: false,
        };
    }
    if ch.is_ascii_alphabetic() {
        return Parsed {
            xml: format!("<mi>{}</mi>", esc_s(&ch.to_string())),
            next: i + 1,
            large: false,
        };
    }
    Parsed {
        xml: format!("<mo>{}</mo>", esc_s(&ch.to_string())),
        next: i + 1,
        large: false,
    }
}

pub(super) fn parse_matrix(
    tex: &[char],
    start: usize,
    env: &str,
    depth: usize,
    state: &mut State,
) -> Parsed {
    let mut body = String::new();
    let mut j = start;
    let end_marker: Vec<char> = "\\end{".chars().collect();
    while j < tex.len()
        && !(j + end_marker.len() <= tex.len() && tex[j..j + end_marker.len()] == end_marker[..])
    {
        body.push(tex[j]);
        j += 1;
        if body.chars().count() > LIMIT_INPUT {
            break;
        }
    }
    let next = match env_at(tex, j, "end") {
        Some((_, length)) => j + length,
        None => j,
    };
    let rows = split_rows(&body, 20);
    let mut out = String::new();
    if env == "cases" {
        out.push_str("<mo fence=\"true\" stretchy=\"true\">{</mo>");
    }
    out.push_str("<mtable>");
    for row in rows {
        let cells: Vec<&str> = row.split('&').take(10).collect();
        out.push_str("<mtr>");
        for cell in cells {
            let cell_chars = chars_of(cell);
            let parsed = parse_sequence(&cell_chars, 0, depth + 1, state, None);
            out.push_str("<mtd>");
            if parsed.xml.is_empty() {
                out.push_str("<mtext></mtext>");
            } else {
                out.push_str(&parsed.xml);
            }
            out.push_str("</mtd>");
        }
        out.push_str("</mtr>");
    }
    out.push_str("</mtable>");
    if env == "cases" {
        out.push_str("<mo fence=\"true\" stretchy=\"true\">}</mo>");
    }
    Parsed {
        xml: format!("<mrow>{out}</mrow>"),
        next,
        large: false,
    }
}

pub(super) fn split_rows(body: &str, cap: usize) -> Vec<String> {
    let chars = chars_of(body);
    let mut rows = Vec::new();
    let mut current = String::new();
    let mut idx = 0;
    while idx < chars.len() {
        if chars[idx] == '\\' && idx + 1 < chars.len() && chars[idx + 1] == '\\' {
            rows.push(current);
            current = String::new();
            idx += 2;
        } else {
            current.push(chars[idx]);
            idx += 1;
        }
    }
    rows.push(current);
    rows.truncate(cap);
    rows
}

pub(super) fn env_at(tex: &[char], i: usize, kind: &str) -> Option<(String, usize)> {
    let pat = format!("\\{kind}{{");
    let expected: Vec<char> = pat.chars().collect();
    if i + expected.len() > tex.len() || tex[i..i + expected.len()] != expected[..] {
        return None;
    }
    let mut k = i + expected.len();
    let env_start = k;
    while k < tex.len() && tex[k].is_ascii_lowercase() {
        k += 1;
    }
    if k < tex.len() && tex[k] == '}' {
        Some((slice_text(tex, env_start, k), (k + 1) - i))
    } else {
        None
    }
}

pub(super) fn strip_tags(xml: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in xml.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            other if !in_tag => out.push(other),
            _ => {}
        }
    }
    out
}

