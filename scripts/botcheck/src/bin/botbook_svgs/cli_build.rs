//! Artwork renderers and build composition.

use crate::diagrams::{self, Step};
use crate::diagrams_extra;
use crate::flows;
use crate::inventory::{self, Asset};
use crate::locales;
use crate::markup;
use crate::paths;
use crate::registry;
use crate::render;
use crate::screens;
use regex::Regex;
use std::collections::BTreeMap;
use std::fs;

const DESKTOP_SHELLS: [&str; 2] = ["desktop", "suite"];
const REDIRECTS: [(&str, &str); 2] = [("admin", "settings"), ("sales", "xrm")];

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn render_screen(asset: &Asset) -> Result<String, String> {
    if DESKTOP_SHELLS.contains(&asset.app_id.as_str()) {
        return desktop(asset);
    }
    if let Some((_, target)) = REDIRECTS
        .iter()
        .find(|item| item.0 == asset.app_id.as_str())
    {
        return redirect(asset, *target);
    }
    let model = screens::screen(&asset.name)?;
    render::screen_svg_default(&model)
}

fn desktop(asset: &Asset) -> Result<String, String> {
    let shell = paths::root()
        .join("botui")
        .join("ui")
        .join("suite")
        .join("desktop.html");
    let markup_text = fs::read_to_string(&shell)
        .map_err(|error| format!("desktop shell: {error}"))?;
    for key in ["taskbar-start", "taskbar-search"] {
        if !markup_text.contains(&format!("data-i18n-aria-label=\"{key}\"")) {
            return Err(format!(
                "desktop shell no longer carries {key}; artwork is stale"
            ));
        }
    }
    let apps = registry::apps()?;
    let always = always_visible()?;
    let rail: Vec<String> = always
        .iter()
        .filter_map(|app_id| apps.get(app_id).map(|app| app.title.clone()))
        .collect();
    let start = match locales::label(Some("taskbar-start"))? {
        Some(value) => value,
        None => String::new(),
    };
    let search = match locales::label(Some("taskbar-search"))? {
        Some(value) => value,
        None => String::new(),
    };
    diagrams_extra::desktop_svg(&asset.title, "", &rail, &start, &search)
}

fn redirect(asset: &Asset, target_id: &str) -> Result<String, String> {
    let apps = registry::apps()?;
    let target = match apps.get(target_id) {
        Some(target) => target,
        None => {
            return Err(format!(
                "redirect {}: target app {target_id} left the registry",
                asset.app_id
            ))
        }
    };
    let source0 = match asset.sources.first() {
        Some(source) => source,
        None => return Err(format!("redirect {}: no source page", asset.app_id)),
    };
    let page = paths::root().join(source0);
    let bytes = fs::read(&page)
        .map_err(|error| format!("redirect {}: {}: {error}", asset.app_id, page.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let needle = target.url.split('?').next().unwrap_or("");
    if !text.contains(needle) {
        return Err(format!(
            "redirect {}: {source0} no longer points at {needle}",
            asset.app_id
        ));
    }
    let source = source0
        .strip_prefix("botui/ui/suite/")
        .unwrap_or(source0);
    diagrams_extra::redirect_svg(
        &asset.title,
        &target.color,
        source,
        &target.title,
        needle,
    )
}

fn render_flow(asset: &Asset) -> Result<String, String> {
    let flow = flows::flow_for(&asset.app_id)?;
    let apps = registry::apps()?;
    let accent = apps
        .get(&asset.app_id)
        .map_or("", |app| app.color.as_str());
    diagrams::flow_svg(&flow.title, accent, &flow.steps)
}

fn always_visible() -> Result<Vec<String>, String> {
    let path = paths::registry().join("mod.rs");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("registry: {}: {error}", path.display()))?;
    let block_re = compile(r"(?s)const ALWAYS_VISIBLE_7_0[^=]*=\s*&\[(.*?)\];")?;
    let caps = match block_re.captures(&text) {
        Some(caps) => caps,
        None => return Err("registry: ALWAYS_VISIBLE_7_0 not found".to_owned()),
    };
    let body = caps.get(1).map_or("", |m| m.as_str());
    let item_re = compile(r#""([^"]+)""#)?;
    Ok(item_re
        .captures_iter(body)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_owned()))
        .collect())
}

fn render_launcher(_asset: &Asset) -> Result<String, String> {
    let apps = registry::apps()?;
    let categories = registry::categories()?;
    let always = always_visible()?;
    let tiles: Vec<(String, String)> = always
        .iter()
        .filter_map(|app_id| apps.get(app_id))
        .map(|app| {
            let category = match categories.get(&app.category).cloned() {
                Some(value) => value,
                None => String::new(),
            };
            (app.title.clone(), category)
        })
        .collect();
    diagrams::tiles_svg("General Bots Suite", "", &tiles, 4)
}

fn render_layout(_asset: &Asset) -> Result<String, String> {
    let regions: Vec<(String, String, String)> = vec![
        ("desktop".to_owned(), "Desktop shell".to_owned(), String::new()),
        ("sidebar".to_owned(), "Main apps".to_owned(), "desktop".to_owned()),
        (
            "desktop-content".to_owned(),
            "App window".to_owned(),
            "desktop".to_owned(),
        ),
        ("taskbar".to_owned(), "Taskbar".to_owned(), "desktop".to_owned()),
        (
            "taskbar-start".to_owned(),
            "Start".to_owned(),
            "taskbar".to_owned(),
        ),
        (
            "taskbar-search".to_owned(),
            "Search".to_owned(),
            "taskbar".to_owned(),
        ),
    ];
    diagrams::layout_svg("Suite desktop layout", "", &regions)
}

fn monitoring_panels() -> Result<Vec<Step>, String> {
    let sources = vec!["botui/ui/suite/monitoring/index.html".to_owned()];
    let structure = markup::structure(&sources, "")?;
    let panels: Vec<Step> = structure
        .nav
        .iter()
        .map(|name| Step {
            label: name.clone(),
            detail: String::new(),
        })
        .collect();
    if panels.is_empty() {
        Ok(vec![Step {
            label: "Monitoring".to_owned(),
            detail: String::new(),
        }])
    } else {
        Ok(panels)
    }
}

fn render_organism(_asset: &Asset) -> Result<String, String> {
    let panels = monitoring_panels()?;
    diagrams::hub_svg("Live monitoring", "", "Monitoring", &panels)
}

fn render_asset(asset: &Asset) -> Result<String, String> {
    match asset.kind.as_str() {
        "screen" => render_screen(asset),
        "flow" => render_flow(asset),
        "launcher" => render_launcher(asset),
        "layout" => render_layout(asset),
        "organism" => render_organism(asset),
        other => Err(format!("inventory: unknown artwork kind {other}")),
    }
}

pub fn build() -> Result<BTreeMap<String, String>, String> {
    let mut built = BTreeMap::new();
    for asset in inventory::assets()? {
        built.insert(asset.name.clone(), render_asset(asset)?);
    }
    Ok(built)
}

