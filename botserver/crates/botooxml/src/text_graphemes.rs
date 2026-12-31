use super::{Script, TextDirection};

pub fn is_combining(ch: char) -> bool {
    matches!(ch as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2
        | 0x05C4..=0x05C5 | 0x05C7 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670
        | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED
        | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
        | 0x20E3 | 0x302A..=0x302F | 0x3099..=0x309A)
}

pub fn is_variation_selector(ch: char) -> bool {
    matches!(ch as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

pub fn is_emoji_extend(ch: char) -> bool {
    matches!(ch as u32, 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F)
}

pub fn is_regional_indicator(ch: char) -> bool {
    matches!(ch as u32, 0x1F1E6..=0x1F1FF)
}

pub fn is_emoji(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00A9 | 0x00AE | 0x203C | 0x2049 | 0x2122 | 0x2139
            | 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x231A..=0x231B
            | 0x23E9..=0x23F3 | 0x25AA..=0x25FE | 0x2934..=0x2935
    )
}

pub fn is_emoji_base(ch: char) -> bool {
    is_emoji(ch) || is_regional_indicator(ch)
}

/// True when the whole grapheme cluster presents as emoji, including keycap
/// sequences such as `1\u{FE0F}\u{20E3}` whose base code point is an ASCII
/// digit or `#`/`*`.
pub fn cluster_is_emoji_presentation(first: char, slice: &str) -> bool {
    if is_emoji_base(first) {
        return true;
    }
    if slice
        .chars()
        .any(|ch| is_emoji(ch) || is_regional_indicator(ch) || ch == '\u{20E3}')
    {
        return true;
    }
    slice.chars().skip(1).any(is_variation_selector)
        && (first.is_ascii_digit() || matches!(first, '#' | '*'))
}

pub fn is_decimal_digit(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0030..=0x0039 | 0x0660..=0x0669 | 0x06F0..=0x06F9 | 0x0966..=0x096F
            | 0x09E6..=0x09EF | 0x0A66..=0x0A6F | 0x0AE6..=0x0AEF | 0x0B66..=0x0B6F
            | 0x0BE6..=0x0BEF | 0x0C66..=0x0C6F | 0x0CE6..=0x0CEF | 0x0D66..=0x0D6F
            | 0x0E50..=0x0E59 | 0x0ED0..=0x0ED9 | 0x0F20..=0x0F29 | 0x1040..=0x1049
            | 0x17E0..=0x17E9 | 0x1810..=0x1819 | 0x1A80..=0x1A89 | 0x1A90..=0x1A99
            | 0x1B50..=0x1B59 | 0x1BB0..=0x1BB9 | 0x1C40..=0x1C49 | 0x1C50..=0x1C59
            | 0xA620..=0xA629 | 0xA8D0..=0xA8D9 | 0xA900..=0xA909 | 0xA9D0..=0xA9D9
            | 0xA9F0..=0xA9F9 | 0xAA50..=0xAA59 | 0xABF0..=0xABF9 | 0xFF10..=0xFF19
            | 0x104A0..=0x104A9 | 0x1D7CE..=0x1D7FF | 0x1E950..=0x1E959
    )
}

/// Weak numeric separators, signs and currency/percent symbols that stay in
/// the same LTR numeric run when adjacent to digits.
pub fn is_number_joiner(ch: char) -> bool {
    matches!(
        ch,
        '.' | ',' | ':' | '/' | '-' | '+' | '%' | '\u{00A2}' | '\u{00A3}' | '\u{00A4}'
            | '\u{00A5}' | '\u{066A}' | '\u{066B}' | '\u{066C}' | '\u{20AC}' | '\u{2212}'
    )
}

pub fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x061C | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

pub fn is_mirrorable_bracket(ch: char) -> bool {
    matches!(ch, '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>')
}

pub fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x11FF | 0x2E80..=0x2FDF | 0x3000..=0x303F | 0x3040..=0x30FF
            | 0x3100..=0x312F | 0x31A0..=0x31FF | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x2A6DF
    )
}

pub fn is_arabic(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF
            | 0xFE70..=0xFEFF
    )
}

pub fn is_hebrew(ch: char) -> bool {
    matches!(ch as u32, 0x0590..=0x05FF)
}

pub fn is_latin_extended(ch: char) -> bool {
    matches!(ch as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF)
}

pub fn is_latin_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || is_latin_extended(ch)
}

fn is_cjk_forbidden_line_start(ch: char) -> bool {
    "\u{3001}\u{3002}\u{FF0C}\u{FF0E}\u{FF1A}\u{FF1B}\u{FF1F}\u{FF01}\u{FF09}\u{FF3D}\u{FF5D}\u{3009}\u{300B}\u{300D}\u{300F}\u{3011}\u{3015}\u{3017}\u{3019}\u{301B}\u{FF63}\u{FF65}\u{30FC}\u{3005}\u{303B}"
        .contains(ch)
}

fn is_cjk_forbidden_line_end(ch: char) -> bool {
    "\u{FF08}\u{FF3B}\u{FF5B}\u{300C}\u{300E}\u{3010}\u{3008}\u{300A}\u{3014}\u{3016}\u{3018}\u{301A}"
        .contains(ch)
}

