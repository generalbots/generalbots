//! #4853 — bounded `gb-slide-counts-v1` text codec.
//!
//! The browser worker and native server exchange the same deterministic bytes.
//! Format:
//!   gb-slide-counts-v1
//!   S<TAB><ready|empty|disabled|unavailable>
//!   T<TAB><opens><TAB><sessions><TAB><slide_entries><TAB><slide_count>
//!   L<TAB><order><TAB><entries><TAB><sessions><TAB><escaped_stable_slide_id>
//! Only aggregate counts and stable slide IDs are encoded.

use super::counts::{
    summarize_slide_counts, CountStatus, SlideCountError, SlideCountInput, SlideCountRow,
    SlideCountSummary, MAX_ID_CHARS, MAX_SLIDES, PROTOCOL_HEADER,
};

fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_field(value: &str) -> String {
    value
        .replace("%0A", "\n")
        .replace("%0D", "\r")
        .replace("%09", "\t")
        .replace("%25", "%")
}

fn parse_u64(raw: &str) -> Option<u64> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u64>().ok().filter(|value| *value <= 1_000_000_000_000)
}

pub fn encode_slide_count_input(input: &SlideCountInput) -> String {
    let mut out = String::new();
    out.push_str(PROTOCOL_HEADER);
    out.push('\n');
    out.push_str("S\t");
    out.push_str(input.status.as_str());
    out.push('\n');
    out.push_str(&format!(
        "T\t{}\t{}\t{}\t{}\n",
        input.opens,
        input.sessions,
        input.slide_entries,
        input.slides.len()
    ));
    let mut rows = input.slides.clone();
    rows.sort_by_key(|row| row.order);
    for row in rows {
        out.push_str(&format!(
            "L\t{}\t{}\t{}\t{}\n",
            row.order,
            row.entries,
            row.sessions,
            escape_field(&row.slide_id)
        ));
    }
    out
}

pub fn encode_slide_count_summary(summary: &SlideCountSummary) -> String {
    let input = SlideCountInput {
        status: summary.status,
        opens: summary.opens,
        sessions: summary.sessions,
        slide_entries: summary.slide_entries,
        slides: summary.rows.clone(),
    };
    encode_slide_count_input(&input)
}

pub fn decode_slide_count_input(text: &str) -> Result<SlideCountInput, SlideCountError> {
    let trimmed = text.strip_suffix('\n').unwrap_or(text);
    let mut lines = trimmed.split('\n');
    if lines.next() != Some(PROTOCOL_HEADER) {
        return Err(SlideCountError::UnsupportedProtocol);
    }
    let status_line = lines.next().ok_or(SlideCountError::MalformedStatus)?;
    let status_fields: Vec<&str> = status_line.split('\t').collect();
    if status_fields.len() != 2 || status_fields[0] != "S" {
        return Err(SlideCountError::MalformedStatus);
    }
    let status = CountStatus::parse(status_fields[1]).ok_or(SlideCountError::MalformedStatus)?;
    let totals_line = lines.next().ok_or(SlideCountError::MalformedTotals)?;
    let totals: Vec<&str> = totals_line.split('\t').collect();
    if totals.len() != 5 || totals[0] != "T" {
        return Err(SlideCountError::MalformedTotals);
    }
    let opens = parse_u64(totals[1]).ok_or(SlideCountError::MalformedTotals)?;
    let sessions = parse_u64(totals[2]).ok_or(SlideCountError::MalformedTotals)?;
    let slide_entries = parse_u64(totals[3]).ok_or(SlideCountError::MalformedTotals)?;
    let slide_count = parse_u64(totals[4]).ok_or(SlideCountError::MalformedTotals)? as usize;
    if slide_count > MAX_SLIDES {
        return Err(SlideCountError::SlideLimit);
    }
    let mut slides = Vec::with_capacity(slide_count);
    for _ in 0..slide_count {
        let line = lines.next().ok_or(SlideCountError::MalformedSlide)?;
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 5 || fields[0] != "L" {
            return Err(SlideCountError::MalformedSlide);
        }
        let order = parse_u64(fields[1]).ok_or(SlideCountError::MalformedSlide)? as usize;
        let entries = parse_u64(fields[2]).ok_or(SlideCountError::MalformedSlide)?;
        let row_sessions = parse_u64(fields[3]).ok_or(SlideCountError::MalformedSlide)?;
        if order >= MAX_SLIDES {
            return Err(SlideCountError::MalformedSlide);
        }
        let slide_id = unescape_field(fields[4]);
        if slide_id.is_empty()
            || slide_id.chars().count() > MAX_ID_CHARS
            || slide_id.chars().any(|c| c == '\t' || c == '\n' || c == '\r' || c.is_control())
        {
            return Err(SlideCountError::MalformedSlide);
        }
        slides.push(SlideCountRow {
            slide_id,
            order,
            entries,
            sessions: row_sessions,
        });
    }
    if lines.next().is_some() {
        return Err(SlideCountError::MalformedSlide);
    }
    Ok(SlideCountInput {
        status,
        opens,
        sessions,
        slide_entries,
        slides,
    })
}

