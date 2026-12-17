//! #4209 end-to-end PDF checks: layout model, extracted text and a
//! deterministic offline raster of the completed PDF bytes (text boxes and
//! cell borders parsed from the page content streams).

use crate::pdf::model::{MARGIN, PAGE_HEIGHT, PAGE_WIDTH};
use crate::pdf::text::measure;
use crate::pdf::{html_to_pdf, layout_pages, parse_blocks, render_pdf, PdfOptions};
use std::collections::HashMap;

struct RasterPage {
    width: usize,
    height: usize,
    text: Vec<bool>,
    owners: Vec<u32>,
    rules: Vec<bool>,
    overlap: usize,
    baselines: Vec<f32>,
    rule_rects: Vec<(f32, f32, f32, f32)>,
}

impl RasterPage {
    fn new(width: f32, height: f32) -> Self {
        let width = width.ceil().max(1.0) as usize;
        let height = height.ceil().max(1.0) as usize;
        Self {
            width,
            height,
            text: vec![false; width * height],
            owners: vec![0; width * height],
            rules: vec![false; width * height],
            overlap: 0,
            baselines: Vec::new(),
            rule_rects: Vec::new(),
        }
    }

    fn text_pixels(&self) -> usize {
        self.text.iter().filter(|pixel| **pixel).count()
    }

    fn rule_pixels(&self) -> usize {
        self.rules.iter().filter(|pixel| **pixel).count()
    }

    fn distinct_baselines(&self) -> usize {
        let mut values = self.baselines.clone();
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        values.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        values.len()
    }

    fn fill_text(&mut self, x: f32, y: f32, width: f32, height: f32, owner: u32) {
        let x0 = x.floor() as isize;
        let x1 = (x + width).ceil() as isize;
        let y0 = y.floor() as isize;
        let y1 = (y + height).ceil() as isize;
        for py in y0..y1.max(y0 + 1) {
            let row = self.height as isize - 1 - py;
            if row < 0 || row >= self.height as isize {
                continue;
            }
            for px in x0..x1.max(x0 + 1) {
                if px < 0 || px >= self.width as isize {
                    continue;
                }
                let index = row as usize * self.width + px as usize;
                if self.text[index] && self.owners[index] != owner {
                    self.overlap += 1;
                }
                self.text[index] = true;
                self.owners[index] = owner;
            }
        }
    }

    fn mark_rule_rect(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.rule_rects.push((x, y, width, height));
        let x0 = x.floor() as isize;
        let x1 = (x + width).ceil() as isize;
        let y0 = y.floor() as isize;
        let y1 = (y + height).ceil() as isize;
        for py in [y0, y1] {
            let row = self.height as isize - 1 - py;
            if row < 0 || row >= self.height as isize {
                continue;
            }
            for px in x0..=x1 {
                if px >= 0 && px < self.width as isize {
                    self.rules[row as usize * self.width + px as usize] = true;
                }
            }
        }
        for px in [x0, x1] {
            if px < 0 || px >= self.width as isize {
                continue;
            }
            for py in y0..=y1 {
                let row = self.height as isize - 1 - py;
                if row >= 0 && row < self.height as isize {
                    self.rules[row as usize * self.width + px as usize] = true;
                }
            }
        }
    }
}

struct ParsedPdf {
    page_count: usize,
    rasterized: Vec<RasterPage>,
}

fn object_id(chunk: &str) -> Option<u32> {
    let marker = chunk.find(" 0 obj\n")?;
    let prefix = &chunk[..marker];
    let digits = prefix.rsplit('\n').next().unwrap_or(prefix).trim();
    digits.parse::<u32>().ok()
}

fn parse_pdf(pdf: &[u8]) -> ParsedPdf {
    let text = String::from_utf8_lossy(pdf).into_owned();
    let mut streams: HashMap<u32, String> = HashMap::new();
    let mut pages: Vec<(u32, f32, f32)> = Vec::new();
    for chunk in text.split("\nendobj\n") {
        let Some(id) = object_id(chunk) else {
            continue;
        };
        let Some(marker) = chunk.find(" 0 obj\n") else {
            continue;
        };
        let body = &chunk[marker + " 0 obj\n".len()..];
        if body.contains("/Type /Page /Parent") {
            let content_id = body
                .find("/Contents ")
                .and_then(|start| body[start + "/Contents ".len()..].split_whitespace().next())
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(0);
            let mut width = PAGE_WIDTH;
            let mut height = PAGE_HEIGHT;
            if let Some(start) = body.find("/MediaBox [") {
                let rest = &body[start + "/MediaBox [".len()..];
                if let Some(close) = rest.find(']') {
                    let numbers: Vec<f32> = rest[..close]
                        .split_whitespace()
                        .filter_map(|value| value.parse::<f32>().ok())
                        .collect();
                    if numbers.len() >= 4 {
                        width = numbers[2];
                        height = numbers[3];
                    }
                }
            }
            pages.push((content_id, width, height));
        }
        if let Some(start) = body.find("stream\n") {
            if let Some(end) = body.rfind("\nendstream") {
                if end > start {
                    streams.insert(id, body[start + "stream\n".len()..end].to_string());
                }
            }
        }
    }
    let mut rasterized = Vec::new();
    for (content_id, width, height) in &pages {
        let stream = streams.get(content_id).map(String::as_str).unwrap_or("");
        rasterized.push(rasterize_page(stream, *width, *height));
    }
    ParsedPdf {
        page_count: pages.len(),
        rasterized,
    }
}

