//! #4849 — shared deterministic slide timeline planner (native + WASM).
//!
//! Plans trigger groups and integer-millisecond effect start/end times from
//! explicit element targets and trigger inputs. It has no clock, DOM, storage
//! or service dependency. Native export/API validation and the browser WASM
//! worker compile this same file; every plan is deterministic and never saves.

use std::collections::{BTreeMap, BTreeSet};

pub const PROTOCOL_VERSION: u32 = 1;
pub const HEADER: &str = "gb-slide-timeline-v1";
pub const MAX_ELEMENTS: usize = 512;
pub const MAX_EFFECTS: usize = 1024;
pub const MAX_ID_CHARS: usize = 128;
pub const MAX_MS: i64 = 86_400_000;
const MAX_SAFE_MS: u64 = 9_007_199_254_740_991;
const MAX_INPUT_CHARS: usize = 262_144;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineElement {
    pub id: String,
    pub shape_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEffectInput {
    pub id: String,
    pub target_id: String,
    pub effect: String,
    pub trigger: String,
    pub duration_ms: i64,
    pub delay_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimelineInput {
    pub elements: Vec<TimelineElement>,
    pub effects: Vec<TimelineEffectInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedEffect {
    pub effect_id: String,
    pub target_id: String,
    pub shape_id: u32,
    pub effect: String,
    pub trigger: String,
    pub duration_ms: u32,
    pub delay_ms: u32,
    pub start_ms: u64,
    pub end_ms: u64,
    pub group_index: usize,
    pub node_type: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelinePlan {
    pub total_ms: u64,
    pub elements: Vec<TimelineElement>,
    pub effects: Vec<PlannedEffect>,
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_CHARS
        && !value.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
}

pub fn normalize_trigger(value: &str) -> Option<&'static str> {
    let key = value.trim().to_ascii_lowercase().replace('-', "_");
    match key.as_str() {
        "click" | "on_click" => Some("click"),
        "with" | "with_previous" => Some("with"),
        "after" | "after_previous" => Some("after"),
        _ => None,
    }
}

pub fn normalize_effect(value: &str) -> Option<String> {
    let raw: String = value
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|character| match character {
            '_' | ' ' | '\t' => '-',
            other => other,
        })
        .collect();
    if raw.is_empty() {
        return None;
    }
    let (base, suffix) = if let Some(stripped) = raw.strip_suffix("-in") {
        (stripped, "-in")
    } else if let Some(stripped) = raw.strip_suffix("-out") {
        (stripped, "-out")
    } else {
        (raw.as_str(), "")
    };
    match base {
        "fade" | "fly" | "wipe" | "zoom" | "appear" | "pulse" | "spin" | "grow" | "line"
        | "curve" | "custom" | "paragraph" => Some(format!("{base}{suffix}")),
        _ => None,
    }
}

struct NormalizedEffect<'a> {
    id: &'a str,
    target_id: &'a str,
    shape_id: u32,
    effect: String,
    trigger: &'static str,
    duration_ms: u32,
    delay_ms: u32,
}

/// Plans trigger groups and integer-ms start/end times.
///
/// A leading `with`/`after` before any click is attached after the first click
/// so reversing paint order never turns B's `after_previous` into a new click
/// and never loses A's first-click trigger.
pub fn plan_slide_timeline(input: &TimelineInput) -> Result<TimelinePlan, String> {
    if input.elements.len() > MAX_ELEMENTS || input.effects.len() > MAX_EFFECTS {
        return Err("too-large".into());
    }
    let mut by_id: BTreeMap<&str, u32> = BTreeMap::new();
    let mut shapes: BTreeSet<u32> = BTreeSet::new();
    for element in &input.elements {
        if !valid_id(&element.id) {
            return Err("invalid-target".into());
        }
        if by_id.insert(element.id.as_str(), element.shape_id).is_some()
            || !shapes.insert(element.shape_id)
        {
            return Err("duplicate-target".into());
        }
    }
    let mut effects = Vec::with_capacity(input.effects.len());
    let mut effect_ids: BTreeSet<&str> = BTreeSet::new();
    for raw in &input.effects {
        let trigger = normalize_trigger(&raw.trigger).ok_or("unsupported-trigger")?;
        let effect = normalize_effect(&raw.effect).ok_or("unsupported-effect")?;
        if raw.duration_ms <= 0 || raw.duration_ms > MAX_MS {
            return Err("invalid-duration".into());
        }
        if raw.delay_ms < 0 || raw.delay_ms > MAX_MS {
            return Err("invalid-delay".into());
        }
        if !valid_id(&raw.target_id) {
            return Err("missing-target".into());
        }
        let shape_id = *by_id.get(raw.target_id.as_str()).ok_or("missing-target")?;
        if raw.id.len() > MAX_ID_CHARS {
            return Err("malformed-encoding".into());
        }
        if !raw.id.is_empty() && !effect_ids.insert(raw.id.as_str()) {
            return Err("duplicate-effect".into());
        }
        effects.push(NormalizedEffect {
            id: raw.id.as_str(),
            target_id: raw.target_id.as_str(),
            shape_id,
            effect,
            trigger,
            duration_ms: raw.duration_ms as u32,
            delay_ms: raw.delay_ms as u32,
        });
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut orphans: Vec<usize> = Vec::new();
    for (index, effect) in effects.iter().enumerate() {
        if effect.trigger == "click" {
            let mut group = vec![index];
            if groups.is_empty() && !orphans.is_empty() {
                group.append(&mut orphans);
            }
            groups.push(group);
        } else if groups.is_empty() {
            orphans.push(index);
        } else if let Some(group) = groups.last_mut() {
            group.push(index);
        }
    }
    if groups.is_empty() && !orphans.is_empty() {
        groups.push(orphans);
    }
    let mut planned = Vec::with_capacity(effects.len());
    let mut group_base: u64 = 0;
    let mut total: u64 = 0;
    for (group_index, group) in groups.iter().enumerate() {
        let mut prev_start = group_base;
        let mut prev_end = group_base;
        let mut group_max = group_base;
        for (position, effect_index) in group.iter().enumerate() {
            let effect = &effects[*effect_index];
            let delay = u64::from(effect.delay_ms);
            let duration = u64::from(effect.duration_ms);
            let start = if position == 0 {
                group_base.checked_add(delay)
            } else if effect.trigger == "with" {
                prev_start.checked_add(delay)
            } else {
                prev_end.checked_add(delay)
            }
            .filter(|value| *value <= MAX_SAFE_MS)
            .ok_or("overflow")?;
            let end = start
                .checked_add(duration)
                .filter(|value| *value <= MAX_SAFE_MS)
                .ok_or("overflow")?;
            let node_type = if position == 0 {
                "clickEffect"
            } else if effect.trigger == "after" {
                "afterEffect"
            } else {
                "withEffect"
            };
            planned.push(PlannedEffect {
                effect_id: effect.id.to_string(),
                target_id: effect.target_id.to_string(),
                shape_id: effect.shape_id,
                effect: effect.effect.clone(),
                trigger: effect.trigger.to_string(),
                duration_ms: effect.duration_ms,
                delay_ms: effect.delay_ms,
                start_ms: start,
                end_ms: end,
                group_index,
                node_type,
            });
            prev_start = start;
            prev_end = end;
            if end > group_max {
                group_max = end;
            }
        }
        group_base = group_max;
        if group_max > total {
            total = group_max;
        }
    }
    Ok(TimelinePlan {
        total_ms: total,
        elements: input.elements.clone(),
        effects: planned,
    })
}

fn encode_plan(plan: &TimelinePlan) -> String {
    let mut out = format!("ok\nT\t{}\n", plan.total_ms);
    for element in &plan.elements {
        out.push_str(&format!("M\t{}\t{}\n", element.id, element.shape_id));
    }
    for effect in &plan.effects {
        out.push_str(&format!(
            "R\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            effect.group_index,
            effect.node_type,
            effect.target_id,
            effect.shape_id,
            effect.effect,
            effect.trigger,
            effect.duration_ms,
            effect.delay_ms,
            effect.start_ms,
            effect.end_ms,
            effect.effect_id
        ));
    }
    out
}

fn refusal(code: &str) -> String {
    format!("refused\t{code}\n")
}

fn parse_i64_field(value: &str, code: &str) -> Result<i64, String> {
    let trimmed = value.trim();
    let digits = trimmed
        .strip_prefix('-')
        .or_else(|| trimmed.strip_prefix('+'))
        .unwrap_or(trimmed);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(code.into());
    }
    trimmed.parse::<i64>().map_err(|_| code.into())
}

fn parse_text_input(text: &str) -> Result<TimelineInput, String> {
    if text.len() > MAX_INPUT_CHARS {
        return Err("too-large".into());
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if lines.first().copied() != Some(HEADER) {
        return Err("malformed-encoding".into());
    }
    let mut input = TimelineInput::default();
    for line in lines.iter().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() == 3 && fields[0] == "E" {
            if input.elements.len() >= MAX_ELEMENTS {
                return Err("too-large".into());
            }
            let shape_id = fields[1]
                .parse::<u32>()
                .map_err(|_| "malformed-encoding".to_string())?;
            input.elements.push(TimelineElement {
                id: fields[2].to_string(),
                shape_id,
            });
        } else if fields.len() == 7 && fields[0] == "F" {
            if input.effects.len() >= MAX_EFFECTS {
                return Err("too-large".into());
            }
            input.effects.push(TimelineEffectInput {
                id: fields[6].to_string(),
                target_id: fields[5].to_string(),
                effect: fields[4].to_string(),
                trigger: fields[3].to_string(),
                duration_ms: parse_i64_field(fields[1], "invalid-duration")?,
                delay_ms: parse_i64_field(fields[2], "invalid-delay")?,
            });
        } else {
            return Err("malformed-encoding".into());
        }
    }
    Ok(input)
}

/// Parses the bounded `gb-slide-timeline-v1` text request and returns the
/// deterministic text response (`ok...` or `refused\t<code>`).
pub fn plan_slide_timeline_text(text: &str) -> String {
    match parse_text_input(text).and_then(|input| plan_slide_timeline(&input)) {
        Ok(plan) => encode_plan(&plan),
        Err(code) => refusal(&code),
    }
}

/// Encodes typed input into the bounded text protocol used by the WASM worker.
pub fn encode_timeline_input(input: &TimelineInput) -> String {
    let mut out = format!("{HEADER}\n");
    for element in &input.elements {
        out.push_str(&format!("E\t{}\t{}\n", element.shape_id, element.id));
    }
    for effect in &input.effects {
        out.push_str(&format!(
            "F\t{}\t{}\t{}\t{}\t{}\t{}\n",
            effect.duration_ms, effect.delay_ms, effect.trigger, effect.effect,
            effect.target_id, effect.id
        ));
    }
    out
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod tests;