pub fn script_of_char(ch: char) -> Script {
    if is_decimal_digit(ch) {
        Script::Common
    } else if is_arabic(ch) {
        Script::Arabic
    } else if is_hebrew(ch) {
        Script::Hebrew
    } else if is_emoji(ch) || is_regional_indicator(ch) {
        Script::Emoji
    } else if is_cjk(ch) {
        Script::Cjk
    } else if is_latin_letter(ch) {
        Script::Latin
    } else {
        Script::Common
    }
}

pub fn script_of_text(text: &str) -> Script {
    for grapheme in grapheme_clusters(text) {
        let slice = text
            .get(grapheme.start_byte..grapheme.end_byte)
            .unwrap_or("");
        let first = slice.chars().next().unwrap_or(' ');
        if cluster_is_emoji_presentation(first, slice) {
            return Script::Emoji;
        }
        for ch in slice.chars() {
            let script = script_of_char(ch);
            if script != Script::Common {
                return script;
            }
        }
    }
    Script::Common
}

pub fn direction_of_script(script: Script) -> TextDirection {
    match script {
        Script::Arabic | Script::Hebrew => TextDirection::Rtl,
        _ => TextDirection::Ltr,
    }
}

pub fn base_direction(text: &str) -> TextDirection {
    direction_of_script(script_of_text(text))
}

pub fn char_direction(ch: char, base: TextDirection) -> TextDirection {
    match script_of_char(ch) {
        Script::Arabic | Script::Hebrew => TextDirection::Rtl,
        Script::Latin | Script::Cjk | Script::Emoji => TextDirection::Ltr,
        Script::Common => {
            if is_decimal_digit(ch) {
                TextDirection::Ltr
            } else {
                base
            }
        }
    }
}

fn hangul_class(ch: char) -> u8 {
    let code = ch as u32;
    match code {
        0x1100..=0x115F | 0xA960..=0xA97C => 1,
        0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => 2,
        0x11A8..=0x11FF | 0xD7CB..=0xD7FB => 3,
        0xAC00..=0xD7A3 => {
            if (code - 0xAC00) % 28 == 0 {
                4
            } else {
                5
            }
        }
        _ => 0,
    }
}

fn hangul_joins(previous: u8, next: u8) -> bool {
    matches!(
        (previous, next),
        (1, 1) | (1, 2) | (1, 4) | (1, 5) | (2, 2) | (2, 3) | (4, 2) | (4, 3)
            | (3, 3) | (5, 3)
    )
}

/// Splits text into user-perceived grapheme clusters, never splitting a
/// combining sequence, ZWJ emoji sequence, variation selector, skin tone or
/// regional-indicator flag pair.
pub fn grapheme_clusters(text: &str) -> Vec<super::Grapheme> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut clusters = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let (start_byte, first) = chars[index];
        let mut end_byte = start_byte + first.len_utf8();
        let mut hangul = hangul_class(first);
        index += 1;
        if first == '\r' && index < chars.len() && chars[index].1 == '\n' {
            end_byte = chars[index].0 + 1;
            index += 1;
            hangul = 0;
        } else if is_regional_indicator(first)
            && index < chars.len()
            && is_regional_indicator(chars[index].1)
        {
            end_byte = chars[index].0 + chars[index].1.len_utf8();
            index += 1;
            hangul = 0;
        }
        while index < chars.len() {
            let (byte, ch) = chars[index];
            if is_combining(ch) || is_variation_selector(ch) || is_emoji_extend(ch) {
                end_byte = byte + ch.len_utf8();
                index += 1;
            } else if ch == '\u{200D}' {
                end_byte = byte + ch.len_utf8();
                index += 1;
                if index < chars.len() {
                    let (next_byte, next_ch) = chars[index];
                    end_byte = next_byte + next_ch.len_utf8();
                    index += 1;
                }
                hangul = 0;
            } else if hangul != 0 && hangul_joins(hangul, hangul_class(ch)) {
                end_byte = byte + ch.len_utf8();
                hangul = hangul_class(ch);
                index += 1;
            } else {
                break;
            }
        }
        clusters.push(super::Grapheme {
            start_byte,
            end_byte,
        });
    }
    clusters
}

/// Line break opportunities at cluster boundaries only.
pub fn line_break_opportunities(text: &str) -> Vec<usize> {
    let clusters = grapheme_clusters(text);
    let mut breaks = Vec::new();
    for pair in clusters.windows(2) {
        let left = text
            .get(pair[0].start_byte..pair[0].end_byte)
            .unwrap_or("");
        let right = text
            .get(pair[1].start_byte..pair[1].end_byte)
            .unwrap_or("");
        let left_char = left.chars().next().unwrap_or(' ');
        let right_char = right.chars().next().unwrap_or(' ');
        let after_space = left_char.is_whitespace();
        let after_hyphen = matches!(left_char, '-' | '\u{2010}' | '\u{2013}');
        let between_cjk = is_cjk(left_char)
            && is_cjk(right_char)
            && !is_cjk_forbidden_line_end(left_char)
            && !is_cjk_forbidden_line_start(right_char);
        if after_space || after_hyphen || between_cjk {
            breaks.push(pair[1].start_byte);
        }
    }
    breaks
}
