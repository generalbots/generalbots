//! High-fidelity PPTX export/import for Slides.
//!
//! Export builds a valid OOXML presentation (16:9) from the in-memory
//! `Presentation` model: text boxes, shapes, images (data-URI sources),
//! speaker notes, native tables and native charts (#2457). Import extracts
//! text, shapes and images back into the same model. Both sides are pure zip +
//! XML, so the crate needs no OOXML SDK to read or write a deck.
//!
//! A deck imported from an uploaded `.pptx` is saved back into that same
//! package (see `preserve`): text, paragraph, rectangle, table-cell, table-grid
//! and shape add/remove edits patch the original slide XML, so theme, masters,
//! layouts, notes, charts and media survive a save (#2041, #3268).
mod alignment;
mod chart;
mod chart_binding;
mod chart_binding_codec;
mod chart_binding_types;
mod chart_insert;
mod column_chart;
mod column_chart_codec;
mod column_chart_package;
mod chart_patch;
mod chart_workbook;
mod chart_xml;
mod diagram;
mod export;
mod fingerprint;
mod geometry;
mod graph;
mod graph_parts;
mod group_move;
mod import;
mod master;
mod merge;
mod model;
mod notes_create;
mod notes_creation_guard;
mod notes_export;
mod notes_master_synthesis;
mod order_semantics;
pub(crate) mod order;
mod paint;
mod planning;
mod preserve;
mod preserve_export;
mod preserve_helpers;
mod reference_fingerprint;
pub(crate) mod sections;
mod shape_align;
mod shape_plan;
mod source;
mod static_parts;
mod surgery;
mod surgery_cleanup;
mod surgery_parts;
mod table;
mod table_merged;
mod table_merged_codec;
mod table_merged_grid;
mod table_merged_verify;
mod table_plan;
mod timing_export;

#[cfg(test)]
#[path = "export_tests.rs"]
mod export_tests;

#[cfg(test)]
#[path = "preserve_tests.rs"]
mod preserve_tests;

#[cfg(test)]
#[path = "preserve_format_tests.rs"]
mod preserve_format_tests;

#[cfg(test)]
#[path = "notes_placeholder_preserve_tests.rs"]
mod notes_placeholder_preserve_tests;

#[cfg(test)]
#[path = "move_transform_preserve_tests.rs"]
mod move_transform_preserve_tests;

#[cfg(test)]
#[path = "alignment_tests.rs"]
mod alignment_tests;

#[cfg(test)]
#[path = "surgery_flow_tests.rs"]
mod surgery_flow_tests;

#[cfg(test)]
#[path = "issue_4259_tests.rs"]
mod issue_4259_tests;

#[cfg(test)]
#[path = "structure_tests.rs"]
mod structure_tests;

#[cfg(test)]
#[path = "shape_identity_tests.rs"]
mod shape_identity_tests;

#[cfg(test)]
#[path = "run_selection_tests.rs"]
mod run_selection_tests;

#[cfg(test)]
#[path = "s02_target_refusal_tests.rs"]
mod s02_target_refusal_tests;

#[cfg(test)]
#[path = "order_semantics_tests.rs"]
mod order_semantics_tests;

#[cfg(test)]
#[path = "reference_fingerprint_tests.rs"]
mod reference_fingerprint_tests;

#[cfg(test)]
#[path = "notes_create_tests.rs"]
mod notes_create_tests;

#[cfg(test)]
#[path = "issue_4186_notes_export_tests.rs"]
mod issue_4186_notes_export_tests;

#[cfg(test)]
#[path = "import_tests.rs"]
mod import_tests;

#[cfg(test)]
#[path = "issue_4188_tests.rs"]
mod issue_4188_tests;

#[cfg(test)]
#[path = "issue_4188_export_tests.rs"]
mod issue_4188_export_tests;

#[cfg(test)]
#[path = "issue_4186_tests.rs"]
mod issue_4186_tests;

#[cfg(test)]
#[path = "issue_4846_tests.rs"]
mod issue_4846_tests;

#[cfg(test)]
#[path = "issue_4847_tests.rs"]
mod issue_4847_tests;

#[cfg(test)]
#[path = "issue_4849_tests.rs"]
mod issue_4849_tests;

#[cfg(test)]
#[path = "issue_4850_tests.rs"]
mod issue_4850_tests;

#[cfg(test)]
#[path = "issue_4842_fixture.rs"]
mod issue_4842_fixture;

