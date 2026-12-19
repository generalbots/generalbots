use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSettings {
    pub size: String,
    pub orientation: String,
    pub margin_px: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub width: String,
    pub height: String,
    pub padding: String,
}

#[derive(Clone, Debug)]
pub struct Article {
    pub doc_id: String,
    pub html: String,
    pub dataset: BTreeMap<String, String>,
    pub style_width: String,
    pub style_min_height: String,
    pub style_padding: String,
    pub connected: bool,
}

#[derive(Clone, Debug)]
pub struct Saved {
    pub id: String,
    pub body: String,
}

pub fn normalize_size(value: &str) -> String {
    match value.trim().to_lowercase().as_str() {
        "a4" => "a4".to_string(),
        "letter" => "letter".to_string(),
        _ => String::new(),
    }
}

pub fn normalize_orientation(value: &str) -> String {
    match value.trim().to_lowercase().as_str() {
        "portrait" => "portrait".to_string(),
        "landscape" => "landscape".to_string(),
        _ => String::new(),
    }
}

pub fn normalize_margin(value: &str) -> Option<i32> {
    let raw = value.trim();
    if raw.is_empty() || raw.len() > 4 || !raw.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    match raw.parse::<i32>() {
        Ok(parsed) if (0..=500).contains(&parsed) => Some(parsed),
        _ => None,
    }
}

pub fn page_frame(size: &str, orientation: &str) -> (i32, i32) {
    let (width, height) = match size {
        "letter" => (816, 1056),
        _ => (794, 1123),
    };
    if orientation == "landscape" {
        (height, width)
    } else {
        (width, height)
    }
}

pub fn margin_limit(size: &str, orientation: &str) -> i32 {
    let (width, height) = page_frame(size, orientation);
    500.min((width.min(height) - 1) / 2)
}

fn page_px(value: &str) -> Option<i32> {
    let trimmed = value.trim();
    let digits = match trimmed.strip_suffix("px").or_else(|| trimmed.strip_suffix("PX")) {
        Some(part) => part,
        None => return None,
    };
    match digits.parse::<f64>() {
        Ok(number) => Some(number.round() as i32),
        Err(_) => None,
    }
}

fn margin_from_padding(padding: &str) -> Option<i32> {
    let parts: Vec<&str> = padding.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let first = normalize_margin(parts[0].trim_end_matches("px"))?;
    for part in parts.iter().skip(1) {
        if normalize_margin(part.trim_end_matches("px")) != Some(first) {
            return None;
        }
    }
    Some(first)
}

fn dataset_str<'a>(article: &'a Article, key: &str) -> &'a str {
    match article.dataset.get(key) {
        Some(value) => value.as_str(),
        None => "",
    }
}

pub fn read_page_settings(article: &Article) -> PageSettings {
    let mut settings = PageSettings {
        size: "a4".to_string(),
        orientation: "portrait".to_string(),
        margin_px: 96,
    };
    let mut size = normalize_size(dataset_str(article, "pageSize"));
    let mut orientation = normalize_orientation(dataset_str(article, "pageOrient"));
    if size.is_empty() || orientation.is_empty() {
        let from_height = match page_px(dataset_str(article, "pageH")) {
            Some(1123) => Some(("a4", "portrait")),
            Some(1056) => Some(("letter", "portrait")),
            Some(794) => Some(("a4", "landscape")),
            Some(816) => Some(("letter", "landscape")),
            _ => None,
        };
        let frame = match from_height {
            Some((frame_size, frame_orientation)) => {
                Some((frame_size.to_string(), frame_orientation.to_string()))
            }
            None => {
                let width = page_px(&article.style_width);
                let height = page_px(&article.style_min_height);
                match (width, height) {
                    (Some(794), Some(1123)) => Some(("a4".to_string(), "portrait".to_string())),
                    (Some(1123), Some(794)) => Some(("a4".to_string(), "landscape".to_string())),
                    (Some(816), Some(1056)) => Some(("letter".to_string(), "portrait".to_string())),
                    (Some(1056), Some(816)) => Some(("letter".to_string(), "landscape".to_string())),
                    _ => None,
                }
            }
        };
        if let Some((frame_size, frame_orientation)) = frame {
            if size.is_empty() {
                size = frame_size;
            }
            if orientation.is_empty() {
                orientation = frame_orientation;
            }
        }
    }
    if !size.is_empty() {
        settings.size = size;
    }
    if !orientation.is_empty() {
        settings.orientation = orientation;
    }
    let dataset_margin = article
        .dataset
        .get("pageMarginPx")
        .and_then(|value| normalize_margin(value));
    let margin = match dataset_margin {
        Some(value) => Some(value),
        None => margin_from_padding(&article.style_padding),
    };
    if let Some(margin_px) = margin {
        settings.margin_px = margin_px;
    }
    settings
}

