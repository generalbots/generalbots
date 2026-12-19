use regex::Regex;

/// Rust mirror of the model, window and selection helpers in
/// `botui/ui/suite/docs/modules/94_virtual_model.js`,
/// `94c_virtual_projection.js`, `95_virtual_dom.js`,
/// `95b_virtual_selection.js` and `95_virtual_editor.js`.
pub const PAGE_H: usize = 1123;
pub const LINE_H: usize = 24;
pub const LINE_CHARS: usize = 92;
pub const OVERSCAN_PAGES: usize = 1;
pub const MAX_MOUNTED_BLOCKS: usize = 80;
pub const MAX_MOUNTED_NODES: usize = 220;
pub const VIEWPORT: usize = 800;

#[derive(Clone, Debug)]
pub struct Block {
    pub id: String,
    pub html: String,
    pub kind: String,
    pub text: String,
    pub text_start: usize,
    pub start_y: usize,
    pub end_y: usize,
    pub page: usize,
    pub height: usize,
    pub node_cost: usize,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub blocks: Vec<Block>,
    pub page_h: usize,
    pub page_count: usize,
    pub text_length: usize,
    pub total_height: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub start: usize,
    pub end: usize,
    pub start_y: usize,
    pub end_y: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub start_block: usize,
    pub start_local: usize,
    pub start_global: usize,
}

fn regex(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(rx) => Some(rx),
        Err(_) => None,
    }
}

fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub fn flat_text(html: &str) -> String {
    if !html.contains('<') {
        return decode_entities(html);
    }
    let stripped = match regex(r"(?s)<!--.*?-->|<[^>]*>") {
        Some(rx) => rx.replace_all(html, "").to_string(),
        None => html.to_string(),
    };
    decode_entities(&stripped)
}

fn is_page_break(html: &str) -> bool {
    match regex(
        r#"(?i)docs-page-break|gb-doc-page-break|data-page-break\s*=\s*[\"']?true|data-gb-page-break"#,
    ) {
        Some(rx) => rx.is_match(html),
        None => false,
    }
}

fn estimate_height(html: &str, kind: &str) -> usize {
    if kind == "empty" || kind == "page-break" {
        return 0;
    }
    let text_len = flat_text(html).chars().count();
    if kind == "h1" || kind == "h2" || kind == "h3" || kind == "h4" || kind == "h5" || kind == "h6" {
        let level = match kind.chars().nth(1).and_then(|ch| ch.to_digit(10)) {
            Some(value) => value as usize,
            None => 1,
        };
        return 32usize.saturating_sub(level * 2);
    }
    let lines = std::cmp::max(1, (text_len + LINE_CHARS - 1) / LINE_CHARS);
    lines * LINE_H + 10
}

fn count_matches(text: &str, pattern: &str) -> usize {
    match regex(pattern) {
        Some(rx) => rx.find_iter(text).count(),
        None => 0,
    }
}

fn node_cost(html: &str) -> usize {
    let tags = count_matches(html, r"<[a-zA-Z!/]");
    let text_cost = if flat_text(html).is_empty() { 0 } else { 1 };
    tags + text_cost
}

fn make_block(html: &str, index: usize, kind: &str) -> Block {
    Block {
        id: format!("vb-{index}"),
        html: html.to_string(),
        kind: kind.to_string(),
        text: flat_text(html),
        text_start: 0,
        start_y: 0,
        end_y: 0,
        page: 0,
        height: 0,
        node_cost: 0,
    }
}

pub fn reindex(model: &mut Model) {
    let page_h = std::cmp::max(200, model.page_h);
    let mut text_start = 0usize;
    let mut y = 0usize;
    let mut page = 0usize;
    let mut page_top = 0usize;
    let mut max_page = 0usize;
    for (index, block) in model.blocks.iter_mut().enumerate() {
        block.id = if block.id.is_empty() {
            format!("vb-{index}")
        } else {
            block.id.clone()
        };
        block.height = estimate_height(&block.html, &block.kind);
        block.node_cost = node_cost(&block.html);
        block.text_start = text_start;
        text_start += block.text.chars().count();
        if block.kind == "page-break" || is_page_break(&block.html) {
            block.kind = "page-break".to_string();
            block.height = 0;
            block.page = page;
            block.start_y = y;
            block.end_y = y;
            page += 1;
            page_top = page * page_h;
            if y < page_top {
                y = page_top;
            }
        } else {
            if block.height > 0 && y > page_top && y - page_top + block.height > page_h {
                page += 1;
                page_top = page * page_h;
                if y < page_top {
                    y = page_top;
                }
            }
            block.page = page;
            block.start_y = y;
            y += block.height;
            block.end_y = y;
        }
        if block.page > max_page {
            max_page = block.page;
        }
    }
    model.page_h = page_h;
    model.text_length = text_start;
    model.page_count = std::cmp::max(1, max_page + 1);
    model.total_height = std::cmp::max(y, model.page_count * page_h);
}

/// Mirrors `syntheticDoc(pages)` from `webtest-docs-virtualize/00_virtual_harness.js`.
pub fn synthetic_model(pages: usize) -> Model {
    let mut blocks = Vec::new();
    for page in 0..pages {
        let heading = format!("Page {} heading", page + 1);
        let index = blocks.len();
        blocks.push(make_block(&format!("<h1>{heading}</h1>"), index, "h1"));
        for line in 0..9 {
            let paragraph = format!("page {} paragraph {}", page + 1, line + 1);
            let index = blocks.len();
            blocks.push(make_block(&format!("<p>{paragraph}</p>"), index, "p"));
        }
        if page + 1 < pages {
            let index = blocks.len();
            blocks.push(make_block(
                r#"<div class="docs-page-break"></div>"#,
                index,
                "div",
            ));
        }
    }
    let mut model = Model {
        blocks,
        page_h: PAGE_H,
        page_count: 1,
        text_length: 0,
        total_height: 0,
    };
    reindex(&mut model);
    model
}

