use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default)]
struct Viewport {
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    right: f64,
    bottom: f64,
}

fn rect_of(left: f64, top: f64, width: f64, height: f64) -> Rect {
    Rect {
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
    }
}

#[derive(Clone, Default)]
struct Style {
    left: String,
    top: String,
    width: String,
    height: String,
    max_width: String,
    max_height: String,
}

fn px(value: f64) -> String {
    format!("{value}px")
}

fn parser(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex {pattern}: {error}");
            loop {}
        }
    }
}

fn term(expression: &str, viewport: Viewport) -> Option<f64> {
    let mut expr = expression.trim().to_string();
    if let Some(inner) = expr.strip_prefix("calc(").and_then(|rest| rest.strip_suffix(')')) {
        expr = inner.trim().to_string();
    }
    let subtraction = parser(r"^([\d.]+)(vw|vh)\s*-\s*([\d.]+)px$");
    if let Some(capture) = subtraction.captures(&expr) {
        let amount: f64 = capture.get(1)?.as_str().parse().ok()?;
        let unit = capture.get(2)?.as_str();
        let offset: f64 = capture.get(3)?.as_str().parse().ok()?;
        let base = if unit == "vw" { viewport.width } else { viewport.height };
        return Some(amount * base / 100.0 - offset);
    }
    let pixels = parser(r"^([\d.]+)px$");
    pixels
        .captures(&expr)
        .and_then(|capture| capture.get(1))
        .and_then(|value| value.as_str().parse().ok())
}

fn css_length(value: &str, viewport: Viewport) -> Option<f64> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let minimum = parser(r"^min\((.*)\)$");
    if let Some(capture) = minimum.captures(text) {
        let inner = capture.get(1)?.as_str();
        let mut values = Vec::new();
        for item in inner.split(',') {
            values.push(term(item, viewport)?);
        }
        return values.into_iter().reduce(|left, right| left.min(right));
    }
    term(text, viewport)
}

fn layout_size(style: &Style, viewport: Viewport) -> (f64, f64) {
    let mut width = css_length(&style.width, viewport)
        .unwrap_or_else(|| (viewport.width * 0.74).clamp(360.0, 1120.0));
    let mut height = css_length(&style.height, viewport)
        .unwrap_or_else(|| (viewport.height * 0.64).clamp(320.0, 760.0));
    width = width.min(viewport.width - 24.0).max(320.0);
    height = height.min(viewport.height - 54.0).max(240.0);
    if let Some(max_width) = css_length(&style.max_width, viewport) {
        width = width.min(max_width);
    }
    if let Some(max_height) = css_length(&style.max_height, viewport) {
        height = height.min(max_height);
    }
    (width, height)
}

#[derive(Clone, Copy, Default)]
struct Workspace {
    rect: Rect,
    client_left: f64,
    client_top: f64,
    client_width: f64,
    client_height: f64,
}

#[derive(Clone)]
struct Window {
    style: Style,
    sheet: bool,
    maximized_target: bool,
}

struct Bounds {
    margin: f64,
    width: f64,
    height: f64,
    top: f64,
    bottom: f64,
    snap_left: f64,
    snap_top: f64,
    snap_width: f64,
    snap_height: f64,
}

struct Env {
    viewport: Viewport,
    workspace: Workspace,
    has_taskbar: bool,
    windows: BTreeMap<String, Window>,
    open_order: Vec<String>,
    animating: bool,
}

impl Env {
    fn new(viewport: Viewport, workspace: Workspace, has_taskbar: bool) -> Self {
        Self {
            viewport,
            workspace,
            has_taskbar,
            windows: BTreeMap::new(),
            open_order: Vec::new(),
            animating: false,
        }
    }

