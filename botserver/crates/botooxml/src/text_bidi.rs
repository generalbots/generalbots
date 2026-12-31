use super::{
    is_bidi_control, is_decimal_digit, is_mirrorable_bracket, is_number_joiner, TextDirection,
};

/// Marks every cluster in a maximal digit/separator segment as an LTR numeric
/// run. Segments with no digit are left untouched so standalone punctuation
/// keeps the paragraph base direction.
pub fn numeric_run_flags(text: &str, spans: &[(usize, usize)]) -> Vec<bool> {
    let mut flags = vec![false; spans.len()];
    let mut index = 0usize;
    while index < spans.len() {
        let (start, end) = spans[index];
        let first = text
            .get(start..end)
            .and_then(|slice| slice.chars().next())
            .unwrap_or(' ');
        if !is_decimal_digit(first) && !is_number_joiner(first) {
            index += 1;
            continue;
        }
        let run_start = index;
        let mut has_digit = false;
        while index < spans.len() {
            let (span_start, span_end) = spans[index];
            let ch = text
                .get(span_start..span_end)
                .and_then(|slice| slice.chars().next())
                .unwrap_or(' ');
            if !is_decimal_digit(ch) && !is_number_joiner(ch) {
                break;
            }
            has_digit |= is_decimal_digit(ch);
            index += 1;
        }
        if has_digit {
            for flag in flags.iter_mut().skip(run_start).take(index - run_start) {
                *flag = true;
            }
        }
    }
    flags
}

/// Simplified UAX #9 run ordering: LTR runs keep logical order, RTL runs are
/// reversed, and runs follow the paragraph base direction.
pub fn visual_order(
    directions: &[TextDirection],
    base: TextDirection,
) -> (Vec<usize>, bool) {
    let mut runs: Vec<(TextDirection, Vec<usize>)> = Vec::new();
    for (index, direction) in directions.iter().enumerate() {
        match runs.last_mut() {
            Some((run_direction, indices)) if *run_direction == *direction => {
                indices.push(index)
            }
            _ => runs.push((*direction, vec![index])),
        }
    }
    let mixed = runs.len() > 1 && runs.iter().any(|(direction, _)| *direction != base);
    let mut visual = Vec::with_capacity(directions.len());
    if base == TextDirection::Rtl {
        for (direction, indices) in runs.iter().rev() {
            if *direction == TextDirection::Rtl {
                visual.extend(indices.iter().rev().copied());
            } else {
                visual.extend(indices.iter().copied());
            }
        }
    } else {
        for (direction, indices) in runs.iter() {
            if *direction == TextDirection::Rtl {
                visual.extend(indices.iter().rev().copied());
            } else {
                visual.extend(indices.iter().copied());
            }
        }
    }
    (visual, mixed)
}

pub fn needs_directional_warning(
    text: &str,
    base: TextDirection,
    mixed_directions: bool,
) -> bool {
    mixed_directions
        || text.chars().any(is_bidi_control)
        || (base == TextDirection::Rtl && text.chars().any(is_mirrorable_bracket))
}
