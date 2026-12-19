pub const BOARD_W: i64 = 900;
pub const CARD_W: i64 = 220;
pub const CARD_H: i64 = 140;
const PAD: i64 = 16;
const GAP: i64 = 12;
const MAX_ROWS: i64 = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredNote {
    pub text: String,
    pub color: String,
    pub ts: i64,
    pub x: Option<i64>,
    pub y: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub key: String,
    pub ts: i64,
    pub z: i64,
    pub x: i64,
    pub y: i64,
    pub position: &'static str,
    pub editor_focused: bool,
    pub editor_scrolled: bool,
}

impl Card {
    pub fn style_left(&self) -> String {
        format!("{}px", self.x)
    }

    pub fn style_top(&self) -> String {
        format!("{}px", self.y)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

pub fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn is_finite_coord(value: Option<i64>) -> bool {
    value.is_some()
}

fn find_slot(occupied: &[Rect], width: i64) -> (i64, i64) {
    let columns = if width <= 0 {
        1
    } else {
        ((width - PAD * 2 + GAP) / (CARD_W + GAP)).max(1)
    };
    for row in 0..MAX_ROWS {
        for col in 0..columns {
            let mut x = PAD + col * (CARD_W + GAP);
            let y = PAD + row * (CARD_H + GAP);
            if width > 0 && x + CARD_W > width {
                x = PAD.max(width - PAD - CARD_W);
            }
            let candidate = Rect {
                x,
                y,
                w: CARD_W,
                h: CARD_H,
            };
            let blocked = occupied
                .iter()
                .any(|box_rect| overlaps(candidate, *box_rect));
            if !blocked {
                return (x, y);
            }
        }
    }
    let bottom = occupied
        .iter()
        .fold(0i64, |max_bottom, box_rect| {
            max_bottom.max(box_rect.y + box_rect.h)
        });
    (PAD, bottom + GAP)
}

pub struct BoardModel {
    stored: Vec<StoredNote>,
    pub cards: Vec<Card>,
    pub board_position: &'static str,
    pub board_min_height: i64,
    pub html_has_absolute: bool,
    pub list_view: bool,
    pending_focus: Option<String>,
    now: i64,
}

impl BoardModel {
    pub fn new(seed: Vec<StoredNote>) -> Self {
        let mut model = Self {
            stored: seed,
            cards: Vec::new(),
            board_position: "",
            board_min_height: 0,
            html_has_absolute: false,
            list_view: false,
            pending_focus: None,
            now: 1_700_000_004_000,
        };
        model.render();
        model
    }

    fn layout_positions(&self) -> (Vec<(String, i64, i64)>, i64) {
        let mut positions: Vec<(String, i64, i64)> = Vec::new();
        let mut occupied: Vec<Rect> = Vec::new();
        let mut bottom = 0i64;
        for note in &self.stored {
            if !is_finite_coord(note.x) || !is_finite_coord(note.y) {
                continue;
            }
            let x = note.x.map_or(0, |value| value.max(0));
            let y = note.y.map_or(0, |value| value.max(0));
            positions.push((note.ts.to_string(), x, y));
            occupied.push(Rect {
                x,
                y,
                w: CARD_W,
                h: CARD_H,
            });
            bottom = bottom.max(y + CARD_H);
        }
        for note in &self.stored {
            if is_finite_coord(note.x) && is_finite_coord(note.y) {
                continue;
            }
            let slot = find_slot(&occupied, BOARD_W);
            positions.push((note.ts.to_string(), slot.0, slot.1));
            occupied.push(Rect {
                x: slot.0,
                y: slot.1,
                w: CARD_W,
                h: CARD_H,
            });
            bottom = bottom.max(slot.1 + CARD_H);
        }
        (positions, 600.max(bottom + PAD))
    }

    pub fn render(&mut self) {
        if self.list_view {
            self.board_position = "";
            self.board_min_height = 0;
            self.html_has_absolute = false;
            self.cards = self
                .stored
                .iter()
                .map(|note| Card {
                    key: note.ts.to_string(),
                    ts: note.ts,
                    z: 0,
                    x: 0,
                    y: 0,
                    position: "",
                    editor_focused: false,
                    editor_scrolled: false,
                })
                .collect();
            self.pending_focus = None;
            return;
        }
        let (positions, height) = self.layout_positions();
        let total = self.stored.len();
        self.board_position = "relative";
        self.board_min_height = height;
        self.html_has_absolute = !self.stored.is_empty();
        let focus = self.pending_focus.take();
        self.cards = Vec::new();
        for (rank, note) in self.stored.iter().enumerate() {
            let key = note.ts.to_string();
            let slot = match positions.iter().find(|entry| entry.0 == key) {
                Some(entry) => (entry.1, entry.2),
                None => (PAD, PAD),
            };
            let focused = match &focus {
                Some(target) => target == &key,
                None => false,
            };
            self.cards.push(Card {
                key,
                ts: note.ts,
                z: 10 + (total as i64 - rank as i64),
                x: slot.0,
                y: slot.1,
                position: "absolute",
                editor_focused: focused,
                editor_scrolled: focused,
            });
        }
    }

    fn free_slot(&self) -> Option<(i64, i64)> {
        if self.list_view {
            return None;
        }
        let occupied: Vec<Rect> = self
            .cards
            .iter()
            .map(|card| Rect {
                x: card.x,
                y: card.y,
                w: CARD_W,
                h: CARD_H,
            })
            .collect();
        Some(find_slot(&occupied, BOARD_W))
    }

    pub fn add(&mut self, text: &str) -> i64 {
        let slot = self.free_slot();
        let mut newest = 0i64;
        for note in &self.stored {
            if note.ts > newest {
                newest = note.ts;
            }
        }
        let ts = self.now.max(newest + 1);
        self.now = ts + 1;
        let (x, y) = match slot {
            Some(value) => (Some(value.0), Some(value.1)),
            None => (None, None),
        };
        self.stored.insert(
            0,
            StoredNote {
                text: text.to_string(),
                color: "#fef3c7".to_string(),
                ts,
                x,
                y,
            },
        );
        self.pending_focus = Some(ts.to_string());
        self.render();
        ts
    }

    pub fn record(&self) -> Vec<StoredNote> {
        self.stored.clone()
    }
}

pub fn seed_fixture() -> Vec<StoredNote> {
    vec![
        StoredNote {
            text: "gamma".to_string(),
            color: "#d9f99d".to_string(),
            ts: 1_700_000_003_000,
            x: None,
            y: None,
        },
        StoredNote {
            text: "beta".to_string(),
            color: "#bfdbfe".to_string(),
            ts: 1_700_000_002_000,
            x: Some(16),
            y: Some(16),
        },
        StoredNote {
            text: "alpha".to_string(),
            color: "#fef3c7".to_string(),
            ts: 1_700_000_001_000,
            x: Some(16),
            y: Some(16),
        },
    ]
}

pub fn find_card(cards: &[Card], key: i64) -> Option<&Card> {
    let key = key.to_string();
    cards.iter().find(|card| card.key == key)
}

pub fn card_rect(card: &Card) -> Rect {
    Rect {
        x: card.x,
        y: card.y,
        w: CARD_W,
        h: CARD_H,
    }
}
