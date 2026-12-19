//! Design-system tokens for the rendered SVGs.

use crate::paths;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const NEEDED: &[&str] = &[
    "--id-frame",
    "--id-paper",
    "--id-surface-solid",
    "--id-fill",
    "--id-line",
    "--id-ink",
    "--id-text",
    "--id-muted",
    "--id-gray-100",
    "--id-gray-200",
    "--id-gray-300",
    "--id-gray-400",
    "--id-gray-500",
    "--id-accent",
    "--id-accent-text",
    "--id-accent-soft",
    "--id-on-accent",
    "--id-danger",
    "--id-success",
    "--id-warn",
    "--id-radius-panel",
    "--id-radius-control",
    "--id-radius-sm",
    "--id-gutter",
    "--id-font",
    "--id-font-mono",
    "--id-text-xs",
    "--id-text-sm",
    "--id-text-base",
    "--id-text-lg",
];

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn block(pattern: &Regex, css: &str) -> Result<BTreeMap<String, String>, String> {
    let declarations = compile(r"(--id-[a-z0-9-]+)\s*:\s*([^;]+);")?;
    let mut table = BTreeMap::new();
    let matched = match pattern.captures(css) {
        Some(caps) => caps,
        None => return Ok(table),
    };
    let body = matched.get(1).map_or("", |m| m.as_str());
    for caps in declarations.captures_iter(body) {
        let name = caps.get(1).map_or("", |m| m.as_str()).to_owned();
        let value = caps
            .get(2)
            .map_or("", |m| m.as_str())
            .trim()
            .to_owned();
        table.insert(name, value);
    }
    Ok(table)
}

fn load_tables() -> Result<(BTreeMap<String, String>, BTreeMap<String, String>), String> {
    let css = std::fs::read_to_string(paths::tokens_css())
        .map_err(|error| format!("tokens: cannot read tokens.css: {error}"))?;
    let light_re = compile(r"(?s):root\s*\{(.*?)\}")?;
    let dark_re = compile(r#"(?s):root\[data-theme=["']dark["']\]\s*\{(.*?)\}"#)?;
    let light = block(&light_re, &css)?;
    let dark = block(&dark_re, &css)?;
    let missing: Vec<&str> = NEEDED
        .iter()
        .copied()
        .filter(|name| !light.contains_key(*name))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "tokens.css is missing design tokens: {}",
            missing.join(", ")
        ));
    }
    Ok((light, dark))
}

fn tables(
) -> Result<(&'static BTreeMap<String, String>, &'static BTreeMap<String, String>), String> {
    static TABLES: OnceLock<
        Result<(BTreeMap<String, String>, BTreeMap<String, String>), String>,
    > = OnceLock::new();
    match TABLES.get_or_init(load_tables) {
        Ok(tables) => Ok((&tables.0, &tables.1)),
        Err(error) => Err(error.clone()),
    }
}

fn decls(table: &BTreeMap<String, String>, names: &[String]) -> String {
    let mut lines = Vec::new();
    for name in names {
        if let Some(value) = table.get(name) {
            lines.push(format!("    {name}: {value};"));
        }
    }
    lines.join("\n")
}

pub fn style_block(accent: &str) -> Result<String, String> {
    let (light, dark) = tables()?;
    let names: Vec<String> = NEEDED.iter().map(|name| (*name).to_owned()).collect();
    let dark_names: Vec<String> = dark.keys().cloned().collect();
    let light_decls = decls(light, &names);
    let dark_decls = decls(dark, &dark_names);
    Ok(format!(
        "<style>\n  /* Tokens: botui/ui/suite/identity/tokens.css (DESIGN-SYSTEM.md) */\n  :root {{\n{light_decls}\n    --sheet-accent: {accent};\n  }}\n  @media (prefers-color-scheme: dark) {{\n    :root {{\n{dark_decls}\n    }}\n  }}\n  .bg {{ fill: var(--id-surface-solid); }}\n  .frame {{ fill: var(--id-paper); }}\n  .chrome {{ fill: var(--id-fill); }}\n  .line {{ stroke: var(--id-line); stroke-width: 1; fill: none; }}\n  .soft-line {{ stroke: var(--id-line); stroke-width: 1; fill: none; stroke-dasharray: 3 3; }}\n  .skeleton {{ fill: var(--id-gray-200); }}\n  .skeleton-soft {{ fill: var(--id-gray-100); }}\n  .accent {{ fill: var(--sheet-accent); }}\n  .accent-soft {{ fill: var(--sheet-accent); fill-opacity: .12; }}\n  .accent-line {{ stroke: var(--sheet-accent); stroke-width: 1.4; fill: none; }}\n  .ink {{ fill: var(--id-ink); }}\n  .text {{ fill: var(--id-text); }}\n  .muted {{ fill: var(--id-muted); }}\n  .pill {{ fill: var(--id-fill); }}\n  .on-accent {{ fill: var(--id-surface-solid); }}\n  .text-main {{ font-family: var(--id-font); font-size: var(--id-text-base); fill: var(--id-ink); }}\n  .text-sm {{ font-family: var(--id-font); font-size: var(--id-text-sm); fill: var(--id-text); }}\n  .text-xs {{ font-family: var(--id-font); font-size: var(--id-text-xs); fill: var(--id-muted); }}\n  .text-title {{ font-family: var(--id-font); font-size: var(--id-text-lg); font-weight: 600; fill: var(--id-ink); }}\n  .text-mono {{ font-family: var(--id-font-mono); font-size: var(--id-text-xs); fill: var(--id-muted); }}\n  .arrow-head {{ fill: var(--id-gray-400); }}\n</style>\n"
    ))
}