    fn viewport_bounds(&self) -> Bounds {
        let margin = 8.0;
        let vw = self.viewport.width.max(160.0);
        let vh = self.viewport.height;
        let ws = self.workspace;
        let left = ws.rect.left + ws.client_left;
        let top = ws.rect.top + ws.client_top;
        let mut right = (left + ws.client_width).min(vw);
        let mut bottom = (top + ws.client_height).min(vh);
        if self.has_taskbar {
            let taskbar_top = ws.rect.bottom - 29.0;
            if taskbar_top > 0.0 {
                bottom = bottom.min(taskbar_top);
            }
        }
        let visible_top = top.max(0.0);
        let visible_left = left.max(0.0);
        if right < left {
            right = left;
        }
        let width = (right - left).max(0.0);
        let height = (bottom - visible_top - margin * 2.0).max(120.0);
        Bounds {
            margin,
            width,
            height,
            top: margin,
            bottom: margin + height,
            snap_left: visible_left - left,
            snap_top: visible_top - top,
            snap_width: (right - visible_left).max(0.0),
            snap_height: (bottom - visible_top).max(0.0),
        }
    }

    fn layout_rect(&self, style: &Style) -> Rect {
        let (width, height) = layout_size(style, self.viewport);
        let origin_left = self.workspace.rect.left + self.workspace.client_left;
        let origin_top = self.workspace.rect.top + self.workspace.client_top;
        let left = parse_px(&style.left).unwrap_or(0.0);
        let top = parse_px(&style.top).unwrap_or(0.0);
        rect_of(origin_left + left, origin_top + top, width, height)
    }

    fn animated_rect(&self, style: &Style) -> Rect {
        let (width, height) = layout_size(style, self.viewport);
        let scale = 0.98;
        let origin_left = self.workspace.rect.left + self.workspace.client_left;
        let origin_top = self.workspace.rect.top + self.workspace.client_top;
        let left = parse_px(&style.left).unwrap_or(0.0);
        let top = parse_px(&style.top).unwrap_or(0.0);
        rect_of(
            origin_left + left + (width - width * scale) / 2.0,
            origin_top + top + 6.0 + (height - height * scale) / 2.0,
            width * scale,
            height * scale,
        )
    }

    fn rect_for(&self, id: &str) -> Rect {
        let key = id.strip_prefix("window-").unwrap_or(id);
        let Some(window) = self.windows.get(key) else {
            return rect_of(0.0, 0.0, 0.0, 0.0);
        };
        if self.animating {
            self.animated_rect(&window.style)
        } else {
            self.layout_rect(&window.style)
        }
    }

    fn default_size(id: &str) -> Option<(f64, f64)> {
        match id {
            "chat" => Some((1080.0, 800.0)),
            "timer" => Some((360.0, 300.0)),
            "timeclock" => Some((400.0, 320.0)),
            "calculator" => Some((380.0, 560.0)),
            "clock" => Some((360.0, 300.0)),
            "notepad" => Some((420.0, 320.0)),
            "settings" | "admin" => Some((1000.0, 720.0)),
            "preview" => Some((780.0, 640.0)),
            "drive" => Some((1180.0, 780.0)),
            "xrm" => Some((1240.0, 820.0)),
            "mail" => Some((1280.0, 800.0)),
            "docs" => Some((1180.0, 800.0)),
            "sheet" => Some((1260.0, 840.0)),
            _ => None,
        }
    }

    fn open(&mut self, id: &str, opts: WindowOptions) {
        let mut window = Window {
            style: Style::default(),
            sheet: false,
            maximized_target: false,
        };
        self.open_order.push(id.to_string());
        let w_rect = self.workspace.rect;
        let ten_pct = (w_rect.height * 0.10).round().max(60.0);
        let top_base = ten_pct;
        let left_base = 180.0;
        let offset = (self.open_order.len() as f64 * 28.0) % 140.0;
        let (default_top, default_left) = if id == "chat" { (24.0, 24.0) } else { (top_base + offset, left_base + offset) };
        let top = opts.top.unwrap_or(default_top);
        let left = opts.left.unwrap_or(default_left);
        window.style.top = px(top);
        window.style.left = px(left);

        let ws_width = self
            .workspace
            .client_width
            .max(160.0)
            .round();
        let ws_height = self
            .workspace
            .client_height
            .max(120.0)
            .round();
        let max_width = (ws_width - 16.0).max(160.0);
        let max_height = (ws_height - 16.0).max(120.0);
        let default_size = Self::default_size(id);
        let want_width = opts.width.or_else(|| default_size.map(|size| size.0));
        let want_height = opts.height.or_else(|| default_size.map(|size| size.1));
        if let Some(width) = want_width {
            window.style.width = px(width.min(max_width));
        }
        if let Some(height) = want_height {
            window.style.height = px(height.min(max_height));
        }
        self.windows.insert(id.to_string(), window);
        self.clamp_window(id);
    }

