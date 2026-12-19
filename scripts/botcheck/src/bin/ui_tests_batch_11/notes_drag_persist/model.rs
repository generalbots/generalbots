pub fn overlaps(a: &Boxt, b: &Boxt) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boxt {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug)]
pub struct Note {
    pub text: String,
    pub color: String,
    pub ts: u64,
    pub pending: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

impl Note {
    fn key(&self) -> String {
        self.ts.to_string()
    }
    fn has_coords(&self) -> bool {
        match (self.x, self.y) {
            (Some(x), Some(y)) => x.is_finite() && y.is_finite(),
            _ => false,
        }
    }
    fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("text".into(), json!(self.text));
        map.insert("color".into(), json!(self.color));
        map.insert("ts".into(), json!(self.ts));
        if self.pending {
            map.insert("pending".into(), json!(true));
        }
        if let Some(x) = self.x {
            map.insert("x".into(), json!(x));
        }
        if let Some(y) = self.y {
            map.insert("y".into(), json!(y));
        }
        Value::Object(map)
    }
    fn from_json(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let ts = object.get("ts").and_then(Value::as_u64)?;
        Some(Self {
            text: object
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            color: object
                .get("color")
                .and_then(Value::as_str)
                .unwrap_or("#fef3c7")
                .to_string(),
            ts,
            pending: object.get("pending").and_then(Value::as_bool).unwrap_or(false),
            x: object.get("x").and_then(Value::as_f64),
            y: object.get("y").and_then(Value::as_f64),
        })
    }
}

#[derive(Clone, Debug)]
pub struct Board {
    pub style_position: String,
    pub style_min_height: String,
    pub scroll_left: f64,
    pub scroll_top: f64,
    pub client_width: f64,
    pub client_height: f64,
    pub rect_width: f64,
    pub rect_height: f64,
    pub inner_html: String,
}

impl Board {
    pub fn new_fixture() -> Self {
        Self {
            style_position: String::new(),
            style_min_height: String::new(),
            scroll_left: 0.0,
            scroll_top: 0.0,
            client_width: 1200.0,
            client_height: 0.0,
            rect_width: 1200.0,
            rect_height: 600.0,
            inner_html: String::new(),
        }
    }
    fn bounds(&self) -> (f64, f64) {
        let width = if self.client_width != 0.0 {
            self.client_width
        } else if self.rect_width != 0.0 {
            self.rect_width
        } else {
            0.0
        };
        let height = if self.client_height != 0.0 {
            self.client_height
        } else if self.rect_height != 0.0 {
            self.rect_height
        } else {
            600.0
        };
        (width, height)
    }
}

#[derive(Clone, Debug)]
pub struct Card {
    pub index: usize,
    pub key: String,
    pub ts: u64,
    pub style_left: String,
    pub style_top: String,
    pub style_position: String,
    pub style_width: String,
    pub style_z_index: String,
    pub style_cursor: String,
}

impl Card {
    fn parse_float(value: &str) -> Option<f64> {
        let trimmed = value.trim();
        let end = trimmed
            .char_indices()
            .take_while(|(index, ch)| {
                ch.is_ascii_digit() || *ch == '.' || (*index == 0 && (*ch == '-' || *ch == '+'))
            })
            .map(|(index, ch)| index + ch.len_utf8())
            .last()
            .unwrap_or(0);
        trimmed[..end].parse::<f64>().ok()
    }
    pub fn rect(&self) -> Boxt {
        let left = Self::parse_float(&self.style_left).unwrap_or(100.0);
        let top = Self::parse_float(&self.style_top).unwrap_or(200.0);
        Boxt {
            x: left,
            y: top,
            w: 220.0,
            h: 120.0,
        }
    }
}

fn parse_cards(html: &str) -> Vec<Card> {
    let key_re = match Regex::new(r#"data-key="([^"]*)" data-ts="(\d+)""#) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let left_re = match Regex::new(r"left:(-?\d+)px") {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let top_re = match Regex::new(r"top:(-?\d+)px") {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut cards = Vec::new();
    for caps in key_re.captures_iter(html) {
        let whole = match caps.get(0) {
            Some(value) => value,
            None => continue,
        };
        let key = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let ts = caps
            .get(2)
            .and_then(|m| m.as_str().parse::<u64>().ok())
            .unwrap_or(0);
        let end = html[whole.start()..]
            .find("</div>")
            .map(|offset| whole.start() + offset)
            .unwrap_or(html.len());
        let tag_start = html[..whole.start()].rfind("<div").unwrap_or(whole.start());
        let fragment = &html[tag_start..end];
        let left = left_re.captures(fragment).and_then(|c| c.get(1));
        let top = top_re.captures(fragment).and_then(|c| c.get(1));
        cards.push(Card {
            index: cards.len(),
            key: key.to_string(),
            ts,
            style_left: left.map(|m| format!("{}px", m.as_str())).unwrap_or_default(),
            style_top: top.map(|m| format!("{}px", m.as_str())).unwrap_or_default(),
            style_position: "absolute".to_string(),
            style_width: "220px".to_string(),
            style_z_index: String::new(),
            style_cursor: String::new(),
        });
    }
    cards
}

