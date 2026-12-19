pub use super::html_parse::{
    decode, estimate_height, flat_text, is_page_break, kind_of, node_cost, split_top_level,
    text_of,
};

pub fn clamp_i64(value: i64, low: usize, high: usize) -> usize {
    let low_i = low as i64;
    let high_i = high as i64;
    if value < low_i {
        low
    } else if value > high_i {
        high
    } else {
        value as usize
    }
}

pub fn char_len(text: &str) -> usize {
    text.chars().count()
}

pub fn slice_chars(text: &str, start: usize, end: usize) -> String {
    if end <= start {
        return String::new();
    }
    text.chars().skip(start).take(end - start).collect()
}

pub fn find_chars(text: &str, needle: &str, from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from);
    }
    let hay: Vec<char> = text.chars().collect();
    let pat: Vec<char> = needle.chars().collect();
    if pat.len() > hay.len() {
        return None;
    }
    let start = from.min(hay.len());
    for at in start..=(hay.len() - pat.len()) {
        if hay[at..at + pat.len()] == pat[..] {
            return Some(at);
        }
    }
    None
}


#[derive(Clone, Debug)]
pub struct Block {
    pub uid: usize,
    pub id: String,
    pub index: usize,
    pub html: String,
    pub kind: String,
    pub text: String,
    pub height: i64,
    pub measured_height: i64,
    pub measured: bool,
    pub node_cost: usize,
    pub text_start: usize,
    pub start_y: i64,
    pub end_y: i64,
    pub page: usize,
    pub anchor_id: String,
    pub rev: u64,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub page_h: i64,
    pub blocks: Vec<Block>,
    pub source_bytes: usize,
    pub measured: bool,
    pub measured_blocks: i64,
    pub revision: u64,
    pub revision_reason: String,
    pub page_count: usize,
    pub text_length: usize,
    pub indexed_height: i64,
    pub total_height: i64,
    next_uid: usize,
}

pub fn make_block(html: &str, index: usize, uid: usize) -> Block {
    let kind = kind_of(html);
    Block {
        uid,
        id: format!("vb-{index}"),
        index,
        html: html.to_string(),
        text: flat_text(html),
        height: estimate_height(html, Some(&kind)),
        kind,
        measured_height: 0,
        measured: false,
        node_cost: node_cost(html),
        text_start: 0,
        start_y: 0,
        end_y: 0,
        page: 0,
        anchor_id: String::new(),
        rev: 0,
    }
}

impl Model {
    pub fn build(html: &str) -> Self {
        let segments = split_top_level(html);
        let mut model = Self {
            page_h: 1123,
            blocks: Vec::new(),
            source_bytes: html.len(),
            measured: false,
            measured_blocks: 0,
            revision: 1,
            revision_reason: String::new(),
            page_count: 1,
            text_length: 0,
            indexed_height: 0,
            total_height: 0,
            next_uid: 0,
        };
        for (index, segment) in segments.iter().enumerate() {
            let mut block = make_block(segment, index, model.next_uid);
            model.next_uid += 1;
            block.rev = 1;
            model.blocks.push(block);
        }
        model.reindex();
        model
    }

    pub fn alloc_uid(&mut self) -> usize {
        let uid = self.next_uid;
        self.next_uid += 1;
        uid
    }

    pub fn bump(&mut self, reason: &str) -> u64 {
        self.revision += 1;
        self.revision_reason = reason.to_string();
        self.revision
    }

    pub fn reindex(&mut self) {
        let page_h = self.page_h.max(200);
        let mut text_start = 0usize;
        let mut y = 0i64;
        let mut page = 0usize;
        let mut page_top = 0i64;
        let mut max_page = 0usize;
        for index in 0..self.blocks.len() {
            let html = self.blocks[index].html.clone();
            let mut kind = self.blocks[index].kind.clone();
            if self.blocks[index].text.is_empty() {
                self.blocks[index].text = flat_text(&html);
            }
            let text_len = char_len(&self.blocks[index].text);
            let height = if self.blocks[index].measured_height > 0 {
                self.blocks[index].measured_height
            } else {
                estimate_height(&html, Some(&kind))
            };
            self.blocks[index].index = index;
            if self.blocks[index].id.is_empty() {
                self.blocks[index].id = format!("vb-{index}");
            }
            self.blocks[index].height = height;
            self.blocks[index].node_cost = node_cost(&html);
            self.blocks[index].text_start = text_start;
            text_start += text_len;
            if kind == "page-break" || is_page_break(&html) {
                kind = "page-break".to_string();
                self.blocks[index].kind = kind;
                self.blocks[index].height = 0;
                self.blocks[index].page = page;
                self.blocks[index].start_y = y;
                self.blocks[index].end_y = y;
                page += 1;
                page_top = page as i64 * page_h;
                y = y.max(page_top);
            } else {
                if height > 0 && y > page_top && y - page_top + height > page_h {
                    page += 1;
                    page_top = page as i64 * page_h;
                    y = y.max(page_top);
                }
                self.blocks[index].page = page;
                self.blocks[index].start_y = y;
                y += height;
                self.blocks[index].end_y = y;
            }
            if page > max_page {
                max_page = page;
            }
        }
        self.page_h = page_h;
        self.text_length = text_start;
        self.page_count = (max_page + 1).max(1);
        self.indexed_height = y;
        self.total_height = y.max(self.page_count as i64 * page_h);
    }

    pub fn serialize(&self) -> String {
        self.blocks.iter().map(|block| block.html.as_str()).collect()
    }