pub fn page_setup_markup(settings: &PageSettings) -> String {
    format!(
        "<div class=\"docs-page-setup\" contenteditable=\"false\" aria-hidden=\"true\" \
         data-page-size=\"{}\" data-page-orient=\"{}\" data-page-margin=\"{}\" \
         style=\"display:none\"></div>",
        settings.size, settings.orientation, settings.margin_px
    )
}

fn marker_regex() -> Option<Regex> {
    Regex::new(
        r#"(?i)<div[^>]*\bclass=["'][^"']*\bdocs-page-setup\b[^"']*["'][^>]*>\s*</div>"#,
    )
    .ok()
}

pub fn strip_markers(html: &str) -> String {
    match marker_regex() {
        Some(re) => re.replace_all(html, "").into_owned(),
        None => html.to_string(),
    }
}

pub fn marker_count(html: &str) -> usize {
    match marker_regex() {
        Some(re) => re.find_iter(html).count(),
        None => 0,
    }
}

fn attr_in_tag(tag_html: &str, name: &str) -> Option<String> {
    let pattern = format!(r#"{}="([^"]*)""#, regex::escape(name));
    let re = match Regex::new(&pattern) {
        Ok(re) => re,
        Err(_) => return None,
    };
    match re.captures(tag_html) {
        Some(captures) => match captures.get(1) {
            Some(part) => Some(part.as_str().to_string()),
            None => None,
        },
        None => None,
    }
}

pub fn take_page_setup(article: &mut Article) -> Option<PageSettings> {
    let mut found: Option<PageSettings> = None;
    let snapshot = article.html.clone();
    if let Some(re) = marker_regex() {
        for found_marker in re.find_iter(&snapshot) {
            let tag = found_marker.as_str();
            let size_attr = match attr_in_tag(tag, "data-page-size") {
                Some(value) => value,
                None => String::new(),
            };
            let orientation_attr = match attr_in_tag(tag, "data-page-orient") {
                Some(value) => value,
                None => String::new(),
            };
            let size = normalize_size(&size_attr);
            let orientation = normalize_orientation(&orientation_attr);
            let margin = match attr_in_tag(tag, "data-page-margin") {
                Some(value) => normalize_margin(&value),
                None => None,
            };
            if !size.is_empty() && !orientation.is_empty() {
                if let Some(margin_px) = margin {
                    if found.is_none() {
                        found = Some(PageSettings {
                            size,
                            orientation,
                            margin_px,
                        });
                    }
                }
            }
        }
    }
    article.html = strip_markers(&article.html);
    found
}

pub fn p_text(html: &str) -> String {
    let pattern = r"(?is)<p[^>]*>(.*?)</p>";
    let re = match Regex::new(pattern) {
        Ok(re) => re,
        Err(_) => return String::new(),
    };
    let captures = match re.captures(html) {
        Some(captures) => captures,
        None => return String::new(),
    };
    let inner = match captures.get(1) {
        Some(part) => part.as_str(),
        None => return String::new(),
    };
    match Regex::new(r"(?is)<[^>]+>") {
        Ok(tags) => tags.replace_all(inner, "").into_owned(),
        Err(_) => inner.to_string(),
    }
}
