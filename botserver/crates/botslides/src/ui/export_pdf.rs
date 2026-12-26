use super::*;

#[path = "pdf_assets.rs"]
mod pdf_assets;
#[path = "export_pdf_chart.rs"]
mod chart;
#[path = "export_pdf_chart_series.rs"]
mod chart_series;
#[path = "export_pdf_draw.rs"]
mod draw;
#[path = "export_pdf_table.rs"]
mod table;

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

pub(super) fn pdf_number(value: f32) -> String {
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

pub(super) fn parse_pdf_color(value: &str) -> Option<(f32, f32, f32)> {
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

pub(super) fn pdf_fill_color(rgb: (f32, f32, f32)) -> String {
    format!(
        "{} {} {} rg",
        pdf_number(rgb.0),
        pdf_number(rgb.1),
        pdf_number(rgb.2)
    )
}

pub(super) fn pdf_stroke_color(rgb: (f32, f32, f32)) -> String {
    format!(
        "{} {} {} RG",
        pdf_number(rgb.0),
        pdf_number(rgb.1),
        pdf_number(rgb.2)
    )
}

/// Opens a `q` transform block rotated around the element's centre (#4193).
pub(super) fn begin_rotation(
    out: &mut String,
    element: &SlideElement,
    page_height: f32,
) -> bool {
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

fn draw_placeholder_lines(
    out: &mut String,
    text: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    page_height: f32,
) {
    let boxed = draw::TextBox {
        text,
        x,
        y,
        width,
        height,
        font_size: 24.0,
        color: (0.0, 0.0, 0.0),
        bold: false,
        align: "left",
        valign: "top",
        padding: 0.0,
    };
    draw::draw_text_box(out, &boxed, page_height);
}

pub fn export_to_pdf(presentation: &Presentation) -> Result<Vec<u8>, String> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    // 1: catalog, 2: pages, 3: Helvetica, 4: Helvetica-Bold
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(Vec::new()); // pages placeholder
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec());

    let mut page_ids: Vec<usize> = Vec::new();
    let slides: Vec<&Slide> = if presentation.slides.is_empty() {
        Vec::new()
    } else {
        presentation.slides.iter().collect()
    };
    let slide_count = if slides.is_empty() { 1 } else { slides.len() };

    for i in 0..slide_count {
        let page = match slides.get(i) {
            Some(slide) => crate::layouts::page_for_slide_in(presentation, slide),
            None => crate::layouts::page_for_presentation(presentation),
        };
        let page_w = page.width as f32;
        let page_h = page.height as f32;

        let mut content = String::new();
        let mut page_images: Vec<(String, pdf_assets::PdfImage)> = Vec::new();
        if let Some(slide) = slides.get(i) {
            let background = slide
                .background
                .color
                .as_deref()
                .or(Some(&presentation.theme.colors.background))
                .and_then(parse_pdf_color);
            if let Some(rgb) = background {
                content.push_str(&format!(
                    "q {} 0 0 {} {} re f Q\n",
                    pdf_fill_color(rgb),
                    pdf_number(page_w),
                    pdf_number(page_h)
                ));
            }
            let mut next_image = 0usize;
            for element in &slide.elements {
                match element.element_type.as_str() {
                    "image" => draw_image_commands(
                        &mut content,
                        element,
                        page_h,
                        &mut next_image,
                        &mut page_images,
                    ),
                    _ => draw::draw_element_commands(
                        &mut content,
                        element,
                        page_h,
                        &presentation.theme,
                    ),
                }
            }
            if slide.elements.is_empty() {
                draw_placeholder_lines(
                    &mut content,
                    &format!("Slide {}", i + 1),
                    72.0,
                    48.0,
                    (page_w - 144.0).max(10.0),
                    page_h - 96.0,
                    page_h,
                );
            }
        } else {
            let background = parse_pdf_color(&presentation.theme.colors.background)
                .unwrap_or((1.0, 1.0, 1.0));
            content.push_str(&format!(
                "q {} 0 0 {} {} re f Q\n",
                pdf_fill_color(background),
                pdf_number(page_w),
                pdf_number(page_h)
            ));
            draw_placeholder_lines(
                &mut content,
                &presentation.name,
                72.0,
                48.0,
                (page_w - 144.0).max(10.0),
                page_h - 96.0,
                page_h,
            );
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

        let content_bytes = content.into_bytes();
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
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.0} {:.0}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >>{xobject_entry} >> /Contents {} 0 R >>",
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
