//! Rich text paragraphs, runs and paragraph formatting (#4187).
//!
//! `ElementContent::text` remains the plain paragraph fallback the preserve
//! save has always compared. The rich structures mirror the authored source
//! so the editor can paint mixed weights, colours, line breaks, list markers
//! and RTL direction without flattening the sentence into one span.

use serde::{Deserialize, Serialize};

/// One styled text run inside a paragraph.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scale: Option<f64>,
}

/// One paragraph of a text element with its runs and authored formatting.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TextParagraph {
    #[serde(default)]
    pub runs: Vec<TextRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// Bullet glyph, e.g. `•`, or `auto` for an automatic numbered list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbered: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtl: Option<bool>,
    /// Line spacing multiplier (`a:lnSpc/a:spcPct`, 102000 = 1.02).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_left: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent: Option<f64>,
}

impl TextParagraph {
    /// Concatenated run text (line breaks are stored as `\n` inside runs).
    pub fn plain_text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }

    /// True when every run is empty.
    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|run| run.text.is_empty())
    }

    /// The paragraph style (`align`, `bullet`, `rtl`, spacing), for cloning a
    /// new paragraph next to an existing one.
    pub fn clone_style(&self) -> Self {
        Self {
            runs: Vec::new(),
            align: self.align.clone(),
            level: self.level,
            bullet: self.bullet.clone(),
            numbered: self.numbered,
            rtl: self.rtl,
            line_height: self.line_height,
            margin_left: self.margin_left,
            indent: self.indent,
        }
    }

    /// A single run cloned from this paragraph's first styled run.
    pub fn clone_run_style(&self) -> TextRun {
        let mut run = self.runs.first().cloned().unwrap_or_default();
        run.text.clear();
        run
    }
}

/// Synchronises `content.paragraphs` after the editor changed `content.text`
/// (#4187). Existing runs keep their formatting; only the edited byte span is
/// replaced inside the run that held it. New/deleted lines align to the
/// surviving paragraphs so bullets, alignment and RTL survive multiline edits.
pub fn sync_paragraphs_from_text(paragraphs: &mut Vec<TextParagraph>, text: &str) {
    let lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    if paragraphs.is_empty() {
        *paragraphs = lines
            .into_iter()
            .map(|line| TextParagraph {
                runs: vec![TextRun { text: line, ..Default::default() }],
                ..Default::default()
            })
            .collect();
        return;
    }
    let old_plain: Vec<String> = paragraphs.iter().map(TextParagraph::plain_text).collect();
    if old_plain == lines {
        return;
    }
    if old_plain.len() == lines.len() {
        for (paragraph, line) in paragraphs.iter_mut().zip(lines.iter()) {
            if paragraph.plain_text().as_str() != line.as_str() {
                rewrite_runs(&mut paragraph.runs, line);
            }
        }
        return;
    }

    let pairs = common_line_pairs(&old_plain, &lines);
    let mut next: Vec<TextParagraph> = Vec::with_capacity(lines.len());
    let mut old_cursor = 0usize;
    let mut new_cursor = 0usize;
    for (old_index, new_index) in pairs.into_iter().chain(std::iter::once((old_plain.len(), lines.len()))) {
        let mut template = paragraphs.get(old_cursor).cloned().unwrap_or_default();
        // New lines between anchors inherit the previous line's paragraph style
        // and first run format (a bulleted list stays bulleted).
        while new_cursor < new_index {
            let mut paragraph = template.clone_style();
            paragraph.runs = vec![TextRun {
                text: lines[new_cursor].clone(),
                ..template.clone_run_style()
            }];
            next.push(paragraph);
            new_cursor += 1;
        }
        if old_index < old_plain.len() && new_index < lines.len() {
            let mut paragraph = paragraphs[old_index].clone();
            if old_plain[old_index].as_str() != lines[new_index].as_str() {
                rewrite_runs(&mut paragraph.runs, &lines[new_index]);
            }
            template = paragraph.clone();
            next.push(paragraph);
            old_cursor = old_index + 1;
            new_cursor = new_index + 1;
        }
    }
    *paragraphs = next;
}

