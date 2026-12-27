//! Present/master/layout/theme inheritance for imported packages (#4198).
//!
//! A slide in a `.pptx` is not a standalone page: its placeholder geometry,
//! typography, level styles, margins, visibility and background are inherited
//! through `presentation → slide → slideLayout → slideMaster → theme`, with a
//! per-master `p:clrMap` and layout/slide `p:clrMapOvr` remapping theme slots.
//! The importer used to read only what each slide's own XML stated, so a title
//! placeholder with no `a:xfrm` and no run colour fell back to the editor's
//! default box and near-white ink on a white page.
//!
//! This module parses the package's inheritance graph with a small pure-Rust
//! OOXML reader and exposes:
//!
//! * [`MasterChain::resolve_slide`] — effective background, resolved
//!   placeholders (by index/type, geometry, body insets, nine level styles,
//!   source fonts/colours and image/gradient fills) and inherited layout/master
//!   artwork (logos, footers) with hidden shapes and `showMasterSp="0"`
//!   respected;
//! * [`MasterChain::masters`] / [`MasterChain::layouts`] and
//!   [`MasterChain::presentation_theme`] — source theme, palette/font samples
//!   and slide counts for the master editor;
//! * [`resolve_text_color`] / [`legible_ink_for`] / [`contrast_ratio`] —
//!   legible fallback for unresolved colours and WCAG contrast checks.
//!
//! Inherited elements carry their source part and owner kind. Callers can
//! compose them behind editable content without writing them into the slide
//! model, so saving an untouched deck never duplicates master items. The
//! original package bytes are never modified here.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use base64::Engine;
use zip::ZipArchive;

#[path = "theme_patch.rs"]
pub mod theme_patch;
#[path = "theme_source.rs"]
mod theme_source;

use crate::ooxml::format::{normalize_align, normalize_color};
use crate::ooxml::plan::{extent_px, EMU_PER_PX};
use crate::types::{
    ElementStyle, GradientStop as ModelGradientStop, GradientStyle as ModelGradientStyle,
    PresentationTheme, SlideBackground, ThemeColors as AppThemeColors,
    ThemeFonts as AppThemeFonts,
};

const DEFAULT_FONT_SIZE_PX: f64 = 18.0;
const BODY_INSET_LR_EMU: f64 = 91_440.0;
const BODY_INSET_TB_EMU: f64 = 45_720.0;

// ---------------------------------------------------------------------------
// Tiny XML DOM
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
}

fn local_name(name: &str) -> &str {
    match name.rsplit_once(':') {
        Some((_, local)) => local,
        None => name,
    }
}

impl Node {
    fn local(&self) -> &str {
        local_name(&self.name)
    }

    fn is(&self, local: &str) -> bool {
        self.local() == local
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn attr_local(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == local || local_name(key) == local)
            .map(|(_, value)| value.as_str())
    }

    /// Relationship id attribute (`r:id` or the same attribute through a
    /// namespace alias), never the unprefixed persistent `id` attribute.
    fn relationship_id_attr(&self) -> Option<&str> {
        self.attr("r:id").or_else(|| {
            self.attrs
                .iter()
                .find(|(key, _)| key.contains(':') && local_name(key) == "id")
                .map(|(_, value)| value.as_str())
        })
    }

    fn bool_attr(&self, name: &str) -> Option<bool> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name || local_name(key) == name)
            .and_then(|(_, value)| parse_bool(value))
    }

    fn child(&self, local: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.is(local))
    }

    fn children_named<'a>(&'a self, local: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.is(local))
    }

    fn find_descendant(&self, local: &str) -> Option<&Node> {
        for child in &self.children {
            if child.is(local) {
                return Some(child);
            }
            if let Some(found) = child.find_descendant(local) {
                return Some(found);
            }
        }
        None
    }

    fn collect_descendants<'a>(&'a self, local: &str, out: &mut Vec<&'a Node>) {
        for child in &self.children {
            if child.is(local) {
                out.push(child);
            }
            child.collect_descendants(local, out);
        }
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

fn parse_xml(xml: &str) -> Node {
    let bytes = xml.as_bytes();
    let mut stack = vec![Node {
        name: "#document".to_string(),
        ..Node::default()
    }];
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            let mut end = index;
            while end < bytes.len() && bytes[end] != b'<' {
                end += 1;
            }
            if let Some(current) = stack.last_mut() {
                current
                    .text
                    .push_str(&crate::ooxml::scan::unescape_xml(&xml[index..end]));
            }
            index = end;
            continue;
        }
        if xml[index..].starts_with("<!--") {
            index = xml[index + 4..]
                .find("-->")
                .map(|offset| index + 4 + offset + 3)
                .unwrap_or(bytes.len());
            continue;
        }
        if xml[index..].starts_with("<![CDATA[") {
            if let Some(offset) = xml[index + 9..].find("]]>") {
                let end = index + 9 + offset;
                if let Some(current) = stack.last_mut() {
                    current.text.push_str(&xml[index + 9..end]);
                }
                index = end + 3;
            } else {
                index = bytes.len();
            }
            continue;
        }
        if xml[index..].starts_with("<?") {
            index = xml[index + 2..]
                .find("?>")
                .map(|offset| index + 2 + offset + 2)
                .unwrap_or(bytes.len());
            continue;
        }
        if xml[index..].starts_with("<!") {
            index = xml[index + 2..]
                .find('>')
                .map(|offset| index + 2 + offset + 1)
                .unwrap_or(bytes.len());
            continue;
        }

        let mut cursor = index + 1;
        let mut quote: Option<u8> = None;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            match quote {
                Some(active) if byte == active => quote = None,
                Some(_) => {}
                None => {
                    if byte == b'"' || byte == b'\'' {
                        quote = Some(byte);
                    } else if byte == b'>' {
                        break;
                    }
                }
            }
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        let tag_end = cursor;
        let content = &xml[index + 1..tag_end];
        if let Some(rest) = content.strip_prefix('/') {
            let name = rest.split_whitespace().next().unwrap_or("");
            if let Some(position) = stack.iter().rposition(|node| node.name == name) {
                while stack.len() > position + 1 {
                    if let Some(child) = stack.pop() {
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(child);
                        }
                    }
                }
                if stack.len() > 1 {
                    if let Some(child) = stack.pop() {
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(child);
                        }
                    }
                }
            }
            index = tag_end + 1;
            continue;
        }

        let trimmed_end = content.trim_end();
        let self_closing = trimmed_end.ends_with('/');
        let body = if self_closing {
            &trimmed_end[..trimmed_end.len().saturating_sub(1)]
        } else {
            content
        };
        let node = parse_open_tag(body);
        if self_closing {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            }
        } else {
            stack.push(node);
        }
        index = tag_end + 1;
    }
    while stack.len() > 1 {
        if let Some(child) = stack.pop() {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(child);
            }
        }
    }
    stack.pop().unwrap_or_default()
}

fn parse_open_tag(body: &str) -> Node {
    let bytes = body.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    let name = body[..index].to_string();
    let mut attrs = Vec::new();
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
        {
            index += 1;
        }
        let attr_name = body[name_start..index].to_string();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = crate::ooxml::scan::unescape_xml(&body[value_start..index]);
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
                    index += 1;
                }
                value = crate::ooxml::scan::unescape_xml(&body[value_start..index]);
            }
        }
        if !attr_name.is_empty() {
            attrs.push((attr_name, value));
        }
    }
    Node {
        name,
        attrs,
        children: Vec::new(),
        text: String::new(),
    }
}

fn root_element<'a>(doc: &'a Node, local: &str) -> Option<&'a Node> {
    if doc.is(local) {
        Some(doc)
    } else {
        doc.child(local).or_else(|| doc.find_descendant(local))
    }
}

// ---------------------------------------------------------------------------
// Colour parsing, theme colour maps and contrast
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

impl Rgb {
    fn from_hex(value: &str) -> Option<Self> {
        let hex = value.trim().trim_start_matches('#');
        let expanded;
        let hex = if hex.len() == 3 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            expanded = hex
                .chars()
                .map(|c| format!("{c}{c}"))
                .collect::<String>();
            expanded.as_str()
        } else {
            hex
        };
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    fn blend(self, other: Self, amount: f64) -> Self {
        let t = amount.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| -> u8 {
            ((a as f64) * (1.0 - t) + (b as f64) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
        }
    }

    fn to_hsl(self) -> (f64, f64, f64) {
        let r = self.r as f64 / 255.0;
        let g = self.g as f64 / 255.0;
        let b = self.b as f64 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) / 2.0;
        if (max - min).abs() < f64::EPSILON {
            return (0.0, 0.0, l);
        }
        let d = max - min;
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let h = if max == r {
            ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
        } else if max == g {
            ((b - r) / d + 2.0) / 6.0
        } else {
            ((r - g) / d + 4.0) / 6.0
        };
        (h, s, l)
    }

