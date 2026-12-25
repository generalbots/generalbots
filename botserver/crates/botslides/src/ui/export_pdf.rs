use super::*;

#[path = "pdf_assets.rs"]
mod pdf_assets;

fn pdf_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn pdf_number(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    let mut text = format!("{rounded:.3}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

fn parse_pdf_color(value: &str) -> Option<(f32, f32, f32)> {
    let raw = value.trim().trim_start_matches('#');
    let hex = if raw.len() == 3 {
        raw.chars().flat_map(|ch| [ch, ch]).collect::<String>()
    } else {
        raw.to_string()
    };
    if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16)
            .ok()
            .map(|value| f32::from(value) / 255.0)
    };
    Some((channel(0..2)?, channel(2..4)?, channel(4..6)?))
}

fn pdf_fill_color(rgb: (f32, f32, f32)) -> String {
    format!(
        "{} {} {} rg",
        pdf_number(rgb.0),
        pdf_number(rgb.1),
        pdf_number(rgb.2)
    )
}

fn pdf_stroke_color(rgb: (f32, f32, f32)) -> String {
    format!(
        "{} {} {} RG",
        pdf_number(rgb.0),
        pdf_number(rgb.1),
        pdf_number(rgb.2)
    )
}

/// Opens a `q` transform block rotated around the element's centre (#4193).
fn begin_rotation(out: &mut String, element: &SlideElement, page_height: f32) -> bool {
    let rotation = element.rotation;
    if !rotation.is_finite() || rotation.abs() < 1e-6 {
        return false;
    }
    let center_x = (element.x + element.width / 2.0) as f32;
    let center_y = page_height - (element.y + element.height / 2.0) as f32;
    let radians = (rotation as f32).to_radians();
    let (sin, cos) = radians.sin_cos();
    out.push_str(&format!(
        "q 1 0 0 1 {} {} cm {} {} {} {} 0 0 cm 1 0 0 1 {} {} cm ",
        pdf_number(center_x),
        pdf_number(center_y),
        pdf_number(cos),
        pdf_number(sin),
        pdf_number(-sin),
        pdf_number(cos),
        pdf_number(-center_x),
        pdf_number(-center_y)
    ));
    true
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> String {
    let k = 0.552_284_75_f32;
    format!(
        "{} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c h ",
        pdf_number(cx + rx),
        pdf_number(cy),
        pdf_number(cx + rx),
        pdf_number(cy + k * ry),
        pdf_number(cx + k * rx),
        pdf_number(cy + ry),
        pdf_number(cx),
        pdf_number(cy + ry),
        pdf_number(cx - k * rx),
        pdf_number(cy + ry),
        pdf_number(cx - rx),
        pdf_number(cy + k * ry),
        pdf_number(cx - rx),
        pdf_number(cy),
        pdf_number(cx - rx),
        pdf_number(cy - k * ry),
        pdf_number(cx - k * rx),
        pdf_number(cy - ry),
        pdf_number(cx),
        pdf_number(cy - ry),
        pdf_number(cx + k * rx),
        pdf_number(cy - ry),
        pdf_number(cx + rx),
        pdf_number(cy - k * ry),
        pdf_number(cx + rx),
        pdf_number(cy)
    )
}

fn draw_shape_commands(out: &mut String, element: &SlideElement, page_height: f32) {
    let rotated = begin_rotation(out, element, page_height);
    let shape_type = element.content.shape_type.as_deref().unwrap_or("rectangle");
    let x = element.x as f32;
    let bottom = page_height - (element.y + element.height) as f32;
    let top = page_height - element.y as f32;
    let width = element.width as f32;
    let height = element.height as f32;
    let fill = element.style.fill.as_deref().and_then(parse_pdf_color);
    let stroke = element
        .style
        .stroke
        .as_deref()
        .and_then(parse_pdf_color)
        .or_else(|| {
            if shape_type == "line" {
                element.style.color.as_deref().and_then(parse_pdf_color)
            } else {
                None
            }
        });
    let stroke_width = element
        .style
        .stroke_width
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(1.0)
        .clamp(0.25, 1000.0) as f32;
    if shape_type == "line" {
        if let Some(color) = stroke {
            let (end_x, end_y) = (x + width, top - height);
            out.push_str(&format!(
                "q {} w {} {} {} m {} {} l S Q\n",
                pdf_number(stroke_width),
                pdf_stroke_color(color),
                pdf_number(x),
                pdf_number(top),
                pdf_number(end_x),
                pdf_number(end_y)
            ));
        }
    } else if fill.is_some() || stroke.is_some() {
        out.push_str("q ");
        if let Some(rgb) = fill {
            out.push_str(&format!("{} ", pdf_fill_color(rgb)));
        }
        if let Some(rgb) = stroke {
            out.push_str(&format!(
                "{} {} w ",
                pdf_stroke_color(rgb),
                pdf_number(stroke_width)
            ));
        }
        match shape_type {
            "circle" | "ellipse" | "oval" => out.push_str(&ellipse_path(
                x + width / 2.0,
                bottom + height / 2.0,
                width / 2.0,
                height / 2.0,
            )),
            "triangle" => out.push_str(&format!(
                "{} {} m {} {} l {} {} l h ",
                pdf_number(x + width / 2.0),
                pdf_number(top),
                pdf_number(x),
                pdf_number(bottom),
                pdf_number(x + width),
                pdf_number(bottom)
            )),
            "diamond" => out.push_str(&format!(
                "{} {} m {} {} l {} {} l {} {} l h ",
                pdf_number(x + width / 2.0),
                pdf_number(top),
                pdf_number(x + width),
                pdf_number(bottom + height / 2.0),
                pdf_number(x + width / 2.0),
                pdf_number(bottom),
                pdf_number(x),
                pdf_number(bottom + height / 2.0)
            )),
            _ => out.push_str(&format!(
                "{} {} {} {} re ",
                pdf_number(x),
                pdf_number(bottom),
                pdf_number(width),
                pdf_number(height)
            )),
        }
        let paint = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };
        out.push_str(&format!("{paint} Q\n"));
    }
    if rotated {
        out.push_str("Q\n");
    }
}

