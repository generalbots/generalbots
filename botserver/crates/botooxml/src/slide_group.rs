//! #4847 — shared, dependency-free slide group translation geometry.
//!
//! The same source file compiles for the native server and for the
//! `wasm32-unknown-unknown` leaf crate shipped to the Slides Web Worker. It
//! resolves one top-level group by its persisted id, converts the requested
//! delta once through the shared botooxml units, applies only the parent
//! `a:off` translation, and projects every child's world bounds from the
//! unchanged child coordinate space (`a:chOff`/`a:chExt`). Child offsets,
//! extents, connector target ids and animation target ids never change; a
//! connector crossing the group boundary is refused because moving the group
//! would require rerouting it.

use std::collections::BTreeSet;

use crate::display_list::{Point, Rect};
use crate::units::{emu_to_points, Length, Unit, UnitError};

pub const SLIDE_GROUP_PROTOCOL_VERSION: u32 = 1;
pub const MAX_GROUP_CHILDREN: usize = 256;
pub const MAX_GROUP_CONNECTORS: usize = 512;
pub const MAX_ABS_EMU: i64 = 1_000_000_000_000;
pub const MAX_ABS_EDITOR_UNITS: f64 = 1_000_000.0;

/// Which connector endpoint a link refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SlideEndpoint {
    Start,
    End,
}

impl SlideEndpoint {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "start" | "stCxn" => Some(Self::Start),
            "end" | "endCxn" => Some(Self::End),
            _ => None,
        }
    }
}

/// One authored rectangle in EMU (the slide part's coordinate space).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupBoxEmu {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideGroupChild {
    pub id: u32,
    /// Child-local `a:off`/`a:ext` in the group's child coordinate space.
    pub local_bounds_emu: GroupBoxEmu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideGroupConnectorLink {
    pub connector_id: u32,
    pub endpoint: SlideEndpoint,
    pub target_id: u32,
    pub connector_in_group: bool,
    pub target_in_group: bool,
}

/// Everything one checked group translation needs.
#[derive(Debug, Clone, PartialEq)]
pub struct SlideGroupMoveInput {
    pub group_id: u32,
    pub source_revision: u64,
    pub group_present: bool,
    pub group_duplicate: bool,
    pub group_top_level: bool,
    pub group_nested: bool,
    pub group_rotated: bool,
    pub group_flipped: bool,
    pub parent_origin_emu: (i64, i64),
    pub parent_extent_emu: (i64, i64),
    /// `a:chOff` of the group's child coordinate space.
    pub child_origin_emu: (i64, i64),
    /// `a:chExt` of the group's child coordinate space.
    pub child_extent_emu: (i64, i64),
    pub delta: (f64, f64),
    pub delta_unit: Unit,
    pub children: Vec<SlideGroupChild>,
    pub connectors: Vec<SlideGroupConnectorLink>,
}

/// A projected child rectangle and center in slide editor units (72 dpi).
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedGroupChild {
    pub id: u32,
    pub center: Point,
    pub bounds: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedGroupEndpoint {
    pub connector_id: u32,
    pub endpoint: SlideEndpoint,
    pub target_id: u32,
}

/// The checked result of translating one group.
#[derive(Debug, Clone, PartialEq)]
pub struct SlideGroupMoveOutput {
    pub group_id: u32,
    pub source_revision: u64,
    pub new_parent_off_emu: (i64, i64),
    pub projected_children: Vec<ProjectedGroupChild>,
    pub endpoints: Vec<ProjectedGroupEndpoint>,
    /// Stable target shape ids of the connectors that travel with the group.
    pub endpoint_ids: Vec<u32>,
}

/// Typed refusal shared by native planning and the browser worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlideGroupRefusal {
    UnknownGroup,
    DuplicateId(u32),
    GroupNotTopLevel,
    NestedTransformUnsupported,
    RotatedTransformUnsupported,
    EmptyGroup,
    TooManyChildren,
    TooManyConnectors,
    InvalidTransform,
    InvalidChildBounds(u32),
    InvalidConnector { connector_id: u32, target_id: u32 },
    DuplicateEndpoint { connector_id: u32, endpoint: SlideEndpoint },
    ExternalConnector { connector_id: u32, target_id: u32 },
    NonFiniteDelta,
    Overflow,
}

