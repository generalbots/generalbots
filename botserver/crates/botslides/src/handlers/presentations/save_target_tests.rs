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
