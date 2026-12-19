#[derive(Clone, Copy, Debug)]
pub struct Category {
    pub id: &'static str,
    pub key: &'static str,
    pub fallback: &'static str,
}

pub const CATEGORIES: &[Category] = &[
    Category { id: "recent", key: "slides-insert-recent", fallback: "Recent" },
    Category { id: "favorites", key: "slides-insert-favorites", fallback: "Favourites" },
    Category { id: "layouts", key: "slides-insert-cat-layouts", fallback: "Layouts" },
    Category { id: "text", key: "slides-insert-cat-text", fallback: "Text" },
    Category { id: "media", key: "slides-insert-cat-media", fallback: "Media" },
    Category { id: "shapes", key: "slides-insert-cat-shapes", fallback: "Shapes" },
    Category { id: "icons", key: "slides-insert-cat-icons", fallback: "Icons" },
    Category { id: "charts", key: "slides-insert-cat-charts", fallback: "Charts" },
    Category { id: "tables", key: "slides-insert-cat-tables", fallback: "Tables" },
    Category { id: "diagrams", key: "slides-insert-cat-diagrams", fallback: "Diagrams" },
    Category { id: "equations", key: "slides-insert-cat-equations", fallback: "Equations" },
    Category { id: "fields", key: "slides-insert-cat-fields", fallback: "Fields" },
    Category { id: "reuse", key: "slides-insert-cat-reuse", fallback: "Reuse from deck" },
];

#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub category: &'static str,
    pub key: String,
    pub fallback: &'static str,
    pub kind: &'static str,
    pub glyph: &'static str,
    pub keywords: &'static str,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub layout: Option<&'static str>,
    pub media_source: Option<&'static str>,
    pub shape_type: Option<&'static str>,
    pub chart_type: Option<&'static str>,
    pub diagram: Option<&'static str>,
    pub font_size: Option<f64>,
    pub weight: Option<&'static str>,
    pub style: Option<&'static str>,
    pub mono: bool,
    pub field: Option<&'static str>,
    pub value_key: Option<String>,
    pub formula: Option<&'static str>,
    pub formula_key: Option<String>,
}

impl Item {
    fn boxed(mut self, w: f64, h: f64) -> Item {
        self.w = Some(w);
        self.h = Some(h);
        self
    }

    fn layout(mut self, layout: &'static str, w: f64, h: f64) -> Item {
        self.layout = Some(layout);
        self.w = Some(w);
        self.h = Some(h);
        self
    }

    fn media(mut self, source: &'static str, w: f64, h: f64) -> Item {
        self.media_source = Some(source);
        self.w = Some(w);
        self.h = Some(h);
        self
    }

    fn shape(mut self, value: &'static str) -> Item {
        self.shape_type = Some(value);
        self.w = Some(180.0);
        self.h = Some(110.0);
        self
    }

    fn chart(mut self, value: &'static str) -> Item {
        self.chart_type = Some(value);
        self.w = Some(380.0);
        self.h = Some(260.0);
        self
    }

    fn diagram(mut self, value: &'static str) -> Item {
        self.diagram = Some(value);
        self.w = Some(520.0);
        self.h = Some(260.0);
        self
    }

    fn font(mut self, size: f64) -> Item {
        self.font_size = Some(size);
        self
    }

    fn equation(mut self, formula: &'static str, key: String) -> Item {
        self.formula = Some(formula);
        self.formula_key = Some(key);
        self.w = Some(380.0);
        self.h = Some(80.0);
        self.font_size = Some(26.0);
        self
    }

    fn field(mut self, name: &'static str, key: String) -> Item {
        self.field = Some(name);
        self.value_key = Some(key);
        self.w = Some(220.0);
        self.h = Some(50.0);
        self.font_size = Some(14.0);
        self
    }
}

