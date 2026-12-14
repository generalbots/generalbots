//! In-memory `DriveRepository` for the #3761 restore-order tests.
//!
//! It keeps objects in memory, records calls, and can simulate a concurrent
//! prune deleting a key right after the restore pins its bytes.

use super::super::versions_prefix;
use crate::drive_types::FileScope;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult, DriveObjectInfo,
    DriveRepository,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) const BUCKET: &str = "test.gbai";
pub(super) const UID: &str = "u-1";
pub(super) const CURRENT: &[u8] = b"current bytes";
const PATH: &str = "docs/a.txt";

#[derive(Debug, Default)]
struct FakeInner {
    objects: BTreeMap<String, Vec<u8>>,
    calls: Vec<String>,
    /// When one of these keys is read, delete the listed keys immediately.
    delete_after_get: BTreeMap<String, Vec<String>>,
    fail_put_once: BTreeSet<String>,
    /// (key being written, key to check for presence at that moment)
    observe_on_put: Option<(String, String)>,
    observed_present: Option<bool>,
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

impl FakeDrive {
    fn seed(&self, key: &str, data: &[u8]) {
        lock_inner(&self.inner)
            .objects
            .insert(key.into(), data.to_vec());
    }

    pub(super) fn contains(&self, key: &str) -> bool {
        lock_inner(&self.inner).objects.contains_key(key)
    }

    pub(super) fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        lock_inner(&self.inner).objects.get(key).cloned()
    }

    pub(super) fn version_keys(&self, prefix: &str) -> Vec<String> {
        lock_inner(&self.inner)
            .objects
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect()
    }

    pub(super) fn calls(&self) -> Vec<String> {
        lock_inner(&self.inner).calls.clone()
    }

    pub(super) fn delete_after_reading(&self, read_key: &str, delete_keys: &[String]) {
        lock_inner(&self.inner)
            .delete_after_get
            .insert(read_key.into(), delete_keys.to_vec());
    }

    pub(super) fn fail_next_put(&self, key: &str) {
        lock_inner(&self.inner).fail_put_once.insert(key.into());
    }

    pub(super) fn observe_present_on_put(&self, put_key: &str, observe_key: &str) {
        lock_inner(&self.inner).observe_on_put = Some((put_key.into(), observe_key.into()));
    }

    pub(super) fn observed_present(&self) -> Option<bool> {
        lock_inner(&self.inner).observed_present
    }
}

impl DriveRepository for FakeDrive {
    fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let key = key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("put {key}"));
            if state.fail_put_once.remove(&key) {
                return Err(format!("injected put failure for {key}"));
            }
            if let Some((watch, observe)) = state.observe_on_put.clone() {
                if key == watch {
                    state.observed_present = Some(state.objects.contains_key(&observe));
                    state.observe_on_put = None;
                }
            }
            state.objects.insert(key, data);
            Ok(())
        })
    }

    fn get_object(&self, _bucket: &str, key: &str) -> BoxFutureVecU8 {
        let inner = self.inner.clone();
        let key = key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("get {key}"));
            let data = state
                .objects
                .get(&key)
                .cloned()
                .ok_or_else(|| format!("missing object {key}"))?;
            if let Some(delete) = state.delete_after_get.remove(&key) {
                for key in delete {
                    state.calls.push(format!("concurrent-prune {key}"));
                    state.objects.remove(&key);
                }
            }
            Ok(data)
        })
    }

    fn delete_object(&self, _bucket: &str, key: &str) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let key = key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("delete {key}"));
            state.objects.remove(&key);
            Ok(())
        })
    }

    fn copy_object(&self, _bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let inner = self.inner.clone();
        let from_key = from_key.to_string();
        let to_key = to_key.to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("copy {from_key} -> {to_key}"));
            let data = state
                .objects
                .get(&from_key)
                .cloned()
                .ok_or_else(|| format!("missing object {from_key}"))?;
            state.objects.insert(to_key, data);
            Ok(())
        })
    }

    fn list_objects(&self, _bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let inner = self.inner.clone();
        let prefix = prefix.unwrap_or("").to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            Ok(state
                .objects
                .keys()
                .filter(|key| key.starts_with(&prefix))
                .cloned()
                .collect())
        })
    }

    fn list_objects_with_metadata(
        &self,
        _bucket: &str,
        prefix: Option<&str>,
    ) -> BoxFutureVecDriveObject {
        let inner = self.inner.clone();
        let prefix = prefix.unwrap_or("").to_string();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            state.calls.push(format!("list {prefix}"));
            Ok(state
                .objects
                .iter()
                .filter(|(key, _)| key.starts_with(&prefix))
                .map(|(key, data)| DriveObjectInfo {
                    key: key.clone(),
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
        Box::pin(async { Ok(Vec::new()) })
    }

    fn object_exists(&self, _bucket: &str, key: &str) -> BoxFutureBool {
        let inner = self.inner.clone();
        let key = key.to_string();
        Box::pin(async move {
            let state = lock_inner(&inner);
            Ok(state.objects.contains_key(&key))
        })
    }

    fn get_object_metadata(&self, _bucket: &str, _key: &str) -> BoxFutureOptionDriveMeta {
        Box::pin(async { Ok(None) })
    }

    fn create_bucket_if_not_exists(&self, _bucket: &str) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }

    fn delete_objects(&self, _bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let inner = self.inner.clone();
        Box::pin(async move {
            let mut state = lock_inner(&inner);
            for key in keys {
                state.objects.remove(&key);
            }
            Ok(())
        })
    }

    fn head_bucket(&self, _bucket: &str) -> BoxFutureBool {
        Box::pin(async { Ok(true) })
    }

    fn list_objects_v2(
        &self,
        _bucket: &str,
        _prefix: &str,
        _delimiter: Option<&str>,
    ) -> BoxFutureDriveList {
        Box::pin(async {
            Ok(DriveListResult {
                objects: Vec::new(),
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
        Box::pin(async { Err("upload_file is not used by this fixture".into()) })
    }

    fn download_file(&self, _bucket: &str, _key: &str, _file_path: &str) -> BoxFutureUnit {
        Box::pin(async { Err("download_file is not used by this fixture".into()) })
    }
}

pub(super) struct Fixture {
    pub(super) fake: FakeDrive,
    pub(super) drive: Arc<dyn DriveRepository>,
    pub(super) key: String,
    pub(super) prefix: String,
    pub(super) selected: String,
    pub(super) selected_bytes: Vec<u8>,
}

pub(super) fn fixture(version_count: usize) -> Fixture {
    let scope = FileScope::User;
    let key = format!("users/{UID}/{PATH}");
    let prefix = versions_prefix(&scope, UID, &key);
    let fake = FakeDrive::default();
    fake.seed(&key, CURRENT);
    for index in 0..version_count {
        fake.seed(
            &format!("{prefix}20260101T0000{index:02}Z"),
            format!("revision-{index}").as_bytes(),
        );
    }
    let selected = format!("{prefix}20260101T000000Z");
    let selected_bytes = format!("revision-{}", 0).into_bytes();
    Fixture {
        drive: Arc::new(fake.clone()),
        fake,
        key,
        prefix,
        selected,
        selected_bytes,
    }
}

pub(super) fn delete_calls(fake: &FakeDrive) -> Vec<String> {
    fake.calls()
        .into_iter()
        .filter(|call| call.starts_with("delete "))
        .collect()
}
