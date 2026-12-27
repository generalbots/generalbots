//! Authorized-package adapter. Refuse paint combinations the portable graph
//! cannot represent rather than inventing a slide-wide owner for mixed paints.
use super::*;
use botslides_core::theme::{
    normalized_color, ThemeAccentLayout, ThemeAccentMaster, ThemeAccentSlide, ThemeAccentSnapshot,
};
use std::collections::BTreeSet;

#[derive(Default)]
struct PartPaint {
    tokens: BTreeSet<String>,
    direct: Option<String>,
}
impl PartPaint {
    fn overrides(&self) -> BTreeMap<String, String> {
        match &self.direct {
            Some(color) => [
                "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
                "accent6", "hlink", "folHlink",
            ]
            .into_iter()
            .map(|token| (token.to_string(), color.clone()))
            .collect(),
            None => BTreeMap::new(),
        }
    }
}
fn part_paint(xml: &str, inherited_part: bool, edited_token: &str) -> Result<PartPaint, String> {
    crate::ooxml::xml::Document::parse(xml).map_err(|_| "invalid_theme_xml")?;
    let doc = parse_xml(xml);
    let mut result = PartPaint::default();
    let mut fills = Vec::new();
    let mut shapes = Vec::new();
    doc.collect_descendants("sp", &mut shapes);
    for shape in shapes {
        if inherited_part && shape.find_descendant("ph").is_none() {
            continue;
        }
        if let Some(properties) = shape.child("spPr") {
            for kind in ["solidFill", "gradFill", "pattFill"] {
                if let Some(fill) = properties.child(kind) {
                    fills.push(fill);
                }
            }
        }
    }
    let mut unrepresentable_direct = false;
    for fill in fills {
        let mut refs = Vec::new();
        fill.collect_descendants("schemeClr", &mut refs);
        let targets = refs
            .iter()
            .any(|node| node.attr("val") == Some(edited_token));
        if targets
            && refs
                .iter()
                .any(|node| node.attr("val") == Some(edited_token) && !node.children.is_empty())
        {
            return Err("unsupported_theme_transform".to_string());
        }
        if targets && (!fill.is("solidFill") || fill.children.len() != 1) {
            return Err("unsupported_mixed_object_overrides".to_string());
        }
        for node in refs {
            if let Some(token) = node.attr("val") {
                result.tokens.insert(token.to_string());
            }
        }
        if !fill.is("solidFill") {
            unrepresentable_direct = true;
            continue;
        }
        if fill.children.len() != 1 {
            unrepresentable_direct = true;
            continue;
        }
        let color = &fill.children[0];
        if color.is("schemeClr") {
            continue;
        }
        if !color.is("srgbClr") {
            unrepresentable_direct = true;
            continue;
        }
        if !color.children.is_empty() {
            unrepresentable_direct = true;
            continue;
        }
        let value = normalized_color(color.attr("val").ok_or("invalid_color")?)
            .map_err(|_| "invalid_color")?;
        if result
            .direct
            .as_ref()
            .is_some_and(|previous| previous != &value)
        {
            unrepresentable_direct = true;
        }
        result.direct = Some(value);
    }
    // Line/font/effect style references are independent from a shape's fill.
    // In particular a direct RGB fill must not become scheme-bound merely
    // because python-pptx emits an accent1 lineRef/fillRef in p:style.
    if unrepresentable_direct || !result.tokens.is_empty() {
        result.direct = None;
    }
    for kind in ["clrMap", "overrideClrMapping"] {
        let mut maps = Vec::new();
        doc.collect_descendants(kind, &mut maps);
        for map in maps {
            if map
                .attrs
                .iter()
                .any(|(key, value)| key == edited_token && key != value)
            {
                return Err("unsupported_theme_color_map".to_string());
            }
        }
    }
    Ok(result)
}

