//! Notes are kept as RTF.
//!
//! Project stores a task's notes as an RTF document in single byte text rather
//! than as UTF-16 like every other string. Only the text is of interest here,
//! so writing produces the plainest document that carries it, and reading
//! keeps the text and drops the formatting.

/// Whether a stored value is an RTF document rather than UTF-16 text.
pub fn is_rtf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"{\\rtf")
}

/// Wrap plain text in a minimal RTF document.
///
/// Characters outside ASCII are written as `\uN?`, which every RTF reader
/// understands, so the document itself stays ASCII whatever the text holds.
pub fn encode(text: &str) -> Vec<u8> {
    let mut out = String::from(
        "{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0\\fnil Segoe UI;}}\\uc1\\pard\\f0\\fs20 ",
    );
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        for c in line.trim_end_matches('\r').chars() {
            match c {
                '\\' | '{' | '}' => {
                    out.push('\\');
                    out.push(c);
                }
                '\t' => out.push_str("\\tab "),
                ' '..='~' => out.push(c),
                _ => {
                    let mut units = [0u16; 2];
                    for unit in c.encode_utf16(&mut units) {
                        out.push_str(&format!("\\u{}?", *unit as i16));
                    }
                }
            }
        }
        if lines.peek().is_some() {
            out.push_str("\\par\n");
        }
    }
    out.push('}');
    out.into_bytes()
}

/// The text of an RTF document, without its formatting.
///
/// Groups that hold no text (font and colour tables, and any destination
/// marked `\*`) are skipped. Unicode escapes are honoured, including pairs that
/// make up one character, and the fallback character after each is dropped.
pub fn decode(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::new();
    // Depth of each group, and whether its contents are skipped.
    let mut skipping: Vec<bool> = vec![false];
    let mut at = 0usize;
    let mut fallback = 0usize;

    while at < bytes.len() {
        let skip = *skipping.last().unwrap_or(&false);
        match bytes[at] {
            b'{' => {
                skipping.push(skip);
                at += 1;
            }
            b'}' => {
                skipping.pop();
                at += 1;
            }
            b'\\' => {
                at += 1;
                let Some(&next) = bytes.get(at) else { break };
                if !next.is_ascii_alphabetic() {
                    at += 1;
                    match next {
                        b'\'' => {
                            let hex = bytes.get(at..at + 2).unwrap_or(&[]);
                            at += 2;
                            let value = std::str::from_utf8(hex)
                                .ok()
                                .and_then(|h| u8::from_str_radix(h, 16).ok());
                            if let (false, Some(value)) = (skip, value) {
                                push_text(&mut units, &mut fallback, value as u16);
                            }
                        }
                        b'*' => {
                            if let Some(top) = skipping.last_mut() {
                                *top = true;
                            }
                        }
                        b'\n' | b'\r' => {
                            if !skip {
                                units.push(u16::from(b'\n'));
                            }
                        }
                        other => {
                            if !skip {
                                push_text(&mut units, &mut fallback, other as u16);
                            }
                        }
                    }
                    continue;
                }
                let word_start = at;
                while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
                    at += 1;
                }
                let word = &bytes[word_start..at];
                let number_start = at;
                if at < bytes.len() && bytes[at] == b'-' {
                    at += 1;
                }
                while at < bytes.len() && bytes[at].is_ascii_digit() {
                    at += 1;
                }
                let number = std::str::from_utf8(&bytes[number_start..at])
                    .ok()
                    .and_then(|n| n.parse::<i32>().ok());
                // A single space ends a control word and belongs to it.
                if at < bytes.len() && bytes[at] == b' ' {
                    at += 1;
                }
                match word {
                    b"fonttbl" | b"colortbl" | b"stylesheet" | b"info" | b"pict" => {
                        if let Some(top) = skipping.last_mut() {
                            *top = true;
                        }
                    }
                    _ if skip => {}
                    b"par" | b"line" => units.push(u16::from(b'\n')),
                    b"tab" => units.push(u16::from(b'\t')),
                    b"u" => {
                        if let Some(value) = number {
                            units.push(value as i16 as u16);
                            fallback = 1;
                        }
                    }
                    _ => {}
                }
            }
            // Project pads the RTF stream with NUL bytes; they are storage
            // terminators, never text.
            b'\0' => at += 1,
            b'\r' | b'\n' => at += 1,
            other => {
                at += 1;
                if !skip {
                    push_text(&mut units, &mut fallback, other as u16);
                }
            }
        }
    }

    String::from_utf16_lossy(&units)
}

/// Add a character of text, unless it is the fallback a `\u` escape asked to
/// have dropped.
fn push_text(units: &mut Vec<u16>, fallback: &mut usize, unit: u16) {
    if *fallback > 0 {
        *fallback -= 1;
    } else {
        units.push(unit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_survives_a_trip_through_rtf() {
        for text in [
            "Plain",
            "Two\nlines",
            "Braces {and} back\\slashes",
            "Tabs\tand accents: caf\u{e9}, na\u{ef}ve",
            "Beyond the basic plane: \u{1F680}",
        ] {
            let encoded = encode(text);
            assert!(is_rtf(&encoded));
            assert!(encoded.is_ascii(), "the document itself stays ASCII");
            assert_eq!(decode(&encoded), text);
        }
    }

    #[test]
    fn formatting_and_tables_are_dropped() {
        let doc = b"{\\rtf1\\ansi{\\fonttbl{\\f0 Arial;}}{\\colortbl;\\red0;}\\f0\\b Bold\\b0  plain\\'e9\\par end}";
        assert_eq!(decode(doc), "Bold plain\u{e9}\nend");
    }

    #[test]
    fn nul_padding_is_not_part_of_the_text() {
        let doc = b"{\\rtf1\\ansi\\pard Synthetic notes\\par\r\n}\r\n\0";
        let text = decode(doc);
        assert!(text.contains("Synthetic notes"));
        assert!(!text.contains('\0'));
    }
}