fn base(
    id: &str,
    category: &'static str,
    key: &str,
    fallback: &'static str,
    kind: &'static str,
    keywords: &'static str,
    glyph: &'static str,
) -> Item {
    Item {
        id: id.to_string(),
        category,
        key: key.to_string(),
        fallback,
        kind,
        glyph,
        keywords,
        w: None,
        h: None,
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

pub fn items() -> Vec<Item> {
    let mut out = Vec::new();
    out.push(base("layout-title", "layouts", "slides-insert-layout-title", "Title slide", "layout", "title cover starter start", "title").layout("title", 960.0, 540.0));
    let mut content = base("layout-content", "layouts", "slides-insert-layout-content", "Title and content", "layout", "body content starter start text", "content");
    content.layout = Some("content");
    out.push(content);
    out.push(base("layout-two-column", "layouts", "slides-insert-layout-two-column", "Two columns", "layout", "two column split side by side", "two-col").layout("two_column", 960.0, 540.0));
    out.push(base("layout-section", "layouts", "slides-insert-layout-section", "Section header", "layout", "section divider chapter", "section").layout("section", 960.0, 540.0));
    out.push(base("layout-image", "layouts", "slides-insert-layout-image", "Image highlight", "layout", "photo picture media highlight", "image").layout("image", 960.0, 540.0));
    out.push(base("layout-blank", "layouts", "slides-insert-layout-blank", "Blank", "layout", "empty clean blank starter", "blank").layout("blank", 960.0, 540.0));

    let mut heading = base("text-heading", "text", "slides-insert-text-heading", "Heading", "text", "title heading", "heading").boxed(480.0, 80.0).font(32.0);
    heading.weight = Some("bold");
    out.push(base("text-body", "text", "slides-insert-text-body", "Body text", "text", "paragraph body textbox text box writing", "text").boxed(360.0, 90.0).font(18.0));
    out.push(heading);
    out.push(base("text-caption", "text", "slides-insert-text-caption", "Caption", "text", "small note", "caption").boxed(260.0, 60.0).font(14.0));
    let mut quote = base("text-quote", "text", "slides-insert-text-quote", "Quote", "text", "blockquote citation", "quote").boxed(420.0, 110.0).font(22.0);
    quote.style = Some("italic");
    out.push(quote);
    let mut code = base("text-code", "text", "slides-insert-text-code", "Code block", "text", "source monospace", "code").boxed(420.0, 150.0).font(14.0);
    code.mono = true;
    out.push(code);

    out.push(base("media-image", "media", "slides-insert-media-url", "Image from URL", "image", "photo picture url", "image").media("url", 420.0, 260.0));
    out.push(base("media-drive", "media", "slides-insert-media-drive", "Image from Drive", "image", "drive file storage", "folder").media("drive", 420.0, 260.0));
    out.push(base("media-upload", "media", "slides-insert-media-upload", "Upload image", "image", "upload local file", "upload").media("file", 420.0, 260.0));
    out.push(base("media-video", "media", "slides-insert-media-video", "Video from URL", "video", "movie mp4 link", "video").media("url", 480.0, 270.0));

    let shapes = [
        ("rectangle", "Rectangle", "rect square"),
        ("rounded", "Rounded rectangle", "rounded corners"),
        ("circle", "Ellipse", "circle oval"),
        ("triangle", "Triangle", "triangle"),
        ("star", "Star", "star"),
        ("arrow", "Arrow", "arrow right"),
        ("line", "Line", "line rule"),
        ("diamond", "Diamond", "diamond rhombus"),
    ];
    for (name, fallback, words) in shapes {
        let id = format!("shape-{name}");
        let key = format!("slides-insert-shape-{name}");
        out.push(base(&id, "shapes", &key, fallback, "shape", words, name).shape(name));
    }
    let icons = [
        ("check", "Check", "check tick ok"),
        ("star", "Star icon", "star favourite"),
        ("heart", "Heart", "heart like"),
        ("arrow", "Arrow right", "arrow next"),
        ("cloud", "Cloud", "cloud storage"),
        ("lock", "Lock", "lock secure"),
        ("mail", "Mail", "mail email"),
        ("calendar", "Calendar", "calendar date"),
        ("user", "User", "user person"),
        ("chart", "Chart icon", "chart graph"),
        ("folder", "Folder", "folder files"),
        ("bolt", "Bolt", "bolt flash"),
    ];
    for (name, fallback, words) in icons {
        let id = format!("icon-{name}");
        let key = format!("slides-insert-icon-{name}");
        out.push(base(&id, "icons", &key, fallback, "icon", words, name).boxed(72.0, 72.0).font(44.0));
    }
    let charts = [
        ("bar", "Bar chart", "bar columns"),
        ("line", "Line chart", "line trend"),
        ("pie", "Pie chart", "pie circle"),
        ("doughnut", "Doughnut chart", "donut ring"),
        ("area", "Area chart", "area fill"),
    ];
    for (name, fallback, words) in charts {
        let id = format!("chart-{name}");
        let key = format!("slides-insert-chart-{name}");
        out.push(base(&id, "charts", &key, fallback, "chart", words, name).chart(name));
    }
    out.push(base("table-grid", "tables", "slides-insert-table-grid", "Table", "table", "grid rows columns", "table").boxed(420.0, 220.0));
    let diagrams = [
        ("flow", "Flow chart", "flow process steps"),
        ("timeline", "Timeline", "timeline dates"),
        ("org", "Org chart", "organisation hierarchy"),
        ("mindmap", "Mind map", "mindmap branches"),
    ];
    for (name, fallback, words) in diagrams {
        let id = format!("diagram-{name}");
        let key = format!("slides-insert-diagram-{name}");
        out.push(base(&id, "diagrams", &key, fallback, "diagram", words, name).diagram(name));
    }
    let equations = [
        ("emc", "Mass–energy", "E = mc^2", "E = m c²"),
        ("quadratic", "Quadratic formula", "x = (-b ± √Δ)/2a", "x = (−b ± √Δ) / 2a"),
        ("pythagoras", "Pythagoras", "a^2 + b^2 = c^2", "a² + b² = c²"),
        ("sum", "Summation", "sigma sum", "∑ i = 1…n"),
        ("integral", "Integral", "integral calculus", "∫ f(x) dx"),
    ];
    for (name, fallback, words, formula) in equations {
        let id = format!("equation-{name}");
        let key = format!("slides-insert-equation-{name}");
        let value_key = format!("slides-insert-equation-{name}-value");
        out.push(base(&id, "equations", &key, fallback, "equation", words, "equation").equation(formula, value_key));
    }
    let fields = [
        ("slide-number", "Slide number", "number page"),
        ("date", "Date", "date today"),
        ("author", "Author", "author name"),
        ("footer", "Footer", "footer bottom"),
        ("logo", "Logo placeholder", "logo brand"),
    ];
    for (name, fallback, words) in fields {
        let id = format!("field-{name}");
        let key = format!("slides-insert-field-{name}");
        let value_key = format!("slides-insert-field-{name}-value");
        out.push(base(&id, "fields", &key, fallback, "field", words, "field").field(name, value_key));
    }
    out
}

pub fn gb_t(key: &str, fallback: &str) -> String {
    if key.is_empty() {
        fallback.to_string()
    } else {
        format!("<{key}>")
    }
}

pub fn category(id: &str) -> Option<Category> {
    CATEGORIES.iter().copied().find(|cat| cat.id == id)
}

pub fn find_item<'a>(list: &'a [Item], id: &str) -> Option<&'a Item> {
    list.iter().find(|item| item.id == id)
}

