    use super::*;
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;

    fn package(custom: Option<&str>, core: Option<&str>) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        writer
            .start_file(
                "[Content_Types].xml",
                options.clone(),
            )
            .unwrap();
        writer
            .write_all(
                br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#,
            )
            .unwrap();
        writer
            .start_file("_rels/.rels", options.clone())
            .unwrap();
        writer
            .write_all(
                br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
            )
            .unwrap();
        writer.start_file("word/document.xml", options.clone()).unwrap();
        writer.write_all(b"<w:document/>").unwrap();
        if let Some(custom) = custom {
            writer.start_file(CUSTOM_PART, options.clone()).unwrap();
            writer.write_all(custom.as_bytes()).unwrap();
        }
        if let Some(core) = core {
            writer.start_file(CORE_PART, options.clone()).unwrap();
            writer.write_all(core.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn custom_xml(properties: &[(&str, &str)]) -> String {
        let body: String = properties
            .iter()
            .enumerate()
            .map(|(index, (name, value))| {
                format!(
                    "<property fmtid=\"{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}\" pid=\"{}\" name=\"{name}\"><vt:lpwstr>{value}</vt:lpwstr></property>",
                    index + 2
                )
            })
            .collect();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Properties xmlns=\"{CUSTOM_NS}\" xmlns:vt=\"{VT_NS}\">{body}</Properties>"
        )
    }

    #[test]
    fn a_classified_package_reports_its_level_label_and_policy() {
        let xml = custom_xml(&[
            ("GBClassification", "Restricted"),
            ("GBClassificationLabel", "Project X"),
            ("GBClassificationWatermark", "PROJECT X - RESTRICTED"),
            ("GBClassificationExport", "true"),
            ("GBClassificationShareable", "false"),
            ("GBClassificationOwner", "security-owner"),
            ("GBClassificationCleanup", "7d"),
            ("GBClassificationRevision", "abc123"),
        ]);
        let bytes = package(Some(&xml), None);
        let classification = read_ooxml_classification(&bytes).unwrap();
        assert_eq!(classification.level, ClassificationLevel::Restricted);
        assert_eq!(classification.visible_label(), "Project X");
        assert_eq!(classification.required_watermark(), Some("PROJECT X - RESTRICTED"));
        assert!(classification.export_authorized);
        assert!(!classification.shareable);
        assert_eq!(classification.storage_owner.as_deref(), Some("security-owner"));
        assert_eq!(classification.cleanup_rule.as_deref(), Some("7d"));
        assert_eq!(classification.source_revision.as_deref(), Some("abc123"));
    }

    #[test]
    fn an_unclassified_package_is_refused() {
        let bytes = package(None, None);
        assert_eq!(
            read_ooxml_classification(&bytes),
            Err(ClassificationError::Missing)
        );
    }

    #[test]
    fn a_core_category_is_a_legacy_fallback() {
        let core = "<cp:coreProperties><cp:category>Confidential</cp:category></cp:coreProperties>";
        let bytes = package(None, Some(core));
        let classification = read_ooxml_classification(&bytes).unwrap();
        assert_eq!(classification.level, ClassificationLevel::Confidential);
        assert_eq!(classification.visible_label(), "Confidential");
    }

    #[test]
    fn an_unknown_level_is_not_silently_downgraded() {
        let xml = custom_xml(&[("GBClassification", "TS-SCI")]);
        let bytes = package(Some(&xml), None);
        assert!(matches!(
            read_ooxml_classification(&bytes),
            Err(ClassificationError::UnknownLevel(_))
        ));
    }

    #[test]
    fn microsoft_information_protection_label_names_are_read() {
        let xml = custom_xml(&[(
            "MSIP_Label_00000000-0000-0000-0000-000000000000_Name",
            "Highly Confidential",
        )]);
        let bytes = package(Some(&xml), None);
        let classification = read_ooxml_classification(&bytes).unwrap();
        assert_eq!(classification.level, ClassificationLevel::Restricted);
    }

    #[test]
    fn stamping_round_trips_and_preserves_the_other_parts() {
        let original = package(Some(&custom_xml(&[("Unrelated", "kept")])), None);
        let mut classification = Classification::new(ClassificationLevel::Confidential);
        classification.label = Some("Customer data".to_string());
        classification.watermark = Some("CONFIDENTIAL".to_string());
        classification.export_authorized = true;
        classification.audience = vec!["reviewer@example.test".to_string()];
        let stamped = stamp_ooxml_classification(&original, &classification).unwrap();

        let read_back = read_ooxml_classification(&stamped).unwrap();
        assert_eq!(read_back.level, ClassificationLevel::Confidential);
        assert_eq!(read_back.visible_label(), "Customer data");
        assert_eq!(read_back.required_watermark(), Some("CONFIDENTIAL"));
        assert!(read_back.export_authorized);
        assert_eq!(read_back.audience, vec!["reviewer@example.test".to_string()]);

        let mut archive = ZipArchive::new(Cursor::new(stamped)).unwrap();
        let mut document = String::new();
        archive
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut document)
            .unwrap();
        assert_eq!(document, "<w:document/>");
        let mut custom = String::new();
        archive
            .by_name(CUSTOM_PART)
            .unwrap()
            .read_to_string(&mut custom)
            .unwrap();
        assert!(custom.contains("Unrelated"));
        assert!(custom.contains("GBClassificationLabel"));
    }

    #[test]
    fn a_non_zip_payload_is_refused() {
        assert!(matches!(
            read_ooxml_classification(b"not a package"),
            Err(ClassificationError::Invalid(_))
        ));
    }
