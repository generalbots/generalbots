//! Theme colour resolution for styles, borders and shading.

use std::collections::HashMap;

use crate::math_omml_scan::next_tag;

use super::style::ThemeColors;
use super::xml::{attr, element_inner};

pub(crate) fn parse_theme_colors(xml: &str) -> HashMap<String, String> {
    let mut colors = HashMap::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        let key = match tag.local {
            "dk1" | "lt1" | "dk2" | "lt2" | "accent1" | "accent2" | "accent3" | "accent4"
            | "accent5" | "accent6" | "hlink" | "folHlink" => tag.local,
            _ => {
                pos = tag.end;
                continue;
            }
        };
        if tag.opening {
            if let Some((inner, after)) = element_inner(xml, &tag) {
                if let Some(hex) = theme_color_in(inner) {
                    colors.insert(key.to_string(), hex);
                }
                pos = after;
                continue;
            }
        }
        pos = tag.end;
    }
    let aliases = [
        ("text1", "dk1"),
        ("background1", "lt1"),
        ("text2", "dk2"),
        ("background2", "lt2"),
        ("dark1", "dk1"),
        ("light1", "lt1"),
        ("dark2", "dk2"),
        ("light2", "lt2"),
        ("hyperlink", "hlink"),
        ("followedHyperlink", "folHlink"),
    ];
    for (alias, key) in aliases {
        if let Some(color) = colors.get(key).cloned() {
            colors.insert(alias.to_string(), color);
        }
    }
    colors
}

fn theme_color_in(inner: &str) -> Option<String> {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        if !tag.closing && matches!(tag.local, "srgbClr" | "sysClr") {
            if let Some(last) = attr(&tag.body, "lastClr") {
                let hex = normalise_hex(&last);
                if hex.len() == 6 && hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
                    return Some(hex);
                }
            }
            if let Some(value) = attr(&tag.body, "val") {
                let value = value.trim();
                if value.len() == 6 && value.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Some(normalise_hex(value));
                }
            }
        }
        pos = tag.end;
    }
    None
}

fn normalise_hex(value: &str) -> String {
    value.trim().trim_start_matches('#').to_ascii_uppercase()
}

fn hex_channel(value: &str) -> Option<u8> {
    u8::from_str_radix(value.trim().trim_start_matches('#'), 16).ok()
}

pub(crate) fn apply_tint_shade(base: &str, tint: Option<&str>, shade: Option<&str>) -> String {
    let hex = normalise_hex(base);
    if hex.len() != 6 {
        return hex;
    }
    let mut channels: Vec<u8> = Vec::with_capacity(3);
    for index in (0..6).step_by(2) {
        let Some(mut channel) = hex_channel(&hex[index..index + 2]) else {
            return hex;
        };
        if let Some(shade) = shade.and_then(hex_channel) {
            channel = ((channel as u32 * shade as u32) / 255) as u8;
        }
        if let Some(tint) = tint.and_then(hex_channel) {
            channel = (((channel as u32 * tint as u32) / 255) + (255 - tint as u32)) as u8;
        }
        channels.push(channel);
    }
    format!("{:02X}{:02X}{:02X}", channels[0], channels[1], channels[2])
}

pub(crate) fn resolve_color(
    direct: Option<&str>,
    theme_color: Option<&str>,
    tint: Option<&str>,
    shade: Option<&str>,
    theme: &ThemeColors,
) -> Option<String> {
    if let Some(theme_color) = theme_color {
        if !theme_color.trim().is_empty() {
            if let Some(resolved) = theme.resolve(theme_color, tint, shade) {
                return Some(resolved);
            }
        }
    }
    let direct = direct?.trim();
    if direct.is_empty() {
        return None;
    }
    if direct.eq_ignore_ascii_case("auto") {
        return Some("000000".to_string());
    }
    let hex = normalise_hex(direct);
    (hex.len() == 6 && hex.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(hex)
}
