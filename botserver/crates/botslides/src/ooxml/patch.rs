//! Write a package back out, replacing only the parts that changed (#2041).
//!
//! Untouched entries are copied as raw compressed data, so their bytes — and
//! their compression method, timestamps and permissions — survive exactly.
//! Only a targeted part is decompressed, edited and re-deflated.
//!
//! Since #3268 a part is rewritten from a [`SlidePatch`]: paragraph rewrites,
//! paragraph inserts/deletes inside an existing shape, a moved/resized shape
//! rectangle and a table cell text. Every edit is a byte splice on the original
//! slide XML, so tags, attributes and the parts the model does not represent
//! stay exactly as the author saved them.

use std::io::{Cursor, Read, Write};

use super::plan::{GeometryPx, ParagraphOp, SlidePatch};
use super::scan::{escape_xml, find_open, scan_shapes, Shape};
use super::table;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const PX_TO_EMU: f64 = 12_700.0; // 914400 / 72
/// Guards the `as i64` conversion: no slide rectangle is ever this large.
const MAX_EMU: f64 = 1.0e12;

/// Rebuilds a package, giving `replace` a chance to rewrite the named parts.
///
/// `replace` returns `None` to keep a part as it is. Every part that is not a
/// target is copied as raw compressed data.
pub fn rewrite_package(
    original: &[u8],
    targets: &[String],
    mut replace: impl FnMut(&str, &[u8]) -> Result<Option<Vec<u8>>, String>,
) -> Result<Vec<u8>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(original)).map_err(|e| format!("open pptx: {e}"))?;
    let comment = archive.comment().to_vec();

    let mut output = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut output);

        for index in 0..archive.len() {
            let mut file = archive
                .by_index(index)
                .map_err(|e| format!("read archive entry: {e}"))?;
            let name = match file.name() {
                Ok(name) => name.to_string(),
                Err(error) => {
                    log::warn!("slides rewrite: archive entry {index} has no readable name ({error}); copying unnamed");
                    String::new()
                }
            };

            if !targets.iter().any(|target| target == &name) {
                writer
                    .raw_copy_file(file)
                    .map_err(|e| format!("copy {name}: {e}"))?;
                continue;
            }

            let mut content = Vec::new();
            file.read_to_end(&mut content)
                .map_err(|e| format!("read {name}: {e}"))?;
            let options = entry_options(&file);
            drop(file);

            let replacement = replace(&name, &content)?;
            let bytes = replacement.as_deref().unwrap_or(&content);

            writer
                .start_file(&name, options)
                .map_err(|e| format!("start {name}: {e}"))?;
            writer
                .write_all(bytes)
                .map_err(|e| format!("write {name}: {e}"))?;
        }

        writer
            .set_raw_comment(comment.into_boxed_slice())
            .map_err(|e| format!("comment: {e}"))?;
        writer.finish().map_err(|e| format!("finish zip: {e}"))?;
    }

    Ok(output.into_inner())
}

/// Keeps the entry's compression method, timestamp and unix mode so a rewritten
/// slide does not look like a different file to PowerPoint.
fn entry_options(file: &zip::read::ZipFile<'_, impl Read>) -> SimpleFileOptions {
    let mut options = SimpleFileOptions::default().compression_method(file.compression());
    if let Some(modified) = file.last_modified() {
        options = options.last_modified_time(modified);
    }
    if let Some(mode) = file.unix_mode() {
        options = options.unix_permissions(mode);
    }
    options
}

/// A patched package and how many slide parts were rewritten.
pub struct PatchedPackage {
    pub bytes: Vec<u8>,
    pub slides_patched: usize,
}

/// Writes every plan into the original package, leaving all other parts —
/// theme, masters, layouts, notes, charts, media — byte-identical.
pub fn update_pptx_parts(
    original: &[u8],
    patches: &[SlidePatch],
) -> Result<PatchedPackage, String> {
    if patches.is_empty() {
        // A save with no edit must hand back the very same file.
        return Ok(PatchedPackage {
            bytes: original.to_vec(),
            slides_patched: 0,
        });
    }
    let targets: Vec<String> = patches.iter().map(|patch| patch.part.clone()).collect();
    let mut slides_patched = 0usize;

    let bytes = rewrite_package(original, &targets, |name, content| {
        let Some(patch) = patches.iter().find(|patch| patch.part == name) else {
            return Ok(None);
        };
        if patch.is_empty() {
            return Ok(None);
        }
        let current = String::from_utf8_lossy(content);
        match patch_slide_xml(&current, patch)? {
            Some(patched) => {
                slides_patched = slides_patched.saturating_add(1);
                Ok(Some(patched.into_bytes()))
            }
            None => Ok(None),
        }
    })?;

    Ok(PatchedPackage {
        bytes,
        slides_patched,
    })
}

