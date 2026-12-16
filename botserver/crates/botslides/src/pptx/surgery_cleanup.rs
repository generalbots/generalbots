//! Owned-part cleanup for slide deletion (#4259).
//!
//! Deleting a slide may remove only resources owned solely by that slide. The
//! package relationship graph is the authority: every reachable non-shared
//! part is a candidate, but a part referenced by any surviving part (including
//! shared media, layouts, masters and themes) is kept together with its own
//! dependency subtree. A surviving part that links directly to a deleted slide
//! fails the deletion before anything is written.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::ooxml::package::{part_names, read_part_bytes};
use crate::ooxml::xml::{
    attr_any_local, attr_unprefixed, element_matches, resolve_part_target, Document, PACKAGE_REL_NS,
};

#[derive(Debug, Clone)]
struct Relationship {
    id: String,
    target: Option<String>,
    kind: String,
    external: bool,
}

/// Package parts to remove together with a deleted slide, including its notes,
/// comments, charts/diagrams and exclusively-owned media.
pub(super) fn owned_slide_parts(
    original: &[u8],
    removed_slides: &[String],
    removed_rids: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let names: HashSet<String> = part_names(original)?.into_iter().collect();
    let mut owners = Vec::new();
    for name in &names {
        if name.ends_with(".rels") {
            if let Some(owner) = owner_of_rels(name) {
                owners.push(owner);
            }
        }
    }
    let mut rels_map: HashMap<String, Vec<Relationship>> = HashMap::new();
    for owner in &owners {
        let rels_name = rels_part_name(owner);
        let Some(bytes) = read_part_bytes(original, &rels_name)? else {
            continue;
        };
        let xml = String::from_utf8_lossy(&bytes);
        rels_map.insert(owner.clone(), parse_relationships(&xml, owner));
    }

    let removed_slide_set: HashSet<&str> = removed_slides.iter().map(String::as_str).collect();
    let mut closure: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut enqueue = |part: String, closure: &mut HashSet<String>, queue: &mut VecDeque<String>| {
        if names.contains(&part) && closure.insert(part.clone()) {
            queue.push_back(part);
        }
    };
    for slide in removed_slides {
        if !names.contains(slide) {
            return Err(format!("slide part {slide} does not exist"));
        }
        enqueue(slide.clone(), &mut closure, &mut queue);
        enqueue(rels_part_name(slide), &mut closure, &mut queue);
    }

    // A surviving part pointing at a deleted slide would be orphaned. Refuse
    // instead of dropping the surviving relationship.
    for (owner, rels) in &rels_map {
        if owner.starts_with("ppt/slides/") && closure.contains(owner) {
            continue;
        }
        let owner_is_removed_rels = owner.ends_with(".rels") && closure.contains(owner);
        if owner_is_removed_rels {
            continue;
        }
        for rel in rels {
            let Some(target) = &rel.target else {
                continue;
            };
            if !removed_slide_set.contains(target.as_str()) {
                continue;
            }
            if owner == "ppt/presentation.xml" && removed_rids.contains(&rel.id) {
                continue;
            }
            if closure.contains(owner) {
                continue;
            }
            return Err(format!(
                "slide part {target} is still referenced by {owner} relationship {}",
                rel.id
            ));
        }
    }

    let stop_kinds: HashSet<&str> = [
        "slideLayout",
        "slideMaster",
        "theme",
        "notesMaster",
        "presentation",
        "presProps",
        "viewProps",
        "tableStyles",
        "slide",
    ]
    .into_iter()
    .collect();

    while let Some(owner) = queue.pop_front() {
        let rels_part = rels_part_name(&owner);
        if names.contains(&rels_part) && closure.insert(rels_part.clone()) {
            queue.push_back(rels_part);
        }
        let Some(rels) = rels_map.get(&owner) else {
            continue;
        };
        for rel in rels {
            if rel.external {
                continue;
            }
            if stop_kinds.contains(rel.kind.as_str()) {
                continue;
            }
            let Some(target) = &rel.target else {
                continue;
            };
            if removed_slide_set.contains(target.as_str()) && !removed_slides.contains(target) {
                continue;
            }
            if names.contains(target) && closure.insert(target.clone()) {
                queue.push_back(target.clone());
            }
        }
    }

    // Any candidate referenced by a surviving owner is shared: keep it and its
    // dependency subtree.
    let mut needed: HashSet<String> = HashSet::new();
    for (owner, rels) in &rels_map {
        if closure.contains(owner) && !removed_slide_set.contains(owner.as_str()) {
            continue;
        }
        for rel in rels {
            if owner == "ppt/presentation.xml" && removed_rids.contains(&rel.id) {
                continue;
            }
            if let Some(target) = &rel.target {
                if closure.contains(target) && !removed_slide_set.contains(target.as_str()) {
                    needed.insert(target.clone());
                }
            }
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        let snapshot: Vec<String> = needed.iter().cloned().collect();
        for owner in snapshot {
            if let Some(rels) = rels_map.get(&owner) {
                for rel in rels {
                    if let Some(target) = &rel.target {
                        if closure.contains(target) && needed.insert(target.clone()) {
                            changed = true;
                        }
                    }
                }
            }
        }
    }

    let mut dropped: Vec<String> = closure
        .into_iter()
        .filter(|part| !needed.contains(part))
        .collect();
    for slide in removed_slides {
        if !dropped.contains(slide) {
            dropped.push(slide.clone());
        }
        let rels = rels_part_name(slide);
        if names.contains(&rels) && !dropped.contains(&rels) {
            dropped.push(rels);
        }
    }
    dropped.sort();
    dropped.dedup();
    Ok(dropped)
}

fn parse_relationships(xml: &str, owner: &str) -> Vec<Relationship> {
    let Ok(document) = Document::parse(xml) else {
        return Vec::new();
    };
    document
        .elements
        .iter()
        .filter(|element| {
            element_matches(
                element,
                "Relationship",
                crate::ooxml::xml::PACKAGE_REL_NS,
            )
        })
        .map(|element| {
            let id = attr_unprefixed(element, "Id")
                .or_else(|| attr_any_local(element, "Id"))
                .unwrap_or_default()
                .to_string();
            let kind = attr_unprefixed(element, "Type")
                .or_else(|| attr_any_local(element, "Type"))
                .unwrap_or_default();
            let kind = kind
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(&kind)
                .to_string();
            let external = attr_unprefixed(element, "TargetMode")
                .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
            let target = attr_unprefixed(element, "Target")
                .or_else(|| attr_any_local(element, "Target"))
                .map(|target| resolve_part_target(owner, target));
            Relationship {
                id,
                target,
                kind,
                external,
            }
        })
        .collect()
}

fn owner_of_rels(name: &str) -> Option<String> {
    if name == "_rels/.rels" {
        return Some(String::new());
    }
    let (prefix, file) = name.rsplit_once("/_rels/")?;
    let file = file.strip_suffix(".rels")?;
    Some(format!("{prefix}/{file}"))
}

pub(super) fn rels_part_name(part: &str) -> String {
    let base = part.rsplit('/').next().unwrap_or(part);
    match part.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/_rels/{base}.rels"),
        None => format!("_rels/{base}.rels"),
    }
}

// Keep these namespace constants referenced for readers of control parts.
const _: &str = OFFICE_REL_NS;
const _: &str = PACKAGE_REL_NS;
const _: &str = "";
const _: fn(&super::super::ooxml::xml::Element) -> Option<&str> = attr_in_ns;
