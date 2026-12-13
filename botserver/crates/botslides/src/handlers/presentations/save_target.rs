//! Where a save-back writes, and whether it may (#3268).
//!
//! `source_bucket`/`source_path` are recorded when a file is opened, so they
//! are request data and carry no authority: the repository uses instance
//! credentials, and a stale working copy from another tenant would otherwise
//! overwrite that tenant's object. The destination is therefore decided (and
//! re-authorised) on every save:
//!
//! * a preserved package is written back to the object the user opened
//!   (`in_place: true`), like Docs (#3267) and Sheets (#3272);
//! * a regenerated package never replaces the original — it goes to the
//!   `{stem}.gbslides.pptx` sibling;
//! * a bucket that is not the bot's Drive bucket, or a path in another member's
//!   namespace, is refused with the typed code `source_not_writable`.

use botdrive::tenant_access::path_belongs_to_owner;

/// Machine code for a destination the caller may not write.
pub const SOURCE_NOT_WRITABLE: &str = "source_not_writable";

/// The key a save-back writes and whether it is the opened object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveDestination {
    pub key: String,
    pub in_place: bool,
}

/// `dir/sample.pptx` → `dir/sample.gbslides.pptx`; a path without an extension
/// gets `.gbslides.pptx` appended. Save-back never overwrites the source with a
/// rebuilt deck.
pub fn sibling_pptx_path(path: &str) -> String {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
    format!("{dir}{stem}.gbslides.pptx")
}

/// The destination of a save-back, or the typed code that refuses one.
pub fn destination(
    source_bucket: &str,
    source_path: &str,
    owner_id: &str,
    bot_bucket: Option<&str>,
    preserved: bool,
) -> Result<SaveDestination, &'static str> {
    let bucket = source_bucket.trim();
    if bucket.is_empty() || bot_bucket != Some(bucket) {
        log::warn!("slides save-back: refused bucket '{source_bucket}' for owner {owner_id}");
        return Err(SOURCE_NOT_WRITABLE);
    }
    let path = source_path.trim();
    if path.is_empty() || !path_belongs_to_owner(path, owner_id) {
        log::warn!("slides save-back: denied source path '{path}' for owner {owner_id}");
        return Err(SOURCE_NOT_WRITABLE);
    }
    if preserved {
        return Ok(SaveDestination {
            key: path.to_string(),
            in_place: true,
        });
    }
    Ok(SaveDestination {
        key: sibling_pptx_path(path),
        in_place: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use crate::storage::{write_source_object, DriveOps};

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
        write_source_object(
            &drive,
            BUCKET,
            &destination.key,
            b"patched deck".to_vec(),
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
}
