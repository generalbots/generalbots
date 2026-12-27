use super::*;
use crate::display_list::Rect;

fn sample_document() -> ConstrainedDocument {
    let geometry = PageGeometry::new(800.0, 600.0, 50.0);
    let mut table = SimpleTable {
        rows: vec![
            vec!["Name".to_string(), "Value".to_string()],
            vec!["Alpha".to_string(), "1".to_string()],
        ],
        column_widths_css_px: vec![160.0, 120.0],
        row_height_css_px: 24.0,
    };
    table.rows.push(vec!["Beta".to_string(), "2".to_string()]);
    ConstrainedDocument {
        sections: vec![
            SectionSpec {
                geometry,
                header_footer: HeaderFooterBinding::new(
                    Some("Inherited Header {{page}}/{{pages}}"),
                    Some("Footer {{page}}"),
                ),
                blocks: vec![
                    DocBlock::Paragraph(Paragraph::new("First paragraph text", 12.0)),
                    DocBlock::Table(table),
                    DocBlock::PageBreak,
                    DocBlock::Paragraph(Paragraph::new("Second page paragraph", 12.0)),
                ],
            },
            SectionSpec {
                geometry,
                header_footer: HeaderFooterBinding::inherited(),
                blocks: vec![DocBlock::Paragraph(Paragraph::new("Section two text", 12.0))],
            },
        ],
    }
}

#[test]
fn two_section_fixture_paginates_with_line_boxes_tables_and_inherited_hf() {
    let document = sample_document();
    let preview = paginate_document(&document);
    assert!(preview.is_ok());
    if let Ok(preview) = preview {
        assert_eq!(preview.validate_against(&document), Ok(()));
        assert_eq!(preview.page_count, 3);
        assert_eq!(preview.quality, PreviewQuality::Exact);
        assert_eq!(
            preview.section_pages,
            vec![
                SectionPageMap {
                    section_index: 0,
                    first_page: 0,
                    last_page: 1,
                },
                SectionPageMap {
                    section_index: 1,
                    first_page: 2,
                    last_page: 2,
                }
            ]
        );
        let first_line = preview.pages.get(0).and_then(|page| page.lines.first());
        assert!(first_line.is_some());
        if let Some(line) = first_line {
            assert_eq!(line.text, "First paragraph text");
            assert_eq!(line.paragraph_index, 0);
            assert_eq!(line.line_index, 0);
            assert_eq!(line.bounds_css_px.x_css_px, 50.0);
            assert_eq!(line.bounds_css_px.y_css_px, 68.0);
            assert!(!line.font_substituted);
        }
        let table = preview.pages.get(0).and_then(|page| page.tables.first());
        assert!(table.is_some());
        if let Some(table) = table {
            assert_eq!(table.rows, 3);
            assert_eq!(table.cols, 2);
            assert_eq!(table.bounds_css_px.width_css_px, 280.0);
            assert_eq!(table.bounds_css_px.height_css_px, 72.0);
        }
        assert_eq!(
            preview.header_footer.get(0).and_then(|hf| hf.header.as_deref()),
            Some("Inherited Header 1/3")
        );
        assert_eq!(
            preview.header_footer.get(0).and_then(|hf| hf.footer.as_deref()),
            Some("Footer 1")
        );
        assert_eq!(
            preview.header_footer.get(2).and_then(|hf| hf.header.as_deref()),
            Some("Inherited Header 3/3")
        );
        assert_eq!(
            preview.header_footer.get(2).and_then(|hf| hf.footer.as_deref()),
            Some("Footer 3")
        );
    }
}

#[test]
fn longer_edit_moves_only_expected_following_content() {
    let geometry = PageGeometry::new(100.0, 400.0, 20.0);
    let base_doc = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry,
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![
                DocBlock::Paragraph(Paragraph::new("Alpha beta", 12.0)),
                DocBlock::Paragraph(Paragraph::new("Gamma delta", 12.0)),
            ],
        }],
    };
    let edited_doc = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry,
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![
                DocBlock::Paragraph(Paragraph::new(
                    "Alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu",
                    12.0,
                )),
                DocBlock::Paragraph(Paragraph::new("Gamma delta", 12.0)),
            ],
        }],
    };
    let base = paginate_document(&base_doc);
    let edited = paginate_document(&edited_doc);
    assert!(base.is_ok() && edited.is_ok());
    if let (Ok(base), Ok(edited)) = (base, edited) {
        let base_lines: Vec<&LineBox> = base.pages.iter().flat_map(|page| page.lines.iter()).collect();
        let edited_lines: Vec<&LineBox> = edited.pages.iter().flat_map(|page| page.lines.iter()).collect();
        assert!(base_lines.len() >= 2 && edited_lines.len() > base_lines.len());
        assert_eq!(base_lines.first().map(|line| line.text.as_str()), edited_lines.first().map(|line| line.text.as_str()));
        assert_eq!(
            base_lines.first().map(|line| line.bounds_css_px.y_css_px),
            edited_lines.first().map(|line| line.bounds_css_px.y_css_px)
        );
        let base_following: Vec<&LineBox> = base_lines
            .iter()
            .copied()
            .filter(|line| line.paragraph_index == 1)
            .collect();
        let edited_following: Vec<&LineBox> = edited_lines
            .iter()
            .copied()
            .filter(|line| line.paragraph_index == 1)
            .collect();
        assert!(!base_following.is_empty() && !edited_following.is_empty());
        let base_text: Vec<&str> = base_following
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        let edited_text: Vec<&str> = edited_following
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        assert_eq!(base_text.join(" "), "Gamma delta");
        assert_eq!(
            edited_text, base_text,
            "only the edited paragraph's flow changes, following text stays intact"
        );
        assert_eq!(edited_text.join(" "), "Gamma delta");
        assert!(
            edited_following[0].bounds_css_px.y_css_px
                > base_following[0].bounds_css_px.y_css_px
        );
        let edited_para0: Vec<&LineBox> = edited_lines
            .iter()
            .copied()
            .filter(|line| line.paragraph_index == 0)
            .collect();
        assert!(edited_para0.len() >= 2);
        assert!(edited_para0.iter().all(|line| line.text != "missing"));
    }
}

