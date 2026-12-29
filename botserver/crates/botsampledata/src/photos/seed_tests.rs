//! Exercise the actual Drive seed without connecting to object storage.
use super::PHOTO_FIXTURES;
use crate::{drive::seed_photo_objects, sample::SAMPLE_USER_ID};
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveRepository,
};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Default)]
struct PhotoDrive {
    objects: Mutex<BTreeMap<String, Vec<u8>>>,
}

#[tokio::test]
async fn seed_writes_each_album_member_once_and_preserves_existing_images() -> Result<(), String> {
    let drive = PhotoDrive::default();
    seed_photo_objects(&drive).await?;

    let prefix = format!("users/{SAMPLE_USER_ID}/photos/");
    let expected: BTreeMap<_, _> = PHOTO_FIXTURES
        .iter()
        .map(|photo| (format!("{prefix}{}", photo.name), photo.bytes.to_vec()))
        .collect();
    assert_eq!(expected.len(), 3);
    {
        let mut objects = drive.objects.lock().map_err(|e| e.to_string())?;
        assert_eq!(*objects, expected);
        // A later seed must leave a sample user's edited image alone.
        objects.insert(format!("{prefix}sample-blue.png"), b"edited".to_vec());
    }
    seed_photo_objects(&drive).await?;
    let objects = drive.objects.lock().map_err(|e| e.to_string())?;
    assert_eq!(objects.len(), 3);
    assert_eq!(objects[&format!("{prefix}sample-blue.png")], b"edited");
    Ok(())
}

impl DriveRepository for PhotoDrive {
    fn create_bucket_if_not_exists(&self, bucket: &str) -> BoxFutureUnit {
        assert_eq!(bucket, format!("user-{SAMPLE_USER_ID}"));
        Box::pin(async { Ok(()) })
    }

    fn object_exists(&self, bucket: &str, key: &str) -> BoxFutureBool {
        assert_eq!(bucket, format!("user-{SAMPLE_USER_ID}"));
        let exists = self
            .objects
            .lock()
            .map(|map| map.contains_key(key))
            .map_err(|e| e.to_string());
        Box::pin(async move { exists })
    }

    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        content_type: Option<&str>,
    ) -> BoxFutureUnit {
        assert_eq!(bucket, format!("user-{SAMPLE_USER_ID}"));
        assert_eq!(content_type, Some("image/png"));
        let inserted = self
            .objects
            .lock()
            .map(|mut map| {
                assert!(
                    map.insert(key.to_owned(), data).is_none(),
                    "duplicate PUT: {key}"
                );
            })
            .map_err(|e| e.to_string());
        Box::pin(async move { inserted })
    }

    fn get_object(&self, _: &str, _: &str) -> BoxFutureVecU8 {
        unreachable!()
    }
    fn delete_object(&self, _: &str, _: &str) -> BoxFutureUnit {
        unreachable!()
    }
    fn copy_object(&self, _: &str, _: &str, _: &str) -> BoxFutureUnit {
        unreachable!()
    }
    fn list_objects(&self, _: &str, _: Option<&str>) -> BoxFutureVecString {
        unreachable!()
    }
    fn list_objects_with_metadata(&self, _: &str, _: Option<&str>) -> BoxFutureVecDriveObject {
        unreachable!()
    }
    fn list_common_prefixes(&self, _: &str, _: &str) -> BoxFutureVecString {
        unreachable!()
    }
    fn list_all_buckets(&self) -> BoxFutureVecString {
        unreachable!()
    }
    fn get_object_metadata(&self, _: &str, _: &str) -> BoxFutureOptionDriveMeta {
        unreachable!()
    }
    fn delete_objects(&self, _: &str, _: Vec<String>) -> BoxFutureUnit {
        unreachable!()
    }
    fn head_bucket(&self, _: &str) -> BoxFutureBool {
        unreachable!()
    }
    fn list_objects_v2(&self, _: &str, _: &str, _: Option<&str>) -> BoxFutureDriveList {
        unreachable!()
    }
    fn upload_file(&self, _: &str, _: &str, _: &str, _: Option<&str>) -> BoxFutureUnit {
        unreachable!()
    }
    fn download_file(&self, _: &str, _: &str, _: &str) -> BoxFutureUnit {
        unreachable!()
    }
}