fn draw_image_commands(
    out: &mut String,
    element: &SlideElement,
    page_height: f32,
    next_name: &mut usize,
    images: &mut Vec<(String, pdf_assets::PdfImage)>,
) {
    let Some(src) = element.content.src.as_deref() else {
        return;
    };
    let Some(image) = pdf_assets::decode(src) else {
        return;
    };
    let frame_width = element.width.max(0.0) as f32;
    let frame_height = element.height.max(0.0) as f32;
    if frame_width <= 0.0 || frame_height <= 0.0 {
        return;
    }
    *next_name += 1;
    let name = format!("Im{next_name}");
    let rotated = begin_rotation(out, element, page_height);
    let frame_x = element.x as f32;
    let frame_bottom = page_height - (element.y + element.height) as f32;
    if let Some(crop) = element
        .content
        .crop
        .as_ref()
        .filter(|crop| crop.is_visible() && !crop.is_identity())
    {
        let visible_width = crop.visible_width() as f32;
        let visible_height = crop.visible_height() as f32;
        let draw_width = frame_width / visible_width;
        let draw_height = frame_height / visible_height;
        let draw_x = frame_x - (crop.left as f32) / visible_width * frame_width;
        let draw_y = frame_bottom - (crop.bottom as f32) / visible_height * frame_height;
        out.push_str(&format!(
            "q {} {} {} {} re W n {} 0 0 {} {} {} cm /{} Do Q\n",
            pdf_number(frame_x),
            pdf_number(frame_bottom),
            pdf_number(frame_width),
            pdf_number(frame_height),
            pdf_number(draw_width),
            pdf_number(draw_height),
            pdf_number(draw_x),
            pdf_number(draw_y),
            name
        ));
    } else {
        let intrinsic_width = image.width as f32;
        let intrinsic_height = image.height as f32;
        let scale = (frame_width / intrinsic_width)
            .min(frame_height / intrinsic_height)
            .max(0.0);
        let draw_width = intrinsic_width * scale;
        let draw_height = intrinsic_height * scale;
        let draw_x = frame_x + (frame_width - draw_width) / 2.0;
        let draw_y = frame_bottom + (frame_height - draw_height) / 2.0;
        out.push_str(&format!(
            "q {} 0 0 {} {} {} cm /{} Do Q\n",
            pdf_number(draw_width),
            pdf_number(draw_height),
            pdf_number(draw_x),
            pdf_number(draw_y),
            name
        ));
    }
    images.push((name, image));
    if rotated {
        out.push_str("Q\n");
    }
}

