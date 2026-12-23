//! Frame, fill and transparency the source package authors (#3812).
//!
//! The importer used to force `rotation: 0.0`, a gray fill and a rectangle for
//! every non-text shape. A deck's thin accent rules therefore still rendered as
//! gray blocks after the extent fix: their preset, rotation, theme colour and
//! alpha were never read. This module extracts exactly those four attributes
//! from the shape's own `p:spPr`/`p:style`, resolving `a:schemeClr` through the
//! deck's theme. Only data the package does not state is left for the caller's
//! fallback.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::ooxml::format::normalize_color;
use crate::ooxml::plan::{extent_px, EMU_PER_PX};

/// Geometry and rotation of one authored frame, in editor pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Clockwise degrees, as `a:xfrm/@rot` states them (1/60 000 degree).
    pub rotation: f64,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 100.0,
            rotation: 0.0,
        }
    }
}

/// Read `<a:xfrm>` of a shape, picture or connector.
///
/// A missing `a:off`/`a:ext` keeps the editor default; a present extent is
/// converted from its true EMU and only a zero one is lifted to the hairline
/// minimum so a rule still paints (#3812).
pub(super) fn frame(xml: &str) -> Frame {
    let mut frame = Frame::default();
    let Some(start) = find_tag(xml, "<a:xfrm") else {
        return frame;
    };
    let xfrm = &xml[start..];
    if let Some(value) = attr_value(xfrm, "rot").and_then(|value| parse_i64(&value)) {
        frame.rotation = value as f64 / 60_000.0;
    }
    if let Some(off_start) = find_tag(xfrm, "<a:off") {
        let off = &xfrm[off_start..];
        if let Some(value) = attr_value(off, "x").and_then(|value| parse_i64(&value)) {
            frame.x = value as f64 / EMU_PER_PX;
        }
        if let Some(value) = attr_value(off, "y").and_then(|value| parse_i64(&value)) {
            frame.y = value as f64 / EMU_PER_PX;
        }
    }
    if let Some(ext_start) = find_tag(xfrm, "<a:ext") {
        let ext = &xfrm[ext_start..];
        if let Some(value) = attr_value(ext, "cx").and_then(|value| parse_i64(&value)) {
            frame.width = extent_px(value);
        }
        if let Some(value) = attr_value(ext, "cy").and_then(|value| parse_i64(&value)) {
            frame.height = extent_px(value);
        }
    }
    frame
}

fn parse_i64(value: &str) -> Option<i64> {
    value.trim().parse::<i64>().ok()
}

/// The author's fill, as the canvas stores it.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum FillColor {
    /// A resolved author colour (`#rrggbb`, lower case).
    Solid(String),
    /// The shape explicitly states it has no fill (`a:noFill`/`fillRef idx="0"`).
    None,
    /// A fill exists but is not a plain solid colour the importer can express
    /// (gradient/pattern/texture, or a scheme name the theme does not define).
    /// The caller may apply its own fallback for this case.
    Unresolved,
}

/// Fill and transparency of one shape.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ShapePaint {
    pub color: FillColor,
    pub opacity: Option<f64>,
}

/// Resolve the fill of a `p:sp` shape.
///
/// Precedence follows OOXML: an explicit `p:spPr` fill wins over `p:style`
/// `a:fillRef`. A line fill (`a:ln > a:solidFill`) paints the outline, so the
/// line element is removed before the interior is read.
pub(super) fn shape_fill(xml: &str, theme: &ThemeColors) -> ShapePaint {
    if let Some(props) = shape_properties(xml) {
        let interior = strip_line_element(&props);
        if let Some(start) = find_tag(&interior, "<a:solidFill") {
            let fragment = &interior[start..];
            let (color, opacity) = paint_of(fragment, theme);
            return ShapePaint {
                color: color.unwrap_or(FillColor::Unresolved),
                opacity,
            };
        }
        if find_tag(&interior, "<a:noFill").is_some() {
            return ShapePaint {
                color: FillColor::None,
                opacity: None,
            };
        }
        if find_tag(&interior, "<a:gradFill").is_some()
            || find_tag(&interior, "<a:pattFill").is_some()
        {
            return ShapePaint {
                color: FillColor::Unresolved,
                opacity: None,
            };
        }
    }
    fill_reference(xml, theme)
}

