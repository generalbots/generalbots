//! Reading the skill packages of an external assistant export bundle.
//!
//! A skill package is the only part of the bundle that carries *source*, so it
//! is the only part with a second, stricter gate: the declared slug must match
//! the one the manifest declares (a mismatch means the bundle is lying about
//! where a package lives), every tool name must be a single safe segment, and
//! a package with no usable tool is refused as an item instead of imported
//! half-built.

use std::io::Cursor;

use super::bundle::{
    BundleDefect, ItemKind, ReasonCode, SkillSource, SkillToolSource, MAX_LABEL, MAX_SLUG,
    MAX_TEXT, MAX_TOOL_NAME,
};
use super::bundle_keys::sha256_hex;
use super::parse::{clipped, entry_bytes, is_safe_segment, MAX_SKILLS, MAX_SKILL_TOOLS};

/// `skills/<slug>/skill.json`.
#[derive(Debug, Clone, serde::Deserialize)]
struct SkillDocument {
    #[serde(default)]
    slug: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tools: Vec<SkillToolDocument>,
}

/// One tool of a skill package, with its BASIC source inline.
#[derive(Debug, Clone, serde::Deserialize)]
struct SkillToolDocument {
    name: String,
    #[serde(default)]
    source: String,
}

/// Every skill package the manifest declares. A package that cannot be read
/// becomes a defect; the others still import.
pub(super) fn parse_skills(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    declared: &[super::parse::ManifestSkill],
    defects: &mut Vec<BundleDefect>,
) -> Vec<SkillSource> {
    let mut out: Vec<SkillSource> = Vec::new();
    for declared in declared {
        if out.len() >= MAX_SKILLS {
            defects.push(defect(
                &declared.slug,
                &declared.slug,
                ReasonCode::LimitReached,
                "skill limit reached",
            ));
            continue;
        }
        if !is_safe_segment(&declared.slug) || declared.slug.len() > MAX_SLUG {
            defects.push(defect(
                &declared.slug,
                &declared.slug,
                ReasonCode::UnsafePath,
                "skill slug is not a safe name",
            ));
            continue;
        }
        let Ok(raw) = entry_bytes(archive, &format!("skills/{}/skill.json", declared.slug)) else {
            defects.push(defect(
                &declared.slug,
                &declared.slug,
                ReasonCode::MissingPart,
                "skill manifest is missing from the bundle",
            ));
            continue;
        };
        let Ok(document) = serde_json::from_slice::<SkillDocument>(&raw) else {
            defects.push(defect(
                &declared.slug,
                &declared.slug,
                ReasonCode::InvalidItem,
                "skill manifest is not valid JSON",
            ));
            continue;
        };
        if !is_safe_segment(&document.slug)
            || document.slug.len() > MAX_SLUG
            || document.slug != declared.slug
        {
            defects.push(defect(
                &declared.slug,
                &declared.slug,
                ReasonCode::InvalidItem,
                "skill slug does not match its manifest",
            ));
            continue;
        }
        if document.name.trim().is_empty() {
            defects.push(defect(
                &declared.slug,
                &declared.slug,
                ReasonCode::InvalidItem,
                "skill has no name",
            ));
            continue;
        }
        let mut tools: Vec<SkillToolSource> = Vec::new();
        let mut broken = false;
        for tool in &document.tools {
            if tools.len() >= MAX_SKILL_TOOLS {
                defects.push(defect(
                    &declared.slug,
                    &declared.slug,
                    ReasonCode::LimitReached,
                    "tool limit reached",
                ));
                break;
            }
            if !is_safe_segment(&tool.name) || tool.name.len() > MAX_TOOL_NAME {
                defects.push(defect(
                    &declared.slug,
                    &tool.name,
                    ReasonCode::UnsafePath,
                    "tool name is not a safe name",
                ));
                broken = true;
                continue;
            }
            if tool.source.len() > MAX_TEXT {
                defects.push(defect(
                    &declared.slug,
                    &tool.name,
                    ReasonCode::TooLarge,
                    "tool source exceeds the accepted length",
                ));
                broken = true;
                continue;
            }
            tools.push(SkillToolSource {
                name: clipped(&tool.name, MAX_TOOL_NAME),
                source: clipped(&tool.source, MAX_TEXT),
                sha256: sha256_hex(&tool.source),
            });
        }
        if tools.is_empty() && (broken || document.tools.is_empty()) {
            defects.push(defect(
                &declared.slug,
                &declared.slug,
                ReasonCode::InvalidItem,
                "skill has no usable tool",
            ));
            continue;
        }
        out.push(SkillSource {
            id: declared.slug.clone(),
            slug: document.slug.clone(),
            name: clipped(&document.name, MAX_LABEL),
            description: clipped(&document.description, MAX_TEXT),
            tools,
        });
    }
    out
}

fn defect(source_key: &str, label: &str, reason_code: ReasonCode, reason: &str) -> BundleDefect {
    BundleDefect {
        kind: ItemKind::Skill,
        source_key: format!("skill-{source_key}"),
        label: clipped(label, MAX_LABEL),
        reason_code,
        reason: reason.to_string(),
    }
}