fn slide_text_lines(slide: &Slide, idx: usize) -> Vec<(String, f32)> {
    let mut lines: Vec<(String, f32, f32, f32)> = Vec::new();
    for element in &slide.elements {
        if element.element_type == "text" || element.element_type == "shape" {
            if let Some(ref text) = element.content.text {
                let t = text.trim();
                if t.is_empty() {
                    continue;
                }
                let font_size = element.style.font_size.unwrap_or(18.0) as f32;
                lines.push((t.to_string(), font_size, element.y as f32, element.x as f32));
            }
        } else if element.element_type == "table" {
            if let Some(ref table) = element.content.table_data {
                for row in &table.cells {
                    let row_text = row
                        .iter()
                        .map(|c| c.content.trim())
                        .filter(|c| !c.is_empty())
                        .collect::<Vec<_>>()
                        .join(" | ");
                    if !row_text.is_empty() {
                        lines.push((row_text, 12.0_f32, element.y as f32, element.x as f32));
                    }
                }
            }
        } else if element.element_type == "chart" {
            // #3095 — a generated chart slide must survive the PDF export: the
            // title plus one line per point keeps the data readable on paper.
            if let Some(ref chart) = element.content.chart_data {
                if let Some(title) = element.content.text.as_deref() {
                    let title = title.trim();
                    if !title.is_empty() {
                        lines.push((
                            title.to_string(),
                            14.0_f32,
                            element.y as f32,
                            element.x as f32,
                        ));
                    }
                }
                let mut row = 0usize;
                for (dataset_index, dataset) in chart.datasets.iter().enumerate() {
                    for (index, value) in dataset.data.iter().enumerate().take(12) {
                        let label = chart
                            .labels
                            .get(index)
                            .cloned()
                            .unwrap_or_else(Default::default);
                        let prefix = if dataset_index == 0 || dataset.label.trim().is_empty() {
                            String::new()
                        } else {
                            format!("{} - ", dataset.label.trim())
                        };
                        lines.push((
                            format!("{prefix}{label}: {value}"),
                            12.0_f32,
                            element.y as f32 + 20.0 + row as f32 * 16.0,
                            element.x as f32,
                        ));
                        row += 1;
                    }
                }
            }
        }
    }
    if lines.is_empty() {
        lines.push((format!("Slide {}", idx + 1), 24.0, 72.0, 72.0));
    }
    lines.sort_by(|a, b| {
        a.2.partial_cmp(&b.2)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.3.partial_cmp(&b.3).unwrap_or(std::cmp::Ordering::Equal))
    });
    lines.into_iter().map(|(t, s, _, _)| (t, s)).collect()
}

