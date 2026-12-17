//! Reference parsing/rendering helpers for shared-formula translation (#4253).

pub(super) fn is_sheet_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '\\' | '?')
}

fn is_boundary(chars: &[char], start: usize) -> bool {
    match start.checked_sub(1).and_then(|index| chars.get(index)) {
        None => true,
        Some(previous) => {
            !(previous.is_alphanumeric()
                || matches!(*previous, '_' | '.' | '$' | '\\' | '?'))
        }
    }
}

fn next_is_identifier(chars: &[char], index: usize) -> bool {
    chars.get(index).is_some_and(|ch| {
        ch.is_alphanumeric() || matches!(*ch, '_' | '.' | '\\' | '?' | '!')
    })
}

pub(super) fn unquoted_sheet_end(chars: &[char], start: usize) -> Option<usize> {
    if !is_boundary(chars, start) || !is_sheet_char(*chars.get(start)?) {
        return None;
    }
    let mut index = start;
    while index < chars.len() && is_sheet_char(chars[index]) {
        index += 1;
    }
    if index > start && chars.get(index) == Some(&'!') {
        Some(index + 1)
    } else {
        None
    }
}

fn column_number(chars: &[char]) -> Option<i64> {
    if chars.is_empty() {
        return None;
    }
    let mut col: i64 = 0;
    for ch in chars {
        if !ch.is_ascii_alphabetic() {
            return None;
        }
        col = col
            .checked_mul(26)?
            .checked_add(i64::from(ch.to_ascii_uppercase() as u32 - 'A' as u32 + 1))?;
    }
    Some(col)
}

pub(super) fn translate_whole_columns(
    chars: &[char],
    start: usize,
    dcol: i64,
) -> Option<(usize, String)> {
    if !is_boundary(chars, start) {
        return None;
    }
    let mut index = start;
    let abs_a = chars.get(index) == Some(&'$');
    if abs_a {
        index += 1;
    }
    let a_start = index;
    while index < chars.len()
        && chars[index].is_ascii_alphabetic()
        && index - a_start < 3
    {
        index += 1;
    }
    let a_end = index;
    if a_end == a_start || chars.get(index) != Some(&':') {
        return None;
    }
    index += 1;
    let abs_b = chars.get(index) == Some(&'$');
    if abs_b {
        index += 1;
    }
    let b_start = index;
    while index < chars.len()
        && chars[index].is_ascii_alphabetic()
        && index - b_start < 3
    {
        index += 1;
    }
    if index == b_start || next_is_identifier(chars, index) {
        return None;
    }
    let col_a = column_number(&chars[a_start..a_end])?;
    let col_b = column_number(&chars[b_start..index])?;
    if col_a > 16_384 || col_b > 16_384 {
        return None;
    }
    let new_a = if abs_a { col_a } else { col_a + dcol };
    let new_b = if abs_b { col_b } else { col_b + dcol };
    if !(1..=16_384).contains(&new_a) || !(1..=16_384).contains(&new_b) {
        return Some((index, "#REF!".to_string()));
    }
    let mut out = String::new();
    if abs_a {
        out.push('$');
    }
    out.push_str(&column_name(new_a as u32));
    out.push(':');
    if abs_b {
        out.push('$');
    }
    out.push_str(&column_name(new_b as u32));
    Some((index, out))
}

pub(super) fn translate_whole_rows(
    chars: &[char],
    start: usize,
    drow: i64,
) -> Option<(usize, String)> {
    if !is_boundary(chars, start) {
        return None;
    }
    let mut index = start;
    let abs_a = chars.get(index) == Some(&'$');
    if abs_a {
        index += 1;
    }
    let a_start = index;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    let a_end = index;
    if a_end == a_start || chars.get(index) != Some(&':') {
        return None;
    }
    index += 1;
    let abs_b = chars.get(index) == Some(&'$');
    if abs_b {
        index += 1;
    }
    let b_start = index;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == b_start || next_is_identifier(chars, index) {
        return None;
    }
    let row_a: i64 = chars[a_start..a_end].iter().collect::<String>().parse().ok()?;
    let row_b: i64 = chars[b_start..index].iter().collect::<String>().parse().ok()?;
    if !(1..=1_048_576).contains(&row_a) || !(1..=1_048_576).contains(&row_b) {
        return None;
    }
    let new_a = if abs_a { row_a } else { row_a + drow };
    let new_b = if abs_b { row_b } else { row_b + drow };
    if !(1..=1_048_576).contains(&new_a) || !(1..=1_048_576).contains(&new_b) {
        return Some((index, "#REF!".to_string()));
    }
    let mut out = String::new();
    if abs_a {
        out.push('$');
    }
    out.push_str(&new_a.to_string());
    out.push(':');
    if abs_b {
        out.push('$');
    }
    out.push_str(&new_b.to_string());
    Some((index, out))
}

