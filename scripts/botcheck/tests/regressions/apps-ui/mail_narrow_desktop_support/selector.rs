fn is_ident_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '-' || ch == '_'
}

fn skip_parens(chars: &[char], open: usize) -> usize {
    let mut depth = 0i32;
    let mut index = open;
    while index < chars.len() {
        match chars[index] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    chars.len()
}

pub(super) fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            current if current == separator && depth == 0 => {
                parts.push(text[start..index].trim());
                start = index + current.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts
}

pub(super) fn specificity(selector: &str) -> (usize, usize) {
    let chars: Vec<char> = selector.chars().collect();
    let mut ids = 0usize;
    let mut classes = 0usize;
    let mut index = 0usize;
    while index < chars.len() {
        match chars[index] {
            '#' if index + 1 < chars.len() && is_ident_char(chars[index + 1]) => {
                ids += 1;
                index += 1;
                while index < chars.len() && is_ident_char(chars[index]) {
                    index += 1;
                }
            }
            '.' if index + 1 < chars.len() && is_ident_char(chars[index + 1]) => {
                classes += 1;
                index += 1;
                while index < chars.len() && is_ident_char(chars[index]) {
                    index += 1;
                }
            }
            '[' => {
                classes += 1;
                let mut depth = 0i32;
                while index < chars.len() {
                    match chars[index] {
                        '[' => depth += 1,
                        ']' => {
                            depth -= 1;
                            if depth == 0 {
                                index += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    index += 1;
                }
            }
            ':' => {
                if index + 1 < chars.len() && chars[index + 1] == ':' {
                    index += 2;
                    while index < chars.len() && is_ident_char(chars[index]) {
                        index += 1;
                    }
                    continue;
                }
                let start = index + 1;
                let mut end = start;
                while end < chars.len() && is_ident_char(chars[end]) {
                    end += 1;
                }
                let name: String = chars[start..end].iter().collect();
                if end < chars.len() && chars[end] == '(' {
                    let after = skip_parens(&chars, end);
                    if matches!(name.as_str(), "is" | "not" | "has" | "matches") {
                        let inner: String = chars[end + 1..after - 1].iter().collect();
                        let mut best = (0usize, 0usize);
                        for part in split_top_level(&inner, ',') {
                            let current = specificity(part);
                            if current.0 > best.0
                                || (current.0 == best.0 && current.1 > best.1)
                            {
                                best = current;
                            }
                        }
                        ids += best.0;
                        classes += best.1;
                    } else if name != "where" {
                        classes += 1;
                    }
                    index = after;
                } else {
                    classes += 1;
                    index = end;
                }
            }
            _ => index += 1,
        }
    }
    (ids, classes)
}

pub(super) fn matches_layout_selector(selector: &str, collapsed: bool) -> bool {
    let marker = ".mail-layout";
    let Some(position) = selector.find(marker) else {
        return false;
    };
    let suffix = selector[position + marker.len()..].trim();
    if !suffix.is_empty() && suffix != ".is-rail-collapsed" {
        return false;
    }
    if suffix == ".is-rail-collapsed" && !collapsed {
        return false;
    }
    true
}