pub fn export_to_pdf(presentation: &Presentation) -> Result<Vec<u8>, String> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    // 1: catalog, 2: pages, 3: font
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(Vec::new()); // pages placeholder
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());

    let mut page_ids: Vec<usize> = Vec::new();
    let slides: Vec<&Slide> = if presentation.slides.is_empty() {
        Vec::new()
    } else {
        presentation.slides.iter().collect()
    };
    let slide_count = if slides.is_empty() { 1 } else { slides.len() };

    for i in 0..slide_count {
        // A poster is a print sheet, not a 16:9 slide: the page size follows the
        // slide's own layout (#3095).
        let page = match slides.get(i) {
            Some(slide) => crate::layouts::page_for_slide_in(presentation, slide),
            None => crate::layouts::page_for_presentation(presentation),
        };
        let page_w = page.width as f32;
        let page_h = page.height as f32;
        let lines = if slides.is_empty() {
            vec![(presentation.name.clone(), 28.0_f32)]
        } else {
            slide_text_lines(slides[i], i)
        };

        let mut graphics = String::new();
        let mut page_images: Vec<(String, pdf_assets::PdfImage)> = Vec::new();
        if let Some(slide) = slides.get(i) {
            let background = slide
                .background
                .color
                .as_deref()
                .or(Some(&presentation.theme.colors.background))
                .and_then(parse_pdf_color);
            if let Some(rgb) = background {
                graphics.push_str(&format!(
                    "q {} 0 0 {} {} re f Q\n",
                    pdf_fill_color(rgb),
                    pdf_number(page_w),
                    pdf_number(page_h)
                ));
            }
            let mut next_image = 0usize;
            for element in &slide.elements {
                match element.element_type.as_str() {
                    "shape" => draw_shape_commands(&mut graphics, element, page_h),
                    "image" => draw_image_commands(
                        &mut graphics,
                        element,
                        page_h,
                        &mut next_image,
                        &mut page_images,
                    ),
                    _ => {}
                }
            }
        }

        let mut xobjects = String::new();
        for (name, image) in page_images {
            let first_id = objects.len() + 1;
            objects.extend(image.objects(first_id));
            xobjects.push_str(&format!("/{name} {first_id} 0 R "));
        }
        let xobject_entry = if xobjects.is_empty() {
            String::new()
        } else {
            format!(" /XObject << {} >>", xobjects.trim_end())
        };

        let mut content2 = graphics;
        content2.push_str("BT\n");
        let mut y2 = page_h - 72.0;
        for (text, font_size) in &lines {
            let size = (*font_size).clamp(10.0, 48.0);
            let max_chars = ((page_w - 144.0) / (size * 0.52)).max(10.0) as usize;
            let mut remaining = text.as_str();
            while !remaining.is_empty() {
                if y2 < 48.0 {
                    break;
                }
                let take = remaining
                    .char_indices()
                    .nth(max_chars)
                    .map(|(idx, _)| idx)
                    .unwrap_or(remaining.len());
                let (part, rest) = remaining.split_at(take);
                content2.push_str(&format!(
                    "/F1 {:.1} Tf 1 0 0 1 72 {:.1} Tm ({}) Tj\n",
                    size,
                    y2,
                    pdf_escape(part)
                ));
                y2 -= size * 1.6;
                remaining = rest.trim_start();
            }
        }
        content2.push_str("ET\n");

        let content_bytes = content2.into_bytes();
        let content_id = objects.len() + 1;
        objects.push(
            format!(
                "<< /Length {} >>\nstream\n{}\nendstream",
                content_bytes.len(),
                String::from_utf8_lossy(&content_bytes)
            )
            .into_bytes(),
        );

        let page_id = objects.len() + 1;
        let page_obj = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.0} {:.0}] /Resources << /Font << /F1 3 0 R >>{xobject_entry} >> /Contents {} 0 R >>",
            page_w, page_h, content_id
        );
        objects.push(page_obj.into_bytes());
        page_ids.push(page_id);
    }

    let kids = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids,
        page_ids.len()
    )
    .into_bytes();

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = Vec::with_capacity(objects.len() + 1);
    offsets.push(0);
    for (idx, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", idx + 1).as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_start = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objects.len() + 1,
            xref_start
        )
        .as_bytes(),
    );
    Ok(out)
}