/// Parses the bounded aggregate protocol, validates consistency and emits the
/// canonical ordered summary (or `refused<TAB><code>`).
pub fn summarize_slide_counts_text(text: &str) -> String {
    match decode_slide_count_input(text)
        .and_then(|input| summarize_slide_counts(&input))
    {
        Ok(summary) => encode_slide_count_summary(&summary),
        Err(error) => format!("refused\t{}\n", error.code()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> SlideCountInput {
        SlideCountInput {
            status: CountStatus::Ready,
            opens: 2,
            sessions: 2,
            slide_entries: 1,
            slides: vec![
                SlideCountRow {
                    slide_id: "slide-2".to_string(),
                    order: 1,
                    entries: 1,
                    sessions: 1,
                },
                SlideCountRow {
                    slide_id: "slide-1".to_string(),
                    order: 0,
                    entries: 0,
                    sessions: 0,
                },
            ],
        }
    }

    #[test]
    fn protocol_round_trip_is_ordered_and_deterministic() {
        let encoded = encode_slide_count_input(&fixture());
        assert!(encoded.starts_with("gb-slide-counts-v1\nS\tready\n"));
        let output = summarize_slide_counts_text(&encoded);
        assert_eq!(output, summarize_slide_counts_text(&encoded));
        assert!(output.contains("L\t0\t0\t0\tslide-1\n"));
        assert!(output.contains("L\t1\t1\t1\tslide-2\n"));
    }

    #[test]
    fn disabled_and_empty_round_trip() {
        let disabled = SlideCountInput {
            status: CountStatus::Disabled,
            opens: 0,
            sessions: 0,
            slide_entries: 0,
            slides: Vec::new(),
        };
        let output = summarize_slide_counts_text(&encode_slide_count_input(&disabled));
        assert!(output.starts_with("gb-slide-counts-v1\nS\tdisabled\n"));
        let empty = SlideCountInput {
            status: CountStatus::Empty,
            opens: 0,
            sessions: 0,
            slide_entries: 0,
            slides: Vec::new(),
        };
        let output = summarize_slide_counts_text(&encode_slide_count_input(&empty));
        assert!(output.starts_with("gb-slide-counts-v1\nS\tempty\n"));
    }

    #[test]
    fn malformed_and_inconsistent_requests_are_refused() {
        assert_eq!(
            summarize_slide_counts_text("nope"),
            "refused\tunsupported-protocol\n"
        );
        let mut bad = fixture();
        bad.sessions = 3;
        assert_eq!(
            summarize_slide_counts_text(&encode_slide_count_input(&bad)),
            "refused\tinconsistent-counts\n"
        );
    }
}
