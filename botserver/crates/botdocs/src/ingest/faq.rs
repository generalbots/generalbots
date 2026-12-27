//! Structured FAQ / Q&A extraction with source-location citations.

use super::types::{QaEntry, SheetData};

/// Extract Q&A pairs from spreadsheet rows and markdown text.
pub fn extract(
    source_path: &str,
    sheets: &[SheetData],
    markdown: &str,
    text: &str,
) -> Vec<QaEntry> {
    let mut entries = Vec::new();
    for sheet in sheets {
        extract_sheet(source_path, sheet, &mut entries);
    }
    extract_text(source_path, markdown, &mut entries);
    if entries.is_empty() {
        extract_text(source_path, text, &mut entries);
    }
    dedupe(entries)
}

fn extract_sheet(source_path: &str, sheet: &SheetData, out: &mut Vec<QaEntry>) {
    let Some((question_idx, answer_idx, header_row)) = header_columns(sheet) else {
        extract_sheet_pairs(source_path, sheet, out);
        return;
    };
    for row in sheet.rows.iter().filter(|row| row.row > header_row) {
        let question = row.cells.get(question_idx).map(String::as_str).unwrap_or("").trim();
        let answer = row.cells.get(answer_idx).map(String::as_str).unwrap_or("").trim();
        if question.len() < 3 || answer.len() < 2 {
            continue;
        }
        out.push(QaEntry {
            question: question.to_string(),
            answer: answer.to_string(),
            source_path: source_path.to_string(),
            locator: format!("sheet:{} row:{}", sheet.name, row.row),
            citation: format!("{source_path} · sheet:{} · row:{}", sheet.name, row.row),
        });
    }
}

fn header_columns(sheet: &SheetData) -> Option<(usize, usize, usize)> {
    for row in sheet.rows.iter().take(5) {
        let lowered: Vec<String> = row
            .cells
            .iter()
            .map(|cell| cell.trim().to_ascii_lowercase())
            .collect();
        let question = lowered.iter().position(|cell| {
            matches!(
                cell.as_str(),
                "question" | "questions" | "pergunta" | "perguntas" | "q" | "faq question"
            ) || cell.starts_with("question")
        });
        let answer = lowered.iter().position(|cell| {
            matches!(
                cell.as_str(),
                "answer" | "answers" | "resposta" | "respostas" | "a" | "response" | "faq answer"
            ) || cell.starts_with("answer")
        });
        if let (Some(q), Some(a)) = (question, answer) {
            if q != a {
                return Some((q, a, row.row));
            }
        }
    }
    None
}

fn extract_sheet_pairs(source_path: &str, sheet: &SheetData, out: &mut Vec<QaEntry>) {
    let mut pending: Option<(usize, String)> = None;
    for row in &sheet.rows {
        let first = row.cells.first().map(|cell| cell.trim()).unwrap_or("");
        if first.is_empty() {
            continue;
        }
        let lower = first.to_ascii_lowercase();
        if let Some(question) = lower
            .strip_prefix("q:")
            .or_else(|| lower.strip_prefix("question:"))
            .or_else(|| lower.strip_prefix("pergunta:"))
        {
            let _ = question;
            pending = Some((row.row, strip_prefix_case(first).to_string()));
            continue;
        }
        if let Some(answer) = lower
            .strip_prefix("a:")
            .or_else(|| lower.strip_prefix("answer:"))
            .or_else(|| lower.strip_prefix("resposta:"))
        {
            let _ = answer;
            if let Some((question_row, question)) = pending.take() {
                let value = strip_prefix_case(first);
                if value.len() >= 2 {
                    out.push(QaEntry {
                        question,
                        answer: value.to_string(),
                        source_path: source_path.to_string(),
                        locator: format!("sheet:{} row:{}", sheet.name, row.row),
                        citation: format!(
                            "{source_path} · sheet:{} · row:{} (question row {})",
                            sheet.name, row.row, question_row
                        ),
                    });
                }
            }
        }
    }
}

fn strip_prefix_case(text: &str) -> &str {
    let trimmed = text.trim();
    match trimmed.find(':') {
        Some(index) => trimmed[index + 1..].trim(),
        None => trimmed,
    }
}

fn extract_text(source_path: &str, body: &str, out: &mut Vec<QaEntry>) {
    let mut section = String::new();
    let mut pending: Option<(String, usize)> = None;
    for (index, raw_line) in body.lines().enumerate() {
        let line = raw_line.trim().trim_start_matches(['*', '-', '>', ' ']).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            section = line.trim_start_matches('#').trim().to_string();
            continue;
        }
        if let Some(question) = take_labeled(line, &["q:", "question:", "pergunta:"]) {
            pending = Some((question, index + 1));
            continue;
        }
        if let Some(answer) = take_labeled(line, &["a:", "answer:", "resposta:"]) {
            if let Some((question, line_number)) = pending.take() {
                if question.len() >= 3 && answer.len() >= 2 {
                    let locator = if section.is_empty() {
                        format!("line:{}", line_number)
                    } else {
                        format!("section:{} line:{}", section, line_number)
                    };
                    out.push(QaEntry {
                        question,
                        answer,
                        source_path: source_path.to_string(),
                        locator: locator.clone(),
                        citation: format!("{source_path} · {locator}"),
                    });
                }
            }
            continue;
        }
        if let Some((question, line_number)) = pending.take() {
            if question.ends_with('?') && line.len() >= 2 && !line.ends_with('?') {
                let locator = if section.is_empty() {
                    format!("line:{}", line_number)
                } else {
                    format!("section:{} line:{}", section, line_number)
                };
                out.push(QaEntry {
                    question,
                    answer: line.to_string(),
                    source_path: source_path.to_string(),
                    locator: locator.clone(),
                    citation: format!("{source_path} · {locator}"),
                });
            }
        }
    }
}

fn take_labeled(line: &str, labels: &[&str]) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    for label in labels {
        if lower.starts_with(label) {
            let value = line[label.len()..].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn dedupe(entries: Vec<QaEntry>) -> Vec<QaEntry> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for entry in entries {
        let key = (entry.question.to_ascii_lowercase(), entry.answer.to_ascii_lowercase());
        if seen.insert(key) {
            out.push(entry);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::types::{SheetData, SheetRow};

    #[test]
    fn faq_sheet_becomes_structured_entries_with_row_citations() {
        let sheet = SheetData {
            name: "FAQ".to_string(),
            rows: vec![
                SheetRow { row: 1, cells: vec!["Question".into(), "Answer".into()] },
                SheetRow { row: 2, cells: vec!["What is the vacation policy?".into(), "Thirty days.".into()] },
            ],
        };
        let entries = extract("Methodology.xlsx", &[sheet], "", "");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].question, "What is the vacation policy?");
        assert_eq!(entries[0].answer, "Thirty days.");
        assert!(entries[0].citation.contains("Methodology.xlsx"));
        assert!(entries[0].citation.contains("sheet:FAQ · row:2"));
    }

    #[test]
    fn q_a_markdown_blocks_are_extracted_with_section_citation() {
        let md = "## Security\nQ: What is the password policy?\nA: Rotate every 90 days.";
        let entries = extract("Handbook.md", &[], md, "");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].locator, "section:Security line:3");
    }
}
