//! Skeleton, table, list, board and calendar bodies.

use crate::diagrams::fmt_g;
use crate::render::{fit, rect, text, Screen, GAP, WIDTH};

const ROW_H: f64 = 42.0;
const SKELETON: [f64; 10] = [0.62, 0.78, 0.45, 0.86, 0.54, 0.7, 0.38, 0.9, 0.58, 0.74];

fn skeleton(x: f64, y: f64, width: f64, index: usize, soft: bool) -> String {
    let fraction = SKELETON[index % SKELETON.len()];
    rect(
        x,
        y,
        (width * fraction).max(12.0),
        8.0,
        if soft { "skeleton-soft" } else { "skeleton" },
        4.0,
        "",
    )
}

pub(crate) fn table(screen: &Screen, x0: f64, top: f64) -> String {
    let mut out = String::new();
    let width = WIDTH - x0 - GAP;
    let count = if screen.columns.len().min(6) == 0 {
        3
    } else {
        screen.columns.len().min(6)
    };
    let cell = width / count as f64;
    let header_y = top + 4.0;
    if !screen.columns.is_empty() {
        for (index, column) in screen.columns.iter().take(count).enumerate() {
            let (label, size) = fit(column, cell - 16.0, 10.0);
            out.push_str(&text(
                x0 + index as f64 * cell + 4.0,
                header_y + 10.0,
                &label,
                "text-xs",
                "start",
                Some(size),
            ));
        }
    }
    out.push_str(&format!(
        "  <path d=\"M{} {} H{}\" class=\"line\"/>\n",
        fmt_g(x0),
        fmt_g(header_y + 20.0),
        fmt_g(x0 + width)
    ));
    let mut y = header_y + 20.0;
    let mut rows = 0usize;
    while y + ROW_H <= 600.0 - GAP && rows < screen.skeleton_rows {
        if rows % 2 == 1 {
            out.push_str(&rect(
                x0 - 4.0,
                y,
                width + 8.0,
                ROW_H,
                "frame",
                0.0,
                " stroke=\"none\"",
            ));
        }
        for index in 0..count {
            let bar_w = cell - 24.0;
            out.push_str(&skeleton(
                x0 + index as f64 * cell + 4.0,
                y + ROW_H / 2.0 - 4.0,
                bar_w,
                rows * count + index,
                false,
            ));
        }
        y += ROW_H;
        rows += 1;
    }
    out
}

pub(crate) fn list(screen: &Screen, x0: f64, top: f64) -> String {
    let mut out = String::new();
    let width = WIDTH - x0 - GAP;
    let mut y = top;
    let mut row = 0usize;
    while y + 52.0 <= 600.0 - GAP && row < 8 {
        out.push_str(&rect(x0, y, width, 44.0, "frame", 6.0, ""));
        out.push_str(&format!(
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"44\" rx=\"6\" class=\"line\"/>\n",
            fmt_g(x0),
            fmt_g(y),
            fmt_g(width)
        ));
        out.push_str(&rect(x0 + 14.0, y + 12.0, width * 0.34, 8.0, "skeleton", 4.0, ""));
        out.push_str(&rect(
            x0 + 14.0,
            y + 26.0,
            width * 0.22,
            7.0,
            "skeleton-soft",
            4.0,
            "",
        ));
        out.push_str(&rect(
            x0 + width - 92.0,
            y + 14.0,
            62.0,
            16.0,
            "accent-soft",
            8.0,
            "",
        ));
        y += 52.0;
        row += 1;
    }
    let _ = screen;
    out
}

pub(crate) fn board(screen: &Screen, x0: f64, top: f64) -> String {
    let columns = 4usize;
    let mut out = String::new();
    let width = WIDTH - x0 - GAP;
    let column_w = (width - (columns as f64 - 1.0) * GAP) / columns as f64;
    for index in 0..columns {
        let x = x0 + index as f64 * (column_w + GAP);
        out.push_str(&rect(x, top, column_w, 26.0, "pill", 6.0, ""));
        if let Some(column) = screen.columns.get(index) {
            let (label, size) = fit(column, column_w - 20.0, 11.0);
            out.push_str(&text(
                x + 10.0,
                top + 17.0,
                &label,
                "text-xs",
                "start",
                Some(size),
            ));
        }
        let mut y = top + 34.0;
        for _ in 0..3 {
            if y + 66.0 > 600.0 - GAP {
                break;
            }
            out.push_str(&rect(
                x,
                y,
                column_w,
                58.0,
                "bg",
                6.0,
                " stroke-width=\"1\" style=\"stroke:var(--id-line)\"",
            ));
            out.push_str(&rect(
                x + 10.0,
                y + 12.0,
                column_w - 40.0,
                8.0,
                "skeleton",
                4.0,
                "",
            ));
            out.push_str(&rect(
                x + 10.0,
                y + 28.0,
                column_w * 0.5,
                7.0,
                "skeleton-soft",
                4.0,
                "",
            ));
            out.push_str(&rect(
                x + column_w - 26.0,
                y + 40.0,
                14.0,
                14.0,
                "accent-soft",
                7.0,
                "",
            ));
            y += 66.0;
        }
    }
    out
}

pub(crate) fn calendar_grid(screen: &Screen, x0: f64, top: f64) -> String {
    let mut out = String::new();
    let width = WIDTH - x0 - GAP;
    let cell_w = width / 7.0;
    let band = 18.0;
    out.push_str(&format!(
        "  <path d=\"M{} {} H{}\" class=\"line\"/>\n",
        fmt_g(x0),
        fmt_g(top),
        fmt_g(x0 + width)
    ));
    for column in 0..7 {
        out.push_str(&rect(
            x0 + column as f64 * cell_w + cell_w * 0.3,
            top + 6.0,
            cell_w * 0.4,
            6.0,
            "skeleton",
            3.0,
            "",
        ));
    }
    let grid_top = top + band;
    let rows = 5usize;
    let cell_h = (600.0 - GAP - grid_top) / rows as f64;
    for row in 0..rows {
        for column in 0..7 {
            let x = x0 + column as f64 * cell_w;
            let y = grid_top + row as f64 * cell_h;
            out.push_str(&format!(
                "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" class=\"frame\" stroke=\"none\"/>\n",
                fmt_g(x),
                fmt_g(y),
                fmt_g(cell_w),
                fmt_g(cell_h)
            ));
            out.push_str(&format!(
                "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" class=\"line\"/>\n",
                fmt_g(x),
                fmt_g(y),
                fmt_g(cell_w),
                fmt_g(cell_h)
            ));
            out.push_str(&rect(x + 6.0, y + 8.0, 16.0, 6.0, "skeleton", 3.0, ""));
            if (column + row) % 3 != 0 {
                out.push_str(&rect(
                    x + 6.0,
                    y + 22.0,
                    cell_w * 0.5,
                    6.0,
                    "accent-soft",
                    3.0,
                    "",
                ));
            }
        }
    }
    let _ = screen;
    out
}