    fn from_hsl(h: f64, s: f64, l: f64) -> Self {
        let h = ((h % 1.0) + 1.0) % 1.0;
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);
        if s.abs() < f64::EPSILON {
            let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
            return Self { r: v, g: v, b: v };
        }
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let channel = |mut t: f64| -> f64 {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                return p + (q - p) * 6.0 * t;
            }
            if t < 0.5 {
                return q;
            }
            if t < 2.0 / 3.0 {
                return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
            }
            p
        };
        Self {
            r: (channel(h + 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: (channel(h) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: (channel(h - 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }
}

fn normalize_hex(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_start_matches('#');
    if trimmed.len() == 3 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        let expanded: String = trimmed.chars().map(|c| format!("{c}{c}")).collect();
        return normalize_color(&expanded).map(|hex| format!("#{hex}"));
    }
    normalize_color(value).map(|hex| format!("#{hex}"))
}

fn parse_ratio(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    if let Some(percent) = trimmed.strip_suffix('%') {
        return percent.trim().parse::<f64>().ok().map(|v| v / 100.0);
    }
    trimmed.parse::<f64>().ok().map(|v| v / 100_000.0)
}

fn is_color_element(node: &Node) -> bool {
    matches!(
        node.local(),
        "srgbClr" | "schemeClr" | "sysClr" | "prstClr" | "scrgbClr" | "hslClr"
    )
}

fn preset_color(name: &str) -> Option<Rgb> {
    let hex = match name.trim().to_ascii_lowercase().as_str() {
        "black" => "000000",
        "white" => "ffffff",
        "red" => "ff0000",
        "green" => "008000",
        "blue" => "0000ff",
        "yellow" => "ffff00",
        "cyan" | "aqua" => "00ffff",
        "magenta" | "fuchsia" => "ff00ff",
        "gray" | "grey" => "808080",
        "dkgray" | "darkgray" | "darkgrey" => "404040",
        "ltgray" | "lightgray" | "lightgrey" => "c0c0c0",
        "orange" => "ffa500",
        "purple" => "800080",
        "maroon" => "800000",
        "navy" => "000080",
        "olive" => "808000",
        "teal" => "008080",
        "lime" => "00ff00",
        "silver" => "c0c0c0",
        _ => return None,
    };
    Rgb::from_hex(hex)
}

fn sys_color(name: &str) -> Option<Rgb> {
    let hex = match name.trim().to_ascii_lowercase().as_str() {
        "windowtext" => "000000",
        "window" => "ffffff",
        "btntext" => "000000",
        "btnface" => "f0f0f0",
        "highlight" => "0078d7",
        "highlighttext" => "ffffff",
        _ => return None,
    };
    Rgb::from_hex(hex)
}

fn apply_color_transforms(node: &Node, rgb: &mut Rgb) {
    for transform in &node.children {
        let raw = transform
            .attr("val")
            .and_then(|value| value.trim().parse::<f64>().ok());
        let ratio = raw.map(|value| value / 100_000.0);
        match transform.local() {
            "tint" => {
                if let Some(amount) = ratio {
                    *rgb = rgb.blend(Rgb { r: 255, g: 255, b: 255 }, 1.0 - amount);
                }
            }
            "shade" => {
                if let Some(amount) = ratio {
                    *rgb = rgb.blend(Rgb { r: 0, g: 0, b: 0 }, 1.0 - amount);
                }
            }
            "lumMod" | "lumOff" | "satMod" | "satOff" | "hueMod" => {
                if let Some(amount) = ratio {
                    let (h, s, l) = rgb.to_hsl();
                    let (nh, ns, nl) = match transform.local() {
                        "lumMod" => (h, s, l * amount),
                        "lumOff" => (h, s, l + amount),
                        "satMod" => (h, s * amount, l),
                        "satOff" => (h, s + amount, l),
                        "hueMod" => (h * amount, s, l),
                        _ => (h, s, l),
                    };
                    *rgb = Rgb::from_hsl(nh, ns, nl);
                }
            }
            "hueOff" => {
                if let Some(value) = raw {
                    let (h, s, l) = rgb.to_hsl();
                    *rgb = Rgb::from_hsl(h + value / 21_600_000.0, s, l);
                }
            }
            _ => {}
        }
    }
}

fn resolve_color(
    container: &Node,
    theme: Option<&SourceTheme>,
    map: Option<&ColorMap>,
    placeholder: Option<Rgb>,
) -> Option<String> {
    let color_node = if is_color_element(container) {
        container
    } else {
        container
            .children
            .iter()
            .find(|child| is_color_element(child))?
    };
    let mut rgb = match color_node.local() {
        "srgbClr" => Rgb::from_hex(color_node.attr("val")?)?,
        "sysClr" => color_node
            .attr("lastClr")
            .and_then(Rgb::from_hex)
            .or_else(|| sys_color(color_node.attr("val").unwrap_or("")))?,
        "schemeClr" => {
            let mut name = color_node.attr("val")?.trim().to_ascii_lowercase();
            if name == "phclr" {
                placeholder?
            } else {
                if let Some(map) = map {
                    name = map.resolve_slot(&name);
                }
                let hex = theme?.colors.get(name.as_str())?;
                Rgb::from_hex(hex)?
            }
        }
        "prstClr" => preset_color(color_node.attr("val")?)?,
        "scrgbClr" => {
            let channel = |attr: &str| -> Option<u8> {
                let value = parse_ratio(color_node.attr(attr)?)?;
                Some((value * 255.0).round().clamp(0.0, 255.0) as u8)
            };
            Rgb {
                r: channel("r")?,
                g: channel("g")?,
                b: channel("b")?,
            }
        }
        "hslClr" => {
            let hue = color_node
                .attr("hue")
                .and_then(|value| value.trim().parse::<f64>().ok())
                .unwrap_or(0.0)
                / 60_000.0
                / 360.0;
            let sat = color_node.attr("sat").and_then(parse_ratio).unwrap_or(0.0);
            let lum = color_node.attr("lum").and_then(parse_ratio).unwrap_or(0.0);
            Rgb::from_hsl(hue, sat, lum)
        }
        _ => return None,
    };
    apply_color_transforms(color_node, &mut rgb);
    Some(rgb.to_hex())
}

/// Convenience for the import handler: the presentation's own theme mapped to
/// the editor theme model. Returns `None` only when the package cannot be
/// opened or has no readable theme part.
pub fn load_source_theme(bytes: &[u8]) -> Option<PresentationTheme> {
    MasterChain::load(bytes).ok()?.presentation_theme()
}

/// Maps presentation colour aliases (`bg1`, `tx1`, …) onto theme slots.
///
/// A master's `p:clrMap` replaces the defaults; a layout or slide
/// `a:overrideClrMapping` overlays those entries for the effective page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorMap {
    entries: BTreeMap<String, String>,
}

impl Default for ColorMap {
    fn default() -> Self {
        Self::master_default()
    }
}

impl ColorMap {
    /// The OOXML default mapping (`bg1→lt1`, `tx1→dk1`, …).
    pub fn master_default() -> Self {
        let mut entries = BTreeMap::new();
        for (alias, slot) in [
            ("bg1", "lt1"),
            ("tx1", "dk1"),
            ("bg2", "lt2"),
            ("tx2", "dk2"),
            ("accent1", "accent1"),
            ("accent2", "accent2"),
            ("accent3", "accent3"),
            ("accent4", "accent4"),
            ("accent5", "accent5"),
            ("accent6", "accent6"),
            ("hlink", "hlink"),
            ("folhlink", "folhlink"),
        ] {
            entries.insert(alias.to_string(), slot.to_string());
        }
        Self { entries }
    }

    /// Reads a `p:clrMap` node over the default mapping.
    fn from_master_node(node: &Node) -> Self {
        let mut map = Self::master_default();
        map.apply_entries(node);
        map
    }

    fn apply_entries(&mut self, node: &Node) {
        for (name, value) in &node.attrs {
            let key = local_name(name).to_ascii_lowercase();
            if is_color_map_key(&key) {
                self.entries
                    .insert(key, value.trim().to_ascii_lowercase());
            }
        }
    }

    fn entries_from_node(node: &Node) -> Vec<(String, String)> {
        node.attrs
            .iter()
            .filter_map(|(name, value)| {
                let key = local_name(name).to_ascii_lowercase();
                if is_color_map_key(&key) {
                    Some((key, value.trim().to_ascii_lowercase()))
                } else {
                    None
                }
            })
            .collect()
    }

    fn apply_pairs(&mut self, pairs: &[(String, String)]) {
        for (key, value) in pairs {
            self.entries.insert(key.clone(), value.clone());
        }
    }

    /// Follows aliases until the actual theme slot is reached.
    pub fn resolve_slot(&self, name: &str) -> String {
        let mut current = name.trim().to_ascii_lowercase();
        for _ in 0..4 {
            match self.entries.get(&current) {
                Some(next) if next != &current => current = next.clone(),
                _ => break,
            }
        }
        current
    }

    /// Raw mapping entry for an alias.
    pub fn entry(&self, alias: &str) -> Option<&str> {
        self.entries
            .get(&alias.trim().to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Every alias → slot entry.
    pub fn entries(&self) -> &BTreeMap<String, String> {
        &self.entries
    }
}

fn is_color_map_key(key: &str) -> bool {
    matches!(
        key,
        "bg1"
            | "tx1"
            | "bg2"
            | "tx2"
            | "accent1"
            | "accent2"
            | "accent3"
            | "accent4"
            | "accent5"
            | "accent6"
            | "hlink"
            | "folhlink"
    )
}

/// WCAG contrast ratio between two CSS hex colours.
pub fn contrast_ratio(foreground: &str, background: &str) -> f64 {
    let (Some(foreground), Some(background)) =
        (Rgb::from_hex(foreground), Rgb::from_hex(background))
    else {
        return 1.0;
    };
    contrast_ratio_rgb(foreground, background)
}

fn contrast_ratio_rgb(foreground: Rgb, background: Rgb) -> f64 {
    let luminance = |rgb: Rgb| -> f64 {
        let channel = |value: u8| -> f64 {
            let c = value as f64 / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(rgb.r) + 0.7152 * channel(rgb.g) + 0.0722 * channel(rgb.b)
    };
    let left = luminance(foreground);
    let right = luminance(background);
    let (lighter, darker) = if left >= right {
        (left, right)
    } else {
        (right, left)
    };
    (lighter + 0.05) / (darker + 0.05)
}

/// The most legible neutral ink for a background (`#0f172a` or `#f8fafc`).
pub fn legible_ink_for(background: &str) -> String {
    let background = Rgb::from_hex(background).unwrap_or(Rgb {
        r: 255,
        g: 255,
        b: 255,
    });
    let dark = Rgb {
        r: 15,
        g: 23,
        b: 42,
    };
    let light = Rgb {
        r: 248,
        g: 250,
        b: 252,
    };
    if contrast_ratio_rgb(dark, background) >= contrast_ratio_rgb(light, background) {
        dark.to_hex()
    } else {
        light.to_hex()
    }
}

/// Resolves a text colour, preserving authored values and flagging fallbacks.
///
/// Returns `(color, approximated)`. An explicit authored colour (hex, `rgb()`,
/// `hsl()` or `var()`) is returned unchanged with `approximated = false` even
/// when its contrast is low — the author's intent wins. Missing or invalid
/// values choose a legible neutral for `background` and set `approximated`.
pub fn resolve_text_color(explicit: Option<&str>, background: &str) -> (String, bool) {
    if let Some(value) = explicit.map(str::trim).filter(|value| !value.is_empty()) {
        if let Some(color) = authored_css_color(value) {
            return (color, false);
        }
    }
    (legible_ink_for(background), true)
}

// ---------------------------------------------------------------------------
// Source theme
// ---------------------------------------------------------------------------

/// The colour slots, fonts and fill style list of a source `themeN.xml`.
#[derive(Debug, Clone)]
pub struct SourceTheme {
    pub name: String,
    pub colors: BTreeMap<String, String>,
    pub major_font: Option<String>,
    pub minor_font: Option<String>,
    fill_styles: Vec<Node>,
    bg_fill_styles: Vec<Node>,
}

impl SourceTheme {
    fn parse(xml: &str) -> Option<Self> {
        let doc = parse_xml(xml);
        let theme_node = root_element(&doc, "theme")?;
        let name = theme_node.attr("name").unwrap_or("").trim().to_string();
        let mut colors = BTreeMap::new();
        if let Some(scheme) = theme_node.find_descendant("clrScheme") {
            for child in &scheme.children {
                let slot = local_name(&child.name).to_ascii_lowercase();
                if slot.is_empty() || slot == "extlst" {
                    continue;
                }
                if let Some(color) = resolve_color(child, None, None, None) {
                    colors.insert(slot, color);
                }
            }
        }
        let font_scheme = theme_node.find_descendant("fontScheme");
        let font_from = |font_kind: &str| -> Option<String> {
            let container = font_scheme?.child(font_kind)?;
            container
                .child("latin")
                .or_else(|| container.find_descendant("latin"))
                .and_then(|latin| latin.attr("typeface"))
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        };
        let major_font = font_from("majorFont");
        let minor_font = font_from("minorFont");
        let fmt_scheme = theme_node.find_descendant("fmtScheme");
        let fill_styles = fmt_scheme
            .and_then(|fmt| fmt.child("fillStyleLst"))
            .map(|list| list.children.clone())
            .unwrap_or_default();
        let bg_fill_styles = fmt_scheme
            .and_then(|fmt| fmt.child("bgFillStyleLst"))
            .map(|list| list.children.clone())
            .unwrap_or_default();
        Some(Self {
            name,
            colors,
            major_font,
            minor_font,
            fill_styles,
            bg_fill_styles,
        })
    }

    /// A colour slot (`dk1`, `lt1`, `accent1`, …) as `#rrggbb`.
    pub fn color(&self, slot: &str) -> Option<&str> {
        self.colors
            .get(&slot.trim().to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Resolves a scheme name through a colour map.
    pub fn resolve_scheme(&self, scheme: &str, map: &ColorMap) -> Option<String> {
        let slot = map.resolve_slot(scheme);
        self.colors.get(&slot).cloned()
    }

    /// Maps the source theme into the editor's theme fields, preserving the
    /// presentation's own name, palette and fonts instead of replacing them
    /// with the application default theme.
    pub fn to_presentation_theme(&self) -> PresentationTheme {
        self.to_presentation_theme_with_map(&ColorMap::master_default())
    }

    /// Maps the source theme using a master's `p:clrMap`, so a deck whose
    /// master swaps `bg1`/`tx1` imports with the effective page and ink rather
    /// than the OOXML slot defaults.
    fn to_presentation_theme_with_map(&self, map: &ColorMap) -> PresentationTheme {
        let scheme = |name: &str| -> Option<String> {
            let slot = map.resolve_slot(name);
            self.colors
                .get(&slot)
                .cloned()
                .or_else(|| self.colors.get(name).cloned())
        };
        let primary = scheme("accent1")
            .unwrap_or_else(|| crate::identity::DEFAULT_ACCENT.to_string());
        let secondary = scheme("accent2").unwrap_or_else(|| primary.clone());
        let background = scheme("bg1")
            .or_else(|| scheme("lt1"))
            .unwrap_or_else(|| "#ffffff".to_string());
        let text = scheme("tx1")
            .or_else(|| scheme("dk1"))
            .unwrap_or_else(|| "#000000".to_string());
        let text_light = match (scheme("dk2"), scheme("lt2")) {
            (Some(dark), Some(light)) => {
                if contrast_ratio(&background, &dark) >= contrast_ratio(&background, &light) {
                    dark
                } else {
                    light
                }
            }
            (Some(dark), None) => dark,
            (None, Some(light)) => light,
            (None, None) => text.clone(),
        };
        let name = if self.name.trim().is_empty() {
            "Imported theme".to_string()
        } else {
            self.name.clone()
        };
        PresentationTheme {
            name,
            colors: AppThemeColors {
                primary,
                secondary,
                accent: scheme("accent1").unwrap_or_else(|| {
                    crate::identity::DEFAULT_ACCENT.to_string()
                }),
                background,
                text,
                text_light,
            },
            fonts: AppThemeFonts {
                heading: self
                    .major_font
                    .clone()
                    .unwrap_or_else(|| crate::identity::DEFAULT_FONT.to_string()),
                body: self
                    .minor_font
                    .clone()
                    .unwrap_or_else(|| crate::identity::DEFAULT_FONT.to_string()),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Background fills
// ---------------------------------------------------------------------------

/// One resolved gradient stop (positions are `0.0..=1.0`).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedGradientStop {
    pub position: f64,
    pub color: String,
}

/// Effective page background after following slide → layout → master → theme.
#[derive(Debug, Clone, PartialEq)]
pub enum BackgroundFill {
    Solid(String),
    Gradient {
        gradient_type: String,
        angle: f64,
        stops: Vec<ResolvedGradientStop>,
    },
    Image {
        src: String,
        media_part: String,
        fit: String,
    },
    None,
    Unsupported {
        kind: String,
        color: Option<String>,
    },
}

impl BackgroundFill {
    /// Best single colour for contrast/fallback decisions.
    pub fn effective_color(&self) -> String {
        match self {
            Self::Solid(color) => {
                normalize_hex(color).unwrap_or_else(|| "#ffffff".to_string())
            }
            Self::Gradient { stops, .. } => {
                let samples: Vec<Rgb> = stops
                    .iter()
                    .filter_map(|stop| Rgb::from_hex(&stop.color))
                    .collect();
                if samples.is_empty() {
                    return "#ffffff".to_string();
                }
                let count = samples.len() as f64;
                let r = samples.iter().map(|rgb| rgb.r as f64).sum::<f64>() / count;
                let g = samples.iter().map(|rgb| rgb.g as f64).sum::<f64>() / count;
                let b = samples.iter().map(|rgb| rgb.b as f64).sum::<f64>() / count;
                Rgb {
                    r: r.round().clamp(0.0, 255.0) as u8,
                    g: g.round().clamp(0.0, 255.0) as u8,
                    b: b.round().clamp(0.0, 255.0) as u8,
                }
                .to_hex()
            }
            Self::Image { .. } => "#ffffff".to_string(),
            Self::None => "#ffffff".to_string(),
            Self::Unsupported { color, .. } => color
                .as_deref()
                .and_then(normalize_hex)
                .unwrap_or_else(|| "#ffffff".to_string()),
        }
    }
}

/// The layer that supplied the effective background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PartKind {
    Slide,
    Layout,
    Master,
    Theme,
    None,
}

impl PartKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slide => "slide",
            Self::Layout => "layout",
            Self::Master => "master",
            Self::Theme => "theme",
            Self::None => "none",
        }
    }
}

/// Effective background with its source part.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedBackground {
    pub source: PartKind,
    pub part: String,
    pub fill: BackgroundFill,
    /// True when the package authored a composition this model cannot
    /// reproduce faithfully and a fallback colour is being shown.
    pub approximation: bool,
}

impl ResolvedBackground {
    /// Best solid colour for contrast and fallback ink.
    pub fn effective_color(&self) -> String {
        self.fill.effective_color()
    }

    /// Converts to the editor's `Slide.background` shape.
    pub fn to_slide_background(&self) -> SlideBackground {
        match &self.fill {
            BackgroundFill::Solid(color) => SlideBackground {
                bg_type: "solid".to_string(),
                color: Some(color.clone()),
                gradient: None,
                image_url: None,
                image_fit: None,
                inherited_elements: Vec::new(),
            },
            BackgroundFill::Gradient {
                gradient_type,
                angle,
                stops,
            } => SlideBackground {
                bg_type: "gradient".to_string(),
                color: stops.first().map(|stop| stop.color.clone()),
                gradient: Some(ModelGradientStyle {
                    gradient_type: gradient_type.clone(),
                    angle: *angle,
                    stops: stops
                        .iter()
                        .map(|stop| ModelGradientStop {
                            color: stop.color.clone(),
                            position: stop.position,
                        })
                        .collect(),
                }),
                image_url: None,
                image_fit: None,
                inherited_elements: Vec::new(),
            },
            BackgroundFill::Image { src, fit, .. } => SlideBackground {
                bg_type: "image".to_string(),
                color: None,
                gradient: None,
                image_url: Some(src.clone()),
                image_fit: Some(fit.clone()),
                inherited_elements: Vec::new(),
            },
            BackgroundFill::None => SlideBackground {
                bg_type: "solid".to_string(),
                color: Some("#ffffff".to_string()),
                gradient: None,
                image_url: None,
                image_fit: None,
                inherited_elements: Vec::new(),
            },
            BackgroundFill::Unsupported { color, .. } => SlideBackground {
                bg_type: "solid".to_string(),
                color: Some(
                    color
                        .clone()
                        .and_then(|value| normalize_hex(&value))
                        .unwrap_or_else(|| "#ffffff".to_string()),
                ),
                gradient: None,
                image_url: None,
                image_fit: None,
                inherited_elements: Vec::new(),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Resolved placeholder / inherited artwork
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ResolvedFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rotation: f64,
}

impl Default for ResolvedFrame {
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

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedInsets {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedBody {
    pub insets: ResolvedInsets,
    pub anchor: String,
    pub wrap: String,
}

#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct ResolvedTextStyle {
    pub font_family: Option<String>,
    /// Editor pixels (`a:rPr/@sz` is hundredths of a point = px * 75).
    pub font_size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// Authored/inherited colour, or `None` when it could not be resolved.
    pub color: Option<String>,
    /// Set once [`Self::color_for_background`] substitutes a fallback.
    pub color_approximated: bool,
    pub align: Option<String>,
    pub line_height: Option<f64>,
}

impl ResolvedTextStyle {
    /// Fills an unresolved colour from the effective background, flagging the
    /// approximation. A resolved authored colour is left untouched.
    pub fn color_for_background(&mut self, background: &str) -> bool {
        if self.color.is_none() {
            let (color, approximated) = resolve_text_color(None, background);
            self.color = Some(color);
            self.color_approximated = approximated;
            approximated
        } else {
            false
        }
    }
}

/// Completes an element's local style with resolved inherited values.
///
/// Local authored values always win (including intentionally low-contrast
/// colours); missing fields fall back to the placeholder/master style. When
/// neither local nor inherited rules resolve a colour, a legible fallback for
/// `background` is applied and the returned bool is `true` to flag it.
pub fn apply_inherited_text_style(
    base: &ResolvedTextStyle,
    style: &mut ElementStyle,
    background: &str,
) -> bool {
    if style
        .font_family
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        if let Some(font) = &base.font_family {
            style.font_family = Some(font.clone());
        }
    }
    if style.font_size.is_none() {
        style.font_size = base.font_size.or(Some(DEFAULT_FONT_SIZE_PX));
    }
    if style.font_weight.is_none() {
        if let Some(bold) = base.bold {
            style.font_weight = Some(if bold { "bold" } else { "normal" }.to_string());
        }
    }
    if style.font_style.is_none() {
        if let Some(italic) = base.italic {
            style.font_style = Some(if italic { "italic" } else { "normal" }.to_string());
        }
    }
    if style.text_align.is_none() {
        style.text_align = base.align.clone();
    }
    if style.line_height.is_none() {
        style.line_height = base.line_height;
    }
    let local_color = style.color.as_deref().map(str::trim).unwrap_or("");
    if local_color.is_empty() {
        if let Some(color) = &base.color {
            style.color = Some(color.clone());
            base.color_approximated
        } else {
            let (color, approximated) = resolve_text_color(None, background);
            style.color = Some(color);
            approximated
        }
    } else if let Some(normalized) = authored_css_color(local_color) {
        // Respect intentionally authored local colours (including low-contrast
        // ones), normalising a legacy RRGGBB value for the HTML boundary.
        style.color = Some(normalized);
        false
    } else if let Some(color) = &base.color {
        // An invalid local value is not an authored colour: inherit or fall
        // back so the canvas never receives a CSS value the browser drops.
        style.color = Some(color.clone());
        base.color_approximated
    } else {
        let (color, approximated) = resolve_text_color(None, background);
        style.color = Some(color);
        approximated
    }
}

fn authored_css_color(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(hex) = normalize_hex(trimmed) {
        return Some(hex);
    }
    let lower = trimmed.to_ascii_lowercase();
    let valid_function = ["rgb(", "rgba(", "hsl(", "hsla(", "var("]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        && trimmed.ends_with(')');
    if valid_function {
        return Some(trimmed.to_string());
    }
    None
}

/// Fills vertical alignment from inherited placeholder body properties.
pub fn apply_inherited_body(body: &ResolvedBody, style: &mut ElementStyle) {
    if style.vertical_align.is_none() {
        style.vertical_align = Some(body.anchor.clone());
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPlaceholder {
    /// Index among the slide's `p:sp` shapes in document order.
    pub shape_index: usize,
    pub ph_type: String,
    pub ph_idx: Option<String>,
    /// Final geometry (slide → layout → master), when any layer states one.
    pub frame: Option<ResolvedFrame>,
    pub frame_source: Option<PartKind>,
    pub layout_part: Option<String>,
    pub master_part: Option<String>,
    pub(super) fill: Option<super::paint::ShapePaint>,
    /// Levels 1..=9, indexed by `level - 1`.
    pub level_styles: Vec<ResolvedTextStyle>,
    pub body: ResolvedBody,
}

impl ResolvedPlaceholder {
    /// Style for an OOXML paragraph level (`1..=9`).
    pub fn style_for_level(&self, level: u8) -> Option<&ResolvedTextStyle> {
        let index = usize::from(level.clamp(1, 9) - 1);
        self.level_styles.get(index)
    }

    /// Style for a level with a legible colour resolved against `background`.
    pub fn style_for_level_on_background(
        &self,
        level: u8,
        background: &str,
    ) -> Option<ResolvedTextStyle> {
        let mut style = self.style_for_level(level)?.clone();
        style.color_for_background(background);
        Some(style)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InheritedElementKind {
    Shape,
    Picture,
}

/// A layout or master element composed behind the slide's editable content.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InheritedElement {
    pub origin: PartKind,
    /// Source part (`ppt/slideMasters/slideMaster1.xml`, …).
    pub part: String,
    pub id: Option<String>,
    pub name: Option<String>,
    pub kind: InheritedElementKind,
    pub frame: ResolvedFrame,
    pub rotation: f64,
    pub preset: Option<String>,
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub opacity: Option<f64>,
    pub text: Option<String>,
    pub style: ResolvedTextStyle,
    /// Data URI of a picture (master logo, layout artwork).
    pub image_src: Option<String>,
    pub media_part: Option<String>,
}

/// Everything inherited for one slide.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedSlide {
    pub slide_part: String,
    pub layout_part: Option<String>,
    pub master_part: Option<String>,
    pub theme_part: Option<String>,
    pub theme_name: String,
    pub background: ResolvedBackground,
    pub color_map: ColorMap,
    pub placeholders: Vec<ResolvedPlaceholder>,
    /// Inherited layout/master artwork in paint order (master, then layout).
    pub inherited_elements: Vec<InheritedElement>,
}

impl ResolvedSlide {
    /// Finds a resolved placeholder by slide placeholder type/index.
    pub fn placeholder_for(
        &self,
        ph_type: &str,
        ph_idx: Option<&str>,
    ) -> Option<&ResolvedPlaceholder> {
        let normalized = normalize_ph_type(Some(ph_type));
        if let Some(idx) = ph_idx {
            if let Some(found) = self
                .placeholders
                .iter()
                .find(|ph| ph.ph_idx.as_deref() == Some(idx) && ph.ph_type.eq_ignore_ascii_case(&normalized))
            {
                return Some(found);
            }
            if let Some(found) = self
                .placeholders
                .iter()
                .find(|ph| ph.ph_idx.as_deref() == Some(idx))
            {
                return Some(found);
            }
        }
        self.placeholders
            .iter()
            .find(|ph| ph.ph_type.eq_ignore_ascii_case(&normalized))
    }

    /// Parses one `p:sp` / `p:pic` fragment and returns the matching resolved
    /// placeholder.
    pub fn placeholder_for_shape_xml(&self, sp_xml: &str) -> Option<&ResolvedPlaceholder> {
        let doc = parse_xml(sp_xml);
        let node = root_element(&doc, "sp")
            .or_else(|| root_element(&doc, "pic"))
            .unwrap_or(&doc);
        let (raw_type, idx) = placeholder_info(node)?;
        let ph_type = normalize_ph_type(raw_type.as_deref());
        self.placeholder_for(&ph_type, idx.as_deref())
    }

    /// Placeholder by document-order index among the slide's `p:sp` shapes.
    pub fn placeholder_at_shape(&self, shape_index: usize) -> Option<&ResolvedPlaceholder> {
        self.placeholders
            .iter()
            .find(|ph| ph.shape_index == shape_index)
    }
}

// ---------------------------------------------------------------------------
// Internal package model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Relationship {
    id: String,
    rel_type: String,
    target: String,
}

impl Relationship {
    fn kind(&self) -> &str {
        self.rel_type.rsplit('/').next().unwrap_or(&self.rel_type)
    }
}

#[derive(Debug, Clone, Default)]
struct TxStyles {
    title: BTreeMap<u8, Node>,
    body: BTreeMap<u8, Node>,
    other: BTreeMap<u8, Node>,
}

#[derive(Debug, Clone)]
struct PlaceholderShape {
    ph_type: String,
    ph_idx: Option<String>,
    node: Node,
}

#[derive(Debug, Clone)]
struct MasterData {
    part: String,
    name: String,
    background: Option<Node>,
    shapes: Vec<Node>,
    placeholders: Vec<PlaceholderShape>,
    tx_styles: TxStyles,
    clr_map: ColorMap,
}

#[derive(Debug, Clone)]
struct LayoutData {
    part: String,
    name: String,
    background: Option<Node>,
    shapes: Vec<Node>,
    placeholders: Vec<PlaceholderShape>,
    clr_map_override: Option<Vec<(String, String)>>,
    show_master_sp: bool,
}

/// Master/layout/theme graph extracted from one package.
#[derive(Debug, Clone)]
pub struct MasterChain {
    slide_parts: Vec<String>,
    master_parts: Vec<String>,
    masters: BTreeMap<String, MasterData>,
    layouts: BTreeMap<String, LayoutData>,
    themes: BTreeMap<String, SourceTheme>,
    rels: BTreeMap<String, Vec<Relationship>>,
    media: BTreeMap<String, Vec<u8>>,
    presentation_theme: Option<String>,
}

impl MasterChain {
    /// Parses the inheritance parts of a `.pptx` package.
    ///
    /// The package is only read. Missing or malformed optional parts degrade
    /// gracefully: a deck without a layout/master simply resolves to its own
    /// XML plus any theme part found.
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        let mut archive =
            ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("open pptx: {e}"))?;
        let mut names = Vec::new();
        for index in 0..archive.len() {
            let Ok(file) = archive.by_index(index) else {
                continue;
            };
            let Ok(name) = file.name() else {
                continue;
            };
            names.push(name.to_string());
        }

        let mut rels: BTreeMap<String, Vec<Relationship>> = BTreeMap::new();
        let mut themes_xml: BTreeMap<String, String> = BTreeMap::new();
        let mut masters_xml: BTreeMap<String, String> = BTreeMap::new();
        let mut layouts_xml: BTreeMap<String, String> = BTreeMap::new();
        let mut media: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut presentation_xml: Option<String> = None;

        for name in names {
            let is_rels =
                name.ends_with(".rels") && (name.contains("/_rels/") || name.starts_with("_rels/"));
            if is_rels {
                let Some(bytes) = read_archive_part(&mut archive, &name) else {
                    continue;
                };
                let xml = String::from_utf8_lossy(&bytes);
                rels.insert(owner_of_rels(&name), parse_relationships(&xml));
                continue;
            }
            if name == "ppt/presentation.xml" {
                if let Some(bytes) = read_archive_part(&mut archive, &name) {
                    presentation_xml = Some(String::from_utf8_lossy(&bytes).into_owned());
                }
                continue;
            }
            if name.starts_with("ppt/theme/") && name.ends_with(".xml") {
                if let Some(bytes) = read_archive_part(&mut archive, &name) {
                    themes_xml.insert(name, String::from_utf8_lossy(&bytes).into_owned());
                }
                continue;
            }
            if name.starts_with("ppt/slideMasters/") && name.ends_with(".xml") {
                if let Some(bytes) = read_archive_part(&mut archive, &name) {
                    masters_xml.insert(name, String::from_utf8_lossy(&bytes).into_owned());
                }
                continue;
            }
            if name.starts_with("ppt/slideLayouts/") && name.ends_with(".xml") {
                if let Some(bytes) = read_archive_part(&mut archive, &name) {
                    layouts_xml.insert(name, String::from_utf8_lossy(&bytes).into_owned());
                }
                continue;
            }
            if name.starts_with("ppt/media/") {
                if let Some(bytes) = read_archive_part(&mut archive, &name) {
                    media.insert(name, bytes);
                }
            }
        }

        let mut themes = BTreeMap::new();
        for (part, xml) in themes_xml {
            if let Some(theme) = SourceTheme::parse(&xml) {
                themes.insert(part, theme);
            }
        }
        let presentation_theme = rels
            .get("ppt/presentation.xml")
            .and_then(|entries| entries.iter().find(|rel| rel.kind() == "theme"))
            .map(|rel| resolve_target("ppt/presentation.xml", &rel.target));

        let mut masters = BTreeMap::new();
        for (part, xml) in masters_xml {
            let master = parse_master(part.clone(), &xml);
            masters.insert(part, master);
        }
        let mut layouts = BTreeMap::new();
        for (part, xml) in layouts_xml {
            let layout = parse_layout(part.clone(), &xml);
            layouts.insert(part, layout);
        }

        let (slide_parts, mut master_parts) = match presentation_xml {
            Some(xml) => parse_presentation_order(&xml, &rels),
            None => (Vec::new(), Vec::new()),
        };
        let mut slide_parts = slide_parts;
        if slide_parts.is_empty() {
            if let Some(entries) = rels.get("ppt/presentation.xml") {
                for rel in entries.iter().filter(|rel| rel.kind() == "slide") {
                    let part = resolve_target("ppt/presentation.xml", &rel.target);
                    if !slide_parts.contains(&part) {
                        slide_parts.push(part);
                    }
                }
            }
        }
        if master_parts.is_empty() {
            if let Some(entries) = rels.get("ppt/presentation.xml") {
                for rel in entries.iter().filter(|rel| rel.kind() == "slideMaster") {
                    let part = resolve_target("ppt/presentation.xml", &rel.target);
                    if !master_parts.contains(&part) {
                        master_parts.push(part);
                    }
                }
            }
            if master_parts.is_empty() {
                master_parts.extend(masters.keys().cloned());
            }
        }
        Self::finish_load(
            slide_parts,
            master_parts,
            masters,
            layouts,
            themes,
            rels,
            media,
            presentation_theme,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_load(
        slide_parts: Vec<String>,
        master_parts: Vec<String>,
        masters: BTreeMap<String, MasterData>,
        layouts: BTreeMap<String, LayoutData>,
        themes: BTreeMap<String, SourceTheme>,
        rels: BTreeMap<String, Vec<Relationship>>,
        media: BTreeMap<String, Vec<u8>>,
        presentation_theme: Option<String>,
    ) -> Result<Self, String> {
        Ok(Self {
            slide_parts,
            master_parts,
            masters,
            layouts,
            themes,
            rels,
            media,
            presentation_theme,
        })
    }

    /// Slide part names in presentation order.
    pub fn slide_parts(&self) -> &[String] {
        &self.slide_parts
    }

    /// The presentation-level source theme, or a master theme/first theme.
    pub fn presentation_theme(&self) -> Option<PresentationTheme> {
        let part = self
            .presentation_theme
            .as_deref()
            .filter(|part| self.themes.contains_key(*part))
            .map(str::to_string)
            .or_else(|| {
                self.master_parts.iter().find_map(|part| {
                    self.master_theme_part(part)
                        .filter(|theme| self.themes.contains_key(theme))
                })
            })
            .or_else(|| self.themes.keys().next().cloned())?;
        let theme = self.themes.get(&part)?;
        let map = self
            .master_parts
            .iter()
            .find(|master| self.master_theme_part(master).as_deref() == Some(part.as_str()))
            .and_then(|master| self.masters.get(master))
            .map(|master| &master.clr_map);
        Some(match map {
            Some(map) => theme.to_presentation_theme_with_map(map),
            None => theme.to_presentation_theme(),
        })
    }

    /// A source theme mapped to the editor theme model for a given theme part.
    pub fn sample_theme(&self, theme_part: &str) -> Option<PresentationTheme> {
        let theme = self.themes.get(theme_part)?;
        let map = self
            .master_parts
            .iter()
            .find(|master| self.master_theme_part(master).as_deref() == Some(theme_part))
            .and_then(|master| self.masters.get(master))
            .map(|master| &master.clr_map);
        Some(match map {
            Some(map) => theme.to_presentation_theme_with_map(map),
            None => theme.to_presentation_theme(),
        })
    }

    /// Every parsed source theme.
    pub fn themes(&self) -> Vec<&SourceTheme> {
        self.themes.values().collect()
    }

    fn master_theme_part(&self, master_part: &str) -> Option<String> {
        self.related_part_by_kind(master_part, "theme")
    }

    fn theme_for_master(&self, master_part: &str) -> Option<&SourceTheme> {
        let part = self
            .master_theme_part(master_part)
            .filter(|part| self.themes.contains_key(part))
            .or_else(|| {
                self.presentation_theme
                    .clone()
                    .filter(|part| self.themes.contains_key(part))
            })
            .or_else(|| self.themes.keys().next().cloned())?;
        self.themes.get(&part)
    }

    fn related_part_by_kind(&self, owner: &str, kind: &str) -> Option<String> {
        let rel = self
            .rels
            .get(owner)?
            .iter()
            .find(|rel| rel.kind() == kind)?;
        Some(resolve_target(owner, &rel.target))
    }

    fn related_part(&self, owner: &str, id: &str) -> Option<String> {
        let rel = self.rels.get(owner)?.iter().find(|rel| rel.id == id)?;
        Some(resolve_target(owner, &rel.target))
    }

    fn layout_master_part(&self, layout_part: &str) -> Option<String> {
        self.related_part_by_kind(layout_part, "slideMaster")
            .or_else(|| {
                // Some producers omit the layout → master relationship and
                // declare ownership from the master side. Match by part, never
                // by the layout's display name: two masters can legitimately
                // ship layouts with the same name (#4263).
                self.masters
                    .keys()
                    .find(|master| {
                        self.rels.get(*master).is_some_and(|entries| {
                            entries.iter().any(|rel| {
                                rel.kind() == "slideLayout"
                                    && resolve_target(master.as_str(), &rel.target)
                                        == layout_part
                            })
                        })
                    })
                    .cloned()
            })
            .or_else(|| {
                if self.masters.len() == 1 {
                    self.masters.keys().next().cloned()
                } else {
                    None
                }
            })
    }

    /// Resolves the theme palette used by one slide's specific master chain.
    /// Every shape, chart and local scheme override on a mixed-template slide
    /// must use its own master's theme and colour map (#4263).
    pub(super) fn theme_colors_for_resolved(
        &self,
        resolved: &ResolvedSlide,
    ) -> Option<super::paint::ThemeColors> {
        let theme = resolved
            .theme_part
            .as_deref()
            .and_then(|part| self.themes.get(part))?;
        Some(super::paint::ThemeColors::from_source_theme(
            theme,
            &resolved.color_map,
        ))
    }

    fn slide_layout_part(&self, slide_part: &str) -> Option<String> {
        self.related_part_by_kind(slide_part, "slideLayout")
    }

    /// Resolves a slide's inherited page state.
    pub fn resolve_slide(&self, slide_part: &str, slide_xml: &str) -> ResolvedSlide {
        let doc = parse_xml(slide_xml);
        let slide_node = root_element(&doc, "sld");
        let layout_part = self.slide_layout_part(slide_part);
        let layout = layout_part
            .as_deref()
            .and_then(|part| self.layouts.get(part));
        let master_part = layout_part
            .as_deref()
            .and_then(|part| self.layout_master_part(part));
        let master = master_part
            .as_deref()
            .and_then(|part| self.masters.get(part));
        let theme_part = master_part
            .as_deref()
            .and_then(|part| self.master_theme_part(part))
            .filter(|part| self.themes.contains_key(part))
            .or_else(|| {
                self.presentation_theme
                    .clone()
                    .filter(|part| self.themes.contains_key(part))
            })
            .or_else(|| self.themes.keys().next().cloned());
        let theme = theme_part
            .as_deref()
            .and_then(|part| self.themes.get(part));

        let mut color_map = master
            .map(|master| master.clr_map.clone())
            .unwrap_or_default();
        if let Some(layout) = layout {
            if let Some(entries) = &layout.clr_map_override {
                color_map.apply_pairs(entries);
            }
        }
        if let Some(slide) = slide_node {
            if let Some(entries) = color_map_override_entries(slide) {
                color_map.apply_pairs(&entries);
            }
        }

        let background = self.resolve_background(
            slide_part,
            slide_node,
            layout,
            layout_part.as_deref(),
            master,
            master_part.as_deref(),
            theme,
            theme_part.as_deref(),
            &color_map,
        );
        let placeholders = resolve_placeholders(
            slide_node,
            layout,
            layout_part.as_deref(),
            master,
            master_part.as_deref(),
            theme,
            &color_map,
        );

        let mut inherited_elements = Vec::new();
        let slide_shows_master = slide_node
            .and_then(|node| node.bool_attr("showMasterSp"))
            .unwrap_or(true);
        if slide_shows_master {
            let layout_shows_master = layout.map(|layout| layout.show_master_sp).unwrap_or(true);
            let empty_tx = TxStyles::default();
            let master_tx = master.map(|master| &master.tx_styles).unwrap_or(&empty_tx);
            if layout_shows_master {
                if let (Some(master), Some(part)) = (master, master_part.as_deref()) {
                    inherited_elements.extend(self.artwork(
                        &master.shapes,
                        PartKind::Master,
                        part,
                        theme,
                        &color_map,
                        &master.tx_styles,
                    ));
                }
            }
            if let (Some(layout), Some(part)) = (layout, layout_part.as_deref()) {
                inherited_elements.extend(self.artwork(
                    &layout.shapes,
                    PartKind::Layout,
                    part,
                    theme,
                    &color_map,
                    master_tx,
                ));
            }
        }

        ResolvedSlide {
            slide_part: slide_part.to_string(),
            layout_part,
            master_part,
            theme_part,
            theme_name: theme.map(|theme| theme.name.clone()).unwrap_or_default(),
            background,
            color_map,
            placeholders,
            inherited_elements,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_background(
        &self,
        slide_part: &str,
        slide_node: Option<&Node>,
        layout: Option<&LayoutData>,
        layout_part: Option<&str>,
        master: Option<&MasterData>,
        master_part: Option<&str>,
        theme: Option<&SourceTheme>,
        theme_part: Option<&str>,
        map: &ColorMap,
    ) -> ResolvedBackground {
        if let Some(slide) = slide_node {
            if let Some(bg) = slide.child("cSld").and_then(|c_sld| c_sld.child("bg")) {
                if let Some(fill) =
                    background_from_bg_node(bg, slide_part, theme, map, &self.rels, &self.media)
                {
                    return ResolvedBackground {
                        source: PartKind::Slide,
                        part: slide_part.to_string(),
                        approximation: matches!(fill, BackgroundFill::Unsupported { .. }),
                        fill,
                    };
                }
            }
        }
        if let (Some(layout), Some(part)) = (layout, layout_part) {
            if let Some(bg) = layout.background.as_ref() {
                if let Some(fill) =
                    background_from_bg_node(bg, part, theme, map, &self.rels, &self.media)
                {
                    return ResolvedBackground {
                        source: PartKind::Layout,
                        part: part.to_string(),
                        approximation: matches!(fill, BackgroundFill::Unsupported { .. }),
                        fill,
                    };
                }
            }
        }
        if let (Some(master), Some(part)) = (master, master_part) {
            if let Some(bg) = master.background.as_ref() {
                if let Some(fill) =
                    background_from_bg_node(bg, part, theme, map, &self.rels, &self.media)
                {
                    return ResolvedBackground {
                        source: PartKind::Master,
                        part: part.to_string(),
                        approximation: matches!(fill, BackgroundFill::Unsupported { .. }),
                        fill,
                    };
                }
            }
        }
        let color = theme
            .and_then(|theme| {
                let slot = map.resolve_slot("bg1");
                theme.colors.get(&slot).cloned()
            })
            .unwrap_or_else(|| "#ffffff".to_string());
        ResolvedBackground {
            source: PartKind::Theme,
            part: theme_part.unwrap_or("").to_string(),
            fill: BackgroundFill::Solid(color),
            approximation: false,
        }
    }

    fn artwork(
        &self,
        shapes: &[Node],
        origin: PartKind,
        part: &str,
        theme: Option<&SourceTheme>,
        map: &ColorMap,
        tx_styles: &TxStyles,
    ) -> Vec<InheritedElement> {
        let mut out = Vec::new();
        for shape in shapes {
            if let Some(element) =
                self.inherited_element(shape, origin, part, theme, map, tx_styles)
            {
                out.push(element);
            }
        }
        out
    }

    fn inherited_element(
        &self,
        node: &Node,
        origin: PartKind,
        part: &str,
        theme: Option<&SourceTheme>,
        map: &ColorMap,
        tx_styles: &TxStyles,
    ) -> Option<InheritedElement> {
        if shape_hidden(node) || placeholder_info(node).is_some() {
            return None;
        }
        let frame = shape_frame(node)?;
        let c_nv_pr = node.find_descendant("cNvPr");
        let id = c_nv_pr
            .and_then(|node| node.attr("id"))
            .map(str::to_string);
        let name = c_nv_pr
            .and_then(|node| node.attr("name"))
            .map(str::to_string);
        let is_picture = node.is("pic");
        let sp_pr = node.children.iter().find(|child| child.is("spPr"));
        let explicit_no_fill = sp_pr.is_some_and(|props| props.children.iter().any(|c| c.is("noFill")));
        let preset = sp_pr
            .and_then(|props| props.child("prstGeom"))
            .and_then(|geom| geom.attr("prst"))
            .map(str::to_string);
        let (mut fill, opacity) = sp_pr
            .map(|props| shape_fill_color(props, theme, map, None))
            .unwrap_or((None, None));
        if fill.is_none() && !explicit_no_fill {
            fill = node
                .child("style")
                .and_then(|style| style.child("fillRef"))
                .and_then(|fill_ref| {
                    if fill_ref
                        .attr("idx")
                        .and_then(|value| value.trim().parse::<i64>().ok())
                        == Some(0)
                    {
                        None
                    } else {
                        resolve_color(fill_ref, theme, Some(map), None)
                    }
                });
        }
        let stroke = sp_pr
            .and_then(|props| props.child("ln"))
            .and_then(|line| shape_fill_color(line, theme, map, None).0);

        let mut text = None;
        let mut style = ResolvedTextStyle::default();
        if let Some(tx_body) = node.child("txBody") {
            let lines = text_lines(tx_body);
            if !lines.is_empty() {
                text = Some(lines.join("\n"));
            }
            style = master_style_for_level(tx_styles, "other", 1, theme, map);
            if let Some(paragraph) = tx_body.child("p") {
                apply_paragraph_node(&mut style, paragraph, theme, map);
            }
        }

        let mut image_src = None;
        let mut media_part = None;
        if is_picture {
            if let Some(blip) = node.find_descendant("blip") {
                if let Some(rel_id) = blip
                    .attr("r:embed")
                    .or_else(|| blip.attr("embed"))
                    .or_else(|| blip.attr_local("embed"))
                {
                    if let Some(target) = self.related_part(part, rel_id) {
                        if let Some(src) = data_uri_for_part(&self.media, &target) {
                            image_src = Some(src);
                        }
                        media_part = Some(target);
                    }
                }
            }
        }

        Some(InheritedElement {
            origin,
            part: part.to_string(),
            id,
            name,
            kind: if is_picture {
                InheritedElementKind::Picture
            } else {
                InheritedElementKind::Shape
            },
            frame,
            rotation: frame.rotation,
            preset,
            fill,
            stroke,
            opacity,
            text,
            style,
            image_src,
            media_part,
        })
    }

    /// Master summaries for the master editor: identity, theme palette/fonts,
    /// resolved background and the layouts it owns with slide counts.
    pub fn masters(&self) -> Vec<MasterSummary> {
        let mut ordered: Vec<String> = Vec::new();
        for part in &self.master_parts {
            if self.masters.contains_key(part) && !ordered.contains(part) {
                ordered.push(part.clone());
            }
        }
        for part in self.masters.keys() {
            if !ordered.contains(part) {
                ordered.push(part.clone());
            }
        }
        ordered
            .into_iter()
            .filter_map(|part| self.masters.get(&part).map(|master| {
                let layouts: Vec<LayoutSummary> = self
                    .layouts
                    .values()
                    .filter(|layout| {
                        self.layout_master_part(&layout.part).as_deref() == Some(part.as_str())
                    })
                    .map(|layout| self.layout_summary(layout))
                    .collect();
                let slide_count = self
                    .slide_parts
                    .iter()
                    .filter(|slide_part| {
                        self.slide_layout_part(slide_part.as_str())
                            .and_then(|layout_part| self.layout_master_part(&layout_part))
                            .as_deref()
                            == Some(part.as_str())
                    })
                    .count();
                let theme_part = self.master_theme_part(&part);
                let theme = theme_part
                    .as_deref()
                    .and_then(|theme_part| self.themes.get(theme_part));
                let background = self.master_background(master, theme);
                MasterSummary {
                    part: part.clone(),
                    name: master.name.clone(),
                    theme_part,
                    theme_name: theme.map(|theme| theme.name.clone()).unwrap_or_default(),
                    palette: theme.map(|theme| theme.colors.clone()).unwrap_or_default(),
                    major_font: theme.and_then(|theme| theme.major_font.clone()),
                    minor_font: theme.and_then(|theme| theme.minor_font.clone()),
                    background,
                    slide_count,
                    layouts,
                }
            }))
            .collect()
    }

    /// Layout summaries for the master editor, with placeholder kinds and
    /// effective backdrop for layout thumbnails.
    pub fn layouts(&self) -> Vec<LayoutSummary> {
        self.layouts.values().map(|layout| self.layout_summary(layout)).collect()
    }

    fn layout_summary(&self, layout: &LayoutData) -> LayoutSummary {
        let master_part = self.layout_master_part(&layout.part);
        let master = master_part.as_deref().and_then(|part| self.masters.get(part));
        let theme = master_part
            .as_deref()
            .and_then(|part| self.theme_for_master(part))
            .or_else(|| {
                let fallback_part = self
                    .presentation_theme
                    .as_deref()
                    .or_else(|| self.themes.keys().next().map(String::as_str))?;
                self.themes.get(fallback_part)
            });
        let mut map = master
            .map(|master| master.clr_map.clone())
            .unwrap_or_default();
        if let Some(entries) = &layout.clr_map_override {
            map.apply_pairs(entries);
        }
        let mut placeholder_types: Vec<String> = layout
            .placeholders
            .iter()
            .map(|placeholder| placeholder.ph_type.clone())
            .collect();
        placeholder_types.sort();
        placeholder_types.dedup();
        let background = if let Some(bg) = layout.background.as_ref() {
            background_from_bg_node(
                bg,
                &layout.part,
                theme,
                &map,
                &self.rels,
                &self.media,
            )
            .unwrap_or_else(|| {
                master
                    .map(|master| self.master_background(master, theme))
                    .unwrap_or_else(|| BackgroundFill::Solid("#ffffff".to_string()))
            })
        } else if let Some(master) = master {
            self.master_background(master, theme)
        } else {
            theme
                .and_then(|theme| theme.resolve_scheme("bg1", &map))
                .map(BackgroundFill::Solid)
                .unwrap_or_else(|| BackgroundFill::Solid("#ffffff".to_string()))
        };
        LayoutSummary {
            part: layout.part.clone(),
            name: layout.name.clone(),
            master_part,
            slide_count: self
                .slide_parts
                .iter()
                .filter(|slide_part| {
                    self.slide_layout_part(slide_part.as_str()).as_deref()
                        == Some(layout.part.as_str())
                })
                .count(),
            placeholder_types,
            background,
        }
    }

    fn master_background(
        &self,
        master: &MasterData,
        theme: Option<&SourceTheme>,
    ) -> BackgroundFill {
        if let Some(bg) = master.background.as_ref() {
            if let Some(fill) = background_from_bg_node(
                bg,
                &master.part,
                theme,
                &master.clr_map,
                &self.rels,
                &self.media,
            ) {
                return fill;
            }
        }
        theme
            .and_then(|theme| theme.resolve_scheme("bg1", &master.clr_map))
            .map(BackgroundFill::Solid)
            .unwrap_or_else(|| BackgroundFill::Solid("#ffffff".to_string()))
    }
}

/// A master card for the master editor.
#[derive(Debug, Clone, PartialEq)]
pub struct MasterSummary {
    pub part: String,
    pub name: String,
    pub theme_part: Option<String>,
    pub theme_name: String,
    /// Theme slot colours (`dk1`, `lt1`, `accent1`, …) for live samples.
    pub palette: BTreeMap<String, String>,
    pub major_font: Option<String>,
    pub minor_font: Option<String>,
    pub background: BackgroundFill,
    pub slide_count: usize,
    pub layouts: Vec<LayoutSummary>,
}

/// A layout thumbnail card for the master editor.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSummary {
    pub part: String,
    pub name: String,
    pub master_part: Option<String>,
    pub slide_count: usize,
    pub placeholder_types: Vec<String>,
    pub background: BackgroundFill,
}

// ---------------------------------------------------------------------------
// Package helpers
// ---------------------------------------------------------------------------

fn read_archive_part(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let mut file = archive.by_name(name).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn owner_of_rels(name: &str) -> String {
    if name == "_rels/.rels" {
        return String::new();
    }
    let Some((prefix, file)) = name.rsplit_once("/_rels/") else {
        return String::new();
    };
    let file = file.strip_suffix(".rels").unwrap_or(file);
    format!("{prefix}/{file}")
}

fn parse_relationships(xml: &str) -> Vec<Relationship> {
    let doc = parse_xml(xml);
    let mut nodes = Vec::new();
    doc.collect_descendants("Relationship", &mut nodes);
    nodes
        .into_iter()
        .filter_map(|node| {
            let id = node
                .attr("Id")
                .or_else(|| node.attr("id"))?
                .to_string();
            let rel_type = node
                .attr("Type")
                .or_else(|| node.attr("type"))?
                .to_string();
            let target = node
                .attr("Target")
                .or_else(|| node.attr("target"))?
                .to_string();
            Some(Relationship {
                id,
                rel_type,
                target,
            })
        })
        .collect()
}

fn resolve_target(owner_part: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or(target);
    let target = target.replace('\\', "/");
    if target.starts_with('/') {
        return normalize_path(target.trim_start_matches('/'));
    }
    let base = owner_part
        .rsplit_once('/')
        .map(|(directory, _)| directory)
        .unwrap_or("");
    let joined = if base.is_empty() {
        target
    } else {
        format!("{base}/{target}")
    };
    normalize_path(&joined)
}

fn normalize_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

fn data_uri_for_part(media: &BTreeMap<String, Vec<u8>>, part: &str) -> Option<String> {
    let bytes = media.get(part)?;
    let extension = part.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mime = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        _ => "image/png",
    };
    Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

fn parse_presentation_order(
    xml: &str,
    rels: &BTreeMap<String, Vec<Relationship>>,
) -> (Vec<String>, Vec<String>) {
    let doc = parse_xml(xml);
    let presentation = root_element(&doc, "presentation");
    let owner = "ppt/presentation.xml";
    let mut slides = Vec::new();
    let mut masters = Vec::new();
    if let Some(presentation) = presentation {
        if let Some(list) = presentation.child("sldIdLst") {
            for entry in list.children_named("sldId") {
                if let Some(rid) = entry.relationship_id_attr() {
                    if let Some(rel) = rels
                        .get(owner)
                        .and_then(|rels| rels.iter().find(|rel| rel.id == rid))
                    {
                        slides.push(resolve_target(owner, &rel.target));
                    }
                }
            }
        }
        if let Some(list) = presentation.child("sldMasterIdLst") {
            for entry in list.children_named("sldMasterId") {
                if let Some(rid) = entry.relationship_id_attr() {
                    if let Some(rel) = rels
                        .get(owner)
                        .and_then(|rels| rels.iter().find(|rel| rel.id == rid))
                    {
                        masters.push(resolve_target(owner, &rel.target));
                    }
                }
            }
        }
    }
    (slides, masters)
}

// ---------------------------------------------------------------------------
// Master / layout XML parsing
// ---------------------------------------------------------------------------

fn parse_master(part: String, xml: &str) -> MasterData {
    let doc = parse_xml(xml);
    let root = root_element(&doc, "sldMaster");
    let c_sld = root.and_then(|node| node.child("cSld"));
    let name = c_sld
        .and_then(|node| node.attr("name"))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| part.clone());
    let background = c_sld.and_then(|node| node.child("bg")).cloned();
    let clr_map = root
        .and_then(|node| node.child("clrMap"))
        .map(ColorMap::from_master_node)
        .unwrap_or_default();
    let sp_tree = c_sld.and_then(|node| node.child("spTree"));
    let shapes = sp_tree_shapes(sp_tree);
    let placeholders = shapes
        .iter()
        .filter_map(|node| placeholder_of_node(node))
        .collect();
    let tx_styles = root
        .and_then(|node| node.find_descendant("txStyles"))
        .map(parse_tx_styles)
        .unwrap_or_default();
    MasterData {
        part,
        name,
        background,
        shapes,
        placeholders,
        tx_styles,
        clr_map,
    }
}

fn parse_layout(part: String, xml: &str) -> LayoutData {
    let doc = parse_xml(xml);
    let root = root_element(&doc, "sldLayout");
    let c_sld = root.and_then(|node| node.child("cSld"));
    let name = c_sld
        .and_then(|node| node.attr("name"))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| part.clone());
    let background = c_sld.and_then(|node| node.child("bg")).cloned();
    let clr_map_override = root.and_then(color_map_override_entries);
    let show_master_sp = root
        .and_then(|node| node.bool_attr("showMasterSp"))
        .unwrap_or(true);
    let sp_tree = c_sld.and_then(|node| node.child("spTree"));
    let shapes = sp_tree_shapes(sp_tree);
    let placeholders = shapes
        .iter()
        .filter_map(|node| placeholder_of_node(node))
        .collect();
    LayoutData {
        part,
        name,
        background,
        shapes,
        placeholders,
        clr_map_override,
        show_master_sp,
    }
}

fn color_map_override_entries(root: &Node) -> Option<Vec<(String, String)>> {
    let override_node = root
        .child("clrMapOvr")
        .and_then(|node| node.find_descendant("overrideClrMapping"))?;
    let entries = ColorMap::entries_from_node(override_node);
    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

fn sp_tree_shapes(sp_tree: Option<&Node>) -> Vec<Node> {
    let Some(sp_tree) = sp_tree else {
        return Vec::new();
    };
    sp_tree
        .children
        .iter()
        .filter(|child| child.is("sp") || child.is("pic") || child.is("cxnSp"))
        .cloned()
        .collect()
}

fn placeholder_info(node: &Node) -> Option<(Option<String>, Option<String>)> {
    let non_visual = node.children.iter().find(|child| {
        matches!(
            child.local(),
            "nvSpPr" | "nvPicPr" | "nvGraphicFramePr" | "nvCxnSpPr"
        )
    })?;
    let non_visual_props = non_visual.child("nvPr")?;
    let placeholder = non_visual_props.child("ph")?;
    let ph_type = placeholder
        .attr("type")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let ph_idx = placeholder
        .attr("idx")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    Some((ph_type, ph_idx))
}

fn placeholder_of_node(node: &Node) -> Option<PlaceholderShape> {
    let (raw_type, ph_idx) = placeholder_info(node)?;
    Some(PlaceholderShape {
        ph_type: normalize_ph_type(raw_type.as_deref()),
        ph_idx,
        node: node.clone(),
    })
}

fn normalize_ph_type(raw: Option<&str>) -> String {
    let value = raw.unwrap_or("body").trim();
    if value.is_empty() {
        "body".to_string()
    } else {
        value.to_string()
    }
}

fn placeholder_family(kind: &str) -> &str {
    match kind {
        "title" | "ctrTitle" => "title",
        "dt" | "ftr" | "sldNum" => kind,
        "body" | "subTitle" | "obj" | "pic" | "tbl" | "chart" | "dgm" | "media" | "clipArt" => {
            "body"
        }
        other => other,
    }
}

fn find_layout_placeholder<'a>(
    placeholders: &'a [PlaceholderShape],
    ph_idx: Option<&str>,
    ph_type: &str,
) -> Option<&'a PlaceholderShape> {
    if let Some(idx) = ph_idx {
        if let Some(found) = placeholders
            .iter()
            .find(|placeholder| placeholder.ph_idx.as_deref() == Some(idx))
        {
            return Some(found);
        }
    }
    if let Some(found) = placeholders
        .iter()
        .find(|placeholder| placeholder.ph_type.eq_ignore_ascii_case(ph_type))
    {
        return Some(found);
    }
    let family = placeholder_family(ph_type);
    placeholders
        .iter()
        .find(|placeholder| placeholder_family(&placeholder.ph_type) == family)
}

fn find_master_placeholder<'a>(
    placeholders: &'a [PlaceholderShape],
    ph_idx: Option<&str>,
    ph_type: &str,
) -> Option<&'a PlaceholderShape> {
    if let Some(idx) = ph_idx {
        if let Some(found) = placeholders
            .iter()
            .find(|placeholder| placeholder.ph_idx.as_deref() == Some(idx))
        {
            return Some(found);
        }
    }
    if let Some(found) = placeholders
        .iter()
        .find(|placeholder| placeholder.ph_type.eq_ignore_ascii_case(ph_type))
    {
        return Some(found);
    }
    let family = placeholder_family(ph_type);
    placeholders
        .iter()
        .find(|placeholder| placeholder_family(&placeholder.ph_type) == family)
}

fn placeholder_style_kind(ph_type: &str) -> &'static str {
    match ph_type {
        "title" | "ctrTitle" => "title",
        "dt" | "ftr" | "sldNum" => "other",
        _ => "body",
    }
}

fn collect_level_nodes(container: Option<&Node>) -> BTreeMap<u8, Node> {
    let mut levels = BTreeMap::new();
    let Some(container) = container else {
        return levels;
    };
    for child in &container.children {
        if let Some(level) = level_from_node_name(local_name(&child.name)) {
            levels.insert(level, child.clone());
        }
    }
    levels
}

fn level_from_node_name(local: &str) -> Option<u8> {
    let rest = local.strip_prefix("lvl")?;
    let number = rest.strip_suffix("pPr")?;
    number.parse::<u8>().ok().filter(|level| (1..=9).contains(level))
}

fn parse_tx_styles(tx_styles: &Node) -> TxStyles {
    TxStyles {
        title: collect_level_nodes(tx_styles.child("titleStyle")),
        body: collect_level_nodes(tx_styles.child("bodyStyle")),
        other: collect_level_nodes(tx_styles.child("otherStyle")),
    }
}

fn master_style_for_level(
    tx_styles: &TxStyles,
    kind: &str,
    level: u8,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
) -> ResolvedTextStyle {
    let mut style = ResolvedTextStyle::default();
    let levels = match kind {
        "title" => &tx_styles.title,
        "body" => &tx_styles.body,
        _ => &tx_styles.other,
    };
    if let Some(node) = levels.get(&level) {
        apply_level_node(&mut style, node, theme, map);
    } else if level > 1 {
        if let Some(node) = levels.get(&1) {
            apply_level_node(&mut style, node, theme, map);
        }
    }
    style
}

fn apply_level_node(
    style: &mut ResolvedTextStyle,
    level_node: &Node,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
) {
    if let Some(align) = level_node.attr("algn").and_then(normalize_align) {
        style.align = Some(align);
    }
    if let Some(line_spacing) = level_node.child("lnSpc") {
        if let Some(percent) = line_spacing
            .child("spcPct")
            .and_then(|pct| pct.attr("val"))
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| *value > 0.0)
        {
            style.line_height = Some(percent / 100_000.0);
        }
    }
    if let Some(run_props) = level_node
        .child("defRPr")
        .or_else(|| level_node.child("rPr"))
        .or_else(|| level_node.child("endParaRPr"))
    {
        apply_run_properties(style, run_props, theme, map);
    }
}

fn apply_run_properties(
    style: &mut ResolvedTextStyle,
    run_props: &Node,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
) {
    if let Some(size) = run_props
        .attr("sz")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        style.font_size = Some(size / 75.0);
    }
    if let Some(bold) = run_props.attr("b").and_then(parse_bool) {
        style.bold = Some(bold);
    }
    if let Some(italic) = run_props.attr("i").and_then(parse_bool) {
        style.italic = Some(italic);
    }
    if let Some(fill) = run_props
        .children
        .iter()
        .find(|child| matches!(child.local(), "solidFill" | "gradFill" | "noFill" | "pattFill"))
    {
        match fill.local() {
            "solidFill" => {
                if let Some(color) = resolve_color(fill, theme, Some(map), None) {
                    style.color = Some(color);
                    style.color_approximated = false;
                }
            }
            "gradFill" => {
                if let Some(color) = first_gradient_stop_color(fill, theme, map, None) {
                    style.color = Some(color);
                    style.color_approximated = false;
                }
            }
            "pattFill" => {
                if let Some(foreground) = fill.child("fgClr") {
                    if let Some(color) = resolve_color(foreground, theme, Some(map), None) {
                        style.color = Some(color);
                    }
                }
            }
            _ => {}
        }
    } else if let Some(color_node) = run_props.children.iter().find(|child| is_color_element(child)) {
        if let Some(color) = resolve_color(color_node, theme, Some(map), None) {
            style.color = Some(color);
        }
    }
    if let Some(latin) = run_props.child("latin") {
        if let Some(typeface) = latin.attr("typeface") {
            if let Some(font) = resolve_typeface(typeface, theme) {
                style.font_family = Some(font);
            }
        }
    }
}

fn resolve_typeface(typeface: &str, theme: Option<&SourceTheme>) -> Option<String> {
    let trimmed = typeface.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("+mj-") {
        return theme
            .and_then(|theme| theme.major_font.clone())
            .or_else(|| Some(trimmed.to_string()));
    }
    if lower.starts_with("+mn-") {
        return theme
            .and_then(|theme| theme.minor_font.clone())
            .or_else(|| Some(trimmed.to_string()));
    }
    Some(trimmed.to_string())
}

fn apply_placeholder_style(
    style: &mut ResolvedTextStyle,
    placeholder_node: &Node,
    level: u8,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
    include_paragraph: bool,
) {
    let Some(tx_body) = placeholder_node.child("txBody") else {
        return;
    };
    if let Some(list_style) = tx_body.child("lstStyle") {
        if let Some(level_node) = list_style
            .children
            .iter()
            .find(|child| level_from_node_name(local_name(&child.name)) == Some(level))
        {
            apply_level_node(style, level_node, theme, map);
        }
    }
    if level == 1 && include_paragraph {
        if let Some(paragraph) = tx_body.child("p") {
            apply_paragraph_node(style, paragraph, theme, map);
        }
    }
}

fn apply_paragraph_node(
    style: &mut ResolvedTextStyle,
    paragraph: &Node,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
) {
    if let Some(paragraph_props) = paragraph.child("pPr") {
        if let Some(align) = paragraph_props.attr("algn").and_then(normalize_align) {
            style.align = Some(align);
        }
        if let Some(line_spacing) = paragraph_props.child("lnSpc") {
            if let Some(percent) = line_spacing
                .child("spcPct")
                .and_then(|pct| pct.attr("val"))
                .and_then(|value| value.trim().parse::<f64>().ok())
                .filter(|value| *value > 0.0)
            {
                style.line_height = Some(percent / 100_000.0);
            }
        }
        if let Some(def_r_pr) = paragraph_props.child("defRPr") {
            apply_run_properties(style, def_r_pr, theme, map);
        }
    }
    let run_props = paragraph
        .children
        .iter()
        .filter(|child| child.is("r"))
        .find_map(|run| run.child("rPr"))
        .or_else(|| paragraph.child("endParaRPr"));
    if let Some(run_props) = run_props {
        apply_run_properties(style, run_props, theme, map);
    }
}

fn default_body() -> ResolvedBody {
    ResolvedBody {
        insets: ResolvedInsets {
            left: BODY_INSET_LR_EMU / EMU_PER_PX,
            right: BODY_INSET_LR_EMU / EMU_PER_PX,
            top: BODY_INSET_TB_EMU / EMU_PER_PX,
            bottom: BODY_INSET_TB_EMU / EMU_PER_PX,
        },
        anchor: "top".to_string(),
        wrap: "square".to_string(),
    }
}

fn apply_body_node(body: &mut ResolvedBody, node: &Node) {
    let Some(body_pr) = node.find_descendant("bodyPr") else {
        return;
    };
    if let Some(value) = body_pr
        .attr("lIns")
        .and_then(|value| value.trim().parse::<f64>().ok())
    {
        body.insets.left = value / EMU_PER_PX;
    }
    if let Some(value) = body_pr
        .attr("rIns")
        .and_then(|value| value.trim().parse::<f64>().ok())
    {
        body.insets.right = value / EMU_PER_PX;
    }
    if let Some(value) = body_pr
        .attr("tIns")
        .and_then(|value| value.trim().parse::<f64>().ok())
    {
        body.insets.top = value / EMU_PER_PX;
    }
    if let Some(value) = body_pr
        .attr("bIns")
        .and_then(|value| value.trim().parse::<f64>().ok())
    {
        body.insets.bottom = value / EMU_PER_PX;
    }
    if let Some(anchor) = body_pr.attr("anchor") {
        body.anchor = match anchor.trim() {
            "ctr" | "center" | "middle" => "middle",
            "b" | "bottom" => "bottom",
            "t" | "top" => "top",
            other => other,
        }
        .to_string();
    }
    if let Some(wrap) = body_pr.attr("wrap") {
        let trimmed = wrap.trim();
        if !trimmed.is_empty() {
            body.wrap = trimmed.to_string();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_placeholders(
    slide_node: Option<&Node>,
    layout: Option<&LayoutData>,
    layout_part: Option<&str>,
    master: Option<&MasterData>,
    master_part: Option<&str>,
    theme: Option<&SourceTheme>,
    color_map: &ColorMap,
) -> Vec<ResolvedPlaceholder> {
    let mut resolved = Vec::new();
    let Some(slide_node) = slide_node else {
        return resolved;
    };
    let Some(sp_tree) = slide_node
        .child("cSld")
        .and_then(|c_sld| c_sld.child("spTree"))
    else {
        return resolved;
    };
    let mut shape_index = 0usize;
    for shape in &sp_tree.children {
        if !shape.is("sp") {
            continue;
        }
        let current_index = shape_index;
        shape_index += 1;
        let Some((raw_type, ph_idx)) = placeholder_info(shape) else {
            continue;
        };
        let ph_type = normalize_ph_type(raw_type.as_deref());
        let layout_placeholder = layout.and_then(|layout| {
            find_layout_placeholder(&layout.placeholders, ph_idx.as_deref(), &ph_type)
        });
        let master_lookup_type = layout_placeholder
            .map(|placeholder| placeholder.ph_type.as_str())
            .unwrap_or(ph_type.as_str());
        let master_lookup_idx = layout_placeholder
            .and_then(|placeholder| placeholder.ph_idx.as_deref())
            .or(ph_idx.as_deref());
        let master_placeholder = master.and_then(|master| {
            find_master_placeholder(
                &master.placeholders,
                master_lookup_idx,
                master_lookup_type,
            )
        });

        let (frame, frame_source) = if let Some(frame) = shape_frame(shape) {
            (Some(frame), Some(PartKind::Slide))
        } else if let Some(frame) = layout_placeholder.and_then(|placeholder| shape_frame(&placeholder.node)) {
            (Some(frame), layout_part.map(|_| PartKind::Layout))
        } else if let Some(frame) = master_placeholder.and_then(|placeholder| shape_frame(&placeholder.node)) {
            (Some(frame), master_part.map(|_| PartKind::Master))
        } else {
            (None, None)
        };

        let mut body = default_body();
        if let Some(placeholder) = master_placeholder {
            apply_body_node(&mut body, &placeholder.node);
        }
        if let Some(placeholder) = layout_placeholder {
            apply_body_node(&mut body, &placeholder.node);
        }
        apply_body_node(&mut body, shape);

        let fill = [
            Some(shape),
            layout_placeholder.map(|placeholder| &placeholder.node),
            master_placeholder.map(|placeholder| &placeholder.node),
        ]
        .into_iter()
        .flatten()
        .find_map(|node| placeholder_fill(node, theme, color_map));

        let style_kind = placeholder_style_kind(&ph_type);
        let mut level_styles = Vec::with_capacity(9);
        for level in 1u8..=9 {
            let mut style = ResolvedTextStyle::default();
            if let Some(master) = master {
                style = master_style_for_level(
                    &master.tx_styles,
                    style_kind,
                    level,
                    theme,
                    color_map,
                );
            }
            if let Some(placeholder) = master_placeholder {
                apply_placeholder_style(
                    &mut style,
                    &placeholder.node,
                    level,
                    theme,
                    color_map,
                    true,
                );
            }
            if let Some(placeholder) = layout_placeholder {
                apply_placeholder_style(
                    &mut style,
                    &placeholder.node,
                    level,
                    theme,
                    color_map,
                    true,
                );
            }
            apply_placeholder_style(&mut style, shape, level, theme, color_map, false);
            level_styles.push(style);
        }

        resolved.push(ResolvedPlaceholder {
            shape_index: current_index,
            ph_type,
            ph_idx,
            frame,
            frame_source,
            layout_part: layout_part.map(str::to_string),
            master_part: master_part.map(str::to_string),
            fill,
            level_styles,
            body,
        });
    }
    resolved
}

// ---------------------------------------------------------------------------
// Geometry, fills and shape helpers
// ---------------------------------------------------------------------------

fn shape_frame(node: &Node) -> Option<ResolvedFrame> {
    let sp_pr = node
        .children
        .iter()
        .find(|child| matches!(child.local(), "spPr" | "grpSpPr"))?;
    let xfrm = sp_pr.child("xfrm")?;
    let off = xfrm.child("off")?;
    let ext = xfrm.child("ext")?;
    let x = off.attr("x")?.trim().parse::<f64>().ok()? / EMU_PER_PX;
    let y = off.attr("y")?.trim().parse::<f64>().ok()? / EMU_PER_PX;
    let cx = ext.attr("cx")?.trim().parse::<f64>().ok()?;
    let cy = ext.attr("cy")?.trim().parse::<f64>().ok()?;
    let rotation = xfrm
        .attr("rot")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .map(|value| value / 60_000.0)
        .unwrap_or(0.0);
    Some(ResolvedFrame {
        x,
        y,
        width: extent_px(cx.round() as i64),
        height: extent_px(cy.round() as i64),
        rotation,
    })
}

fn shape_hidden(node: &Node) -> bool {
    if node.bool_attr("hidden") == Some(true) {
        return true;
    }
    let mut nodes = Vec::new();
    node.collect_descendants("cNvPr", &mut nodes);
    nodes
        .into_iter()
        .any(|node| node.bool_attr("hidden") == Some(true))
}

fn background_from_bg_node(
    bg_node: &Node,
    owner_part: &str,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
    rels: &BTreeMap<String, Vec<Relationship>>,
    media: &BTreeMap<String, Vec<u8>>,
) -> Option<BackgroundFill> {
    if let Some(bg_pr) = bg_node.child("bgPr") {
        let fill_node = bg_pr.children.iter().find(|child| {
            matches!(
                child.local(),
                "solidFill" | "gradFill" | "blipFill" | "pattFill" | "noFill" | "grpFill"
            )
        });
        return fill_node.map(|node| {
            parse_fill_node(node, owner_part, theme, map, rels, media, None)
        });
    }
    if let Some(bg_ref) = bg_node.child("bgRef") {
        let idx = bg_ref
            .attr("idx")
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if idx == 0 {
            return Some(BackgroundFill::None);
        }
        let placeholder = bg_ref
            .children
            .iter()
            .find(|child| is_color_element(child))
            .and_then(|node| resolve_color(node, theme, Some(map), None))
            .and_then(|hex| Rgb::from_hex(&hex));
        let template = match theme {
            Some(theme) if idx <= 999 => theme.fill_styles.get(idx.saturating_sub(1)),
            Some(theme) if idx >= 1001 => theme.bg_fill_styles.get(idx - 1001),
            _ => None,
        };
        if let Some(template) = template {
            return Some(parse_fill_node(
                template,
                owner_part,
                theme,
                map,
                rels,
                media,
                placeholder,
            ));
        }
        if let Some(rgb) = placeholder {
            return Some(BackgroundFill::Solid(rgb.to_hex()));
        }
        return Some(BackgroundFill::Unsupported {
            kind: "bgRef".to_string(),
            color: None,
        });
    }
    None
}

fn parse_fill_node(
    fill_node: &Node,
    owner_part: &str,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
    rels: &BTreeMap<String, Vec<Relationship>>,
    media: &BTreeMap<String, Vec<u8>>,
    placeholder: Option<Rgb>,
) -> BackgroundFill {
    match fill_node.local() {
        "noFill" => BackgroundFill::None,
        "solidFill" => match resolve_color(fill_node, theme, Some(map), placeholder) {
            Some(color) => BackgroundFill::Solid(color),
            None => BackgroundFill::Unsupported {
                kind: "solidFill".to_string(),
                color: placeholder.map(Rgb::to_hex),
            },
        },
        "gradFill" => {
            let mut stops = Vec::new();
            if let Some(stop_list) = fill_node.child("gsLst") {
                for stop_node in stop_list.children_named("gs") {
                    let position = stop_node
                        .attr("pos")
                        .and_then(|value| value.trim().parse::<f64>().ok())
                        .map(|value| (value / 100_000.0).clamp(0.0, 1.0))
                        .unwrap_or(0.0);
                    if let Some(color) =
                        resolve_color(stop_node, theme, Some(map), placeholder)
                    {
                        stops.push(ResolvedGradientStop { position, color });
                    }
                }
            }
            stops.sort_by(|left, right| {
                left.position
                    .partial_cmp(&right.position)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            if stops.is_empty() {
                return BackgroundFill::Unsupported {
                    kind: "gradFill".to_string(),
                    color: placeholder.map(Rgb::to_hex),
                };
            }
            let (gradient_type, angle) = if let Some(linear) = fill_node.child("lin") {
                let angle = linear
                    .attr("ang")
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .map(|value| value / 60_000.0)
                    .unwrap_or(0.0);
                ("linear".to_string(), angle)
            } else if fill_node.child("path").is_some() {
                ("radial".to_string(), 0.0)
            } else {
                ("linear".to_string(), 0.0)
            };
            BackgroundFill::Gradient {
                gradient_type,
                angle,
                stops,
            }
        }
        "blipFill" => {
            let blip = fill_node
                .find_descendant("blip")
                .or_else(|| fill_node.child("blip"));
            let rel_id = blip.and_then(|blip| {
                blip.attr("r:embed")
                    .or_else(|| blip.attr("embed"))
                    .or_else(|| blip.attr_local("embed"))
            });
            let target = rel_id.and_then(|rel_id| {
                rels.get(owner_part)?
                    .iter()
                    .find(|rel| rel.id == rel_id)
                    .map(|rel| resolve_target(owner_part, &rel.target))
            });
            if let Some(target) = target.clone() {
                if let Some(src) = data_uri_for_part(media, &target) {
                    let fit = if fill_node.child("tile").is_some() {
                        "tile"
                    } else if fill_node.child("srcRect").is_some() {
                        "cover"
                    } else {
                        "cover"
                    };
                    return BackgroundFill::Image {
                        src,
                        media_part: target,
                        fit: fit.to_string(),
                    };
                }
            }
            BackgroundFill::Unsupported {
                kind: "blipFill".to_string(),
                color: placeholder.map(Rgb::to_hex),
            }
        }
        "pattFill" => {
            let color = fill_node
                .child("fgClr")
                .and_then(|fg| resolve_color(fg, theme, Some(map), placeholder));
            BackgroundFill::Unsupported {
                kind: "pattFill".to_string(),
                color,
            }
        }
        other => BackgroundFill::Unsupported {
            kind: other.to_string(),
            color: placeholder.map(Rgb::to_hex),
        },
    }
}

fn first_gradient_stop_color(
    fill_node: &Node,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
    placeholder: Option<Rgb>,
) -> Option<String> {
    let stop_list = fill_node.child("gsLst")?;
    for stop in stop_list.children_named("gs") {
        if let Some(color) = resolve_color(stop, theme, Some(map), placeholder) {
            return Some(color);
        }
    }
    None
}

fn placeholder_fill(
    node: &Node,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
) -> Option<super::paint::ShapePaint> {
    use super::paint::{FillColor, ShapePaint};
    let props = node.child("spPr");
    if let Some(props) = props {
        if props.child("noFill").is_some() {
            return Some(ShapePaint {
                color: FillColor::None,
                opacity: None,
            });
        }
        if ["solidFill", "gradFill", "pattFill", "blipFill", "grpFill"]
            .iter()
            .any(|kind| props.child(kind).is_some())
        {
            let (color, opacity) = shape_fill_color(props, theme, map, None);
            return Some(ShapePaint {
                color: color.map_or(FillColor::Unresolved, FillColor::Solid),
                opacity,
            });
        }
    }
    let reference = node.child("style")?.child("fillRef")?;
    if reference.attr("idx")?.trim().parse::<u32>().ok()? == 0 {
        return Some(ShapePaint {
            color: FillColor::None,
            opacity: None,
        });
    }
    Some(ShapePaint {
        color: resolve_color(reference, theme, Some(map), None)
            .map_or(FillColor::Unresolved, FillColor::Solid),
        opacity: color_alpha(reference),
    })
}

fn shape_fill_color(
    container: &Node,
    theme: Option<&SourceTheme>,
    map: &ColorMap,
    placeholder: Option<Rgb>,
) -> (Option<String>, Option<f64>) {
    if container.is("solidFill") {
        return (
            resolve_color(container, theme, Some(map), placeholder),
            color_alpha(container),
        );
    }
    if let Some(solid) = container.child("solidFill") {
        return (
            resolve_color(solid, theme, Some(map), placeholder),
            color_alpha(solid),
        );
    }
    if let Some(gradient) = container.child("gradFill") {
        return (
            first_gradient_stop_color(gradient, theme, map, placeholder),
            color_alpha(gradient),
        );
    }
    if let Some(pattern) = container.child("pattFill") {
        let color = pattern
            .child("fgClr")
            .and_then(|fg| resolve_color(fg, theme, Some(map), placeholder));
        return (color, color_alpha(pattern));
    }
    (None, None)
}

fn color_alpha(container: &Node) -> Option<f64> {
    let color_node = if is_color_element(container) {
        container
    } else {
        container.children.iter().find(|child| is_color_element(child))?
    };
    let alpha = color_node.child("alpha")?;
    let value = alpha.attr("val")?.trim().parse::<f64>().ok()?;
    Some((value / 100_000.0).clamp(0.0, 1.0))
}

fn text_lines(tx_body: &Node) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in tx_body.children_named("p") {
        let mut text_nodes = Vec::new();
        paragraph.collect_descendants("t", &mut text_nodes);
        let mut text = String::new();
        for node in text_nodes {
            text.push_str(&node.text);
        }
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
        }
    }
    lines
}
