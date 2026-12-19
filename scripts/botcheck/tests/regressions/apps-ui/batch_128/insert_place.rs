use serde_json::{json, Map, Value};
use super::insert_model::{gb_t, Item};

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub src: String,
    pub alt: Option<String>,
    pub fit: Option<String>,
    pub text: Option<String>,
    pub rows: Option<String>,
    pub cols: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub drive_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageExtra {
    pub alt: String,
    pub fit: String,
}

#[derive(Clone, Debug)]
pub struct PlaceModel {
    pub cascade: i32,
    pub uid: u32,
    pub slide_index: i32,
    pub deck: String,
    pub pending_images: Vec<(String, ImageExtra)>,
    pub stored_images: Vec<(String, ImageExtra)>,
}

impl PlaceModel {
    pub fn new() -> PlaceModel {
        PlaceModel {
            cascade: 0,
            uid: 0,
            slide_index: 0,
            deck: "<deck>".to_string(),
            pending_images: Vec::new(),
            stored_images: Vec::new(),
        }
    }

    pub fn next_id(&mut self) -> String {
        self.uid += 1;
        format!("<uid{}>", self.uid)
    }

    pub fn point(&mut self, w: f64, h: f64, at: Option<(f64, f64)>) -> (f64, f64) {
        if let Some((ax, ay)) = at {
            if ax.is_finite() && ay.is_finite() {
                return (ax.round(), ay.round());
            }
        }
        let n = (self.cascade + 1) % 8;
        self.cascade = n;
        let x = ((960.0 - w) / 2.0 - 40.0 + n as f64 * 16.0).round().max(0.0);
        let y = ((540.0 - h) / 2.0 - 30.0 + n as f64 * 14.0).round().max(0.0);
        (x, y)
    }

