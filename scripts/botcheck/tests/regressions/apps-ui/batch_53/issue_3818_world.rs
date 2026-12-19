use std::collections::BTreeSet;

pub const ROW: f64 = 44.0;
pub const PAD: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    pub fn centre(&self) -> (f64, f64) {
        ((self.left + self.right) / 2.0, (self.top + self.bottom) / 2.0)
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelGeometry {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub max_height: f64,
}

/// Mirrors `position()` in 06_recipient_suggest.js: clamps to the composer
/// dialog frame and to the visual viewport (keyboard), caps height at 280px,
/// and flips above the field when the space below is under 88px.
pub fn position_panel(
    input: Rect,
    dialog: Rect,
    viewport_width: f64,
    viewport_height: f64,
    visual_height: Option<f64>,
    visual_offset_top: f64,
) -> PanelGeometry {
    let mut vh = viewport_height;
    if let Some(height) = visual_height {
        if height > 0.0 {
            vh = vh.min(visual_offset_top + height);
        }
    }
    let left_edge = 8.0f64.max(if dialog.left != 0.0 {
        dialog.left + 8.0
    } else {
        8.0
    });
    let right_edge = (viewport_width - 8.0).min(if dialog.right != 0.0 {
        dialog.right - 8.0
    } else {
        viewport_width - 8.0
    });
    let width = input
        .width()
        .max(240.0)
        .min(200.0f64.max(right_edge - left_edge));
    let mut top = input.bottom + 4.0;
    let bottom_edge = if dialog.bottom != 0.0 {
        (vh - 8.0).min(dialog.bottom - 8.0)
    } else {
        vh - 8.0
    };
    let space_below = bottom_edge - top;
    let mut max_height = 280.0f64.min(88.0f64.max(space_below));
    if space_below < 88.0 && input.top > vh / 2.0 {
        max_height = 280.0f64.min(88.0f64.max(input.top - 12.0));
        top = 8.0f64.max(input.top - max_height - 4.0);
    }
    let left = left_edge
        .max(input.left)
        .min(left_edge.max(right_edge - width));
    PanelGeometry {
        left,
        top,
        width,
        max_height,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub email: String,
    pub name: String,
}

impl Suggestion {
    pub fn new(email: &str, name: &str) -> Self {
        Self {
            email: email.to_string(),
            name: name.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenPanel {
    pub geometry: PanelGeometry,
    pub panel_rect: Rect,
    pub row_rects: Vec<Rect>,
}

/// In-memory model of the phone composer world from
/// `issue_3818_mail_suggest_world.js`.
pub struct SuggestWorld {
    pub width: f64,
    pub height: f64,
    pub visual_height: Option<f64>,
    pub dialog: Rect,
    pub to: Rect,
    pub status: Rect,
    pub cc: Rect,
    pub subject: Rect,
    pub body: Rect,
    pub field: String,
    pub panel_open: bool,
    pub expanded: BTreeSet<String>,
    pub suggestions: Vec<Suggestion>,
    pub panel: Option<OpenPanel>,
    pub selected: Vec<(String, String)>,
    pub input_values: [String; 2],
    pub active: String,
    pub status_text: String,
    pub pending_requests: usize,
}

impl SuggestWorld {
    pub fn new(width: f64, height: f64) -> Self {
        let mut world = Self {
            width,
            height,
            visual_height: None,
            dialog: Rect::new(0.0, 0.0, 0.0, 0.0),
            to: Rect::new(0.0, 0.0, 0.0, 0.0),
            status: Rect::new(0.0, 0.0, 0.0, 0.0),
            cc: Rect::new(0.0, 0.0, 0.0, 0.0),
            subject: Rect::new(0.0, 0.0, 0.0, 0.0),
            body: Rect::new(0.0, 0.0, 0.0, 0.0),
            field: "to".to_string(),
            panel_open: false,
            expanded: BTreeSet::new(),
            suggestions: Vec::new(),
            panel: None,
            selected: Vec::new(),
            input_values: [String::new(), String::new()],
            active: "to".to_string(),
            status_text: String::new(),
            pending_requests: 0,
        };
        world.layout();
        world
    }

    pub fn layout(&mut self) {
        let w = self.width;
        let h = self.height;
        self.dialog = Rect::new(8.0, 8.0, w - 8.0, h - 8.0);
        let to_field = Rect::new(16.0, 186.0, w - 16.0, 246.0);
        self.to = Rect::new(26.0, 194.0, 26.0 + (w - 47.0), 242.0);
        self.status = Rect::new(8.0, 250.0, w - 8.0, 298.0);
        let cc_field = Rect::new(16.0, 302.0, w - 16.0, 362.0);
        self.cc = Rect::new(26.0, 310.0, 26.0 + (w - 47.0), 358.0);
        self.subject = Rect::new(26.0, 366.0, 26.0 + (w - 47.0), 410.0);
        self.body = Rect::new(8.0, 150.0, w - 8.0, h - 8.0);
        let _ = (to_field, cc_field);
    }

    pub fn resize(&mut self, width: f64, height: f64) {
        self.width = width;
        self.height = height;
        self.layout();
    }

    fn field_rect(&self, field: &str) -> Rect {
        if field == "cc" {
            self.cc
        } else {
            self.to
        }
    }

    pub fn query(&mut self, field: &str, value: &str) {
        self.field = field.to_string();
        self.active = field.to_string();
        if field == "cc" {
            self.input_values[1] = value.to_string();
        } else {
            self.input_values[0] = value.to_string();
        }
        if field == "bcc" {
            return;
        }
        if value.chars().count() < 2 {
            self.close_panel();
            return;
        }
        self.pending_requests += 1;
    }

    pub fn answer(&mut self, rows: &[Suggestion], current: bool) {
        if self.pending_requests > 0 {
            self.pending_requests -= 1;
        }
        if !current {
            return;
        }
        if rows.is_empty() {
            self.close_panel();
            return;
        }
        self.suggestions = rows.to_vec();
        self.rebuild_panel();
        self.panel_open = true;
        let field = self.field.clone();
        self.expanded.insert(field);
    }

    fn rebuild_panel(&mut self) {
        let field = self.field.clone();
        let input = self.field_rect(&field);
        let geometry = position_panel(
            input,
            self.dialog,
            self.width,
            self.height,
            self.visual_height,
            0.0,
        );
        let content = PAD * 2.0 + self.suggestions.len() as f64 * ROW;
        let panel_rect = Rect::new(
            geometry.left,
            geometry.top,
            geometry.left + geometry.width,
            geometry.top + content.min(geometry.max_height),
        );
        let row_rects = (0..self.suggestions.len())
            .map(|index| {
                Rect::new(
                    geometry.left + PAD,
                    geometry.top + PAD + index as f64 * ROW,
                    geometry.left + geometry.width - PAD,
                    geometry.top + PAD + (index as f64 + 1.0) * ROW,
                )
            })
            .collect();
        self.panel = Some(OpenPanel {
            geometry,
            panel_rect,
            row_rects,
        });
    }

    pub fn reposition(&mut self) {
        if self.panel_open {
            self.rebuild_panel();
        }
    }

    pub fn close_panel(&mut self) {
        self.panel_open = false;
        self.panel = None;
        self.suggestions.clear();
        if !self.field.is_empty() {
            self.expanded.remove(&self.field);
        }
    }

    pub fn hit_id(&self, x: f64, y: f64) -> String {
        if self.panel_open {
            if let Some(open) = &self.panel {
                for (index, rect) in open.row_rects.iter().enumerate() {
                    if rect.contains(x, y) && open.panel_rect.contains(x, y) {
                        return format!("row-{index}");
                    }
                }
                if open.panel_rect.contains(x, y) {
                    return "panel".to_string();
                }
            }
        }
        if self.status.contains(x, y) {
            return "status".to_string();
        }
        if self.subject.contains(x, y) {
            return "subject".to_string();
        }
        if self.to.contains(x, y) {
            return "to".to_string();
        }
        if self.cc.contains(x, y) {
            return "cc".to_string();
        }
        if self.body.contains(x, y) {
            return "body".to_string();
        }
        "none".to_string()
    }

    fn pick(&mut self, index: usize) {
        let Some(row) = self.suggestions.get(index).cloned() else {
            return;
        };
        if self.field == "bcc" {
            return;
        }
        let field = self.field.clone();
        self.selected.push((field.clone(), row.email));
        if field == "cc" {
            self.input_values[1].clear();
        } else {
            self.input_values[0].clear();
        }
        self.status_text = format!("{} recipients selected", self.selected.len());
        self.active = field;
        self.close_panel();
    }

    /// Taps the centre of a row: selects exactly one address when visible.
    pub fn tap_row(&mut self, index: usize) -> bool {
        let Some(open) = &self.panel else {
            return false;
        };
        let Some(rect) = open.row_rects.get(index).copied() else {
            return false;
        };
        let (x, y) = rect.centre();
        if self.hit_id(x, y) != format!("row-{index}") {
            return false;
        }
        self.pick(index);
        true
    }

    pub fn tap_point(&mut self, x: f64, y: f64) -> bool {
        let hit = self.hit_id(x, y);
        if let Some(index) = hit.strip_prefix("row-") {
            if let Ok(index) = index.parse::<usize>() {
                self.pick(index);
                return true;
            }
        }
        if hit != "status" && hit != "subject" && hit != "to" && hit != "cc" && hit != "body" {
            if self.panel_open {
                self.close_panel();
            }
        } else if self.panel_open {
            self.close_panel();
        }
        false
    }

    pub fn press_escape(&mut self) {
        self.close_panel();
    }
}