#[derive(Clone, Copy)]
struct ParsedCell {
    end: usize,
    abs_col: bool,
    abs_row: bool,
    col: i64,
    row: i64,
}

fn parse_cell_at(chars: &[char], start: usize) -> Option<ParsedCell> {
    if !is_boundary(chars, start) {
        return None;
    }
    let mut index = start;
    let abs_col = chars.get(index) == Some(&'$');
    if abs_col {
        index += 1;
    }
    let col_start = index;
    while index < chars.len()
        && chars[index].is_ascii_alphabetic()
        && index - col_start < 3
    {
        index += 1;
    }
    let col_end = index;
    if col_end == col_start || chars.get(index).is_some_and(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    let abs_row = chars.get(index) == Some(&'$');
    if abs_row {
        index += 1;
    }
    let row_start = index;
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    if index == row_start || next_is_identifier(chars, index) || chars.get(index) == Some(&'(') {
        return None;
    }
    let col = column_number(&chars[col_start..col_end])?;
    let row: i64 = chars[row_start..index]
        .iter()
        .collect::<String>()
        .parse()
        .ok()?;
    if !(1..=16_384).contains(&col) || !(1..=1_048_576).contains(&row) {
        return None;
    }
    Some(ParsedCell {
        end: index,
        abs_col,
        abs_row,
        col,
        row,
    })
}

fn render_cell(cell: &ParsedCell, drow: i64, dcol: i64) -> Option<String> {
    let new_col = if cell.abs_col {
        cell.col
    } else {
        cell.col + dcol
    };
    let new_row = if cell.abs_row {
        cell.row
    } else {
        cell.row + drow
    };
    if !(1..=16_384).contains(&new_col) || !(1..=1_048_576).contains(&new_row) {
        return None;
    }
    let mut out = String::new();
    if cell.abs_col {
        out.push('$');
    }
    out.push_str(&column_name(new_col as u32));
    if cell.abs_row {
        out.push('$');
    }
    out.push_str(&new_row.to_string());
    Some(out)
}

pub(super) fn translate_cell_range(
    chars: &[char],
    start: usize,
    drow: i64,
    dcol: i64,
) -> Option<(usize, String)> {
    let first = parse_cell_at(chars, start)?;
    if chars.get(first.end) != Some(&':') {
        return None;
    }
    let second = parse_cell_at(chars, first.end + 1)?;
    let end = second.end;
    match (render_cell(&first, drow, dcol), render_cell(&second, drow, dcol)) {
        (Some(a), Some(b)) => Some((end, format!("{a}:{b}"))),
        _ => Some((end, "#REF!".to_string())),
    }
}

pub(super) fn translate_cell_ref(
    chars: &[char],
    start: usize,
    drow: i64,
    dcol: i64,
) -> Option<(usize, String)> {
    let cell = parse_cell_at(chars, start)?;
    match render_cell(&cell, drow, dcol) {
        Some(translated) => Some((cell.end, translated)),
        None => Some((cell.end, "#REF!".to_string())),
    }
}

fn column_name(mut col: u32) -> String {
    let mut letters = Vec::new();
    while col > 0 {
        let remainder = (col - 1) % 26;
        letters.push((b'A' + remainder as u8) as char);
        col = (col - 1) / 26;
    }
    letters.reverse();
    letters.into_iter().collect()
}