#[test]
fn unsupported_floats_nested_tables_and_font_substitution_are_approximate() {
    let mut style = Paragraph::new("Font fallback paragraph", 12.0);
    style.font_family = "Not Installed Font".to_string();
    let document = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry: PageGeometry::new(500.0, 400.0, 30.0),
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![
                DocBlock::Paragraph(style),
                DocBlock::UnresolvedFloat {
                    label: "float-1".to_string(),
                },
                DocBlock::NestedTable {
                    label: "nested-1".to_string(),
                },
            ],
        }],
    };
    let preview = paginate_document(&document);
    assert!(preview.is_ok());
    if let Ok(preview) = preview {
        assert_eq!(preview.quality, PreviewQuality::Approximate);
        for code in ["font-substitution", "unresolved-float", "nested-table"] {
            assert!(preview.diagnostics.iter().any(|d| d.code == code && d.approximate));
        }
        let line = preview.pages.get(0).and_then(|page| page.lines.first());
        assert!(line.is_some());
        if let Some(line) = line {
            assert!(line.font_substituted);
        }
        assert_eq!(preview.validate_against(&document), Ok(()));
    }
}

#[test]
fn missing_paragraph_and_page_overflow_fail_preview() {
    let mut style = Paragraph::new("", 12.0);
    style.text = "   ".to_string();
    let document = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry: PageGeometry::new(300.0, 300.0, 20.0),
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![DocBlock::Paragraph(style)],
        }],
    };
    let preview = paginate_document(&document)
        .expect("whitespace paragraph paginates and is then caught by preview validation");
    assert_eq!(
        preview.validate_against(&document),
        Err(PreviewFailure::MissingParagraph {
            section_index: 0,
            paragraph_index: 0,
        })
    );

    let too_tall = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry: PageGeometry::new(200.0, 200.0, 20.0),
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![DocBlock::Table(SimpleTable {
                rows: vec![vec!["A".to_string()]],
                column_widths_css_px: vec![80.0],
                row_height_css_px: 200.0,
            })],
        }],
    };
    assert_eq!(
        paginate_document(&too_tall),
        Err(PaginationError::PageOverflow { section_index: 0 })
    );

    let document = sample_document();
    let mut tampered = match paginate_document(&document) {
        Ok(preview) => preview,
        Err(_) => return,
    };
    if let Some(page) = tampered.pages.first_mut() {
        if let Some(line) = page.lines.first_mut() {
            line.bounds_css_px = Rect::new(0.0, 0.0, 5000.0, 5000.0);
        }
    }
    assert_eq!(
        tampered.validate_against(&document),
        Err(PreviewFailure::PageOverflow { page_index: 0 })
    );
}

#[test]
fn invalid_geometry_font_size_and_table_are_refused() {
    let bad_geometry = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry: PageGeometry::new(100.0, 100.0, 60.0),
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: Vec::new(),
        }],
    };
    assert_eq!(paginate_document(&bad_geometry), Err(PaginationError::InvalidGeometry));

    let bad_font = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry: PageGeometry::new(300.0, 300.0, 20.0),
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![DocBlock::Paragraph(Paragraph::new("x", 0.0))],
        }],
    };
    assert_eq!(paginate_document(&bad_font), Err(PaginationError::InvalidFontSize));

    let bad_table = ConstrainedDocument {
        sections: vec![SectionSpec {
            geometry: PageGeometry::new(300.0, 300.0, 20.0),
            header_footer: HeaderFooterBinding::new(None, None),
            blocks: vec![DocBlock::Table(SimpleTable {
                rows: vec![vec!["A".to_string(), "B".to_string()]],
                column_widths_css_px: vec![80.0],
                row_height_css_px: 20.0,
            })],
        }],
    };
    assert_eq!(paginate_document(&bad_table), Err(PaginationError::InvalidTable));
}
