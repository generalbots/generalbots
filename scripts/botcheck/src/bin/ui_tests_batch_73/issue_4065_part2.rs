pub(super) fn parse_csv(source: &str) -> Result<Vec<Vec<String>>, String> {
    let text = match source.strip_prefix('\u{feff}') {
        Some(value) => value,
        None => source,
    };
    let chars: Vec<char> = text.chars().collect();
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut after_quote = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if quoted {
            if ch == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    quoted = false;
                    after_quote = true;
                }
            } else {
                cell.push(ch);
            }
        } else if ch == '"' && cell.is_empty() {
            quoted = true;
        } else if ch == ',' {
            after_quote = false;
            row.push(cell.clone());
            cell.clear();
        } else if ch == '\r' || ch == '\n' {
            after_quote = false;
            if ch == '\r' && chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(cell.clone());
            cell.clear();
            if row.iter().any(|value| !value.is_empty()) {
                records.push(row.clone());
            }
            row.clear();
        } else {
            if after_quote && !ch.is_whitespace() {
                return Err(format!(
                    "Unexpected content after a quoted CSV field at character {i}."
                ));
            }
            cell.push(ch);
        }
        i += 1;
    }
    if quoted {
        return Err("The CSV contains an unclosed quoted field.".to_string());
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        if row.iter().any(|value| !value.is_empty()) {
            records.push(row);
        }
    }
    Ok(records)
}