#[cfg(test)]
#[path = "issue_4842_tests.rs"]
mod issue_4842_tests;

#[cfg(test)]
#[path = "issue_4843_tests.rs"]
mod issue_4843_tests;

#[cfg(test)]
#[path = "issue_4843_column_tests.rs"]
mod issue_4843_column_tests;

#[cfg(test)]
#[path = "issue_3812_tests.rs"]
mod issue_3812_tests;

#[cfg(test)]
#[path = "master_tests.rs"]
mod master_tests;

#[cfg(test)]
#[path = "issue_4260_tests.rs"]
mod issue_4260_tests;

#[cfg(test)]
#[path = "issue_4194_tests.rs"]
mod issue_4194_tests;

#[cfg(test)]
#[path = "mixed_template_parts.rs"]
mod mixed_template_parts;

#[cfg(test)]
#[path = "mixed_template_fixture.rs"]
mod mixed_template_fixture;

#[cfg(test)]
#[path = "mixed_template_tests.rs"]
mod mixed_template_tests;

#[cfg(test)]
#[path = "mixed_template_save_tests.rs"]
mod mixed_template_save_tests;

#[cfg(test)]
#[path = "test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "issue_4259_fixture.rs"]
mod issue_4259_fixture;

pub use chart_binding::{
    canonical_cell_reference, parse_chart_binding_formula, plan_chart_binding_updates,
    ChartBindingChart, ChartBindingOutcome, ChartBindingPlan, ChartBindingRefusal,
    ChartBindingRefusalKind, ChartBindingSeries, ChartBindingWorkbook, ChartCacheEdit,
    ChartCellEdit, ChartVerifiedNoop,
};
pub use chart_binding_codec::{
    decode_chart_binding_request, encode_chart_binding_outcome, encode_chart_binding_request,
    plan_chart_binding_updates_text,
};
pub use column_chart::{
    build_column_chart, unused_id, ColumnChartBounds, ColumnChartCategory, ColumnChartDiagnostic,
    ColumnChartGeometry, ColumnChartInput, ColumnChartPlan, ColumnChartSeriesInput,
    ColumnChartSeriesPlan, COLUMN_CHART_PROTOCOL, COLUMN_CHART_VERSION,
};
pub use column_chart_codec::{
    build_column_chart_text, decode_column_chart_request, encode_column_chart_outcome,
    encode_column_chart_request,
};
pub use table_merged::{
    boundary_crosses_span, build_table_occupancy, plan_merged_row_insert, GridOwner,
    MergedRowInsertPlan, MergedRowInsertRefusal, TableSpanCell,
};
pub use table_merged_codec::{
    decode_table_merged_request, encode_table_merged_plan, encode_table_merged_refusal,
    encode_table_merged_request, plan_merged_row_insert_text,
};
pub use botooxml::slide_group::{
    project_group_child_bounds, translate_slide_group, GroupBoxEmu, ProjectedGroupChild,
    ProjectedGroupEndpoint, SlideEndpoint, SlideGroupChild, SlideGroupConnectorLink,
    SlideGroupMoveInput, SlideGroupMoveOutput, SlideGroupRefusal,
};
pub use botooxml::slide_group_codec::{
    decode_slide_group_request, encode_slide_group_output, encode_slide_group_refusal,
    encode_slide_group_request, translate_slide_group_text,
};
pub use export::export_to_pptx;
pub use import::{load_pptx, read_pptx_slide_size};
pub use master::{
    apply_inherited_body, apply_inherited_text_style, contrast_ratio, legible_ink_for,
    load_source_theme, resolve_text_color, BackgroundFill, ColorMap, InheritedElement,
    InheritedElementKind, LayoutSummary, MasterChain, MasterSummary, PartKind, ResolvedBackground,
    ResolvedBody, ResolvedFrame, ResolvedGradientStop, ResolvedInsets, ResolvedPlaceholder,
    ResolvedSlide, ResolvedTextStyle, SourceTheme,
};
pub use model::{model_slides, slide_paragraphs, ModelShape, ModelSlide, ModelTable};
pub use notes_create::notes_master;
pub use alignment::{align_slides, SlideAlignment};
pub use preserve::{preserve_pptx, PreservedPptx};
pub use preserve_export::{export_presentation_pptx, export_pptx_with_original, ExportedPptx};
pub use source::{SourceSlide, SourceTexts};
pub use surgery::{apply_slide_changes, inherited_layout, NewSlide, SlideChanges};