impl SlideGroupRefusal {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnknownGroup => "unknown-group",
            Self::DuplicateId(_) => "duplicate-id",
            Self::GroupNotTopLevel => "group-not-top-level",
            Self::NestedTransformUnsupported => "nested-transform-unsupported",
            Self::RotatedTransformUnsupported => "rotated-transform-unsupported",
            Self::EmptyGroup => "empty-group",
            Self::TooManyChildren => "too-many-children",
            Self::TooManyConnectors => "too-many-connectors",
            Self::InvalidTransform => "invalid-transform",
            Self::InvalidChildBounds(_) => "invalid-child-bounds",
            Self::InvalidConnector { .. } => "invalid-connector",
            Self::DuplicateEndpoint { .. } => "duplicate-endpoint",
            Self::ExternalConnector { .. } => "external-connector",
            Self::NonFiniteDelta => "non-finite-delta",
            Self::Overflow => "overflow",
        }
    }
}

fn map_unit_error(error: UnitError) -> SlideGroupRefusal {
    match error {
        UnitError::NonFinite(_) => SlideGroupRefusal::NonFiniteDelta,
        UnitError::Overflow | UnitError::InvalidScale | UnitError::NonPositiveScale => {
            SlideGroupRefusal::Overflow
        }
        UnitError::NegativeLength(_) => SlideGroupRefusal::InvalidTransform,
        UnitError::MissingScale => SlideGroupRefusal::InvalidTransform,
        UnitError::DisplayRoundingNotAuthored => SlideGroupRefusal::InvalidTransform,
    }
}

fn checked_bounds(value: i64) -> Result<i64, SlideGroupRefusal> {
    if value > MAX_ABS_EMU || value < -MAX_ABS_EMU {
        Err(SlideGroupRefusal::Overflow)
    } else {
        Ok(value)
    }
}

fn emu_to_editor(value: f64) -> Result<f64, SlideGroupRefusal> {
    if !value.is_finite() || value.abs() > MAX_ABS_EMU as f64 {
        return Err(SlideGroupRefusal::Overflow);
    }
    let rounded = value.round() as i64;
    let points = emu_to_points(rounded).map_err(map_unit_error)?;
    if !points.is_finite() || points.abs() > MAX_ABS_EDITOR_UNITS {
        return Err(SlideGroupRefusal::Overflow);
    }
    Ok(points)
}

fn delta_to_emu(value: f64, unit: Unit) -> Result<i64, SlideGroupRefusal> {
    if !value.is_finite() {
        return Err(SlideGroupRefusal::NonFiniteDelta);
    }
    let length = Length::new(value, unit).map_err(map_unit_error)?;
    let emu = length.to_emu().map_err(map_unit_error)?;
    checked_bounds(emu)
}

/// Projects one child rectangle from the group child coordinate space into
/// slide editor units using the supplied parent origin, extent and child
/// origin/extent. Scale is applied exactly once from `ext / chExt`.
pub fn project_group_child_bounds(
    parent_origin_emu: (i64, i64),
    parent_extent_emu: (i64, i64),
    child_origin_emu: (i64, i64),
    child_extent_emu: (i64, i64),
    local_bounds_emu: GroupBoxEmu,
) -> Result<(Point, Rect), SlideGroupRefusal> {
    if parent_extent_emu.0 <= 0
        || parent_extent_emu.1 <= 0
        || child_extent_emu.0 <= 0
        || child_extent_emu.1 <= 0
    {
        return Err(SlideGroupRefusal::InvalidTransform);
    }
    if local_bounds_emu.width < 0 || local_bounds_emu.height < 0 {
        return Err(SlideGroupRefusal::InvalidChildBounds(0));
    }
    let scale_x = parent_extent_emu.0 as f64 / child_extent_emu.0 as f64;
    let scale_y = parent_extent_emu.1 as f64 / child_extent_emu.1 as f64;
    if !scale_x.is_finite() || !scale_y.is_finite() {
        return Err(SlideGroupRefusal::Overflow);
    }
    let x = parent_origin_emu.0 as f64
        + (local_bounds_emu.x as f64 - child_origin_emu.0 as f64) * scale_x;
    let y = parent_origin_emu.1 as f64
        + (local_bounds_emu.y as f64 - child_origin_emu.1 as f64) * scale_y;
    let width = local_bounds_emu.width as f64 * scale_x;
    let height = local_bounds_emu.height as f64 * scale_y;
    let x_units = emu_to_editor(x)?;
    let y_units = emu_to_editor(y)?;
    let width_units = emu_to_editor(width)?;
    let height_units = emu_to_editor(height)?;
    let bounds = Rect::new(x_units, y_units, width_units, height_units);
    let center = Point {
        x_css_px: x_units + width_units / 2.0,
        y_css_px: y_units + height_units / 2.0,
    };
    Ok((center, bounds))
}

