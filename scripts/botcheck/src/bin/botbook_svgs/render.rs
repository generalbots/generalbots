//! Deterministic SVG drawing for BotBook artwork.

use crate::diagrams::{escape, fmt_g};
use crate::tokens;

pub const WIDTH: f64 = 960.0;
const CHROME_H: f64 = 42.0;
const RAIL_W: f64 = 184.0;
pub(crate) const GAP: f64 = 14.0;

pub fn fit(text: &str, width: f64, size: f64) -> (String, f64) {
    let min_size = 9.0;
    let text = text.trim();
    if text.is_empty() {
        return (String::new(), size);
    }
    fn advance(value: &str, point: f64) -> f64 {
        let mut total = 0.0;
        for ch in value.chars() {
            total += point * if (ch as u32) > 0x2000 { 0.92 } else { 0.56 };
        }
        total
    }
    let mut point = size;
    while point > min_size && advance(text, point) > width {
        point -= 0.5;
    }
    if advance(text, point) <= width {
        return (text.to_owned(), point);
    }
    let mut cut: Vec<char> = text.chars().collect();
    while !cut.is_empty() {
        let candidate: String = cut.iter().collect::<String>() + "…";
        if advance(&candidate, point) <= width {
            break;
        }
        cut.pop();
    }
    if cut.is_empty() {
        (String::new(), point)
    } else {
        let base: String = cut.iter().collect();
        (format!("{}…", base.trim_end()), point)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub app_id: String,
    pub title: String,
    pub category: String,
    pub accent: String,
    pub nav: Vec<String>,
    pub columns: Vec<String>,
    pub filters: Vec<String>,
    pub actions: Vec<String>,
    pub regions: Vec<String>,
    pub skeleton_rows: usize,
    pub board: bool,
    pub calendar: bool,
    pub caption: String,
    pub sources: Vec<String>,
}

pub(crate) fn text(
    x: f64,
    y: f64,
    value: &str,
    class: &str,
    anchor: &str,
    size: Option<f64>,
) -> String {
    let extra = match size {
        Some(size) => format!(" font-size=\"{}\"", fmt_g(size)),
        None => String::new(),
    };
    format!(
        "  <text x=\"{}\" y=\"{}\" class=\"{}\" text-anchor=\"{}\"{}>{}</text>\n",
        fmt_g(x),
        fmt_g(y),
        class,
        anchor,
        extra,
        escape(value)
    )
}

pub(crate) fn rect(x: f64, y: f64, w: f64, h: f64, class: &str, rx: f64, extra: &str) -> String {
    format!(
        "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" class=\"{}\"{}/>\n",
        fmt_g(x),
        fmt_g(y),
        fmt_g(w),
        fmt_g(h),
        fmt_g(rx),
        class,
        extra
    )
}

fn header(screen: &Screen) -> String {
    let mut out = rect(0.5, 0.5, WIDTH - 1.0, CHROME_H, "chrome", 6.0, "");
    out.push_str(&format!(
        "  <path d=\"M0.5 {} H{}\" class=\"line\"/>\n",
        fmt_g(CHROME_H),
        fmt_g(WIDTH - 0.5)
    ));
    let (title, size) = fit(&screen.title, 420.0, 16.0);
    out.push_str(&text(20.0, 27.0, &title, "text-title", "start", Some(size)));
    let badge_w = 8.0 + screen.category.chars().count() as f64 * 6.2;
    out.push_str(&rect(
        WIDTH - 132.0 - badge_w,
        13.0,
        badge_w,
        18.0,
        "pill",
        9.0,
        "",
    ));
    out.push_str(&text(
        WIDTH - 128.0 - badge_w,
        26.0,
        &screen.category,
        "text-xs",
        "start",
        None,
    ));
    for index in 0..3 {
        out.push_str(&format!(
            "  <circle cx=\"{}\" cy=\"21\" r=\"4\" class=\"skeleton\"/>\n",
            fmt_g(WIDTH - 28.0 - index as f64 * 14.0)
        ));
    }
    out
}

fn rail(screen: &Screen) -> String {
    if screen.nav.is_empty() {
        return String::new();
    }
    let mut out = rect(
        0.5,
        CHROME_H + 0.5,
        RAIL_W,
        600.0 - CHROME_H - 1.0,
        "frame",
        0.0,
        " stroke=\"none\"",
    );
    out.push_str(&format!(
        "  <path d=\"M{} {} V600\" class=\"line\"/>\n",
        fmt_g(RAIL_W + 0.5),
        fmt_g(CHROME_H)
    ));
    let mut y = CHROME_H + 16.0;
    for (index, item) in screen.nav.iter().enumerate() {
        if index == 0 {
            out.push_str(&rect(8.0, y, RAIL_W - 16.0, 28.0, "accent-soft", 6.0, ""));
            out.push_str(&rect(8.0, y, 3.0, 28.0, "accent", 1.5, ""));
        }
        let (label, size) = fit(item, RAIL_W - 44.0, 12.0);
        out.push_str(&text(
            20.0,
            y + 19.0,
            &label,
            if index == 0 { "accent" } else { "text" },
            "start",
            Some(size),
        ));
        y += 32.0;
    }
    out
}

fn toolbar(screen: &Screen, x0: f64) -> (String, f64) {
    let mut out = String::new();
    let y = CHROME_H + 14.0;
    let width = WIDTH - x0 - GAP;
    if let Some(filter) = screen.filters.first() {
        let (placeholder, size) = fit(filter, 200.0, 12.0);
        out.push_str(&rect(
            x0,
            y,
            240.0,
            30.0,
            "bg",
            6.0,
            " stroke-width=\"1\" style=\"stroke:var(--id-line)\"",
        ));
        out.push_str(&text(
            x0 + 12.0,
            y + 20.0,
            &placeholder,
            "muted",
            "start",
            Some(size),
        ));
    }
    let mut button_x = x0 + width;
    for (index, action) in screen.actions.iter().rev().enumerate() {
        let (label, size) = fit(action, 150.0, 12.0);
        let button_w = size * 0.56 * label.chars().count() as f64 + 26.0;
        let class = if index == 0 { "accent" } else { "bg" };
        let extra = if index == 0 {
            ""
        } else {
            " stroke-width=\"1\" style=\"stroke:var(--id-line)\""
        };
        button_x -= button_w;
        out.push_str(&rect(button_x, y, button_w, 30.0, class, 6.0, extra));
        out.push_str(&text(
            button_x + button_w / 2.0,
            y + 20.0,
            &label,
            if index == 0 { "on-accent" } else { "text" },
            "middle",
            Some(size),
        ));
        button_x -= 8.0;
    }
    (out, y + 30.0 + 14.0)
}

use crate::render_body::{board, calendar_grid, list, table};

pub fn screen_svg(screen: &Screen, height: f64) -> Result<String, String> {
    let x0 = if screen.nav.is_empty() {
        GAP
    } else {
        RAIL_W + GAP
    };
    let (toolbar, content_top) = toolbar(screen, x0);
    let body = if screen.calendar {
        calendar_grid(screen, x0, content_top)
    } else if screen.board {
        board(screen, x0, content_top)
    } else if screen.columns.len() >= 2 {
        table(screen, x0, content_top)
    } else if !screen.regions.is_empty() {
        let mut labels = String::new();
        for (index, region) in screen.regions.iter().take(3).enumerate() {
            let (label, size) = fit(region, 200.0, 12.0);
            labels.push_str(&text(
                x0 + index as f64 * 210.0,
                content_top + 4.0,
                &label,
                "text-sm",
                "start",
                Some(size),
            ));
        }
        labels + &list(screen, x0, content_top + 14.0)
    } else {
        list(screen, x0, content_top)
    };
    let aria = escape(&format!("{} app screen", screen.title));
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">\n{}{}{}{}{}{}{}</svg>\n",
        fmt_g(WIDTH),
        fmt_g(height),
        fmt_g(WIDTH),
        fmt_g(height),
        aria,
        tokens::style_block(&screen.accent)?,
        rect(0.5, 0.5, WIDTH - 1.0, height - 1.0, "bg", 6.0, ""),
        rect(0.5, 0.5, WIDTH - 1.0, height - 1.0, "line", 6.0, ""),
        header(screen),
        rail(screen),
        toolbar,
        body
    ))
}

pub fn screen_svg_default(screen: &Screen) -> Result<String, String> {
    screen_svg(screen, 600.0)
}