//! Data recorded by the slide timing/shape index scan (#4260).

use std::collections::{BTreeMap, BTreeSet};

use super::scan::ShapeIdentityIssue;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeIndexEntry {
    /// Drawing object kind (`sp`, `grpSp`, `pic`, `cxnSp`, `graphicFrame`, ...).
    pub object_type: String,
    /// Shape ids of enclosing `p:grpSp` groups, outermost first.
    pub parent_groups: Vec<u32>,
    /// Stable signature of the object content (name plus visible paragraphs).
    pub content_signature: String,
    /// Paint/document order among the slide's nonvisual shape ids.
    pub stacking_order: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectTarget {
    pub shape_id: u32,
    pub timing_node: Option<u32>,
    pub paragraph_ranges: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildEntry {
    pub shape_id: u32,
    pub group_id: Option<u32>,
    pub kind: String,
    pub build: Option<String>,
    pub order: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorLink {
    pub connector_id: Option<u32>,
    pub endpoint: String,
    pub target_id: u32,
}

/// Authored transform of one `p:grpSp` (#4847). Offsets/extents are EMU in the
/// group's parent coordinate space; `ch_*` is the child coordinate space the
/// group's direct children use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupFrame {
    pub id: u32,
    /// Shape ids of enclosing `p:grpSp` groups, outermost first. Empty for a
    /// top-level group.
    pub parent_groups: Vec<u32>,
    pub off_emu: (i64, i64),
    pub ext_emu: (i64, i64),
    pub ch_off_emu: (i64, i64),
    pub ch_ext_emu: (i64, i64),
    /// Raw `a:xfrm/@rot` in 1/60000 degree units.
    pub rotation_raw: i64,
    pub flip_h: bool,
    pub flip_v: bool,
    /// False when the group has no readable `a:xfrm`/off/ext/chOff/chExt.
    pub transform_valid: bool,
    /// Byte ranges of the parent `a:off` x and y attribute values.
    pub off_ranges: Option<((usize, usize), (usize, usize))>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerInfo {
    pub timing_node: Option<u32>,
    pub event: Option<String>,
    pub delay: Option<String>,
    pub shape_id: Option<u32>,
    pub referenced_node: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransitionInfo {
    pub duration_ms: Option<u64>,
    pub speed: Option<String>,
    pub advance_on_click: Option<bool>,
    pub effect: Option<String>,
    pub direction: Option<String>,
    pub attributes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimingInfo {
    /// Duplicate or malformed persisted drawing-object ids on the slide. When
    /// present, `shape_index` is empty and shape/structural addressing refuses.
    pub shape_identity_issue: Option<ShapeIdentityIssue>,
    /// Every nonvisual shape id of the slide, including group ids and objects
    /// outside `p:sp`, keyed by id (never by sibling position).
    pub shape_index: BTreeMap<u32, ShapeIndexEntry>,
    /// Authored transforms of `p:grpSp` groups, keyed by persisted group id.
    pub groups: BTreeMap<u32, GroupFrame>,
    pub effect_targets: Vec<EffectTarget>,
    /// Every shape id referenced by `p:spTgt`, `p:bld*`, connectors, triggers or
    /// paragraph ranges.
    pub targets: BTreeSet<u32>,
    /// Paragraph ranges (`st`,`end`) on animated shapes.
    pub paragraph_ranges: BTreeMap<u32, Vec<(u32, u32)>>,
    /// Build entries (`p:bldP`, `p:bldGraphic`, ...).
    pub builds: BTreeSet<u32>,
    /// Build entries in authored order.
    pub build_order: Vec<BuildEntry>,
    /// Shape ids that carry a timing target with a paragraph range or build.
    pub paragraph_animated: BTreeSet<u32>,
    /// Connector endpoint (`p:stCxn`/`p:endCxn`) links.
    pub connectors: Vec<ConnectorLink>,
    pub connector_targets: BTreeSet<u32>,
    /// Interactive/event conditions that trigger timing nodes or shapes.
    pub triggers: Vec<TriggerInfo>,
    pub trigger_targets: BTreeSet<u32>,
    /// Timing node ids (`p:cTn/@id`) and the shape ids their subtree targets.
    pub timing_nodes: BTreeSet<u32>,
    pub timing_node_targets: BTreeMap<u32, BTreeSet<u32>>,
    /// Timing-node dependencies (`p:tn/@val`), keyed by the owning `p:cTn`.
    pub timing_node_refs: BTreeMap<u32, BTreeSet<u32>>,
    /// Transition settings/durations, recorded separately from animation timing.
    pub transitions: Vec<TransitionInfo>,
}

/// A shape id referenced by timing, connector, trigger or build dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DependencySummary<'a> {
    pub referenced: bool,
    pub object_type: Option<&'a str>,
    pub parent_groups: &'a [u32],
    pub content_signature: Option<&'a str>,
    pub stacking_order: Option<usize>,
    pub build_order: Option<usize>,
    pub transition_count: usize,
    pub trigger_count: usize,
    pub timing_node_link_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_timing_info_has_no_indexed_shapes_or_dependencies() {
        let info = TimingInfo::default();
        assert!(info.shape_index.is_empty());
        assert!(info.effect_targets.is_empty());
        assert!(info.targets.is_empty());
        assert!(info.build_order.is_empty());
        assert!(info.connectors.is_empty());
        assert!(info.triggers.is_empty());
        assert!(info.timing_node_refs.is_empty());
        assert!(info.transitions.is_empty());
        let summary = DependencySummary {
            referenced: false,
            object_type: None,
            parent_groups: &[],
            content_signature: None,
            stacking_order: None,
            build_order: None,
            transition_count: 0,
            trigger_count: 0,
            timing_node_link_count: 0,
        };
        assert!(!summary.referenced);
        assert!(summary.parent_groups.is_empty());
    }
}