pub fn global_offset(model: &Model, index: usize, local: usize) -> usize {
    match model.blocks.get(index) {
        Some(block) => {
            let clamped = std::cmp::min(local, block.text.chars().count());
            block.text_start + clamped
        }
        None => 0,
    }
}

pub fn offset_to_block(model: &Model, offset: usize) -> (usize, usize) {
    if model.blocks.is_empty() {
        return (0, 0);
    }
    let target = std::cmp::min(offset, model.text_length);
    let mut low = 0usize;
    let mut high = model.blocks.len() - 1;
    while low < high {
        let mid = (low + high + 1) / 2;
        if model.blocks[mid].text_start <= target {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    (low, target - model.blocks[low].text_start)
}

pub fn window_for(model: &Model, scroll_top: usize, viewport: usize) -> Window {
    let page_h = std::cmp::max(200, model.page_h);
    let total = model.blocks.len();
    let top = scroll_top;
    let height = std::cmp::max(120, viewport);
    if total == 0 {
        return Window { start: 0, end: 0, start_y: 0, end_y: 0 };
    }
    let first_page = (top / page_h).saturating_sub(OVERSCAN_PAGES);
    let last_page = std::cmp::min(
        model.page_count.saturating_sub(1),
        (top + height) / page_h + OVERSCAN_PAGES,
    );
    let mut start = 0usize;
    while start < total - 1 && model.blocks[start].page < first_page {
        start += 1;
    }
    let mut end = total;
    while end > start + 1 && model.blocks[end - 1].page > last_page {
        end -= 1;
    }
    while end > start + 1 && end - start > MAX_MOUNTED_BLOCKS {
        end -= 1;
    }
    let mut nodes = 0usize;
    for block in &model.blocks[start..end] {
        nodes += block.node_cost;
    }
    while end > start + 1 && nodes > MAX_MOUNTED_NODES {
        end -= 1;
        nodes = model.blocks[start..end].iter().map(|block| block.node_cost).sum();
    }
    Window {
        start,
        end,
        start_y: model.blocks[start].start_y,
        end_y: model.blocks[end - 1].end_y,
    }
}

pub fn serialize(model: &Model) -> String {
    model.blocks.iter().map(|block| block.html.as_str()).collect::<String>()
}

pub fn page_top(page: usize) -> usize {
    page * PAGE_H
}

/// Mirrors the controller selection/remount subset used by the two #3709 tests.
pub struct VirtualCtrl {
    pub model: Model,
    pub window: Window,
    pub caret: Option<(usize, usize)>,
    pub host_scroll_top: usize,
}

impl VirtualCtrl {
    pub fn new(pages: usize) -> Self {
        let model = synthetic_model(pages);
        let window = window_for(&model, 0, VIEWPORT);
        Self {
            model,
            window,
            caret: None,
            host_scroll_top: 0,
        }
    }

    pub fn render(&mut self, scroll_top: usize) {
        self.host_scroll_top = scroll_top;
        self.window = window_for(&self.model, scroll_top, VIEWPORT);
    }

    pub fn set_caret(&mut self, block: usize, local: usize) {
        self.caret = Some((block, local));
    }

    pub fn capture_selection(&self) -> Option<Selection> {
        match self.caret {
            Some((block, local)) => {
                if block >= self.model.blocks.len() {
                    return None;
                }
                let clamped = std::cmp::min(local, self.model.blocks[block].text.chars().count());
                Some(Selection {
                    start_block: block,
                    start_local: clamped,
                    start_global: global_offset(&self.model, block, clamped),
                })
            }
            None => None,
        }
    }

    pub fn is_mounted(&self, index: usize) -> bool {
        index >= self.window.start && index < self.window.end
    }

    pub fn restore_selection(&mut self, saved: &Selection, remount: bool) -> bool {
        let mut index = saved.start_block;
        let mut local = saved.start_local;
        if index >= self.model.blocks.len() {
            let found = offset_to_block(&self.model, saved.start_global);
            index = found.0;
            local = found.1;
        }
        if !self.is_mounted(index) {
            if !remount {
                return false;
            }
            let start_y = match self.model.blocks.get(index) {
                Some(block) => block.start_y,
                None => return false,
            };
            self.window = window_for(&self.model, start_y, VIEWPORT);
            self.host_scroll_top = start_y;
        }
        if !self.is_mounted(index) {
            return false;
        }
        let max_local = match self.model.blocks.get(index) {
            Some(block) => block.text.chars().count(),
            None => 0,
        };
        self.caret = Some((index, std::cmp::min(local, max_local)));
        true
    }

    pub fn caret_point(&self) -> Option<Selection> {
        self.capture_selection()
    }

    pub fn mounted_non_break_indices(&self) -> Vec<usize> {
        let mut result = Vec::new();
        let end = std::cmp::min(self.window.end, self.model.blocks.len());
        for index in self.window.start..end {
            if let Some(block) = self.model.blocks.get(index) {
                if block.kind != "page-break" {
                    result.push(index);
                }
            }
        }
        result
    }
}
