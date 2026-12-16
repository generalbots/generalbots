use super::support::fill_tokens;

#[derive(Clone, Debug)]
pub struct InsertItem {
    pub id: String,
    pub category: String,
    pub kind: String,
    pub key: String,
    pub fallback: String,
    pub keywords: String,
    pub shape_type: Option<String>,
    pub font_size: Option<i64>,
    pub weight: Option<String>,
    pub options: Vec<String>,
    pub media_source: Option<String>,
    pub layout: Option<String>,
    pub label_suffix: String,
}

pub fn key_token(key: &str) -> String {
    format!("<{key}>")
}

pub fn si_t_fallback(key: &str, fallback: &str, params: &[(&str, &str)]) -> String {
    let template = if fallback.is_empty() {
        key.to_string()
    } else {
        fallback.to_string()
    };
    fill_tokens(&template, params)
}

pub fn si_fill(text: &str, params: &[(&str, &str)]) -> String {
    fill_tokens(text, params)
}

fn normalized(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn category_fallback(category: &str) -> &'static str {
    match category {
        "recent" => "Recent",
        "favorites" => "Favourites",
        "layouts" => "Layouts",
        "text" => "Text",
        "media" => "Media",
        "shapes" => "Shapes",
        "icons" => "Icons",
        "charts" => "Charts",
        "tables" => "Tables",
        "diagrams" => "Diagrams",
        "equations" => "Equations",
        "fields" => "Fields",
        "reuse" => "Reuse from deck",
        _ => "",
    }
}

fn make_item(
    id: &str,
    category: &str,
    kind: &str,
    fallback: &str,
    keywords: &str,
) -> InsertItem {
    InsertItem {
        id: id.to_string(),
        category: category.to_string(),
        kind: kind.to_string(),
        key: format!("slides-insert-{id}"),
        fallback: fallback.to_string(),
        keywords: keywords.to_string(),
        shape_type: None,
        font_size: None,
        weight: None,
        options: Vec::new(),
        media_source: None,
        layout: None,
        label_suffix: String::new(),
    }
}

fn text_item(
    id: &str,
    fallback: &str,
    keywords: &str,
    font_size: i64,
    weight: Option<&str>,
) -> InsertItem {
    let mut item = make_item(id, "text", "text", fallback, keywords);
    item.font_size = Some(font_size);
    item.weight = weight.map(str::to_string);
    item.options = vec!["text".to_string()];
    item
}

fn layout_item(id: &str, layout: &str, fallback: &str, keywords: &str) -> InsertItem {
    let mut item = make_item(id, "layouts", "layout", fallback, keywords);
    item.layout = Some(layout.to_string());
    item
}

pub fn catalog() -> Vec<InsertItem> {
    let mut items = Vec::new();
    items.push(layout_item(
        "layout-title",
        "title",
        "Title slide",
        "title cover starter start",
    ));
    items.push(layout_item(
        "layout-content",
        "content",
        "Title and content",
        "body content starter start text",
    ));
    items.push(layout_item(
        "layout-two-column",
        "two_column",
        "Two columns",
        "two column split side by side",
    ));
    items.push(layout_item(
        "layout-section",
        "section",
        "Section header",
        "section divider chapter",
    ));
    items.push(layout_item(
        "layout-image",
        "image",
        "Image highlight",
        "photo picture media highlight",
    ));
    items.push(layout_item(
        "layout-blank",
        "blank",
        "Blank",
        "empty clean blank starter",
    ));

    items.push(text_item(
        "text-body",
        "Body text",
        "paragraph body textbox text box writing",
        18,
        None,
    ));
    items.push(text_item(
        "text-heading",
        "Heading",
        "title heading",
        32,
        Some("bold"),
    ));
    items.push(text_item(
        "text-caption",
        "Caption",
        "small note",
        14,
        None,
    ));
    items.push(text_item(
        "text-quote",
        "Quote",
        "blockquote citation",
        22,
        None,
    ));
    items.push(text_item(
        "text-code",
        "Code block",
        "source monospace",
        14,
        None,
    ));

    let mut media_image = make_item(
        "media-image",
        "media",
        "image",
        "Image from URL",
        "photo picture url",
    );
    media_image.media_source = Some("url".to_string());
    media_image.options = vec![
        "url".to_string(),
        "drivePath".to_string(),
        "file".to_string(),
        "alt".to_string(),
        "fit".to_string(),
    ];
    items.push(media_image);
    let mut media_drive = make_item(
        "media-drive",
        "media",
        "image",
        "Image from Drive",
        "drive file storage",
    );
    media_drive.media_source = Some("drive".to_string());
    items.push(media_drive);
    let mut media_upload = make_item(
        "media-upload",
        "media",
        "image",
        "Upload image",
        "upload local file",
    );
    media_upload.media_source = Some("file".to_string());
    items.push(media_upload);
    let mut media_video = make_item(
        "media-video",
        "media",
        "video",
        "Video from URL",
        "movie mp4 link",
    );
    media_video.media_source = Some("url".to_string());
    media_video.options = vec!["url".to_string(), "alt".to_string()];
    items.push(media_video);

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
    for (name, fallback, keywords) in shapes {
        let mut item = make_item(
            &format!("shape-{name}"),
            "shapes",
            "shape",
            fallback,
            keywords,
        );
        item.shape_type = Some(name.to_string());
        items.push(item);
    }
    items
}

fn item_matches(item: &InsertItem, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let needle = normalized(query);
    if needle.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {} {} {} <slides-insert-cat-{}>",
        item.fallback,
        category_fallback(&item.category),
        item.category,
        item.keywords,
        item.id,
        item.key,
        item.category
    );
    normalized(&haystack).contains(&needle)
}

pub fn search_all(catalog: &[InsertItem], query: &str) -> Vec<InsertItem> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    catalog
        .iter()
        .filter(|item| item.category != "reuse" && item_matches(item, query))
        .cloned()
        .collect()
}

pub fn items_for_category(catalog: &[InsertItem], category: &str, query: &str) -> Vec<InsertItem> {
    if category == "recent" || category == "favorites" || category == "reuse" {
        return Vec::new();
    }
    catalog
        .iter()
        .filter(|item| item.category == category && item_matches(item, query))
        .cloned()
        .collect()
}

pub fn starter_items(catalog: &[InsertItem]) -> Vec<InsertItem> {
    let wanted = ["layout-content", "layout-title", "layout-blank", "text-body"];
    let mut out = Vec::new();
    for id in wanted {
        if let Some(item) = find_in_catalog(catalog, id) {
            out.push(item);
        }
    }
    out
}

pub fn find_in_catalog(catalog: &[InsertItem], id: &str) -> Option<InsertItem> {
    catalog.iter().find(|item| item.id == id).cloned()
}

pub fn category_status_key(category: &str, status: &str) -> &'static str {
    if category != "reuse" {
        return "slides-insert-status-ready";
    }
    match status {
        "loading" => "slides-insert-reuse-loading",
        "error" => "slides-insert-reuse-failed",
        "empty" => "slides-insert-reuse-empty",
        _ => "slides-insert-status-ready",
    }
}

pub fn empty_status_key(category: &str, query: &str) -> &'static str {
    if !query.trim().is_empty() {
        return "slides-insert-empty";
    }
    if category == "recent" || category == "favorites" {
        return "slides-insert-status-ready";
    }
    "slides-insert-empty"
}
