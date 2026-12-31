    use super::*;
    use crate::storage::{
        content_digest, write_source_object, ConditionalWriteError, DriveOps,
    };
    use crate::types::SourceVersion;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    const OWNER: &str = "user-1";
    const BUCKET: &str = "bot.gbai";

    #[derive(Clone, Default)]
    struct MemoryDrive {
        objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    }

    impl MemoryDrive {
        /// Bytes stored at `key` inside the bot bucket, empty when absent.
        fn get(&self, key: &str) -> Vec<u8> {
            let objects = self.objects.lock().expect("objects");
            objects
                .get(&format!("{BUCKET}/{key}"))
                .cloned()
                .unwrap_or_default()
        }
    }

    impl DriveOps for MemoryDrive {
        async fn put_object(
            &self,
            bucket: &str,
            key: &str,
            body: Vec<u8>,
            _content_type: &str,
        ) -> Result<(), String> {
            let mut objects = self.objects.lock().map_err(|e| e.to_string())?;
            objects.insert(format!("{bucket}/{key}"), body);
            Ok(())
        }

        async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
            let objects = self.objects.lock().map_err(|e| e.to_string())?;
            objects
                .get(&format!("{bucket}/{key}"))
                .cloned()
                .ok_or_else(|| "404 Not Found".to_string())
        }

        async fn list_objects(&self, _bucket: &str, _prefix: &str) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }

        async fn delete_object(&self, _bucket: &str, _key: &str) -> Result<(), String> {
            Ok(())
        }

        async fn put_object_if_match(
            &self,
            bucket: &str,
            key: &str,
            body: Vec<u8>,
            _content_type: &str,
            expected: Option<&SourceVersion>,
        ) -> Result<SourceVersion, ConditionalWriteError> {
            let mut objects = self.objects.lock().map_err(|e| ConditionalWriteError::Failed(e.to_string()))?;
            let full = format!("{bucket}/{key}");
            let current_bytes = objects.get(&full).cloned();
            let current = current_bytes.as_deref().map(|bytes| SourceVersion {
                version: None,
                etag: None,
                digest: Some(content_digest(bytes)),
            }).unwrap_or_default();
            match expected {
                None if current_bytes.is_some() => {
                    return Err(ConditionalWriteError::Conflict { current });
                }
                Some(expected) if current_bytes.is_none() || !expected.matches(&current) => {
                    return Err(ConditionalWriteError::Conflict { current });
                }
                _ => {}
            }
            let digest = content_digest(&body);
            objects.insert(full, body);
            Ok(SourceVersion { version: None, etag: None, digest: Some(digest) })
        }
    }

    #[test]
    fn a_preserved_package_goes_back_to_the_opened_object() {
        let destination = destination(
            BUCKET,
            "users/user-1/docs/deck.pptx",
            OWNER,
            Some(BUCKET),
            true,
        )
        .expect("destination");
        assert_eq!(destination.key, "users/user-1/docs/deck.pptx");
        assert!(destination.in_place);
    }

    #[test]
    fn a_rebuilt_package_goes_to_the_sibling() {
        let destination = destination(
            BUCKET,
            "users/user-1/docs/deck.pptx",
            OWNER,
            Some(BUCKET),
            false,
        )
        .expect("destination");
        assert_eq!(destination.key, "users/user-1/docs/deck.gbslides.pptx");
        assert!(!destination.in_place);
    }

    #[test]
    fn another_bucket_is_refused_with_a_typed_code() {
        assert_eq!(
            destination(
                BUCKET,
                "users/user-1/deck.pptx",
                OWNER,
                Some("other.gbai"),
                true
            ),
            Err(SOURCE_NOT_WRITABLE)
        );
        assert_eq!(
            destination("", "users/user-1/deck.pptx", OWNER, Some(BUCKET), true),
            Err(SOURCE_NOT_WRITABLE)
        );
    }

    #[test]
    fn another_members_path_is_refused_even_in_the_bot_bucket() {
        assert_eq!(
            destination(BUCKET, "users/user-2/deck.pptx", OWNER, Some(BUCKET), true),
            Err(SOURCE_NOT_WRITABLE)
        );
        assert_eq!(
            destination(BUCKET, "   ", OWNER, Some(BUCKET), false),
            Err(SOURCE_NOT_WRITABLE)
        );
    }

    #[test]
    fn a_shared_root_path_stays_writable() {
        let destination = destination(BUCKET, "shared/team/deck.pptx", OWNER, Some(BUCKET), true)
            .expect("destination");
        assert!(destination.in_place);
    }

    #[tokio::test]
    async fn an_in_place_save_overwrites_the_opened_key_and_leaves_the_sibling() {
        let drive = MemoryDrive::default();
        let source = "users/user-1/deck.pptx";
        let sibling = "users/user-1/deck.gbslides.pptx";
        drive
            .put_object(BUCKET, source, b"old deck".to_vec(), "application/pptx")
            .await
            .expect("seed source");
        drive
            .put_object(BUCKET, sibling, b"old sibling".to_vec(), "application/pptx")
            .await
            .expect("seed sibling");

        let destination = destination(BUCKET, source, OWNER, Some(BUCKET), true).expect("in place");
        let expected = SourceVersion {
            version: None,
            etag: None,
            digest: Some(content_digest(b"old deck")),
        };
        write_source_object(
            &drive,
            BUCKET,
            &destination.key,
            b"patched deck".to_vec(),
            Some(&expected),
            |_, _| Ok(()),
        )
        .await
        .expect("write");

        assert_eq!(drive.get(source), b"patched deck");
        assert_eq!(
            drive.get(sibling),
            b"old sibling",
            "the sibling is untouched"
        );
    }

    #[tokio::test]
    async fn a_rebuilt_save_writes_the_sibling_and_keeps_the_opened_file() {
        let drive = MemoryDrive::default();
        let source = "users/user-1/deck.pptx";
        drive
            .put_object(BUCKET, source, b"old deck".to_vec(), "application/pptx")
            .await
            .expect("seed source");

        let destination = destination(BUCKET, source, OWNER, Some(BUCKET), false).expect("sibling");
        write_source_object(
            &drive,
            BUCKET,
            &destination.key,
            b"rebuilt deck".to_vec(),
            None,
            |_, _| Ok(()),
        )
        .await
        .expect("write");

        assert_eq!(
            drive.get(source),
            b"old deck",
            "the opened file is untouched"
        );
        assert_eq!(
            drive.get("users/user-1/deck.gbslides.pptx"),
            b"rebuilt deck"
        );
    }

    #[derive(Clone)]
    struct EtagDrive {
        inner: MemoryDrive,
    }

    impl DriveOps for EtagDrive {
        async fn put_object(
            &self,
            bucket: &str,
            key: &str,
            body: Vec<u8>,
            content_type: &str,
        ) -> Result<(), String> {
            self.inner.put_object(bucket, key, body, content_type).await
        }

        async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
            self.inner.get_object(bucket, key).await
        }

        async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
            self.inner.list_objects(bucket, prefix).await
        }

        async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
            self.inner.delete_object(bucket, key).await
        }

        async fn get_object_versioned(
            &self,
            bucket: &str,
            key: &str,
        ) -> Result<crate::storage::StoredObject, String> {
            let bytes = self.inner.get_object(bucket, key).await?;
            Ok(crate::storage::StoredObject {
                version: SourceVersion {
                    version: Some("v1".to_string()),
                    etag: Some("\"opened-etag\"".to_string()),
                    digest: Some(content_digest(&bytes)),
                },
                bytes,
            })
        }

        async fn put_object_if_match(
            &self,
            bucket: &str,
            key: &str,
            body: Vec<u8>,
            _content_type: &str,
            expected: Option<&SourceVersion>,
        ) -> Result<SourceVersion, ConditionalWriteError> {
            let etag = expected.and_then(|version| version.etag.as_deref());
            if etag != Some("\"opened-etag\"") {
                return Err(ConditionalWriteError::MissingPrecondition);
            }
            self.inner
                .put_object(bucket, key, body.clone(), "application/pptx")
                .await
                .map_err(ConditionalWriteError::Failed)?;
            Ok(SourceVersion {
                version: Some("v2".to_string()),
                etag: Some("\"written-etag\"".to_string()),
                digest: Some(content_digest(&body)),
            })
        }
    }

    #[tokio::test]
    async fn digest_only_binding_upgrades_to_current_etag_and_saves_in_place() {
        let inner = MemoryDrive::default();
        let drive = EtagDrive { inner: inner.clone() };
        let source = "users/user-1/deck.pptx";
        drive
            .put_object(BUCKET, source, b"opened".to_vec(), "application/pptx")
            .await
            .expect("seed source");
        let mut binding = Some(crate::types::SourceBinding {
            bucket: BUCKET.to_string(),
            path: source.to_string(),
            digest: Some(content_digest(b"opened")),
            ..crate::types::SourceBinding::default()
        });
        let outcome = write_source_back(
            &drive,
            BUCKET,
            source,
            OWNER,
            "deck-1",
            Some(BUCKET),
            true,
            b"patched".to_vec(),
            &mut binding,
            |_, _| Ok(()),
        )
        .await
        .expect("digest-only binding must upgrade to the current ETag");
        assert!(outcome.in_place, "preserved save writes the opened object");
        assert!(!outcome.used_unique_copy);
        assert_eq!(outcome.target.path, source);
        assert_eq!(inner.get(source), b"patched");
        assert!(inner.get("users/user-1/deck.gbslides.pptx").is_empty());
        let stored = binding.expect("binding updated");
        assert_eq!(stored.etag.as_deref(), Some("\"written-etag\""));
        assert_eq!(stored.version.as_deref(), Some("v2"));
    }

    fn part(bytes: &[u8], name: &str) -> String {
        let data = crate::ooxml::package::read_part_bytes(bytes, name)
            .expect("read part")
            .expect("part present");
        String::from_utf8(data).expect("utf8 part")
    }

    #[test]
    fn board_fixture_keeps_hidden_state_and_presentation_xml_byte_identical() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../botsampledocs/cases");
        let original =
            std::fs::read(root.join("PPTX-BOARD-01.pptx")).expect("PPTX-BOARD-01 fixture");
        let mut deck = crate::pptx::load_pptx(&original).expect("import board fixture");
        let hidden: Vec<bool> = deck.slides.iter().map(|slide| slide.hidden).collect();
        assert_eq!(hidden, vec![false, false, true, false]);
        assert_eq!(
            deck.sections
                .iter()
                .map(|section| section.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Board", "Appendix"]
        );
        assert_eq!(deck.sections[0].slide_ids.len(), 3);
        assert_eq!(deck.sections[1].slide_ids.len(), 1);
        let summary = serde_json::to_value(&deck).expect("deck JSON");
        assert_eq!(summary["slides"][2]["hidden"], true);
        assert!(summary["slides"][0].get("hidden").is_none());
        let before_presentation = part(&original, "ppt/presentation.xml");

        let unchanged = crate::pptx::export_pptx_with_original(&deck, Some(&original))
            .expect("preserved export");
        assert_eq!(unchanged.fidelity, "preserved");
        assert_eq!(unchanged.bytes, original, "no-edit export stays byte-identical");

        let target = deck.slides[1]
            .elements
            .iter_mut()
            .find(|element| {
                element
                    .content
                    .text
                    .as_deref()
                    .is_some_and(|text| text.contains("Q3 review"))
            })
            .expect("Q3 review text element");
        target.content.text = Some("Q4 review".to_string());
        if let Some(html) = target.content.html.as_mut() {
            *html = html.replace("Q3 review", "Q4 review");
        }
        let edited = crate::pptx::export_pptx_with_original(&deck, Some(&original))
            .expect("preserved text edit");
        assert_eq!(edited.fidelity, "preserved");
        assert!(edited.in_place);
        assert_eq!(
            part(&edited.bytes, "ppt/presentation.xml"),
            before_presentation,
            "an ordinary text edit must not rewrite section membership"
        );
        assert!(part(&edited.bytes, "ppt/slides/slide2.xml").contains("Q4 review"));

        let rebuilt = crate::pptx::export_to_pptx(&deck).expect("rebuilt export");
        let hidden_slide = part(&rebuilt, "ppt/slides/slide3.xml");
        assert!(
            hidden_slide.contains("show=\"0\""),
            "rebuilt export must keep the hidden slide flag: {hidden_slide}"
        );
    }
