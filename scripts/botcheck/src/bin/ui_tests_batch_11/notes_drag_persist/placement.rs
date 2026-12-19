fn columns(width: f64) -> i32 {
    if width == 0.0 {
        return 1;
    }
    (((width - PAD * 2.0 + GAP) / (CARD_W + GAP)).floor() as i32).max(1)
}

fn find_slot(bounds: (f64, f64), occupied: &[Boxt], size: (f64, f64)) -> (f64, f64) {
    let (width, _) = bounds;
    let cols = columns(width);
    for row in 0..MAX_ROWS {
        for col in 0..cols {
            let mut x = PAD + f64::from(col) * (size.0 + GAP);
            let y = PAD + f64::from(row) * (size.1 + GAP);
            if width != 0.0 && x + size.0 > width {
                x = PAD.max(width - PAD - size.0);
            }
            let candidate = Boxt {
                x,
                y,
                w: size.0,
                h: size.1,
            };
            if !occupied.iter().any(|box_| overlaps(&candidate, box_)) {
                return (x, y);
            }
        }
    }
    let bottom = occupied
        .iter()
        .map(|box_| box_.y + box_.h)
        .fold(0.0_f64, f64::max);
    (PAD, round(bottom + GAP))
}

fn card_rects(cards: &[Card]) -> Vec<(String, Boxt)> {
    let mut rects = Vec::new();
    for card in cards {
        let box_ = card.rect();
        if box_.w == 0.0 || box_.h == 0.0 {
            continue;
        }
        rects.push((card.key.clone(), box_));
    }
    rects
}

pub struct Layout {
    pub positions: BTreeMap<String, (f64, f64)>,
    pub height: f64,
}

pub fn layout(board: &Board, cards: &[Card], notes: &[Note]) -> Layout {
    let bounds = board.bounds();
    let measured: HashMap<String, Boxt> = card_rects(cards).into_iter().collect();
    let mut positions = BTreeMap::new();
    let mut occupied: Vec<Boxt> = Vec::new();
    let mut bottom = 0.0_f64;
    for note in notes {
        if !note.has_coords() {
            continue;
        }
        let key = note.key();
        let x = round(note.x.unwrap_or(0.0));
        let y = round(note.y.unwrap_or(0.0));
        let height = measured
            .get(&key)
            .filter(|box_| box_.h >= CARD_H / 2.0)
            .map(|box_| box_.h)
            .unwrap_or(CARD_H);
        positions.insert(key, (x, y));
        occupied.push(Boxt {
            x,
            y,
            w: CARD_W,
            h: height,
        });
        bottom = bottom.max(y + height);
    }
    for note in notes {
        if note.has_coords() {
            continue;
        }
        let key = note.key();
        let slot = find_slot(bounds, &occupied, (CARD_W, CARD_H));
        let height = measured
            .get(&key)
            .filter(|box_| box_.h >= CARD_H / 2.0)
            .map(|box_| box_.h)
            .unwrap_or(CARD_H);
        positions.insert(key, slot);
        occupied.push(Boxt {
            x: slot.0,
            y: slot.1,
            w: CARD_W,
            h: height,
        });
        bottom = bottom.max(slot.1 + height);
    }
    Layout {
        positions,
        height: 600.0_f64.max(bottom + PAD),
    }
}

fn free_slot(
    board: &Board,
    cards: &[Card],
    notes: &[Note],
    skip_key: Option<&str>,
) -> Option<(f64, f64)> {
    let bounds = board.bounds();
    let mut rects = card_rects(cards);
    let on_screen: HashSet<String> = rects.iter().map(|(key, _)| key.clone()).collect();
    for note in notes {
        if !note.has_coords() {
            continue;
        }
        let key = note.key();
        if on_screen.contains(&key) {
            continue;
        }
        rects.push((
            key,
            Boxt {
                x: round(note.x.unwrap_or(0.0)),
                y: round(note.y.unwrap_or(0.0)),
                w: CARD_W,
                h: CARD_H,
            },
        ));
    }
    let occupied: Vec<Boxt> = rects
        .into_iter()
        .filter(|(key, _)| match skip_key {
            Some(skip) => key.as_str() != skip,
            None => true,
        })
        .map(|(_, box_)| box_)
        .collect();
    Some(find_slot(bounds, &occupied, (CARD_W, CARD_H)))
}

#[derive(Clone, Debug)]
struct SnapAxis {
    value: f64,
    at: Option<f64>,
    delta: Option<f64>,
}

fn closest(start: f64, size: f64, targets: &[(f64, f64)]) -> SnapAxis {
    let mut best = SnapAxis {
        value: start,
        at: None,
        delta: None,
    };
    let mut consider = |position: f64, line: f64, best: &mut SnapAxis| {
        let delta = line - position;
        if delta.abs() > THRESHOLD {
            return;
        }
        let replace = match best.delta {
            None => true,
            Some(current) => delta.abs() < current.abs(),
        };
        if replace {
            best.delta = Some(delta);
            best.at = Some(line);
            best.value = start + delta;
        }
    };
    let grid = js_round(start / GRID) * GRID;
    consider(start, grid, &mut best);
    for (target_start, target_size) in targets {
        consider(start, *target_start, &mut best);
        consider(
            start + size / 2.0,
            target_start + target_size / 2.0,
            &mut best,
        );
        consider(start + size, target_start + target_size, &mut best);
    }
    best
}

pub fn snap_for(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    targets: &[Boxt],
    board: Option<(f64, f64)>,
) -> (f64, f64, Option<f64>, Option<f64>) {
    let mut horizontal: Vec<(f64, f64)> = targets.iter().map(|box_| (box_.x, box_.w)).collect();
    let mut vertical: Vec<(f64, f64)> = targets.iter().map(|box_| (box_.y, box_.h)).collect();
    if let Some((board_w, board_h)) = board {
        horizontal.push((0.0, board_w));
        vertical.push((0.0, board_h));
    }
    let snapped_x = closest(x, width, &horizontal);
    let snapped_y = closest(y, height, &vertical);
    (
        clamp(snapped_x.value),
        clamp(snapped_y.value),
        snapped_x.delta.map(|_| snapped_x.at.unwrap_or(0.0)),
        snapped_y.delta.map(|_| snapped_y.at.unwrap_or(0.0)),
    )
}