    pub fn type_of(kind: &str) -> &'static str {
        match kind {
            "image" => "image",
            "video" => "video",
            "chart" => "chart",
            "table" => "table",
            "shape" | "diagram" => "shape",
            _ => "text",
        }
    }

    pub fn payload(&mut self, item: &Item, options: &Options, at: Option<(f64, f64)>) -> Value {
        let w = match item.w {
            Some(value) => value,
            None => 200.0,
        };
        let h = match item.h {
            Some(value) => value,
            None => 120.0,
        };
        let point = self.point(w, h, at);
        let element_id = self.next_id();
        let width = match options.width {
            Some(value) => value,
            None => w,
        };
        let height = match options.height {
            Some(value) => value,
            None => h,
        };
        let mut map = Map::new();
        map.insert("presentation_id".to_string(), json!(self.deck));
        map.insert("slide_index".to_string(), json!(self.slide_index));
        map.insert("slide_id".to_string(), json!(self.slide_index.to_string()));
        map.insert("element_id".to_string(), json!(element_id));
        map.insert("element_type".to_string(), json!(PlaceModel::type_of(item.kind)));
        map.insert("x".to_string(), json!(point.0));
        map.insert("y".to_string(), json!(point.1));
        map.insert("width".to_string(), json!(width));
        map.insert("height".to_string(), json!(height));
        map.insert("rotation".to_string(), json!(0));

        let mut text = String::new();
        match item.kind {
            "text" => {
                text = match &options.text {
                    Some(value) => value.clone(),
                    None => String::new(),
                };
            }
            "icon" => {
                text = match &options.text {
                    Some(value) if !value.is_empty() => value.clone(),
                    _ => gb_t(&item.key, item.fallback),
                };
            }
            "equation" => {
                if let Some(key) = &item.formula_key {
                    let fallback = match item.formula {
                        Some(value) => value,
                        None => "",
                    };
                    text = gb_t(key, fallback);
                }
            }
            "shape" => {
                text = match &options.text {
                    Some(value) => value.clone(),
                    None => String::new(),
                };
            }
            _ => {}
        }
        if !text.is_empty() || item.kind == "text" {
            map.insert("text".to_string(), json!(text));
        }
        if let Some(size) = item.font_size {
            map.insert("font_size".to_string(), json!(size));
        }
        if let Some(weight) = item.weight {
            map.insert("font_weight".to_string(), json!(weight));
        }
        if item.style == Some("italic") {
            map.insert("font_style".to_string(), json!("italic"));
        }
        if item.mono {
            map.insert("font_family".to_string(), json!("monospace"));
        }
        if let Some(shape_type) = item.shape_type {
            map.insert("shape_type".to_string(), json!(shape_type));
        }
        if item.kind == "shape" || item.kind == "diagram" || item.kind == "icon" {
            map.insert("fill".to_string(), json!("rgb(1, 2, 3)"));
            map.insert("color".to_string(), json!("var(--id-surface-solid)"));
        }
        if item.kind == "chart" {
            let chart_type = match item.chart_type {
                Some(value) => value,
                None => "bar",
            };
            map.insert("chart_type".to_string(), json!(chart_type));
            let data = json!({
                "datasets": [{ "label": "", "data": [1, 2, 3], "color": "rgb(1, 2, 3)" }]
            });
            let encoded = match serde_json::to_string(&data) {
                Ok(text) => text,
                Err(_) => String::new(),
            };
            map.insert("data".to_string(), json!(encoded));
        }
        if item.kind == "table" {
            let rows = match &options.rows {
                Some(value) if !value.is_empty() => json!(value),
                _ => json!(3),
            };
            let cols = match &options.cols {
                Some(value) if !value.is_empty() => json!(value),
                _ => json!(3),
            };
            map.insert("rows".to_string(), rows);
            map.insert("cols".to_string(), cols);
        }
        if item.kind == "image" {
            let alt = match &options.alt {
                Some(value) => value.clone(),
                None => String::new(),
            };
            let fit = match &options.fit {
                Some(value) if !value.is_empty() => value.clone(),
                _ => "contain".to_string(),
            };
            let src = options.src.clone();
            map.insert("src".to_string(), json!(src));
            map.insert("alt".to_string(), json!(alt));
            map.insert("fit".to_string(), json!(fit));
            if !src.is_empty() {
                let extra = ImageExtra { alt, fit };
                if let Some(id) = map.get("element_id").and_then(|value| value.as_str()) {
                    self.set_pending(id, extra.clone());
                    self.remember_image(id, extra);
                }
            }
        }
        Value::Object(map)
    }

    fn set_pending(&mut self, id: &str, extra: ImageExtra) {
        for (key, value) in self.pending_images.iter_mut() {
            if key == id {
                *value = extra;
                return;
            }
        }
        self.pending_images.push((id.to_string(), extra));
    }

    pub fn remember_image(&mut self, id: &str, extra: ImageExtra) {
        for (key, value) in self.stored_images.iter_mut() {
            if key == id {
                *value = extra;
                return;
            }
        }
        self.stored_images.push((id.to_string(), extra));
    }

    pub fn pending_image(&self, id: &str) -> Option<&ImageExtra> {
        self.pending_images
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, extra)| extra)
    }

    pub fn stored_image(&self, id: &str) -> Option<&ImageExtra> {
        self.stored_images
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, extra)| extra)
    }
}

pub fn image_apply_style(extra: &ImageExtra) -> (String, String, String) {
    let object_fit = if extra.fit == "contain" { "contain" } else { "cover" };
    let transform = if extra.fit == "crop" { "scale(1.18)" } else { "none" };
    (extra.alt.clone(), object_fit.to_string(), transform.to_string())
}

fn value_str(value: Option<&Value>, fallback: &str) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => fallback.to_string(),
    }
}

fn synthetic_reuse_item(w: f64, h: f64) -> Item {
    Item {
        id: "reuse".to_string(),
        category: "reuse",
        key: "slides-insert-reuse-item".to_string(),
        fallback: "Reuse element",
        kind: "reuse",
        glyph: "text",
        keywords: "",
        w: Some(w),
        h: Some(h),
        layout: None,
        media_source: None,
        shape_type: None,
        chart_type: None,
        diagram: None,
        font_size: None,
        weight: None,
        style: None,
        mono: false,
        field: None,
        value_key: None,
        formula: None,
        formula_key: None,
    }
}

pub fn reuse_items_from_deck(deck: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let slides = match deck.get("slides").and_then(|value| value.as_array()) {
        Some(list) => list.clone(),
        None => Vec::new(),
    };
    for (index, slide) in slides.iter().enumerate() {
        let elements = match slide.get("elements").and_then(|value| value.as_array()) {
            Some(list) => list.clone(),
            None => Vec::new(),
        };
        for (at, element) in elements.iter().enumerate() {
            out.push((format!("reuse-{index}-{at}"), element.clone()));
        }
    }
    out
}