/// Translates one top-level group by a checked delta and projects its children.
pub fn translate_slide_group(
    input: &SlideGroupMoveInput,
) -> Result<SlideGroupMoveOutput, SlideGroupRefusal> {
    if !input.group_present {
        return Err(SlideGroupRefusal::UnknownGroup);
    }
    if input.group_duplicate {
        return Err(SlideGroupRefusal::DuplicateId(input.group_id));
    }
    if !input.group_top_level {
        return Err(SlideGroupRefusal::GroupNotTopLevel);
    }
    if input.group_nested {
        return Err(SlideGroupRefusal::NestedTransformUnsupported);
    }
    if input.group_rotated || input.group_flipped {
        return Err(SlideGroupRefusal::RotatedTransformUnsupported);
    }
    if input.children.len() > MAX_GROUP_CHILDREN {
        return Err(SlideGroupRefusal::TooManyChildren);
    }
    if input.connectors.len() > MAX_GROUP_CONNECTORS {
        return Err(SlideGroupRefusal::TooManyConnectors);
    }
    if input.children.is_empty() {
        return Err(SlideGroupRefusal::EmptyGroup);
    }

    let mut child_ids = BTreeSet::new();
    for child in &input.children {
        if !child_ids.insert(child.id) {
            return Err(SlideGroupRefusal::DuplicateId(child.id));
        }
        if child.local_bounds_emu.width < 0 || child.local_bounds_emu.height < 0 {
            return Err(SlideGroupRefusal::InvalidChildBounds(child.id));
        }
    }

    let mut seen_endpoints = BTreeSet::new();
    let mut endpoints = Vec::new();
    let mut endpoint_ids = BTreeSet::new();
    for link in &input.connectors {
        if link.connector_in_group != link.target_in_group {
            return Err(SlideGroupRefusal::ExternalConnector {
                connector_id: link.connector_id,
                target_id: link.target_id,
            });
        }
        if !link.connector_in_group && !link.target_in_group {
            continue;
        }
        if !child_ids.contains(&link.target_id) {
            return Err(SlideGroupRefusal::InvalidConnector {
                connector_id: link.connector_id,
                target_id: link.target_id,
            });
        }
        if !seen_endpoints.insert((link.connector_id, link.endpoint)) {
            return Err(SlideGroupRefusal::DuplicateEndpoint {
                connector_id: link.connector_id,
                endpoint: link.endpoint,
            });
        }
        endpoint_ids.insert(link.target_id);
        endpoints.push(ProjectedGroupEndpoint {
            connector_id: link.connector_id,
            endpoint: link.endpoint,
            target_id: link.target_id,
        });
    }

    let dx_emu = delta_to_emu(input.delta.0, input.delta_unit)?;
    let dy_emu = delta_to_emu(input.delta.1, input.delta_unit)?;
    let new_x = checked_bounds(
        input
            .parent_origin_emu
            .0
            .checked_add(dx_emu)
            .ok_or(SlideGroupRefusal::Overflow)?,
    )?;
    let new_y = checked_bounds(
        input
            .parent_origin_emu
            .1
            .checked_add(dy_emu)
            .ok_or(SlideGroupRefusal::Overflow)?,
    )?;
    let new_parent_off_emu = (new_x, new_y);

    let mut projected_children = Vec::with_capacity(input.children.len());
    for child in &input.children {
        let (center, bounds) = project_group_child_bounds(
            new_parent_off_emu,
            input.parent_extent_emu,
            input.child_origin_emu,
            input.child_extent_emu,
            child.local_bounds_emu,
        )
        .map_err(|error| match error {
            SlideGroupRefusal::InvalidChildBounds(_) => {
                SlideGroupRefusal::InvalidChildBounds(child.id)
            }
            other => other,
        })?;
        projected_children.push(ProjectedGroupChild {
            id: child.id,
            center,
            bounds,
        });
    }

    Ok(SlideGroupMoveOutput {
        group_id: input.group_id,
        source_revision: input.source_revision,
        new_parent_off_emu,
        projected_children,
        endpoints,
        endpoint_ids: endpoint_ids.into_iter().collect(),
    })
}