fn common_line_pairs(old: &[String], new: &[String]) -> Vec<(usize, usize)> {
    let rows = old.len() + 1;
    let cols = new.len() + 1;
    let mut table = vec![0usize; rows * cols];
    for row in (0..old.len()).rev() {
        for col in (0..new.len()).rev() {
            table[row * cols + col] = if old[row] == new[col] {
                table[(row + 1) * cols + col + 1] + 1
            } else {
                table[(row + 1) * cols + col].max(table[row * cols + col + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut row, mut col) = (0usize, 0usize);
    while row < old.len() && col < new.len() {
        if old[row] == new[col] {
            pairs.push((row, col));
            row += 1;
            col += 1;
        } else if table[(row + 1) * cols + col] >= table[row * cols + col + 1] {
            row += 1;
        } else {
            col += 1;
        }
    }
    pairs
}

fn rewrite_runs(runs: &mut Vec<TextRun>, new_text: &str) {
    if runs.is_empty() {
        runs.push(TextRun { text: new_text.to_string(), ..Default::default() });
        return;
    }
    if runs.len() == 1 {
        runs[0].text = new_text.to_string();
        return;
    }
    let old_text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let (source_start, source_end, target_start, target_end) = changed_span(&old_text, new_text);
    if source_start == source_end && target_start == target_end {
        return;
    }
    let mut offset = 0usize;
    let mut first_affected: Option<usize> = None;
    let mut last_affected: Option<usize> = None;
    let mut prefix_inside = 0usize;
    let mut suffix_inside = String::new();
    for (index, run) in runs.iter().enumerate() {
        let run_start = offset;
        let run_end = offset + run.text.len();
        offset = run_end;
        let touches = if source_start == source_end {
            // Insertion: prefer the run containing the caret, else the run
            // immediately before the boundary, else the first run.
            source_start >= run_start
                && (source_start < run_end
                    || (source_start == run_end
                        && (index + 1 == runs.len()
                            || runs.get(index + 1).map_or(true, |next| next.text.is_empty()))))
        } else {
            source_start < run_end && source_end > run_start
        };
        if !touches {
            continue;
        }
        if first_affected.is_none() {
            first_affected = Some(index);
            prefix_inside = source_start.saturating_sub(run_start).min(run.text.len());
        }
        last_affected = Some(index);
        let local_end = source_end.saturating_sub(run_start).min(run.text.len());
        if source_end > run_start {
            suffix_inside = run.text.get(local_end..).unwrap_or("").to_string();
        }
    }
    let Some(first) = first_affected else {
        runs[0].text = new_text.to_string();
        return;
    };
    let last = last_affected.unwrap_or(first).max(first);
    let replacement = new_text.get(target_start..target_end).unwrap_or("");
    let mut rebuilt = String::new();
    rebuilt.push_str(runs[first].text.get(..prefix_inside).unwrap_or(""));
    rebuilt.push_str(replacement);
    if first == last {
        rebuilt.push_str(&suffix_inside);
    } else {
        rebuilt.push_str(&suffix_inside);
    }
    runs[first].text = rebuilt;
    if first != last {
        for run in runs.iter_mut().take(last + 1).skip(first + 1) {
            run.text.clear();
        }
    }
    runs.retain(|run| !run.text.is_empty());
    if runs.is_empty() {
        runs.push(TextRun { text: new_text.to_string(), ..Default::default() });
    }
}

fn changed_span(source: &str, target: &str) -> (usize, usize, usize, usize) {
    let source_bytes = source.as_bytes();
    let target_bytes = target.as_bytes();
    let limit = source.len().min(target.len());
    let mut prefix = 0usize;
    while prefix < limit && source_bytes[prefix] == target_bytes[prefix] {
        prefix += 1;
    }
    while prefix > 0 && (!source.is_char_boundary(prefix) || !target.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let max_suffix = source.len().saturating_sub(prefix).min(target.len().saturating_sub(prefix));
    let mut suffix = 0usize;
    while suffix < max_suffix
        && source_bytes[source.len() - 1 - suffix] == target_bytes[target.len() - 1 - suffix]
    {
        suffix += 1;
    }
    while suffix > 0
        && (!source.is_char_boundary(source.len() - suffix)
            || !target.is_char_boundary(target.len() - suffix))
    {
        suffix -= 1;
    }
    (
        prefix,
        source.len().saturating_sub(suffix),
        prefix,
        target.len().saturating_sub(suffix),
    )
}
