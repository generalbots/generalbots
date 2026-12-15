use super::*;
use std::io::{Cursor, Write};

    fn inventory(parts: &[&str], relationships: &[(&str, &str)]) -> PackageInventory {
        PackageInventory {
            parts: parts.iter().map(|part| (*part).to_string()).collect(),
            relationships: relationships
                .iter()
                .map(|(rel_type, target)| RelationshipDescriptor {
                    rel_type: (*rel_type).to_string(),
                    target: (*target).to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn policy_matrix_covers_every_feature_and_surface() {
        let table = policy_table();
        assert_eq!(table.version, 1);
        assert_eq!(table.issue, 3722);
        assert_eq!(table.unknown, "fail_closed");
        for feature in [
            ContentFeature::Macro,
            ContentFeature::Script,
            ContentFeature::ExternalLink,
            ContentFeature::RemoteImage,
            ContentFeature::EmbeddedObject,
            ContentFeature::InteractiveField,
            ContentFeature::CalculatedValue,
            ContentFeature::UnsupportedMetadata,
            ContentFeature::UnknownType,
        ] {
            for surface in [
                ConversionSurface::Import,
                ConversionSurface::Preview,
                ConversionSurface::Export,
                ConversionSurface::Index,
                ConversionSurface::Thumbnail,
                ConversionSurface::BackgroundExport,
                ConversionSurface::OfflineReopen,
            ] {
                let row = policy_for(feature, surface).expect("every pair has a row");
                assert!(!row.message_key.is_empty());
                if feature == ContentFeature::UnknownType {
                    assert_eq!(row.action, ContentAction::FailClosed);
                }
            }
        }
        assert_eq!(action_for(ContentFeature::Macro, ConversionSurface::Preview), ContentAction::Strip);
    }

    #[test]
    fn macro_and_embedded_parts_are_classified_and_stripped() {
        assert_eq!(
            classify_part("xl/vbaProject.bin"),
            PartClass::Feature(ContentFeature::Macro)
        );
        assert_eq!(
            classify_part("word/embeddings/oleObject1.bin"),
            PartClass::Feature(ContentFeature::EmbeddedObject)
        );
        assert_eq!(
            classify_part("xl/externalLinks/externalLink1.xml"),
            PartClass::Feature(ContentFeature::ExternalLink)
        );
        assert_eq!(
            classify_part("xl/queryTables/queryTable1.xml"),
            PartClass::Feature(ContentFeature::ExternalLink)
        );
        assert_eq!(
            classify_part("word/afchunk1.mht"),
            PartClass::Feature(ContentFeature::EmbeddedObject)
        );
        assert_eq!(
            classify_part("Object 1/content.xml"),
            PartClass::Feature(ContentFeature::EmbeddedObject)
        );
    }

    #[test]
    fn macros_are_stripped_on_every_surface() {
        for surface in [
            ConversionSurface::Import,
            ConversionSurface::Preview,
            ConversionSurface::Export,
            ConversionSurface::Index,
            ConversionSurface::Thumbnail,
            ConversionSurface::BackgroundExport,
            ConversionSurface::OfflineReopen,
        ] {
            let assessment = assess_inventory(
                OfficeFamily::Docs,
                surface,
                &inventory(&["word/document.xml", "word/vbaProject.bin"], &[]),
            );
            assert!(assessment.is_allowed());
            assert!(assessment.receipt.omitted >= 1);
        }
    }

    #[test]
    fn external_relationships_are_refused_on_import_and_neutralized_for_preview() {
        let package = inventory(
            &["word/document.xml", "word/_rels/document.xml.rels"],
            &[("hyperlink", "https://example.invalid/report")],
        );
        let imported = assess_inventory(OfficeFamily::Docs, ConversionSurface::Import, &package);
        assert!(!imported.is_allowed());
        assert!(imported.receipt.refused >= 1);

        let previewed = assess_inventory(OfficeFamily::Docs, ConversionSurface::Preview, &package);
        assert!(previewed.is_allowed());
        assert!(previewed.receipt.neutralized >= 1);
    }

    #[test]
    fn remote_images_are_refused_on_import_and_stripped_from_preview() {
        let package = inventory(
            &["word/document.xml"],
            &[("image", "http://example.invalid/pixel.png")],
        );
        let imported = assess_inventory(OfficeFamily::Docs, ConversionSurface::Import, &package);
        assert!(!imported.is_allowed());
        let previewed = assess_inventory(OfficeFamily::Docs, ConversionSurface::Preview, &package);
        assert!(previewed.is_allowed());
        assert!(previewed.receipt.omitted >= 1);
    }

    #[test]
    fn internal_links_and_images_stay_passive() {
        let package = inventory(
            &["word/document.xml", "word/media/image1.png"],
            &[
                ("hyperlink", "#bookmark"),
                ("image", "media/image1.png"),
            ],
        );
        let assessment = assess_inventory(OfficeFamily::Docs, ConversionSurface::Preview, &package);
        assert!(assessment.is_allowed());
        assert_eq!(assessment.receipt.omitted, 0);
        assert_eq!(assessment.receipt.neutralized, 0);
        assert!(assessment.receipt.preserved >= 2);
    }

    #[test]
    fn unknown_parts_fail_closed() {
        let assessment = assess_inventory(
            OfficeFamily::Sheet,
            ConversionSurface::Preview,
            &inventory(&["xl/workbook.xml", "xl/unknown.payload"], &[]),
        );
        assert!(!assessment.is_allowed());
        assert!(assessment.receipt.unsupported >= 1);
        assert!(assessment.receipt.refused >= 1);
    }

    #[test]
    fn unknown_target_schemes_fail_closed() {
        assert_eq!(classify_target("ms-word:ofe|x"), TargetClass::Unknown);
        assert_eq!(
            classify_relationship("hyperlink", "ms-word:ofe|x"),
            PartClass::Unknown
        );
        let assessment = assess_inventory(
            OfficeFamily::Docs,
            ConversionSurface::Preview,
            &inventory(
                &["word/document.xml"],
                &[("hyperlink", "ms-word:ofe|u|https://example.invalid")],
            ),
        );
        assert!(!assessment.is_allowed());
    }

    #[test]
    fn script_targets_are_never_treated_as_links() {
        for target in [
            "javascript:alert(1)",
            "java\nscript:alert(1)",
            "&#106;avascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "data:image/svg+xml,<svg onload=alert(1)>",
        ] {
            assert_eq!(classify_target(target), TargetClass::Script, "{target}");
        }
    }

    #[test]
    fn safe_data_images_are_inline_not_remote() {
        assert_eq!(
            classify_target("data:image/png;base64,iVBORw0KGgo="),
            TargetClass::InlineData
        );
        assert_eq!(
            classify_relationship("image", "data:image/png;base64,iVBORw0KGgo="),
            PartClass::Passive
        );
    }

    #[test]
    fn receipt_items_are_bounded() {
        let mut receipt = ConversionReceipt::default();
        for index in 0..(MAX_REPORT_ITEMS + 8) {
            receipt.record(
                ContentFeature::Macro,
                &format!("part-{index}"),
                ContentAction::Strip,
            );
        }
        assert_eq!(receipt.items.len(), MAX_REPORT_ITEMS);
        assert_eq!(receipt.omitted, MAX_REPORT_ITEMS + 8);
        let long = "x".repeat(MAX_REPORT_NAME_CHARS + 20);
        let mut receipt = ConversionReceipt::default();
        receipt.record(ContentFeature::Macro, &long, ContentAction::Strip);
        assert_eq!(
            receipt.items[0].name.chars().count(),
            MAX_REPORT_NAME_CHARS
        );
    }

    #[test]
    fn html_removes_scripts_handlers_and_embedded_objects() {
        let sanitized = sanitize_html_fragment(
            r#"<p>a</p><script>alert(1)</script><p onclick="x">b</p><iframe src="https://x"></iframe><object data="x"></object><p>c</p>"#,
            ConversionSurface::Preview,
        );
        assert!(!sanitized.html.contains("script"));
        assert!(!sanitized.html.contains("onclick"));
        assert!(!sanitized.html.contains("iframe"));
        assert!(!sanitized.html.contains("object"));
        assert!(sanitized.html.contains("<p>b</p>"));
        assert!(sanitized.html.contains("<p>c</p>"));
        assert!(sanitized.receipt.omitted >= 3);
    }

    #[test]
    fn html_neutralizes_external_links_and_keeps_anchors() {
        let sanitized = sanitize_html_fragment(
            r##"<a href="https://example.invalid">site</a><a href="#bookmark">jump</a><a href="javascript:alert(1)">bad</a>"##,
            ConversionSurface::Preview,
        );
        assert!(sanitized.html.contains("<a>site</a>"));
        assert!(sanitized.html.contains(r##"<a href="#bookmark">jump</a>"##));
        assert!(sanitized.html.contains("<a>bad</a>"));
        assert!(!sanitized.html.contains("https://"));
        assert!(!sanitized.html.contains("javascript:"));
        assert!(sanitized.receipt.neutralized >= 1);
        assert!(sanitized.receipt.omitted >= 1);
        assert!(sanitized.receipt.preserved >= 1);
    }

    #[test]
    fn html_strips_remote_images_and_svg_data_images() {
        let sanitized = sanitize_html_fragment(
            r#"<img src="https://example.invalid/a.png" alt="a"><img src="data:image/svg+xml,<svg onload=alert(1)>" alt="b"><img src="data:image/png;base64,AAAA" alt="c">"#,
            ConversionSurface::Preview,
        );
        assert_eq!(sanitized.html.matches("<img").count(), 1);
        assert!(sanitized.html.contains("data:image/png;base64,AAAA"));
        assert!(!sanitized.html.contains("https://"));
        assert!(!sanitized.html.contains("image/svg"));
        assert!(sanitized.receipt.omitted >= 2);
        assert!(sanitized.receipt.preserved >= 1);
    }

    #[test]
    fn html_strips_remote_css_and_unknown_tags() {
        let sanitized = sanitize_html_fragment(
            r#"<p style="background:url(https://example.invalid/x)">a</p><foo>bar</foo>"#,
            ConversionSurface::Export,
        );
        assert!(sanitized.html.contains("<p>a</p>"));
        assert!(sanitized.html.contains("bar"));
        assert!(!sanitized.html.contains("https://"));
        assert!(!sanitized.html.contains("<foo>"));
        assert!(sanitized.receipt.neutralized >= 1);
        assert!(sanitized.receipt.unsupported >= 1);
    }

    #[test]
    fn html_keeps_ordinary_formatting_and_receipt_is_empty() {
        let input = r#"<h2>Title</h2><p>Hello <strong>world</strong></p><table><tr><td>1</td></tr></table>"#;
        let sanitized = sanitize_html_fragment(input, ConversionSurface::Preview);
        assert_eq!(sanitized.html, input);
        assert_eq!(sanitized.receipt.omitted, 0);
        assert_eq!(sanitized.receipt.neutralized, 0);
        assert_eq!(sanitized.receipt.unsupported, 0);
        assert!(sanitized.receipt.html_comment().is_empty());
    }

    #[test]
    fn families_map_from_extensions() {
        assert_eq!(family_for_extension("DOCX"), Some(OfficeFamily::Docs));
        assert_eq!(family_for_extension(".xlsx"), Some(OfficeFamily::Sheet));
        assert_eq!(family_for_extension("pptx"), Some(OfficeFamily::Slides));
        assert_eq!(family_for_extension("mpp"), Some(OfficeFamily::Project));
        assert_eq!(family_for_extension("bin"), None);
    }

    #[test]
    fn inspecting_a_package_reads_relationships_without_fetching() {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::FileOptions::<()>::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer
                .start_file("word/document.xml", options)
                .expect("start document");
            writer.write_all(b"<document/>").expect("write document");
            writer
                .start_file("word/_rels/document.xml.rels", options)
                .expect("start rels");
            writer
                .write_all(
                    br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid"/></Relationships>"#,
                )
                .expect("write rels");
            writer.finish().expect("finish package");
        }
        let package = inspect_package(buffer.get_ref()).expect("inspect package");
        assert_eq!(package.parts.len(), 2);
        assert_eq!(package.relationships.len(), 1);
        assert_eq!(package.relationships[0].target, "https://example.invalid");
        let assessment = assess_inventory(OfficeFamily::Docs, ConversionSurface::Import, &package);
        assert!(!assessment.is_allowed());
    }
