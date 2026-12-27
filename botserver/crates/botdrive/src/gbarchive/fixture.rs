//! Deterministic in-memory `DriveRepository` for #4545 archive tests.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
    DriveListEntry, DriveObjectInfo, DriveObjectMetadata, DriveRepository,
};

#[derive(Debug, Default)]
struct FakeInner {
    objects: BTreeMap<String, Vec<u8>>,
    buckets: BTreeSet<String>,
    calls: Vec<String>,
    corrupt_next_put: BTreeSet<String>,
    fail_delete: BTreeSet<String>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct FakeDrive {
    inner: Arc<Mutex<FakeInner>>,
}

fn lock_inner(inner: &Arc<Mutex<FakeInner>>) -> MutexGuard<'_, FakeInner> {
    match inner.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn full(bucket: &str, key: &str) -> String {
    format!("{bucket}/{key}")
}

impl FakeDrive {
    pub(super) fn seed(&self, bucket: &str, key: &str, data: &[u8]) {
        let mut state = lock_inner(&self.inner);
        state.buckets.insert(bucket.to_string());
        state.objects.insert(full(bucket, key), data.to_vec());
    }

    pub(super) fn seed_bucket(&self, bucket: &str) {
        lock_inner(&self.inner).buckets.insert(bucket.to_string());
    }

    pub(super) fn corrupt_next_put(&self, bucket: &str, key: &str) {
        lock_inner(&self.inner)
            .corrupt_next_put
            .insert(full(bucket, key));
    }

    pub(super) fn fail_delete(&self, bucket: &str, key: &str) {
        lock_inner(&self.inner)
            .fail_delete
            .insert(full(bucket, key));
    }

    pub(super) fn contains(&self, bucket: &str, key: &str) -> bool {
        lock_inner(&self.inner).objects.contains_key(&full(bucket, key))
    }

    pub(super) fn bytes(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        lock_inner(&self.inner).objects.get(&full(bucket, key)).cloned()
    }

    pub(super) fn bucket_created(&self, bucket: &str) -> bool {
        lock_inner(&self.inner).buckets.contains(bucket)
    }

    pub(super) fn keys(&self, bucket: &str, prefix: &str) -> Vec<String> {
        let bucket_prefix = format!("{bucket}/");
        let full_prefix = full(bucket, prefix);
        lock_inner(&self.inner)
            .objects
            .keys()
            .filter(|key| key.starts_with(&bucket_prefix) && key.starts_with(&full_prefix))
            .map(|key| key[bucket_prefix.len()..].to_string())
            .collect()
    }

    pub(super) fn calls(&self) -> Vec<String> {
        lock_inner(&self.inner).calls.clone()
    }
}

impl DriveRepository for FakeDrive {
    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("put {bucket}/{key}"));
            state.buckets.insert(bucket.clone());
            let stored = if state.corrupt_next_put.remove(&full(&bucket, &key)) {
                b"corrupted-copy".to_vec()
            } else {
                data
            };
            state.objects.insert(full(&bucket, &key), stored);
            Ok(())
        })
    }

    fn get_object(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("get {bucket}/{key}"));
            state
                .objects
                .get(&full(&bucket, &key))
                .cloned()
                .ok_or_else(|| format!("missing object {bucket}/{key}"))
        })
    }

    fn delete_object(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("delete {bucket}/{key}"));
            let composite = full(&bucket, &key);
            if state.fail_delete.remove(&composite) {
                return Err(format!("injected delete failure for {bucket}/{key}"));
            }
            state.objects.remove(&composite);
            Ok(())
        })
    }

    fn copy_object(&self, bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let from_key = from_key.to_string();
        let to_key = to_key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("copy {from_key} -> {to_key}"));
            let data = state
                .objects
                .get(&full(&bucket, &from_key))
                .cloned()
                .ok_or_else(|| format!("missing object {bucket}/{from_key}"))?;
            state.objects.insert(full(&bucket, &to_key), data);
            Ok(())
        })
    }

    fn list_objects(&self, bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let prefix = prefix.unwrap_or("").to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            let bucket_prefix = format!("{bucket}/");
            let full_prefix = full(&bucket, &prefix);
            Ok(state
                .objects
                .keys()
                .filter(|key| key.starts_with(&bucket_prefix) && key.starts_with(&full_prefix))
                .map(|key| key[bucket_prefix.len()..].to_string())
                .collect())
        })
    }

    fn list_objects_with_metadata(
        &self,
        bucket: &str,
        prefix: Option<&str>,
    ) -> BoxFutureVecDriveObject {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let prefix = prefix.unwrap_or("").to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            let bucket_prefix = format!("{bucket}/");
            let full_prefix = full(&bucket, &prefix);
            Ok(state
                .objects
                .iter()
                .filter(|(key, _)| key.starts_with(&bucket_prefix) && key.starts_with(&full_prefix))
                .map(|(key, data)| DriveObjectInfo {
                    key: key[bucket_prefix.len()..].to_string(),
                    etag: None,
                    size: data.len() as u64,
                })
                .collect())
        })
    }

    fn list_common_prefixes(&self, _bucket: &str, _delimiter: &str) -> BoxFutureVecString {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn list_all_buckets(&self) -> BoxFutureVecString {
        let inner = self.inner.clone();
        Box::pin(async move {
            let state = lock_inner(&inner);
            Ok(state.buckets.iter().cloned().collect())
        })
    }

    fn object_exists(&self, bucket: &str, key: &str) -> BoxFutureBool {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            Ok(state.objects.contains_key(&full(&bucket, &key)))
        })
    }

    fn get_object_metadata(&self, bucket: &str, key: &str) -> BoxFutureOptionDriveMeta {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            let found = state.objects.get(&full(&bucket, &key)).map(|data| {
                DriveObjectMetadata {
                    size: data.len() as u64,
                    content_type: None,
                    last_modified: None,
                    etag: None,
                }
            });
            Ok(found)
        })
    }

    fn create_bucket_if_not_exists(&self, bucket: &str) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("create-bucket {bucket}"));
            state.buckets.insert(bucket);
            Ok(())
        })
    }

    fn delete_objects(&self, bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            for key in keys {
                state.objects.remove(&full(&bucket, &key));
            }
            Ok(())
        })
    }

    fn head_bucket(&self, bucket: &str) -> BoxFutureBool {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            Ok(state.buckets.contains(&bucket))
        })
    }

    fn list_objects_v2(
        &self,
        bucket: &str,
        prefix: &str,
        _delimiter: Option<&str>,
    ) -> BoxFutureDriveList {
        let inner = self.inner.clone();
        let bucket = bucket.to_string();
        let prefix = prefix.to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            let bucket_prefix = format!("{bucket}/");
            let full_prefix = full(&bucket, &prefix);
            let objects = state
                .objects
                .iter()
                .filter(|(key, _)| key.starts_with(&bucket_prefix) && key.starts_with(&full_prefix))
                .map(|(key, data)| DriveListEntry {
                    key: key[bucket_prefix.len()..].to_string(),
                    size: data.len() as u64,
                })
                .collect();
            Ok(DriveListResult {
                objects,
                common_prefixes: Vec::new(),
            })
        })
    }

    fn upload_file(
        &self,
        _bucket: &str,
        _key: &str,
        _file_path: &str,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        Box::pin(async { Err("upload_file is not used by this fixture".to_string()) })
    }

    fn download_file(&self, _bucket: &str, _key: &str, _file_path: &str) -> BoxFutureUnit {
        Box::pin(async { Err("download_file is not used by this fixture".to_string()) })
    }
}
