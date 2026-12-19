use regex::Regex;

use super::slug::slug;

const DEFAULT_SCALE: f64 = 2.0;
const MAX_SIDE: f64 = 4096.0;
const DEFAULT_BACKGROUND: &str = "#ffffff";

#[derive(Clone, Debug, PartialEq)]
pub struct Dimensions {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    Default,
    None,
    Color(String),
}

impl Default for Background {
    fn default() -> Self {
        Self::Default
    }
}

#[derive(Clone, Debug, Default)]
pub struct PrepareOptions {
    pub width: Option<String>,
    pub height: Option<String>,
    pub background: Background,
}

impl PrepareOptions {
    pub fn transparent() -> Self {
        Self {
            background: Background::None,
            ..Self::default()
        }
    }

    pub fn sized(width: &str, height: &str, background: Background) -> Self {
        Self {
            width: Some(width.to_string()),
            height: Some(height.to_string()),
            background,
        }
    }

    fn background_color(&self) -> Option<&str> {
        match &self.background {
            Background::Default => Some(DEFAULT_BACKGROUND),
            Background::None => None,
            Background::Color(color) if color.is_empty() => None,
            Background::Color(color) => Some(color.as_str()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedBlob {
    pub data: String,
    pub mime: String,
    pub size: usize,
}

#[derive(Clone, Debug)]
pub struct Saved {
    pub blob: SavedBlob,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RasterOp {
    Fill { width: u32, height: u32 },
    Draw { width: u32, height: u32 },
}

#[derive(Clone, Debug)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub ops: Vec<RasterOp>,
}

#[derive(Clone, Debug, Default)]
pub struct RasterOptions {
    pub scale: Option<f64>,
    pub background: Option<String>,
}

pub fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

pub fn open_tag(markup: &str) -> String {
    if let Ok(re) = Regex::new(r"(?i)<svg\b[^>]*>") {
        if let Some(found) = re.find(markup) {
            return found.as_str().to_string();
        }
    }
    String::new()
}

pub fn numeric(value: &str) -> f64 {
    if let Ok(re) = Regex::new(r"^\s*(\d+(?:\.\d+)?)(?:px)?\s*$") {
        if let Some(caps) = re.captures(value) {
            if let Some(number) = caps.get(1).and_then(|m| m.as_str().parse::<f64>().ok()) {
                return number;
            }
        }
    }
    0.0
}

pub fn attr(tag: &str, name: &str) -> String {
    let pattern = format!(
        r#"(?i)\s{}\s*=\s*(?:"([^"]*)"|'([^']*)')"#,
        regex::escape(name)
    );
    if let Ok(re) = Regex::new(&pattern) {
        if let Some(caps) = re.captures(tag) {
            if let Some(value) = caps.get(1).or_else(|| caps.get(2)) {
                return value.as_str().to_string();
            }
        }
    }
    String::new()
}

pub fn dimensions(markup: &str) -> Dimensions {
    let tag = open_tag(markup);
    let width = numeric(&attr(&tag, "width"));
    let height = numeric(&attr(&tag, "height"));
    let box_value = attr(&tag, "viewBox");
    let box_trimmed = box_value.trim();
    if !box_trimmed.is_empty() {
        if let Ok(split_re) = Regex::new(r"[\s,]+") {
            let parts = split_re
                .split(box_trimmed)
                .map(|part| part.parse::<f64>().ok())
                .collect::<Vec<_>>();
            if parts.len() == 4 {
                if let (Some(w), Some(h)) = (parts[2], parts[3]) {
                    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
                        return Dimensions {
                            width: if width > 0.0 { width } else { w },
                            height: if height > 0.0 { height } else { h },
                        };
                    }
                }
            }
        }
    }
    Dimensions { width, height }
}

fn strip_animation(style: &str) -> String {
    let animation = ["stroke-dasharray", "stroke-dashoffset", "transform-box", "transform-origin"];
    let mut kept = Vec::new();
    for piece in style.split(';') {
        let name = piece
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if name.is_empty() || animation.contains(&name.as_str()) {
            continue;
        }
        kept.push(piece.trim().to_string());
    }
    kept.join("; ")
}

fn scrub_styles(markup: &str) -> String {
    if let Ok(re) = Regex::new(r#"(?i)\sstyle\s*=\s*(?:"([^"]*)"|'([^']*)')"#) {
        return re
            .replace_all(markup, |caps: &regex::Captures| {
                let value = caps
                    .get(1)
                    .or_else(|| caps.get(2))
                    .map(|m| m.as_str())
                    .unwrap_or("");
                let cleaned = strip_animation(value);
                if cleaned.is_empty() {
                    String::new()
                } else {
                    format!(" style=\"{cleaned}\"")
                }
            })
            .to_string();
    }
    markup.to_string()
}

fn replace_svg_prefix(tag: &str, attrs: &str) -> String {
    if tag.len() >= 4 && tag[..4].eq_ignore_ascii_case("<svg") {
        format!("<svg {attrs}{}", &tag[4..])
    } else {
        tag.to_string()
    }
}

fn set_attr(tag: &str, name: &str, value: &str) -> String {
    let pattern = format!(
        r#"(?i)\s{}\s*=\s*(?:"([^"]*)"|'([^']*)')"#,
        regex::escape(name)
    );
    if let Ok(re) = Regex::new(&pattern) {
        if re.is_match(tag) {
            let replacement = format!(" {}=\"{}\"", name, escape_attr(value));
            return re.replace(tag, replacement.as_str()).to_string();
        }
    }
    replace_svg_prefix(tag, &format!("{}=\"{}\"", name, escape_attr(value)))
}

fn number_text(value: f64) -> String {
    if (value.fract()).abs() < f64::EPSILON {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn size_open_tag(tag: &str, options: &PrepareOptions) -> String {
    let mut out = tag.to_string();
    let has_xmlns = Regex::new(r"(?i)\sxmlns\s*=")
        .map(|re| re.is_match(&out))
        .unwrap_or(false);
    if !has_xmlns {
        out = replace_svg_prefix(&out, "xmlns=\"http://www.w3.org/2000/svg\"");
    }
    let box_ = dimensions(&out);
    let width = options
        .width
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            if numeric(&attr(&out, "width")) > 0.0 {
                String::new()
            } else if box_.width > 0.0 {
                number_text(box_.width)
            } else {
                String::new()
            }
        });
    let height = options
        .height
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            if numeric(&attr(&out, "height")) > 0.0 {
                String::new()
            } else if box_.height > 0.0 {
                number_text(box_.height)
            } else {
                String::new()
            }
        });
    if !width.is_empty() {
        out = set_attr(&out, "width", &width);
    }
    if !height.is_empty() {
        out = set_attr(&out, "height", &height);
    }
    out
}

fn background_rect(color: &str) -> String {
    format!(
        "<rect x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" fill=\"{}\"/>",
        escape_attr(color)
    )
}

pub fn prepare(markup: &str, options: &PrepareOptions) -> String {
    let text = markup.trim().to_string();
    let tag = open_tag(&text);
    if tag.is_empty() {
        return text;
    }
    let sized = size_open_tag(&tag, options);
    let start = text.find(&tag).unwrap_or(0);
    let mut out = format!("{}{}{}", &text[..start], sized, &text[start + tag.len()..]);
    out = scrub_styles(&out);
    if let Some(color) = options.background_color() {
        let cleaned = open_tag(&out);
        if let Some(at) = out.find(&cleaned) {
            let open_end = at + cleaned.len();
            out = format!(
                "{}{}{}",
                &out[..open_end],
                background_rect(color),
                &out[open_end..]
            );
        }
    }
    out
}

pub fn file_name(base_name: &str, ext: &str) -> String {
    format!("{}.{}", slug(base_name), ext)
}

fn scale_for(box_: &Dimensions, requested: Option<f64>) -> f64 {
    let mut scale = match requested {
        Some(value) if value.is_finite() && value > 0.0 => value,
        _ => DEFAULT_SCALE,
    };
    let width = if box_.width > 0.0 { box_.width } else { 300.0 };
    let height = if box_.height > 0.0 { box_.height } else { 150.0 };
    let longest = width.max(height);
    if longest * scale > MAX_SIDE {
        scale = MAX_SIDE / longest;
    }
    scale
}

pub fn rasterise(markup: &str, options: &RasterOptions) -> Result<Raster, String> {
    if open_tag(markup).is_empty() {
        return Err("there is no drawing to export".to_string());
    }
    let box_ = dimensions(markup);
    let scale = scale_for(&box_, options.scale);
    let width = (((if box_.width > 0.0 { box_.width } else { 300.0 }) * scale).round()).max(1.0) as u32;
    let height = (((if box_.height > 0.0 { box_.height } else { 150.0 }) * scale).round()).max(1.0) as u32;
    let mut ops = Vec::new();
    if options.background.is_some() {
        ops.push(RasterOp::Fill { width, height });
    }
    ops.push(RasterOp::Draw { width, height });
    Ok(Raster { width, height, ops })
}

fn fake_png_blob() -> SavedBlob {
    SavedBlob {
        data: "png-bytes".to_string(),
        mime: "image/png".to_string(),
        size: 9,
    }
}

pub struct Exporter {
    pub saved: Vec<Saved>,
}

impl Exporter {
    pub fn new() -> Self {
        Self { saved: Vec::new() }
    }