    pub fn block_at_y(&self, y: i64) -> usize {
        if self.blocks.is_empty() {
            return 0;
        }
        let target = y.max(0);
        let mut low = 0usize;
        let mut high = self.blocks.len() - 1;
        while low < high {
            let mid = (low + high + 1) / 2;
            if self.blocks[mid].start_y <= target {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        low
    }

    pub fn global_offset(&self, index: usize, local: usize) -> usize {
        match self.blocks.get(index) {
            None => 0,
            Some(block) => {
                block.text_start + local.min(char_len(&block.text))
            }
        }
    }

    pub fn index_of_id(&self, id: &str, fallback: usize) -> usize {
        let last = self.blocks.len().saturating_sub(1);
        if id.is_empty() {
            return clamp_i64(fallback as i64, 0, last);
        }
        if let Some(index) = self.blocks.iter().position(|block| block.id == id) {
            return index;
        }
        clamp_i64(fallback as i64, 0, last)
    }

    pub fn block_for(&self, index: usize) -> Option<&Block> {
        self.blocks.get(self.index_of_id("", index))
    }

    pub fn window_for(&self, scroll_top: i64, viewport_height: i64) -> Window {
        let page_h = self.page_h.max(200);
        let total = self.blocks.len();
        let over: i64 = 1;
        let max_blocks = 80usize;
        let max_nodes = 220usize;
        let top = scroll_top.max(0);
        let height = viewport_height.max(120);
        if total == 0 {
            return Window { start: 0, end: 0, start_y: 0, end_y: 0, pages: (0, 0) };
        }
        let first_page = (top / page_h - over).max(0) as usize;
        let last_page = ((top + height) / page_h + over).min(self.page_count.saturating_sub(1) as i64) as usize;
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
        let mut nodes: usize = (start..end).map(|i| self.blocks[i].node_cost).sum();
        while end > start + 1 && nodes > max_nodes {
            end -= 1;
            nodes = (start..end).map(|i| self.blocks[i].node_cost).sum();
        }
        Window {
            start,
            end,
            start_y: self.blocks[start].start_y,
            end_y: self.blocks[end - 1].end_y,
            pages: (self.blocks[start].page, self.blocks[end - 1].page),
        }
    }

    pub fn anchor_for(&self, scroll_top: i64) -> Anchor {
        let index = self.block_at_y(scroll_top);
        match self.blocks.get(index) {
            None => Anchor { index: 0, delta: 0 },
            Some(block) => Anchor { index, delta: (scroll_top.max(0) - block.start_y).max(0) },
        }
    }

    pub fn scroll_for_anchor(&self, anchor: &Anchor) -> i64 {
        match self.blocks.get(anchor.index) {
            None => 0,
            Some(block) => (block.start_y + anchor.delta).max(0),
        }
    }

    pub fn apply_snapshot(&mut self, html: &str, revision: Option<u64>) -> SnapshotSummary {
        let next = split_top_level(html);
        let old = self.blocks.clone();
        let max = old.len().min(next.len());
        let mut prefix = 0usize;
        while prefix < max && old[prefix].html == next[prefix] {
            prefix += 1;
        }
        let mut suffix = 0usize;
        while suffix < max - prefix
            && old[old.len() - 1 - suffix].html == next[next.len() - 1 - suffix]
        {
            suffix += 1;
        }
        let head_len = prefix;
        let tail_len = suffix;
        let mut blocks = Vec::with_capacity(next.len());
        for item in old.iter().take(head_len) {
            blocks.push(item.clone());
        }
        let from = prefix;
        let to = next.len() - suffix;
        let mut changed = Vec::new();
        for index in from..to {
            let uid = self.alloc_uid();
            let mut block = make_block(&next[index], index, uid);
            if let Some(previous) = old.get(index) {
                if !previous.id.is_empty() {
                    block.id = previous.id.clone();
                }
                if !previous.anchor_id.is_empty() {
                    block.anchor_id = previous.anchor_id.clone();
                }
            }
            blocks.push(block);
            changed.push(index);
        }
        if suffix > 0 {
            for item in old.iter().skip(old.len() - suffix) {
                blocks.push(item.clone());
            }
        }
        self.blocks = blocks;
        let next_revision = match revision {
            Some(value) => value,
            None => self.bump("remote"),
        };
        self.revision = next_revision;
        for block in &mut self.blocks {
            block.rev = next_revision;
        }
        self.reindex();
        SnapshotSummary {
            revision: self.revision,
            applied: true,
            changed,
            changed_from: from,
            changed_to: to,
            reused: head_len + tail_len,
            added: next.len().saturating_sub(old.len()),
            removed: old.len().saturating_sub(next.len()),
            blocks: self.blocks.len(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Window {
    pub start: usize,
    pub end: usize,
    pub start_y: i64,
    pub end_y: i64,
    pub pages: (usize, usize),
}

#[derive(Clone, Debug)]
pub struct Anchor {
    pub index: usize,
    pub delta: i64,
}

#[derive(Clone, Debug)]
pub struct SnapshotSummary {
    pub revision: u64,
    pub applied: bool,
    pub changed: Vec<usize>,
    pub changed_from: usize,
    pub changed_to: usize,
    pub reused: usize,
    pub added: usize,
    pub removed: usize,
    pub blocks: usize,
}

pub fn short_hash(text: &str) -> String {
    let mut hash: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        hash ^= unit as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if hash == 0 {
        return "0".to_string();
    }
    let mut value = hash;
    let mut out = Vec::new();
    while value > 0 {
        out.push(digits[(value % 36) as usize] as char);
        value /= 36;
    }
    out.iter().rev().collect()
}

pub fn base36(mut value: usize) -> String {
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if value == 0 {
        return "0".to_string();
    }
    let mut out = Vec::new();
    while value > 0 {
        out.push(digits[value % 36] as char);
        value /= 36;
    }
    out.iter().rev().collect()
}