fn decode_pdf_literal(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' && index + 1 < bytes.len() {
            index += 1;
            match bytes[index] {
                b'\\' => {
                    out.push('\\');
                    index += 1;
                }
                b'(' => {
                    out.push('(');
                    index += 1;
                }
                b')' => {
                    out.push(')');
                    index += 1;
                }
                b'n' => {
                    out.push('\n');
                    index += 1;
                }
                b'r' => {
                    out.push('\r');
                    index += 1;
                }
                b't' => {
                    out.push('\t');
                    index += 1;
                }
                b'0'..=b'7' => {
                    let mut value = 0u32;
                    let mut digits = 0;
                    while index < bytes.len() && digits < 3 && (b'0'..=b'7').contains(&bytes[index])
                    {
                        value = value * 8 + (bytes[index] - b'0') as u32;
                        index += 1;
                        digits += 1;
                    }
                    out.push(char::from_u32(value).unwrap_or('?'));
                }
                other => {
                    out.push(other as char);
                    index += 1;
                }
            }
        } else {
            out.push(byte as char);
            index += 1;
        }
    }
    out
}

fn rasterize_page(stream: &str, width: f32, height: f32) -> RasterPage {
    let mut page = RasterPage::new(width, height);
    let mut bold = false;
    let mut mono = false;
    let mut size = 10.0_f32;
    let mut line_x = 0.0_f32;
    let mut line_y = 0.0_f32;
    let mut owner = 0_u32;
    for raw in stream.lines() {
        let line = raw.trim();
        if line.ends_with(" Tf") {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() >= 2 {
                bold = tokens[0] == "/F2";
                mono = tokens[0] == "/F4";
                size = tokens[1].parse::<f32>().unwrap_or(10.0);
            }
        } else if line.ends_with(" Tm") {
            let tokens: Vec<f32> = line
                .split_whitespace()
                .filter_map(|token| token.parse::<f32>().ok())
                .collect();
            if tokens.len() >= 6 {
                line_x = tokens[4];
                line_y = tokens[5];
                owner += 1;
            }
        } else if line.ends_with(" Tj") && line.starts_with('(') {
            let body = line
                .strip_suffix(" Tj")
                .unwrap_or(line)
                .trim_end_matches(')')
                .trim_start_matches('(');
            let text = decode_pdf_literal(body);
            if line_y < MARGIN - 1.0 {
                continue;
            }
            let mut cursor = line_x;
            let mut painted = false;
            for ch in text.chars() {
                let single = ch.to_string();
                let advance = measure(&single, size, bold, mono);
                if !ch.is_whitespace() {
                    page.fill_text(cursor, line_y, advance, size, owner);
                    painted = true;
                }
                cursor += advance;
            }
            if painted {
                page.baselines.push(line_y);
            }
        } else if line.contains(" re S Q") {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if let Some(position) = tokens.iter().position(|token| *token == "re") {
                if position >= 4 {
                    let numbers: Vec<f32> = tokens[position - 4..position]
                        .iter()
                        .filter_map(|token| token.parse::<f32>().ok())
                        .collect();
                    if numbers.len() == 4 {
                        page.mark_rule_rect(numbers[0], numbers[1], numbers[2], numbers[3]);
                    }
                }
            }
        }
    }
    page
}

fn tokens(count: usize, prefix: &str) -> Vec<String> {
    (1..=count).map(|index| format!("{prefix}{index:04}")).collect()
}

