use super::model::{
    base36, char_len, clamp_i64, find_chars, slice_chars, short_hash, Model,
};

#[derive(Clone, Debug)]
pub struct ModelAnchor {
    pub anchor_id: String,
    pub offset: usize,
    pub end_anchor_id: Option<String>,
    pub end_offset: Option<usize>,
    pub block_index: Option<usize>,
    pub end_block_index: Option<usize>,
    pub start_global: usize,
    pub end_global: usize,
    pub backward: bool,
    pub quote: String,
}

#[derive(Clone, Debug)]
pub struct Resolved {
    pub block_index: usize,
    pub offset: usize,
    pub end_offset: usize,
    pub anchor_id: String,
    pub page: usize,
    pub start_global: usize,
    pub end_global: usize,
    pub text: String,
    pub found: bool,
}

pub fn anchor_id_for(model: &mut Model, index: usize) -> String {
    if let Some(block) = model.blocks.get(index) {
        if !block.anchor_id.is_empty() {
            return block.anchor_id.clone();
        }
    }
    let (seed, uid) = match model.blocks.get(index) {
        None => return String::new(),
        Some(block) => (block.html.clone(), block.uid),
    };
    let id = format!("va-{}-{}", base36(index + 1), short_hash(&seed));
    if let Some(block) = model.blocks.get_mut(index) {
        if block.uid == uid {
            block.anchor_id = id.clone();
        }
    }
    id
}

pub fn ensure_anchors(model: &mut Model) -> usize {
    for index in 0..model.blocks.len() {
        anchor_id_for(model, index);
    }
    model.blocks.len()
}

pub fn index_of_anchor(model: &Model, anchor_id: &str) -> Option<usize> {
    if anchor_id.is_empty() {
        return None;
    }
    model
        .blocks
        .iter()
        .position(|block| block.anchor_id == anchor_id)
}

fn find_in_body(model: &Model, quote: &str) -> Option<(usize, usize)> {
    for (index, block) in model.blocks.iter().enumerate() {
        if block.text.contains(quote) {
            if let Some(found) = find_chars(&block.text, quote, 0) {
                return Some((index, found));
            }
        }
    }
    None
}

pub fn resolve(model: &mut Model, anchor: &ModelAnchor) -> Option<Resolved> {
    ensure_anchors(model);
    let mut index = match index_of_anchor(model, &anchor.anchor_id) {
        Some(found) => found,
        None => match anchor.block_index {
            Some(fallback) => clamp_i64(
                fallback as i64,
                0,
                model.blocks.len().saturating_sub(1),
            ),
            None => model.blocks.len().saturating_sub(1),
        },
    };
    let mut block = model.blocks.get(index)?.clone();
    let quote = anchor.quote.clone();
    if !quote.is_empty() {
        let offset = clamp_i64(anchor.offset as i64, 0, char_len(&block.text));
        let at_offset = slice_chars(&block.text, offset, offset + char_len(&quote));
        let mut local = offset;
        if at_offset != quote {
            let from = anchor.offset.min(char_len(&block.text));
            match find_chars(&block.text, &quote, from)
                .or_else(|| find_chars(&block.text, &quote, 0))
            {
                Some(found) => local = found,
                None => {
                    if let Some((found_index, found_at)) = find_in_body(model, &quote) {
                        index = found_index;
                        block = model.blocks[index].clone();
                        local = found_at;
                    }
                }
            }
        }
        let local = clamp_i64(local as i64, 0, char_len(&block.text));
        let end_local = clamp_i64(
            (local + char_len(&quote)) as i64,
            local,
            char_len(&block.text),
        );
        return Some(Resolved {
            block_index: index,
            offset: local,
            end_offset: end_local,
            anchor_id: block.anchor_id.clone(),
            page: block.page,
            start_global: model.global_offset(index, local),
            end_global: model.global_offset(index, end_local),
            text: quote,
            found: true,
        });
    }
    let fallback = clamp_i64(anchor.offset as i64, 0, char_len(&block.text));
    let fallback_end = clamp_i64(
        anchor.end_offset.unwrap_or(fallback) as i64,
        fallback,
        char_len(&block.text),
    );
    Some(Resolved {
        block_index: index,
        offset: fallback,
        end_offset: fallback_end,
        anchor_id: block.anchor_id.clone(),
        page: block.page,
        start_global: model.global_offset(index, fallback),
        end_global: model.global_offset(index, fallback_end),
        text: slice_chars(&block.text, fallback, fallback_end),
        found: false,
    })
}