pub fn norm(value: &str) -> String {
    let lowered = value.to_lowercase();
    lowered.split_whitespace().collect::<Vec<&str>>().join(" ")
}

pub fn matches(item: &Item, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let needle = norm(query);
    if needle.is_empty() {
        return true;
    }
    let cat = category(item.category);
    let category_label = match cat {
        Some(value) => gb_t(value.key, value.fallback),
        None => item.category.to_string(),
    };
    let category_fallback = match cat {
        Some(value) => value.fallback,
        None => "",
    };
    let haystack = format!(
        "{} {} {} {} {} {}",
        gb_t(&item.key, item.fallback),
        category_label,
        category_fallback,
        item.category,
        item.keywords,
        item.id
    );
    norm(&haystack).contains(&needle)
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub recent: Vec<String>,
    pub favorites: Vec<String>,
}

impl Store {
    pub fn remember(&mut self, id: &str) {
        self.recent.retain(|entry| entry != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(12);
    }

    pub fn toggle_favorite(&mut self, id: &str) -> bool {
        if let Some(at) = self.favorites.iter().position(|entry| entry == id) {
            self.favorites.remove(at);
            false
        } else {
            self.favorites.push(id.to_string());
            true
        }
    }
}

pub fn items_for(list: &[Item], store: &Store, category_id: &str, query: &str) -> Vec<Item> {
    if category_id == "recent" {
        return store
            .recent
            .iter()
            .filter_map(|id| find_item(list, id))
            .filter(|item| matches(item, query))
            .cloned()
            .collect();
    }
    if category_id == "favorites" {
        return store
            .favorites
            .iter()
            .filter_map(|id| find_item(list, id))
            .filter(|item| matches(item, query))
            .cloned()
            .collect();
    }
    if category_id == "reuse" {
        return Vec::new();
    }
    list.iter()
        .filter(|item| item.category == category_id && matches(item, query))
        .cloned()
        .collect()
}

pub fn item_ids(list: &[Item]) -> String {
    list.iter()
        .map(|item| item.id.as_str())
        .collect::<Vec<&str>>()
        .join(",")
}