/// One byte splice: replaces `start..end` with `replacement`. An insertion is a
/// splice whose `start` and `end` are the same position.
struct Edit {
    start: usize,
    end: usize,
    replacement: String,
    /// Build order, so splices that land on the same offset keep the model's
    /// order (a stable sort alone would reverse consecutive insertions).
    seq: usize,
}

/// Splices one slide part. `Ok(None)` means the plan changed nothing.
fn patch_slide_xml(xml: &str, patch: &SlidePatch) -> Result<Option<String>, String> {
    let shapes = scan_shapes(xml);
    let tables = table::scan_tables(xml);
    let mut edits: Vec<Edit> = Vec::new();
    let mut seq = 0usize;

    for shape_patch in &patch.shapes {
        let shape = shapes.get(shape_patch.shape).ok_or_else(|| {
            format!(
                "{}: shape {} is not in the source package",
                patch.part, shape_patch.shape
            )
        })?;
        if let Some(geometry) = shape_patch.geometry {
            push_geometry_edits(shape, geometry, &mut edits, &mut seq);
        }
        for op in &shape_patch.paragraphs {
            push_paragraph_edit(xml, shape, op, &patch.part, &mut edits, &mut seq)?;
        }
    }

    for table_patch in &patch.tables {
        let frame = tables.get(table_patch.table).ok_or_else(|| {
            format!(
                "{}: table {} is not in the source package",
                patch.part, table_patch.table
            )
        })?;
        for cell_edit in &table_patch.cells {
            let cell = frame
                .rows
                .get(cell_edit.row)
                .and_then(|row| row.get(cell_edit.column))
                .ok_or_else(|| {
                    format!(
                        "{}: table {} has no cell {}:{}",
                        patch.part, table_patch.table, cell_edit.row, cell_edit.column
                    )
                })?;
            if cell.text.trim() == cell_edit.text.trim() {
                continue;
            }
            let runs = table::cell_runs(xml, cell).ok_or_else(|| {
                format!(
                    "{}: table {} cell {}:{} has no text run",
                    patch.part, table_patch.table, cell_edit.row, cell_edit.column
                )
            })?;
            let text = single_line(&cell_edit.text);
            for (run_index, (start, end)) in runs.iter().enumerate() {
                edits.push(Edit {
                    start: *start,
                    end: *end,
                    replacement: if run_index == 0 {
                        escape_xml(&text)
                    } else {
                        String::new()
                    },
                    seq,
                });
                seq = seq.saturating_add(1);
            }
        }
    }

    if edits.is_empty() {
        return Ok(None);
    }
    apply_edits(xml, edits).map(Some)
}

fn push_geometry_edits(
    shape: &Shape,
    geometry: GeometryPx,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) {
    let Some(source) = shape.geometry.as_ref() else {
        return;
    };
    let desired = [
        emu_value(geometry.x),
        emu_value(geometry.y),
        emu_value(geometry.width),
        emu_value(geometry.height),
    ];
    let ranges = [source.off.0, source.off.1, source.ext.0, source.ext.1];
    let current = [source.emu.0, source.emu.1, source.emu.2, source.emu.3];
    for (index, range) in ranges.iter().enumerate() {
        let Some(value) = desired[index] else {
            continue;
        };
        if value == current[index] {
            continue;
        }
        edits.push(Edit {
            start: range.0,
            end: range.1,
            replacement: value.to_string(),
            seq: *seq,
        });
        *seq = seq.saturating_add(1);
    }
}