pub fn reuse_payload(place: &mut PlaceModel, source: &Value) -> Value {
    let content = source.get("content").cloned();
    let style = source.get("style").cloned();
    let width = match source.get("width").and_then(|value| value.as_f64()) {
        Some(value) => value,
        None => 200.0,
    };
    let height = match source.get("height").and_then(|value| value.as_f64()) {
        Some(value) => value,
        None => 120.0,
    };
    let item = synthetic_reuse_item(width, height);
    let base = place.payload(&item, &Options::default(), None);
    let mut map = match base {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    map.insert(
        "element_type".to_string(),
        json!(value_str(source.get("element_type"), "text")),
    );
    map.insert(
        "text".to_string(),
        json!(value_str(
            content.as_ref().and_then(|value| value.get("text")),
            ""
        )),
    );
    map.insert(
        "src".to_string(),
        json!(value_str(
            content.as_ref().and_then(|value| value.get("src")),
            ""
        )),
    );
    map.insert(
        "shape_type".to_string(),
        json!(value_str(
            content.as_ref().and_then(|value| value.get("shape_type")),
            ""
        )),
    );
    map.insert(
        "fill".to_string(),
        json!(value_str(
            style.as_ref().and_then(|value| value.get("fill")),
            ""
        )),
    );
    map.insert(
        "color".to_string(),
        json!(value_str(
            style.as_ref().and_then(|value| value.get("color")),
            ""
        )),
    );
    let font_size = match style
        .as_ref()
        .and_then(|value| value.get("font_size"))
        .and_then(|value| value.as_f64())
    {
        Some(value) => value,
        None => 0.0,
    };
    map.insert("font_size".to_string(), json!(font_size));
    if let Some(chart) = content.as_ref().and_then(|value| value.get("chart_data")) {
        let chart_type = value_str(chart.get("chart_type"), "bar");
        map.insert("chart_type".to_string(), json!(chart_type));
        let encoded = match serde_json::to_string(chart) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        map.insert("data".to_string(), json!(encoded));
    }
    if let Some(table) = content.as_ref().and_then(|value| value.get("table_data")) {
        let rows = match table.get("rows").and_then(|value| value.as_i64()) {
            Some(value) => value,
            None => 3,
        };
        let cols = match table.get("cols").and_then(|value| value.as_i64()) {
            Some(value) => value,
            None => 3,
        };
        map.insert("rows".to_string(), json!(rows));
        map.insert("cols".to_string(), json!(cols));
        let mut headers = Vec::new();
        if let Some(rows_list) = table.get("cells").and_then(|value| value.as_array()) {
            for row in rows_list {
                if let Some(first) = row.as_array().and_then(|cells| cells.first()) {
                    let label = value_str(first.get("content"), "");
                    if !label.is_empty() {
                        headers.push(label);
                    }
                }
            }
        }
        map.insert("headers".to_string(), json!(headers.join(",")));
    }
    Value::Object(map)
}

pub fn option_values(
    source: &str,
    fields: &[(&str, &str)],
    cache: Option<(&str, &str)>,
) -> Map<String, Value> {
    let mut values = Map::new();
    for (name, value) in fields {
        values.insert((*name).to_string(), json!(value));
    }
    if source.is_empty() {
        if let Some((s, src)) = cache {
            values.insert("source".to_string(), json!(s));
            values.insert("src".to_string(), json!(src));
        }
        return values;
    }
    let url = match values.get("url").and_then(|value| value.as_str()) {
        Some(text) => text.to_string(),
        None => String::new(),
    };
    let drive = match values.get("drivePath").and_then(|value| value.as_str()) {
        Some(text) => text.to_string(),
        None => String::new(),
    };
    values.remove("url");
    values.remove("drivePath");
    values.remove("file");
    if source == "url" {
        if !url.trim().is_empty() {
            values.insert("src".to_string(), json!(url));
        }
    } else if let Some((cache_source, src)) = cache {
        if cache_source == source && !src.is_empty() {
            values.insert("src".to_string(), json!(src));
        }
    }
    if source == "drive" && !drive.trim().is_empty() {
        values.insert("drivePath".to_string(), json!(drive));
    }
    values
}
