use regex::Regex;

// Python's str.splitlines treats CRLF as one separator and recognizes Unicode
// line separators as well as the three ASCII information separators.
pub(super) fn line_breaks() -> Result<Regex, regex::Error> {
    Regex::new(r"\r\n|[\n\r\x0b\x0c\x1c-\x1e\u{85}\u{2028}\u{2029}]")
}

pub(super) fn is_space(ch: char) -> bool {
    ch.is_whitespace() || ('\x1c'..='\x1f').contains(&ch)
}