/// The `p:style` colour reference PowerPoint writes for themed shapes.
fn fill_reference(xml: &str, theme: &ThemeColors) -> ShapePaint {
    let Some(start) = find_tag(xml, "<a:fillRef") else {
        // Neither `p:spPr` nor `p:style` states a fill: the author wrote a
        // shape with no interior, not a gray one.
        return ShapePaint {
            color: FillColor::None,
            opacity: None,
        };
    };
    let fragment = &xml[start..];
    let idx = fragment
        .find('>')
        .map(|end| &fragment[..=end])
        .and_then(|tag| attr_value(tag, "idx"))
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(1);
    if idx == 0 {
        return ShapePaint {
            color: FillColor::None,
            opacity: None,
        };
    }
    let (color, opacity) = paint_of(fragment, theme);
    ShapePaint {
        color: color.unwrap_or(FillColor::Unresolved),
        opacity,
    }
}

/// The first `<p:spPr>` body of a shape.
fn shape_properties(xml: &str) -> Option<String> {
    let start = find_tag(xml, "<p:spPr")?;
    let rest = &xml[start..];
    let open_end = rest.find('>')? + 1;
    let end = rest[open_end..].find("</p:spPr>")?;
    Some(rest[open_end..open_end + end].to_string())
}

fn strip_line_element(props: &str) -> String {
    let Some(start) = find_tag(props, "<a:ln") else {
        return props.to_string();
    };
    let Some(open_end) = props[start..].find('>') else {
        return props.to_string();
    };
    let after_open = start + open_end + 1;
    match props[after_open..].find("</a:ln>") {
        Some(offset) => format!(
            "{}{}",
            &props[..start],
            &props[after_open + offset + "</a:ln>".len()..]
        ),
        None => props[..start].to_string(),
    }
}

/// Colour and alpha of the first colour element in a fill fragment.
fn paint_of(fragment: &str, theme: &ThemeColors) -> (Option<FillColor>, Option<f64>) {
    if let Some(start) = find_tag(fragment, "<a:srgbClr") {
        let (open, inner) = element_at(&fragment[start..], "a:srgbClr");
        let color = attr_value(open, "val")
            .as_deref()
            .and_then(normalize_color)
            .map(|hex| FillColor::Solid(format!("#{hex}")));
        return (color, alpha(inner));
    }
    if let Some(start) = find_tag(fragment, "<a:schemeClr") {
        let (open, inner) = element_at(&fragment[start..], "a:schemeClr");
        let color = attr_value(open, "val")
            .as_deref()
            .and_then(|name| theme.resolve(name))
            .map(FillColor::Solid);
        return (color, alpha(inner));
    }
    if let Some(start) = find_tag(fragment, "<a:sysClr") {
        let (open, inner) = element_at(&fragment[start..], "a:sysClr");
        let color = attr_value(open, "lastClr")
            .as_deref()
            .and_then(normalize_color)
            .map(|hex| FillColor::Solid(format!("#{hex}")));
        return (color, alpha(inner));
    }
    (None, None)
}

/// `<a:alpha val="50000"/>` — thousandths of a percent to `0.0..=1.0`.
fn alpha(inner: &str) -> Option<f64> {
    let start = find_tag(inner, "<a:alpha")?;
    let value = attr_value(&inner[start..], "val")?.trim().parse::<f64>().ok()?;
    if !(0.0..=100_000.0).contains(&value) {
        return None;
    }
    Some((value / 100_000.0).clamp(0.0, 1.0))
}

/// The colour scheme of the deck's theme part.
#[derive(Debug, Clone, Default)]
pub(super) struct ThemeColors {
    colors: HashMap<String, String>,
}