impl MasterChain {
    /// Production write preflight. `revision` is the freshly loaded model's
    /// revision, never a client-selected token. No storage mutation occurs here.
    pub fn prepare_theme_package(
        bytes: &[u8],
        revision: u64,
        edits: &[botslides_core::theme::ThemeAccentEdit],
    ) -> Result<Vec<u8>, String> {
        for edit in edits {
            let graph =
                Self::theme_snapshot_for_token(bytes, revision, &edit.token, Some(&edit.theme_id))?;
            botslides_core::theme::resolve_theme_accent(&graph, edit).map_err(
                |error| match error {
                    botslides_core::theme::ThemeAccentError::StaleRevision => {
                        "stale_revision".to_string()
                    }
                    _ => "invalid_theme_edit".to_string(),
                },
            )?;
        }
        let patched = super::theme_patch::patch_theme_package(bytes, edits)?;
        for edit in edits {
            Self::theme_snapshot_for_token(&patched, revision, &edit.token, Some(&edit.theme_id))?;
        }
        Ok(patched)
    }
    pub fn patch_theme_package(
        bytes: &[u8],
        edits: &[botslides_core::theme::ThemeAccentEdit],
    ) -> Result<Vec<u8>, String> {
        super::theme_patch::patch_theme_package(bytes, edits)
    }
    pub fn theme_snapshot_from_package(
        bytes: &[u8],
        revision: u64,
    ) -> Result<ThemeAccentSnapshot, String> {
        Self::theme_snapshot_for_token(bytes, revision, "accent1", None)
    }
    pub fn theme_snapshot_for_token(
        bytes: &[u8],
        revision: u64,
        edited_token: &str,
        selected_theme: Option<&str>,
    ) -> Result<ThemeAccentSnapshot, String> {
        botslides_core::theme::validate_token(edited_token).map_err(|_| "unsupported_token")?;
        let chain = Self::load(bytes)?;
        let mut snapshot = chain.theme_accent_snapshot(revision)?;
        let selected_theme = selected_theme
            .map(str::to_string)
            .or_else(|| snapshot.themes.keys().next().cloned())
            .ok_or("unresolved_theme_link")?;
        let mut archive =
            ZipArchive::new(Cursor::new(bytes)).map_err(|_| "invalid_theme_package")?;
        let mut budget = 1024 * 1024usize;
        let mut read = |part: &str| -> Result<String, String> {
            let mut file = archive.by_name(part).map_err(|_| "unresolved_theme_link")?;
            if file.size() > budget as u64 {
                return Err("theme_budget_exceeded".to_string());
            }
            let mut xml = String::new();
            file.read_to_string(&mut xml)
                .map_err(|_| "invalid_theme_xml")?;
            budget = budget.saturating_sub(xml.len());
            Ok(xml)
        };
        for part in snapshot.themes.keys() {
            if part != &selected_theme {
                continue;
            }
            let xml = read(part)?;
            crate::ooxml::xml::Document::parse(&xml).map_err(|_| "invalid_theme_xml")?;
            let doc = parse_xml(&xml);
            let mut schemes = Vec::new();
            doc.collect_descendants("clrScheme", &mut schemes);
            if schemes.len() != 1 {
                return Err("invalid_theme_xml".to_string());
            }
            for slot in &schemes[0].children {
                if !slot.is(edited_token) {
                    continue;
                }
                if slot.children.len() != 1
                    || !(slot.children[0].is("srgbClr")
                        || (slot.children[0].is("sysClr")
                            && slot.children[0].attr("lastClr").is_some()))
                {
                    return Err("unsupported_color_representation".to_string());
                }
                if !slot.children[0].children.is_empty() {
                    return Err("unsupported_theme_transform".to_string());
                }
            }
        }
        let mut paints = BTreeMap::new();
        for part in snapshot
            .masters
            .keys()
            .chain(snapshot.layouts.keys())
            .chain(snapshot.slides.keys())
        {
            let theme = if let Some(master) = snapshot.masters.get(part) {
                Some(&master.theme_id)
            } else if let Some(layout) = snapshot.layouts.get(part) {
                snapshot
                    .masters
                    .get(&layout.master_id)
                    .map(|master| &master.theme_id)
            } else {
                snapshot
                    .slides
                    .get(part)
                    .and_then(|slide| snapshot.layouts.get(&slide.layout_id))
                    .and_then(|layout| snapshot.masters.get(&layout.master_id))
                    .map(|master| &master.theme_id)
            };
            paints.insert(
                part.clone(),
                part_paint(
                    &read(part)?,
                    !part.starts_with("ppt/slides/"),
                    if theme == Some(&selected_theme) {
                        edited_token
                    } else {
                        "__untouched__"
                    },
                )?,
            );
        }
        for (part, master) in &mut snapshot.masters {
            master.overrides = paints[part].overrides();
        }
        for (part, layout) in &mut snapshot.layouts {
            layout.overrides = paints[part].overrides();
        }
        for (part, slide) in &mut snapshot.slides {
            let own = &paints[part];
            let layout = &snapshot.layouts[&slide.layout_id];
            let layout_paint = &paints[&slide.layout_id];
            let master_paint = &paints[&layout.master_id];
            // A slide's own scheme fill bypasses an explicit layout fill in
            // OOXML; this graph cannot express that per-object bypass.
            if own.tokens.contains(edited_token)
                && (layout_paint.direct.is_some() || master_paint.direct.is_some())
            {
                return Err("unsupported_mixed_object_overrides".to_string());
            }
            slide.overrides = own.overrides();
            slide.used_tokens = Some(if own.direct.is_some() {
                BTreeSet::new()
            } else if !own.tokens.is_empty() {
                own.tokens.clone()
            } else if !layout_paint.tokens.is_empty() {
                layout_paint.tokens.clone()
            } else {
                master_paint.tokens.clone()
            });
        }
        Ok(snapshot)
    }

    /// Keep source part IDs; never synthesize a link to an unrelated theme.
    pub fn theme_accent_snapshot(&self, revision: u64) -> Result<ThemeAccentSnapshot, String> {
        let mut snapshot = ThemeAccentSnapshot {
            revision,
            themes: BTreeMap::new(),
            masters: BTreeMap::new(),
            layouts: BTreeMap::new(),
            slides: BTreeMap::new(),
        };
        for (id, theme) in &self.themes {
            snapshot.themes.insert(id.clone(), theme.colors.clone());
        }
        for id in self.masters.keys() {
            let theme_id = self
                .master_theme_part(id)
                .filter(|part| self.themes.contains_key(part))
                .ok_or("unresolved_theme_link")?;
            snapshot.masters.insert(
                id.clone(),
                ThemeAccentMaster {
                    theme_id,
                    overrides: BTreeMap::new(),
                },
            );
        }
        for id in self.layouts.keys() {
            let master_id = self
                .layout_master_part(id)
                .filter(|part| self.masters.contains_key(part))
                .ok_or("unresolved_theme_link")?;
            snapshot.layouts.insert(
                id.clone(),
                ThemeAccentLayout {
                    master_id,
                    overrides: BTreeMap::new(),
                },
            );
        }
        for id in &self.slide_parts {
            let layout_id = self
                .slide_layout_part(id)
                .filter(|part| self.layouts.contains_key(part))
                .ok_or("unresolved_theme_link")?;
            snapshot.slides.insert(
                id.clone(),
                ThemeAccentSlide {
                    layout_id,
                    overrides: BTreeMap::new(),
                    used_tokens: None,
                },
            );
        }
        Ok(snapshot)
    }
}