    fn clamp_window(&mut self, id: &str) {
        let bounds = self.viewport_bounds();
        let Some(window) = self.windows.get_mut(id) else {
            return;
        };
        if window.maximized_target {
            return;
        }
        if self.viewport.width < 768.0 {
            window.sheet = true;
            let sheet_width = (bounds.width - bounds.margin * 2.0).max(160.0);
            let sheet_height = bounds.height.floor();
            window.style.left = px(bounds.margin);
            window.style.top = px(bounds.top);
            window.style.width = px(sheet_width);
            window.style.height = px(sheet_height);
            window.style.max_width = px(sheet_width);
            window.style.max_height = px(sheet_height);
            return;
        }
        window.sheet = false;
        window.style.max_width.clear();
        window.style.max_height.clear();
        let (layout_w, layout_h) = layout_size(&window.style, self.viewport);
        let avail_w = (bounds.width - bounds.margin * 2.0).max(160.0);
        let clamp_h = if layout_h > bounds.height { Some(bounds.height.floor()) } else { None };
        let clamp_w = if layout_w > avail_w { Some(avail_w.floor()) } else { None };
        let final_h = clamp_h.unwrap_or(layout_h);
        let final_w = clamp_w.unwrap_or(layout_w);
        let cur_top = parse_px(&window.style.top).unwrap_or(0.0);
        let cur_left = parse_px(&window.style.left).unwrap_or(0.0);
        let mut target_left = cur_left;
        let mut target_top = cur_top;
        if cur_left < bounds.margin {
            target_left = bounds.margin;
        }
        if cur_left + final_w > bounds.width - bounds.margin {
            target_left = bounds.width - bounds.margin - final_w;
        }
        if cur_top < bounds.margin {
            target_top = bounds.margin;
        }
        if cur_top + final_h > bounds.margin + bounds.height {
            target_top = bounds.margin + bounds.height - final_h;
        }
        target_left = target_left.max(bounds.margin);
        target_top = target_top.max(bounds.margin);
        if let Some(height) = clamp_h {
            window.style.height = px(height);
            window.style.max_height = px(height);
        }
        if let Some(width) = clamp_w {
            window.style.width = px(width);
            window.style.max_width = px(width);
        }
        window.style.top = px(target_top.max(bounds.margin));
        window.style.left = px(target_left.max(bounds.margin));
    }

    fn maximize_chat(&mut self) {
        self.open("chat", WindowOptions::default());
        if let Some(chat) = self.windows.get_mut("chat") {
            chat.maximized_target = true;
            chat.style.left = "0".to_string();
            chat.style.top = "0".to_string();
            chat.style.width = "100%".to_string();
            chat.style.height = "100%".to_string();
        }
    }

    fn snap_right(&mut self, id: &str) {
        let bounds = self.viewport_bounds();
        let gutter = 4.0;
        let width = bounds.snap_width.floor();
        let height = bounds.snap_height.floor();
        let x1 = (0.5 * width).round() + gutter;
        let x2 = width.round() - gutter;
        let y1 = gutter;
        let y2 = height.round() - gutter;
        let w = (x2 - x1).max(320.0);
        let h = (y2 - y1).max(240.0);
        let left = bounds.snap_left + (x2 - w);
        let top = bounds.snap_top + y1;
        if let Some(window) = self.windows.get_mut(id) {
            window.style.left = px(left);
            window.style.top = px(top);
            window.style.width = px(w);
            window.style.height = px(h);
            window.style.max_width.clear();
            window.style.max_height.clear();
        }
    }
}

fn parse_px(value: &str) -> Option<f64> {
    value.trim().strip_suffix("px")?.parse().ok()
}

#[derive(Default)]
struct WindowOptions {
    left: Option<f64>,
    top: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
}


#[cfg(test)]
#[path = "window_geometry_tests.rs"]
mod tests;