impl ThemeColors {
    /// Read the deck's theme. The importer only needs the colour scheme, and
    /// every generated deck ships `ppt/theme/theme1.xml`; a package without a
    /// theme simply resolves no scheme colour.
    pub(super) fn load(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Self {
        let mut names: Vec<String> = archive
            .file_names()
            .filter_map(|name| name.ok())
            .filter(|name| name.starts_with("ppt/theme/") && name.ends_with(".xml"))
            .map(|name| name.into_owned())
            .collect();
        names.sort();
        let preferred = names
            .iter()
            .find(|name| name.ends_with("theme1.xml"))
            .cloned()
            .or_else(|| names.into_iter().next());
        let Some(name) = preferred else {
            return Self::default();
        };
        let Ok(mut file) = archive.by_name(&name) else {
            return Self::default();
        };
        let mut xml = String::new();
        if file.read_to_string(&mut xml).is_err() {
            return Self::default();
        }
        Self::parse(&xml)
    }

    pub(super) fn parse(xml: &str) -> Self {
        const SLOTS: [&str; 12] = [
            "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
            "accent6", "hlink", "folHlink",
        ];
        let mut colors = HashMap::new();
        if let Some(start) = find_tag(xml, "<a:clrScheme") {
            let rest = &xml[start..];
            let end = rest.find("</a:clrScheme>").unwrap_or(rest.len());
            let scheme = &rest[..end];
            for slot in SLOTS {
                let open = format!("<a:{slot}>");
                let Some(open_start) = find_tag(scheme, &open) else {
                    continue;
                };
                let close = format!("a:{slot}");
                let (_, inner) = element_at(&scheme[open_start..], &close);
                if let Some(hex) = color_xml(inner) {
                    colors.insert(slot.to_string(), hex);
                }
            }
        }
        for (alias, target) in [("tx1", "dk1"), ("bg1", "lt1"), ("tx2", "dk2"), ("bg2", "lt2")] {
            if let Some(hex) = colors.get(target).cloned() {
                colors.insert(alias.to_string(), hex);
            }
        }
        Self { colors }
    }

    /// Builds the palette of one master chain: the source theme's slots
    /// resolved through that master's colour map so a mixed-template deck does
    /// not colour a theme2 shape with theme1's palette (#4263).
    pub(super) fn from_source_theme(
        theme: &super::master::SourceTheme,
        map: &super::master::ColorMap,
    ) -> Self {
        const ALIASES: [&str; 16] = [
            "bg1", "tx1", "bg2", "tx2", "dk1", "lt1", "dk2", "lt2", "accent1", "accent2",
            "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink",
        ];
        let mut colors = HashMap::new();
        for (slot, hex) in &theme.colors {
            colors.insert(
                slot.to_ascii_lowercase(),
                hex.trim_start_matches('#').to_ascii_lowercase(),
            );
        }
        for alias in ALIASES {
            let slot = map.resolve_slot(alias);
            if let Some(hex) = theme
                .colors
                .get(&slot)
                .or_else(|| theme.colors.get(alias))
            {
                colors.insert(
                    alias.to_string(),
                    hex.trim_start_matches('#').to_ascii_lowercase(),
                );
            }
        }
        Self { colors }
    }

    /// Resolve a scheme slot (`accent1`, `dk1`, `tx1`, …) to `#rrggbb`.
    ///
    /// `lumMod`/`tint`/`shade` refinements are approximated by the slot's base
    /// colour: the editor model carries one colour per fill, and painting the
    /// base is closer to the author's intent than the old gray override.
    pub(super) fn resolve(&self, name: &str) -> Option<String> {
        self.colors
            .get(&name.trim().to_ascii_lowercase())
            .map(|hex| format!("#{hex}"))
    }
}

fn color_xml(fragment: &str) -> Option<String> {
    if let Some(start) = find_tag(fragment, "<a:srgbClr") {
        let (open, _) = element_at(&fragment[start..], "a:srgbClr");
        return attr_value(open, "val").as_deref().and_then(normalize_color);
    }
    if let Some(start) = find_tag(fragment, "<a:sysClr") {
        let (open, _) = element_at(&fragment[start..], "a:sysClr");
        return attr_value(open, "lastClr")
            .as_deref()
            .and_then(normalize_color);
    }
    None
}

/// Split one element into its opening tag and the content up to its close.
fn element_at<'a>(fragment: &'a str, name: &str) -> (&'a str, &'a str) {
    let Some(open_end) = fragment.find('>') else {
        return (fragment, "");
    };
    let open = &fragment[..=open_end];
    let rest = &fragment[open_end + 1..];
    let close = format!("</{name}>");
    let inner = rest.find(&close).map(|end| &rest[..end]).unwrap_or("");
    (open, inner)
}

/// Find a tag whose name is not a longer tag sharing the prefix (`a:ln` vs
/// `a:lnRef`, `p:sp` vs `p:spPr`).
pub(super) fn find_tag(xml: &str, name: &str) -> Option<usize> {
    let mut cursor = 0;
    while let Some(pos) = xml[cursor..].find(name) {
        let start = cursor + pos;
        let next = xml[start + name.len()..].chars().next();
        if matches!(next, Some(' ') | Some('>') | Some('/') | None) {
            return Some(start);
        }
        cursor = start + name.len();
    }
    None
}

/// Value of one XML attribute in a tag fragment.
pub(super) fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
}
