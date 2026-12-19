//! Port of `docs/modules/94_virtual_model.js` model/index/window functions.

pub(super) use super::virtual_parse::{
    decode, estimate_height, flat_text, is_page_break, kind_of, make_block, node_cost,
    split_top_level, text_of, Block, Model, LINE_CHARS, LINE_H, MAX_MOUNTED_BLOCKS,
    MAX_MOUNTED_NODES, OVERSCAN_PAGES, PAGE_H, VIRTUAL_MIN_BLOCKS, VIRTUAL_MIN_BYTES,
    VIRTUAL_MIN_PAGES,
};

pub(super) fn reindex(model: &mut Model) {
    let page_h = if model.page_h < 200 { PAGE_H } else { model.page_h };
    let mut text_start = 0i64;
    let mut y = 0i64;
    let mut page = 0usize;
    let mut page_top = 0i64;
    let mut max_page = 0usize;
    for index in 0..model.blocks.len() {
        let (html, kind, measured, existing_text) = {
            let block = &model.blocks[index];
            (block.html.clone(), block.kind.clone(), block.measured_height, block.text.clone())
        };
        let height = if measured > 0 { measured } else { estimate_height(&html, &kind) };
        let cost = node_cost(&html);
        let is_break = kind == "page-break" || is_page_break(&html);
        let block = &mut model.blocks[index];
        block.index = index;
        if block.id.is_empty() {
            block.id = format!("vb-{index}");
        }
        if existing_text.is_empty() {
            block.text = flat_text(&block.html);
        }
        block.height = height;
        block.node_cost = cost;
        block.text_start = text_start;
        text_start += block.text.len() as i64;
        if is_break {
            block.kind = "page-break".to_string();
            block.height = 0;
            block.page = page;
            block.start_y = y;
            block.end_y = y;
            page += 1;
            page_top = (page as i64) * page_h;
            if page_top > y {
                y = page_top;
            }
        } else {
            if block.height > 0 && y > page_top && y - page_top + block.height > page_h {
                page += 1;
                page_top = (page as i64) * page_h;
                if page_top > y {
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
    model.page_count = (max_page + 1).max(1);
    model.indexed_height = y;
    model.total_height = y.max((model.page_count as i64) * page_h);
}

pub(super) fn build(html: &str, page_h: Option<i64>) -> Model {
    let chosen = match page_h {
        Some(value) if value != 0 => value.max(200),
        _ => PAGE_H,
    };
    let segments = split_top_level(html);
    let blocks = segments
        .iter()
        .enumerate()
        .map(|(index, segment)| make_block(segment, index))
        .collect();
    let mut model = Model {
        page_h: chosen,
        blocks,
        source_bytes: html.len(),
        text_length: 0,
        page_count: 1,
        indexed_height: 0,
        total_height: 0,
    };
    reindex(&mut model);
    model
}

pub(super) fn serialize(model: &Model) -> String {
    let mut out = String::new();
    for block in &model.blocks {
        out.push_str(&block.html);
    }
    out
}

pub(super) fn block_at_y(model: &Model, y: i64) -> usize {
    if model.blocks.is_empty() {
        return 0;
    }
    let target = y.max(0);
    let mut low = 0usize;
    let mut high = model.blocks.len() - 1;
    while low < high {
        let mid = (low + high + 1) / 2;
        if model.blocks[mid].start_y <= target {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}

pub(super) fn offset_to_block(model: &Model, offset: i64) -> (usize, i64) {
    if model.blocks.is_empty() {
        return (0, 0);
    }
    let target = offset.max(0).min(model.text_length);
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

pub(super) fn global_offset(model: &Model, index: usize, local: i64) -> i64 {
    match model.blocks.get(index) {
        Some(block) => block.text_start + local.max(0).min(block.text.len() as i64),
        None => 0,
    }
}

pub(super) fn block_at_text_offset(model: &Model, offset: i64) -> Option<&Block> {
    let (index, _) = offset_to_block(model, offset);
    model.blocks.get(index)
}

#[derive(Default, Clone, Copy)]
pub(super) struct WindowOptions {
    pub(super) overscan: Option<i64>,
    pub(super) max_blocks: Option<i64>,
    pub(super) max_nodes: Option<i64>,
}

#[derive(Clone, Debug)]
pub(super) struct Window {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) start_y: i64,
    pub(super) end_y: i64,
    pub(super) nodes: i64,
    pub(super) pages: [usize; 2],
    pub(super) page_count: usize,
    pub(super) empty: bool,
}

pub(super) fn window_for(
    model: &Model,
    scroll_top: i64,
    viewport_height: i64,
    options: WindowOptions,
) -> Window {
    let page_h = if model.page_h < 200 { PAGE_H } else { model.page_h };
    let total = model.blocks.len();
    let over = match options.overscan {
        Some(value) => value.max(0),
        None => OVERSCAN_PAGES,
    };
    let max_blocks = match options.max_blocks {
        Some(value) if value > 0 => value,
        _ => MAX_MOUNTED_BLOCKS as i64,
    };
    let max_nodes = match options.max_nodes {
        Some(value) if value > 0 => value,
        _ => MAX_MOUNTED_NODES,
    };
    let top = scroll_top.max(0);
    let height = if viewport_height > 0 { viewport_height.max(120) } else { page_h };
    if total == 0 {
        return Window {
            start: 0,
            end: 0,
            start_y: 0,
            end_y: 0,
            nodes: 0,
            pages: [0, 0],
            page_count: model.page_count.max(1),
            empty: true,
        };
    }
    let first_page = (top / page_h - over).max(0);
    let page_count = model.page_count.max(1);
    let last_page = (((top + height) / page_h) + over).min((page_count as i64) - 1);
    let first_page = first_page as usize;
    let last_page = last_page.max(0) as usize;
    let mut start = 0usize;
    while start < total - 1 && model.blocks[start].page < first_page {
        start += 1;
    }
    let mut end = total;
    while end > start + 1 && model.blocks[end - 1].page > last_page {
        end -= 1;
    }
    while end > start + 1 && (end - start) as i64 > max_blocks {
        end -= 1;
    }
    let mut nodes = 0i64;
    for block in &model.blocks[start..end] {
        nodes += block.node_cost;
    }
    while end > start + 1 && nodes > max_nodes {
        end -= 1;
        nodes = 0;
        for block in &model.blocks[start..end] {
            nodes += block.node_cost;
        }
    }
    Window {
        start,
        end,
        start_y: model.blocks[start].start_y,
        end_y: model.blocks[end - 1].end_y,
        nodes,
        pages: [model.blocks[start].page, model.blocks[end - 1].page],
        page_count,
        empty: false,
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Anchor {
    pub(super) index: usize,
    pub(super) delta: i64,
}

pub(super) fn anchor_for(model: &Model, scroll_top: i64) -> Anchor {
    let index = block_at_y(model, scroll_top);
    match model.blocks.get(index) {
        Some(block) => Anchor { index, delta: scroll_top.max(0) - block.start_y },
        None => Anchor { index: 0, delta: 0 },
    }
}

pub(super) fn scroll_for_anchor(model: &Model, anchor: Anchor) -> i64 {
    match model.blocks.get(anchor.index) {
        Some(block) => (block.start_y + anchor.delta).max(0),
        None => 0,
    }
}
