//! Office regression suites: docs/sheets/slides interoperability, fidelity, print, conversions.
//!
//! Layout: `tests/regressions/<area>/<behavior>.rs` modules; historical issue numbers
//! remain in each module doc comment.

#[path = "regressions/office/batch_102/folder_root.rs"]
mod batch_102;
#[path = "regressions/office/batch_103/folder_root.rs"]
mod batch_103;
#[path = "regressions/office/batch_104/folder_root.rs"]
mod batch_104;
#[path = "regressions/office/batch_105/folder_root.rs"]
mod batch_105;
#[path = "regressions/office/batch_106/folder_root.rs"]
mod batch_106;
#[path = "regressions/office/batch_107/folder_root.rs"]
mod batch_107;
#[path = "regressions/office/batch_108/folder_root.rs"]
mod batch_108;
#[path = "regressions/office/batch_109/folder_root.rs"]
mod batch_109;
#[path = "regressions/office/batch_111/folder_root.rs"]
mod batch_111;
#[path = "regressions/office/batch_112/folder_root.rs"]
mod batch_112;
#[path = "regressions/office/batch_113/folder_root.rs"]
mod batch_113;
#[path = "regressions/office/batch_114/folder_root.rs"]
mod batch_114;
#[path = "regressions/office/batch_122/folder_root.rs"]
mod batch_122;
#[path = "regressions/office/batch_13/folder_impl_src.rs"]
mod batch_13;
#[path = "regressions/office/batch_141/folder_root.rs"]
mod batch_141;
#[path = "regressions/office/batch_43/folder_root.rs"]
mod batch_43;
#[path = "regressions/office/batch_50/folder_root.rs"]
mod batch_50;
#[path = "regressions/office/batch_87/folder_root.rs"]
mod batch_87;
#[path = "regressions/office/batch_88/folder_root.rs"]
mod batch_88;
#[path = "regressions/office/docx_fields_bookmarks_notes.rs"]
mod docx_fields_bookmarks_notes;
#[path = "regressions/office/docx_formatting_spaces.rs"]
mod docx_formatting_spaces;
#[path = "regressions/office/docx_review_markup.rs"]
mod docx_review_markup;
#[path = "regressions/office/docx_sections.rs"]
mod docx_sections;
#[path = "regressions/office/office_fidelity_4246.rs"]
mod office_fidelity_4246;
#[path = "regressions/office/office_fidelity_4252.rs"]
mod office_fidelity_4252;
#[path = "regressions/office/office_fidelity_4259.rs"]
mod office_fidelity_4259;
#[path = "regressions/office/office_fidelity_4263_layout_redirect.rs"]
mod office_fidelity_4263_layout_redirect;
#[path = "regressions/office/office_fidelity_certification.rs"]
mod office_fidelity_certification;
#[path = "regressions/office/office_fidelity_controls.rs"]
mod office_fidelity_controls;
#[path = "regressions/office/office_fidelity_corpus.rs"]
mod office_fidelity_corpus;
#[path = "regressions/office/pptx_native_graphs.rs"]
mod pptx_native_graphs;
#[path = "regressions/office/pptx_slide_order.rs"]
mod pptx_slide_order;
#[path = "regressions/office/sheet.rs"]
mod sheet;
#[path = "regressions/office/sheet_backend.rs"]
mod sheet_backend;
#[path = "regressions/office/sheet_calendar_4474_4491.rs"]
mod sheet_calendar_4474_4491;
#[path = "regressions/office/sheet_catalogs.rs"]
mod sheet_catalogs;
#[path = "regressions/office/sheet_epic.rs"]
mod sheet_epic;
#[path = "regressions/office/sheet_new.rs"]
mod sheet_new;
#[path = "regressions/office/sheet_rules_js.rs"]
mod sheet_rules_js;
#[path = "regressions/office/slides_4260_animation_preservation.rs"]
mod slides_4260_animation_preservation;
#[path = "regressions/office/slides_4263_mixed_template_save.rs"]
mod slides_4263_mixed_template_save;
#[path = "regressions/office/slides_4476_4477.rs"]
mod slides_4476_4477;
#[path = "regressions/office/slides_4478_color_picker.rs"]
mod slides_4478_color_picker;
#[path = "regressions/office/slides_audit_4197_4200_4202.rs"]
mod slides_audit_4197_4200_4202;
#[path = "regressions/office/slides_pdf_print.rs"]
mod slides_pdf_print;
#[path = "regressions/office/xlsx_pivots.rs"]
mod xlsx_pivots;
pub use xlsx_pivots::types;
#[path = "regressions/office/xlsx_prefixed_worksheets.rs"]
mod xlsx_prefixed_worksheets;
#[path = "regressions/office/xlsx_print_definitions.rs"]
mod xlsx_print_definitions;
#[path = "regressions/office/xlsx_rename.rs"]
mod xlsx_rename;
#[path = "regressions/office/xlsx_rules.rs"]
mod xlsx_rules;
#[path = "regressions/office/xlsx_shared_formulas.rs"]
mod xlsx_shared_formulas;

#[path = "regressions/office/office_toolbar_usability/office_toolbar_usability.rs"]
mod office_toolbar_usability;
