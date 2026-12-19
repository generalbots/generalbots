use super::Env;
use serde_json::Value;
use std::collections::BTreeMap;

fn overlaps(a: (i64, i64, i64, i64), b: (i64, i64, i64, i64)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn find_slot(width: i64, occupied: &[(i64, i64, i64, i64)]) -> (i64, i64) {
    let cols = if width == 0 {
        1
    } else {
        let computed = (width - 32 + 12) / (220 + 12);
        if computed > 1 { computed } else { 1 }
    };
    for row in 0..60 {
        for col in 0..cols {
            let mut x = 16 + col * (220 + 12);
            let y = 16 + row * (140 + 12);
            if width > 0 && x + 220 > width {
                x = width - 16 - 220;
                if x < 16 {
                    x = 16;
                }
            }
            let candidate = (x, y, 220, 140);
            if !occupied.iter().any(|box_rect| overlaps(candidate, *box_rect)) {
                return (x, y);
            }
        }
    }
    let mut bottom = 0i64;
    for box_rect in occupied {
        let value = box_rect.1 + box_rect.3;
        if value > bottom {
            bottom = value;
        }
    }
    (16, bottom + 12)
}

pub fn placement_assign(notes: &[Value]) -> BTreeMap<String, (i64, i64)> {
    let mut positions = BTreeMap::new();
    let mut occupied = Vec::new();
    for note in notes {
        let x = note.get("x").and_then(Value::as_i64);
        let y = note.get("y").and_then(Value::as_i64);
        if let (Some(x), Some(y)) = (x, y) {
            positions.insert(Env::key_of(note), (x, y));
            occupied.push((x, y, 220, 140));
        }
    }
    for note in notes {
        let has_coords = note.get("x").and_then(Value::as_i64).is_some()
            && note.get("y").and_then(Value::as_i64).is_some();
        if has_coords {
            continue;
        }
        let slot = find_slot(1200, &occupied);
        positions.insert(Env::key_of(note), slot);
        occupied.push((slot.0, slot.1, 220, 140));
    }
    positions
}
