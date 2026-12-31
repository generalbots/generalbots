use super::{
    base_direction, bidi, char_direction, cluster_is_emoji_presentation, grapheme_clusters,
    is_combining, is_decimal_digit, is_emoji_base, is_latin_extended,
    line_break_opportunities, ligature_for, script_of_char, script_of_text,
    validate_size, FontMetrics, FontRegistry, Script, ShapingError, ShapingWarning,
    TextDirection, TextStyle, MAX_FONT_SIZE_CSS_PX, MAX_TEXT_BYTES,
};

#[derive(Debug, Clone, PartialEq)]
pub struct ShapedGlyph {
    pub glyph_index: u32,
    pub cluster_byte_offset: u32,
    pub x_css_px: f64,
    pub advance_css_px: f64,
    pub y_offset_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClusterMap {
    pub start_byte: usize,
    pub end_byte: usize,
    pub glyph_start: usize,
    pub glyph_end: usize,
    pub x_css_px: f64,
    pub advance_css_px: f64,
    pub is_rtl: bool,
    pub script: Script,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CursorStop {
    pub byte_offset: usize,
    pub x_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SelectionRange {
    pub start_byte: usize,
    pub end_byte: usize,
    pub x_css_px: f64,
    pub width_css_px: f64,
    pub is_rtl: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapedText {
    pub text: String,
    pub direction: TextDirection,
    pub script: Script,
    pub font_family: String,
    pub font_size_css_px: f64,
    pub metrics: FontMetrics,
    pub glyphs: Vec<ShapedGlyph>,
    pub clusters: Vec<ClusterMap>,
    pub cursor_stops: Vec<CursorStop>,
    pub break_opportunities: Vec<usize>,
    pub advance_css_px: f64,
    pub warnings: Vec<ShapingWarning>,
}

impl ShapedText {
    pub fn selection_range(&self, start_byte: usize, end_byte: usize) -> Result<SelectionRange, ShapingError> {
        if start_byte > end_byte || end_byte > self.text.len() {
            return Err(ShapingError::InvalidRange);
        }
        if !self.text.is_char_boundary(start_byte) || !self.text.is_char_boundary(end_byte) {
            return Err(ShapingError::InvalidRange);
        }
        if !self.is_cluster_boundary(start_byte) || !self.is_cluster_boundary(end_byte) {
            return Err(ShapingError::InvalidRange);
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut matched = false;
        let mut is_rtl = false;
        for cluster in &self.clusters {
            if cluster.end_byte > start_byte && cluster.start_byte < end_byte {
                matched = true;
                is_rtl |= cluster.is_rtl;
                min_x = min_x.min(cluster.x_css_px);
                max_x = max_x.max(cluster.x_css_px + cluster.advance_css_px);
            }
        }
        if !matched {
            let caret = self.caret_x(start_byte);
            min_x = caret;
            max_x = caret;
        }
        let width = max_x - min_x;
        Ok(SelectionRange {
            start_byte,
            end_byte,
            x_css_px: min_x,
            width_css_px: if matched { width } else { 0.0 },
            is_rtl,
        })
    }

    pub fn is_cluster_boundary(&self, byte_offset: usize) -> bool {
        byte_offset == 0
            || byte_offset == self.text.len()
            || self
                .clusters
                .iter()
                .any(|cluster| cluster.start_byte == byte_offset || cluster.end_byte == byte_offset)
    }

    pub fn caret_x(&self, byte_offset: usize) -> f64 {
        for stop in &self.cursor_stops {
            if stop.byte_offset == byte_offset {
                return stop.x_css_px;
            }
            if stop.byte_offset > byte_offset {
                return stop.x_css_px;
            }
        }
        self.advance_css_px
    }

    pub fn cluster_for_byte(&self, byte_offset: usize) -> Option<&ClusterMap> {
        self.clusters
            .iter()
            .find(|cluster| byte_offset >= cluster.start_byte && byte_offset < cluster.end_byte)
    }

    /// Glyph-to-text mapping: returns the logical cluster record owning a
    /// visual glyph index.
    pub fn cluster_for_glyph(&self, glyph_index: usize) -> Option<&ClusterMap> {
        self.clusters
            .iter()
            .find(|cluster| glyph_index >= cluster.glyph_start && glyph_index < cluster.glyph_end)
    }
}

struct LogicalCluster {
    start_byte: usize,
    end_byte: usize,
    script: Script,
    direction: TextDirection,
    advance_css_px: f64,
    glyph_index: u32,
    combining_glyph_count: usize,
    unknown: Option<(usize, f64)>,
}

pub fn shape_text(
    text: &str,
    style: &TextStyle,
    registry: &FontRegistry,
) -> Result<ShapedText, ShapingError> {
    validate_size(style.font_size_css_px)?;
    if text.len() > MAX_TEXT_BYTES {
        return Err(ShapingError::TooLarge);
    }
    let resolved = registry.resolve(&style.font_family);
    let face = resolved.face;
    let metrics = face.metrics(style.font_size_css_px, style.bold)?;
    let base = base_direction(text);
    let mut warnings = Vec::new();
    if let Some(warning) = resolved.warning {
        warnings.push(warning);
    }
    let graphemes = grapheme_clusters(text);
    let mut logical = Vec::new();
    let mut grapheme_index = 0usize;
    while grapheme_index < graphemes.len() {
        let (start, end) = match graphemes.get(grapheme_index) {
            Some(grapheme) => (grapheme.start_byte, grapheme.end_byte),
            None => break,
        };
        let slice = text.get(start..end).unwrap_or("");
        let first = slice.chars().next().unwrap_or(' ');
        if first.is_ascii() {
            if let Some((glyph_index, consumed)) = ligature_for(text, start) {
                if start + consumed <= text.len() {
                    let mut consumed_graphemes = 0usize;
                    let mut expect = start;
                    let mut whole_graphemes = true;
                    while expect < start + consumed {
                        match graphemes.get(grapheme_index + consumed_graphemes) {
                            Some(g) if g.start_byte == expect && g.end_byte == expect + 1 => {
                                expect += 1;
                                consumed_graphemes += 1;
                            }
                            _ => {
                                whole_graphemes = false;
                                break;
                            }
                        }
                    }
                    if whole_graphemes && consumed_graphemes == consumed {
                        let ligature_text = text.get(start..start + consumed).unwrap_or("");
                        let advance_em: f64 = ligature_text
                            .chars()
                            .map(|ch| face.advance_em(ch, style.bold, style.italic))
                            .sum();
                        logical.push(LogicalCluster {
                            start_byte: start,
                            end_byte: start + consumed,
                            script: Script::Latin,
                            direction: char_direction(first, base),
                            advance_css_px: advance_em * style.font_size_css_px,
                            glyph_index,
                            combining_glyph_count: 0,
                            unknown: None,
                        });
                        grapheme_index += consumed_graphemes;
                        continue;
                    }
                }
            }
        }
        let emoji_cluster = cluster_is_emoji_presentation(first, slice);
        let script_here = if emoji_cluster {
            Script::Emoji
        } else {
            script_of_char(first)
        };
        let direction = if emoji_cluster {
            TextDirection::Ltr
        } else {
            char_direction(first, base)
        };
        let glyph_base = if emoji_cluster && !is_emoji_base(first) {
            '\u{1F600}'
        } else {
            first
        };
        let advance_em = face.advance_em(glyph_base, style.bold, style.italic);
        let known = emoji_cluster || is_known_base(first) || is_decimal_digit(first);
        let (glyph_index, advance, unknown) = if known {
            (
                glyph_index_for(glyph_base, style.bold, style.italic),
                advance_em * style.font_size_css_px,
                None,
            )
        } else {
            let replacement = face.advance_em('?', style.bold, style.italic) * style.font_size_css_px;
            (0xFFFD, replacement, Some((start, replacement)))
        };
        let mark_count = if emoji_cluster {
            0
        } else {
            slice
                .chars()
                .skip(1)
                .filter(|ch| is_combining(*ch))
                .count()
        };
        logical.push(LogicalCluster {
            start_byte: start,
            end_byte: end,
            script: script_here,
            direction,
            advance_css_px: advance,
            glyph_index,
            combining_glyph_count: mark_count,
            unknown,
        });
        grapheme_index += 1;
    }
    logical.sort_by_key(|cluster| cluster.start_byte);
    let spans: Vec<(usize, usize)> = logical
        .iter()
        .map(|cluster| (cluster.start_byte, cluster.end_byte))
        .collect();
    let numeric_flags = bidi::numeric_run_flags(text, &spans);
    let has_numbers = numeric_flags.iter().any(|flag| *flag);
    for (cluster, is_numeric) in logical.iter_mut().zip(numeric_flags) {
        if is_numeric {
            cluster.direction = TextDirection::Ltr;
        }
    }
    let script = logical
        .iter()
        .map(|cluster| cluster.script)
        .find(|script| *script != Script::Common)
        .unwrap_or_else(|| script_of_text(text));
    let has_arabic = logical.iter().any(|cluster| cluster.script == Script::Arabic);
    let has_hebrew = logical.iter().any(|cluster| cluster.script == Script::Hebrew);
    let has_cjk = logical.iter().any(|cluster| cluster.script == Script::Cjk);
    let has_emoji = logical.iter().any(|cluster| cluster.script == Script::Emoji);
    let mark_script = logical
        .iter()
        .find(|cluster| {
            cluster.combining_glyph_count > 0
                && !matches!(cluster.script, Script::Arabic | Script::Hebrew)
        })
        .map(|cluster| cluster.script);
    if has_arabic {
        warnings.push(ShapingWarning::UnsupportedShaping {
            script: Script::Arabic,
            approximation: "contextual joining and mark positioning are approximated with pinned metrics",
        });
    }
    if has_hebrew {
        warnings.push(ShapingWarning::UnsupportedShaping {
            script: Script::Hebrew,
            approximation: "contextual joining and mark positioning are approximated with pinned metrics",
        });
    }
    if has_cjk {
        warnings.push(ShapingWarning::UnsupportedShaping {
            script: Script::Cjk,
            approximation: "CJK glyph selection, punctuation and ideographic line breaking are approximated with pinned full-width metrics",
        });
    }
    if has_emoji {
        warnings.push(ShapingWarning::UnsupportedShaping {
            script: Script::Emoji,
            approximation: "emoji are atomic pinned full-width clusters without color, bitmap or OpenType glyph metrics",
        });
    }
    if let Some(script) = mark_script {
        warnings.push(ShapingWarning::UnsupportedShaping {
            script,
            approximation: "combining-mark glyph ids and attachment offsets are approximated",
        });
    }
    let directions: Vec<TextDirection> = logical.iter().map(|cluster| cluster.direction).collect();
    let (visual_order, mixed_directions) = bidi::visual_order(&directions, base);
    if bidi::needs_directional_warning(text, base, mixed_directions) {
        warnings.push(ShapingWarning::DirectionalApproximation {
            mixed_rtl_numbers: (has_arabic || has_hebrew) && has_numbers,
        });
    }
    let mut glyphs = Vec::new();
    let mut cluster_maps: Vec<Option<ClusterMap>> = vec![None; logical.len()];
    let mut x = 0.0f64;
    for logical_index in visual_order {
        let cluster = match logical.get(logical_index) {
            Some(cluster) => cluster,
            None => continue,
        };
        let glyph_start = glyphs.len();
        glyphs.push(ShapedGlyph {
            glyph_index: cluster.glyph_index,
            cluster_byte_offset: cluster.start_byte as u32,
            x_css_px: x,
            advance_css_px: cluster.advance_css_px,
            y_offset_css_px: 0.0,
        });
        for mark_index in 0..cluster.combining_glyph_count {
            glyphs.push(ShapedGlyph {
                glyph_index: 0x0300 + mark_index as u32,
                cluster_byte_offset: cluster.start_byte as u32,
                x_css_px: x,
                advance_css_px: 0.0,
                y_offset_css_px: 0.0,
            });
        }
        if let Some((offset, replacement)) = cluster.unknown {
            warnings.push(ShapingWarning::UnknownGlyph {
                cluster_byte_offset: offset,
                replacement_advance_css_px: replacement,
            });
        }
        let glyph_end = glyphs.len();
        cluster_maps[logical_index] = Some(ClusterMap {
            start_byte: cluster.start_byte,
            end_byte: cluster.end_byte,
            glyph_start,
            glyph_end,
            x_css_px: x,
            advance_css_px: cluster.advance_css_px,
            is_rtl: cluster.direction == TextDirection::Rtl,
            script: cluster.script,
        });
        x += cluster.advance_css_px;
    }
    let clusters: Vec<ClusterMap> = cluster_maps.into_iter().flatten().collect();
    let mut cursor_stops = Vec::new();
    for cluster in &clusters {
        let x_stop = if cluster.is_rtl {
            cluster.x_css_px + cluster.advance_css_px
        } else {
            cluster.x_css_px
        };
        cursor_stops.push(CursorStop {
            byte_offset: cluster.start_byte,
            x_css_px: x_stop,
        });
    }
    if let Some(last) = clusters.last() {
        cursor_stops.push(CursorStop {
            byte_offset: last.end_byte,
            x_css_px: if last.is_rtl {
                last.x_css_px
            } else {
                last.x_css_px + last.advance_css_px
            },
        });
    }
    Ok(ShapedText {
        text: text.to_string(),
        direction: base,
        script,
        font_family: face.family.clone(),
        font_size_css_px: style.font_size_css_px,
        metrics,
        glyphs,
        clusters,
        cursor_stops,
        break_opportunities: line_break_opportunities(text),
        advance_css_px: x,
        warnings,
    })
}

fn is_known_base(ch: char) -> bool {
    if ch == '\u{FFFD}' {
        return true;
    }
    ch == '\n'
        || ch == '\r'
        || ch == '\t'
        || ch == '\u{00A0}'
        || (ch as u32 >= 0x20 && !(0xE000..=0xF8FF).contains(&(ch as u32)) && script_of_char(ch) != Script::Common)
        || ch.is_ascii_graphic()
        || ch.is_ascii_whitespace()
        || is_latin_extended(ch)
}

fn glyph_index_for(ch: char, bold: bool, italic: bool) -> u32 {
    let style = (if bold { 1u32 } else { 0 }) | (if italic { 2u32 } else { 0 });
    let base = ch as u32;
    base.wrapping_mul(3).wrapping_add(style)
}
