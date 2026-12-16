use super::model::Model;

#[derive(Clone, Debug)]
pub struct HeightEntry {
    pub id: String,
    pub anchor_id: String,
    pub page: usize,
    pub start_y: i64,
    pub end_y: i64,
    pub height: i64,
    pub measured: bool,
    pub kind: String,
}

#[derive(Clone, Debug)]
pub struct MeasureResult {
    pub measured: i64,
    pub changed: i64,
    pub blocks: usize,
}

pub fn node_height(rect_height: Option<f64>, offset_height: i64) -> i64 {
    let height = match rect_height {
        Some(rect) if rect != 0.0 => rect,
        _ => offset_height as f64,
    };
    if height > 0.0 && height.is_finite() {
        height.round() as i64
    } else {
        0
    }
}

pub fn height_index(model: &Model) -> Vec<HeightEntry> {
    model
        .blocks
        .iter()
        .map(|block| HeightEntry {
            id: block.id.clone(),
            anchor_id: block.anchor_id.clone(),
            page: block.page,
            start_y: block.start_y,
            end_y: block.end_y,
            height: block.height,
            measured: block.measured || block.measured_height > 0,
            kind: block.kind.clone(),
        })
        .collect()
}

pub fn measure_mounted(
    heights: &[(usize, i64)],
    model: &mut Model,
) -> MeasureResult {
    let mut measured = 0i64;
    let mut changed = 0i64;
    for (index, height) in heights {
        if *height <= 0 {
            continue;
        }
        if let Some(block) = model.blocks.get_mut(*index) {
            measured += 1;
            if (*height - block.measured_height).abs() > 1 {
                block.measured_height = *height;
                block.measured = true;
                changed += 1;
            }
        }
    }
    if changed > 0 {
        model.measured = measured > 0;
        model.measured_blocks = measured;
        model.reindex();
    }
    MeasureResult {
        measured,
        changed,
        blocks: model.blocks.len(),
    }
}