fn assert_tokens_once_in_order(text: &str, tokens: &[String], end_marker: &str) {
    let mut cursor = 0usize;
    for token in tokens.iter().map(|token| token.as_str()).chain([end_marker]) {
        assert_eq!(
            text.matches(token).count(),
            1,
            "extracted text must contain {token} exactly once"
        );
        match text[cursor..].find(token) {
            Some(offset) => cursor += offset + token.len(),
            None => assert!(false, "token {token} missing or out of order in PDF text"),
        }
    }
}

fn assert_raster_health(parsed: &ParsedPdf, expect_wide: Option<bool>) {
    assert!(!parsed.rasterized.is_empty(), "PDF must have pages");
    for (index, page) in parsed.rasterized.iter().enumerate() {
        assert!(
            page.text_pixels() > 0,
            "rasterized page {} is blank",
            index + 1
        );
        assert_eq!(
            page.overlap, 0,
            "rasterized page {} has overlapping text boxes",
            index + 1
        );
        assert!(
            page.rule_pixels() > 0,
            "rasterized page {} is missing table borders",
            index + 1
        );
        for (x, y, w, h) in &page.rule_rects {
            assert!(
                *x >= 0.0
                    && *y >= 0.0
                    && *x + *w <= page.width as f32 + 0.01
                    && *y + *h <= page.height as f32 + 0.01,
                "border rect escaped page {}",
                index + 1
            );
        }
        if let Some(wide) = expect_wide {
            if wide {
                assert!(page.width > page.height, "landscape raster is wider than tall");
            } else {
                assert!(page.height > page.width, "portrait raster is taller than wide");
            }
        }
    }
    assert!(
        parsed.rasterized[0].distinct_baselines() >= 2,
        "first raster page must contain header and body lines"
    );
}

#[test]
fn completed_table_pdf_extracts_tokens_in_order_and_rasterizes_without_loss() {
    let body_tokens = tokens(2000, "w");
    let long = body_tokens.join(" ");
    let html = format!(
        "<table><tr><th>Heading</th></tr>\
         <tr><td>{long} ENDMARK</td></tr></table>"
    );
    let layout = layout_pages(&parse_blocks(&html));
    assert!(layout.len() >= 3, "layout model continues across pages");
    assert!(
        layout[0].text().contains("Heading") && layout[0].text().contains("w0001"),
        "layouts never leave a header-only leading page"
    );

    let pdf = html_to_pdf(&html);
    let text = String::from_utf8_lossy(&pdf).into_owned();
    assert!(
        text.contains("/MediaBox [0 0 595.3 841.9]"),
        "portrait A4 page box missing"
    );
    let parsed = parse_pdf(&pdf);
    assert_eq!(
        parsed.page_count,
        layout.len(),
        "PDF page count matches the layout model"
    );
    assert_raster_health(&parsed, Some(false));

    let extracted = pdf_extract::extract_text_from_mem(&pdf);
    assert!(extracted.is_ok(), "table PDF must remain extractable");
    let plain = extracted.unwrap_or_default();
    assert!(
        plain.contains("Heading"),
        "heading lost in extracted PDF text"
    );
    assert_tokens_once_in_order(&plain, &body_tokens, "ENDMARK");
}

#[test]
fn landscape_table_pdf_uses_landscape_pages_extracts_and_rasterizes_cleanly() {
    let body_tokens = tokens(1200, "p");
    let long = body_tokens.join(" ");
    let html = format!(
        "<div class=\"docs-page-setup\" data-page-size=\"a4\" data-page-orient=\"landscape\" \
         data-page-margin=\"96\" style=\"display:none\"></div>\
         <table><thead><tr><th>WideHead</th><th>Other</th></tr></thead>\
         <tbody><tr><td>{long} ENDMARK</td><td>side</td></tr></tbody></table>"
    );
    let rendered = render_pdf(&html, &PdfOptions::default());
    assert!(rendered.is_ok(), "landscape export must succeed");
    let pdf = rendered.unwrap_or_default();
    let text = String::from_utf8_lossy(&pdf).into_owned();
    assert!(
        text.contains("/MediaBox [0 0 841.9 595.3]"),
        "landscape A4 page box must swap width and height"
    );
    let parsed = parse_pdf(&pdf);
    assert!(parsed.page_count >= 2, "oversized row continues on landscape");
    assert_raster_health(&parsed, Some(true));

    let extracted = pdf_extract::extract_text_from_mem(&pdf);
    assert!(extracted.is_ok(), "landscape table PDF must stay readable");
    let plain = extracted.unwrap_or_default();
    assert!(plain.contains("WideHead"), "landscape header lost");
    assert_tokens_once_in_order(&plain, &body_tokens, "ENDMARK");
    let layout = layout_pages(&parse_blocks(&html));
    assert_eq!(parsed.page_count, layout.len());
}