fn push_paragraph_edit(
    xml: &str,
    shape: &Shape,
    op: &ParagraphOp,
    part: &str,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    match op {
        ParagraphOp::Rewrite { index, text } => {
            let paragraph = shape.paragraphs.get(*index).ok_or_else(|| {
                format!("{part}: paragraph {index} is not in the source shape")
            })?;
            if paragraph.text.trim() == text.trim() {
                return Ok(());
            }
            if paragraph.runs.is_empty() {
                return Err(format!("{part}: paragraph {index} has no text run"));
            }
            for (run_index, (start, end)) in paragraph.runs.iter().enumerate() {
                edits.push(Edit {
                    start: *start,
                    end: *end,
                    replacement: if run_index == 0 {
                        escape_xml(text)
                    } else {
                        String::new()
                    },
                    seq: *seq,
                });
                *seq = seq.saturating_add(1);
            }
        }
        ParagraphOp::Remove { index } => {
            let paragraph = shape.paragraphs.get(*index).ok_or_else(|| {
                format!("{part}: paragraph {index} is not in the source shape")
            })?;
            edits.push(Edit {
                start: paragraph.start,
                end: paragraph.end,
                replacement: String::new(),
                seq: *seq,
            });
            *seq = seq.saturating_add(1);
        }
        ParagraphOp::Insert {
            anchor,
            after,
            text,
        } => {
            let paragraph = shape.paragraphs.get(*anchor).ok_or_else(|| {
                format!("{part}: no paragraph {anchor} to anchor the new paragraph on")
            })?;
            let template = xml.get(paragraph.start..paragraph.end).ok_or_else(|| {
                format!("{part}: paragraph {anchor} is outside the slide XML")
            })?;
            let rendered = render_paragraph(template, text).ok_or_else(|| {
                format!("{part}: paragraph {anchor} cannot be cloned for a new paragraph")
            })?;
            let position = if *after {
                paragraph.end
            } else {
                paragraph.start
            };
            edits.push(Edit {
                start: position,
                end: position,
                replacement: rendered,
                seq: *seq,
            });
            *seq = seq.saturating_add(1);
        }
    }
    Ok(())
}

/// The whole `<a:p>` is replaced by a copy of `template`'s paragraph and run
/// properties carrying `text`. A new bullet must inherit the indent, level and
/// font of the bullet it was typed next to, not the deck default.
fn render_paragraph(template: &str, text: &str) -> Option<String> {
    let open_end = template.find('>')? + 1;
    let open = template.get(..open_end)?;
    let close_start = template.len().checked_sub("</a:p>".len())?;
    let body = template.get(open_end..close_start)?;
    let properties = leading_element(body, "<a:pPr");
    let run_properties = run_properties(body);
    Some(format!(
        "{open}{properties}<a:r>{run_properties}<a:t>{}</a:t></a:r></a:p>",
        escape_xml(text)
    ))
}

/// The `<a:pPr>`/`<a:rPr>` element a body starts with, verbatim — empty when
/// the first child is something else.
fn leading_element<'a>(body: &'a str, tag: &str) -> &'a str {
    if !body.starts_with(tag) {
        return "";
    }
    let Some(tag_end) = body.find('>') else {
        return "";
    };
    if body.get(..tag_end).unwrap_or("").ends_with('/') {
        return body.get(..=tag_end).unwrap_or("");
    }
    let close_tag = format!("</{}>", tag.trim_start_matches('<'));
    match body.find(&close_tag) {
        Some(close) => body.get(..close + close_tag.len()).unwrap_or(""),
        None => "",
    }
}

fn run_properties(body: &str) -> &str {
    let Some(open) = find_open(body, 0, "<a:r") else {
        return "";
    };
    let Some(tag_end) = body.get(open..).and_then(|rest| rest.find('>')) else {
        return "";
    };
    let inner_start = open + tag_end + 1;
    let Some(inner) = body.get(inner_start..) else {
        return "";
    };
    let Some(close) = inner.find("</a:r>") else {
        return "";
    };
    leading_element(inner.get(..close).unwrap_or(""), "<a:rPr")
}

fn emu_value(px: f64) -> Option<i64> {
    let value = (px * PX_TO_EMU).round();
    if value.is_finite() && value.abs() < MAX_EMU {
        Some(value as i64)
    } else {
        None
    }
}

fn single_line(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\n' | '\r' => ' ',
            other => other,
        })
        .collect()
}

/// Applies splices from the end of the string backwards, so every offset stays
/// valid, and keeps model order for splices that share one position.
fn apply_edits(xml: &str, mut edits: Vec<Edit>) -> Result<String, String> {
    edits.sort_by(|a, b| {
        b.start
            .cmp(&a.start)
            .then(b.end.cmp(&a.end))
            .then(b.seq.cmp(&a.seq))
    });
    let mut result = xml.to_string();
    for edit in edits {
        if edit.start > edit.end || edit.end > xml.len() {
            return Err("patch offsets do not address the source slide".to_string());
        }
        result.replace_range(edit.start..edit.end, &edit.replacement);
    }
    Ok(result)
}
