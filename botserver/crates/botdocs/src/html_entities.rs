//! HTML entity decoding shared by the Docs scanners.
//!
//! Split from `storage_core` (#3195) so that module stays below the file-size
//! limit; behaviour is unchanged.

pub fn decode_html_entities(text: &str) -> String {
    // Numeric entities first, `&amp;` last: decoding `&amp;` early would turn
    // `&amp;lt;` into `<`, which is not what a single decode means.
    decode_numeric_entities(text)
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Decodes `&#233;` and `&#xE9;`; anything unrecognised is left untouched.
fn decode_numeric_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut body = String::new();
        while let Some(&next) = chars.peek() {
            if next == ';' || body.len() >= 10 {
                break;
            }
            if !(next.is_ascii_alphanumeric() || next == '#') {
                break;
            }
            body.push(next);
            chars.next();
        }
        let terminated = chars.peek() == Some(&';');
        if terminated {
            chars.next();
        }
        let decoded = body
            .strip_prefix('#')
            .and_then(|digits| match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => digits.parse::<u32>().ok(),
            })
            .and_then(char::from_u32);
        match (decoded, terminated) {
            (Some(ch), true) => out.push(ch),
            _ => {
                out.push('&');
                out.push_str(&body);
                if terminated {
                    out.push(';');
                }
            }
        }
    }
    out
}