    fn save_blob(&mut self, blob: SavedBlob, name: &str) -> String {
        self.saved.push(Saved {
            blob,
            name: name.to_string(),
        });
        name.to_string()
    }

    pub fn download_svg(
        &mut self,
        base_name: &str,
        markup: &str,
        options: &PrepareOptions,
    ) -> Result<Option<String>, String> {
        let svg = prepare(markup, options);
        if open_tag(&svg).is_empty() {
            return Err("there is no drawing to export".to_string());
        }
        let name = file_name(base_name, "svg");
        let blob = SavedBlob {
            data: svg,
            mime: "image/svg+xml;charset=utf-8".to_string(),
            size: 0,
        };
        let saved = self.save_blob(blob, &name);
        Ok(Some(saved))
    }

    pub fn download_png(
        &mut self,
        base_name: &str,
        markup: &str,
        options: &PrepareOptions,
    ) -> Result<Option<String>, String> {
        let settings = options.clone();
        let svg = prepare(markup, &settings);
        if open_tag(&svg).is_empty() {
            return Err("there is no drawing to export".to_string());
        }
        let raster = rasterise(
            &svg,
            &RasterOptions {
                scale: None,
                background: None,
            },
        )?;
        if raster.width == 0 || raster.height == 0 {
            return Err("the image could not be encoded".to_string());
        }
        let name = file_name(base_name, "png");
        let saved = self.save_blob(fake_png_blob(), &name);
        Ok(Some(saved))
    }
}
