use super::docs_html::{
    estimate_height, flat_text, is_page_break, kind_of, node_cost, split_top_level, PAGE_H,
};

#[derive(Clone, Debug)]
pub(super) struct Block {
    pub(super) html: String,
    pub(super) kind: String,
    pub(super) text: String,
    height: f64,
    node_cost: f64,
    pub(super) text_start: usize,
    page: usize,
}

pub(super) struct Model {
    page_h: f64,
    page_count: usize,
    text_length: usize,
    pub(super) blocks: Vec<Block>,
}

impl Model {
    pub(super) fn build(html: &str) -> Self {
        let segments = split_top_level(html);
        let mut blocks: Vec<Block> = segments
            .into_iter()
            .map(|segment| {
                let kind = kind_of(&segment);
                let text = flat_text(&segment);
                let height = estimate_height(&segment, &kind);
                let cost = node_cost(&segment);
                Block {
                    html: segment,
                    kind,
                    text,
                    height,
                    node_cost: cost,
                    text_start: 0,
                    page: 0,
                }
            })
            .collect();
        let page_h = PAGE_H;
        let mut text_start = 0usize;
        let mut y = 0.0f64;
        let mut page = 0usize;
        let mut page_top = 0.0f64;
        let mut max_page = 0usize;
        for block in blocks.iter_mut() {
            block.text_start = text_start;
            text_start += block.text.chars().count();
            if block.kind == "page-break" || is_page_break(&block.html) {
                block.kind = "page-break".to_string();
                block.height = 0.0;
                block.page = page;
                page += 1;
                page_top = page as f64 * page_h;
                y = y.max(page_top);
            } else {
                if block.height > 0.0 && y > page_top && y - page_top + block.height > page_h {
                    page += 1;
                    page_top = page as f64 * page_h;
                    y = y.max(page_top);
                }
                block.page = page;
                y += block.height;
            }
            if block.page > max_page {
                max_page = block.page;
            }
        }
        Self {
            page_h,
            page_count: (max_page + 1).max(1),
            text_length: text_start,
            blocks,
        }
    }

    pub(super) fn serialize(&self) -> String {
        self.blocks
            .iter()
            .map(|block| block.html.as_str())
            .collect::<Vec<_>>()
            .concat()
    }

    pub(super) fn offset_to_block(&self, offset: usize) -> (usize, usize) {
        if self.blocks.is_empty() {
            return (0, 0);
        }
        let target = offset.min(self.text_length);
        let mut low = 0usize;
        let mut high = self.blocks.len() - 1;
        while low < high {
            let mid = (low + high + 1) / 2;
            if self.blocks[mid].text_start <= target {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        (low, target - self.blocks[low].text_start)
    }

    pub(super) fn window_for(&self, scroll_top: f64, viewport_height: f64, overscan: Option<f64>) -> (usize, usize) {
        let total = self.blocks.len();
        if total == 0 {
            return (0, 0);
        }
        let over = overscan.unwrap_or(1.0).max(0.0);
        let max_blocks = 80usize;
        let max_nodes = 220.0f64;
        let top = scroll_top.max(0.0);
        let height = viewport_height.max(120.0);
        let first_page = ((top / self.page_h).floor() - over).max(0.0) as usize;
        let last_page = (((top + height) / self.page_h).floor() + over)
            .min((self.page_count.saturating_sub(1)) as f64)
            .max(0.0) as usize;
        let mut start = 0usize;
        while start < total - 1 && self.blocks[start].page < first_page {
            start += 1;
        }
        let mut end = total;
        while end > start + 1 && self.blocks[end - 1].page > last_page {
            end -= 1;
        }
        while end > start + 1 && end - start > max_blocks {
            end -= 1;
        }
        let mut nodes: f64 = self.blocks[start..end].iter().map(|block| block.node_cost).sum();
        while end > start + 1 && nodes > max_nodes {
            end -= 1;
            nodes = self.blocks[start..end].iter().map(|block| block.node_cost).sum();
        }
        (start, end)
    }
}

