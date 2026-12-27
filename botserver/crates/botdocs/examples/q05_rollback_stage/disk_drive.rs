//! On-disk `DriveRepository` stand-in for the Q05 rollback harness (TEST ONLY).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListEntry, DriveListResult,
    DriveObjectInfo, DriveObjectMetadata, DriveRepository,
};

#[derive(Debug, Clone)]
pub(super) struct DiskDrive {
    root: PathBuf,
}

impl DiskDrive {
    pub(super) fn new(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root = root.into();
        fs::create_dir_all(&root).map_err(|error| format!("create {}: {error}", root.display()))?;
        Ok(Self { root })
    }

    fn object_path(&self, bucket: &str, key: &str) -> Result<PathBuf, String> {
        let mut path = self.root.clone();
        for (label, value) in [("bucket", bucket), ("key", key)] {
            if value.is_empty() {
                return Err(format!("invalid empty {label}"));
            }
            for segment in value.split('/') {
                if segment.is_empty() || segment == "." || segment == ".." || segment.contains('\\') {
                    return Err(format!("invalid {label} path segment"));
                }
                path.push(segment);
            }
        }
        Ok(path)
    }

    fn bucket_path(&self, bucket: &str) -> Result<PathBuf, String> {
        if bucket.is_empty()
            || bucket == "."
            || bucket == ".."
            || bucket.contains(['/', '\\'])
        {
            return Err("invalid bucket name".to_string());
        }
        Ok(self.root.join(bucket))
    }

    fn collect_keys(dir: &Path, base: &Path, out: &mut Vec<String>) -> Result<(), String> {
        if !dir.exists() {
            return Ok(());
        }
        let entries = fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("read entry: {error}"))?;
            let path = entry.path();
            if path.is_dir() {
                Self::collect_keys(&path, base, out)?;
            } else if path.is_file() {
                let relative = path
                    .strip_prefix(base)
                    .map_err(|error| format!("strip prefix: {error}"))?;
                let key = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(key);
            }
        }
        Ok(())
    }

    fn list_keys(&self, bucket: &str, prefix: Option<&str>) -> Result<Vec<String>, String> {
        let bucket_dir = self.bucket_path(bucket)?;
        let mut keys = Vec::new();
        Self::collect_keys(&bucket_dir, &bucket_dir, &mut keys)?;
        let prefix = prefix.unwrap_or("");
        keys.retain(|key| key.starts_with(prefix));
        keys.sort();
        Ok(keys)
    }
}

impl DriveRepository for DiskDrive {
    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::write(&path, data).map_err(|error| format!("write {}: {error}", path.display()))
        })
    }

    fn get_object(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let missing = format!("missing object: {bucket}/{key}");
        Box::pin(async move {
            fs::read(&path).map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    missing
                } else {
                    format!("read {}: {error}", path.display())
                }
            })
        })
    }

    fn delete_object(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(format!("delete {}: {error}", path.display())),
            }
        })
    }

    fn copy_object(&self, bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let from = self.object_path(bucket, from_key);
        let to = self.object_path(bucket, to_key);
        Box::pin(async move {
            let from = from?;
            let to = to?;
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::copy(&from, &to)
                .map(|_| ())
                .map_err(|error| format!("copy {} to {}: {error}", from.display(), to.display()))
        })
    }

    fn list_objects(&self, bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let result = self.list_keys(bucket, prefix);
        Box::pin(async move { result })
    }

    fn list_objects_with_metadata(
        &self,
        bucket: &str,
        prefix: Option<&str>,
    ) -> BoxFutureVecDriveObject {
        let result = (|| -> Result<Vec<DriveObjectInfo>, String> {
            let mut objects = Vec::new();
            for key in self.list_keys(bucket, prefix)? {
                let path = self.object_path(bucket, &key)?;
                let size = fs::metadata(&path)
                    .map_err(|error| format!("metadata {}: {error}", path.display()))?
                    .len();
                objects.push(DriveObjectInfo {
                    key,
                    etag: None,
                    size,
                });
            }
            Ok(objects)
        })();
        Box::pin(async move { result })
    }

    fn list_common_prefixes(&self, _bucket: &str, _delimiter: &str) -> BoxFutureVecString {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn list_all_buckets(&self) -> BoxFutureVecString {
        let result = (|| -> Result<Vec<String>, String> {
            let mut buckets = BTreeSet::new();
            let entries = fs::read_dir(&self.root)
                .map_err(|error| format!("read {}: {error}", self.root.display()))?;
            for entry in entries {
                let entry = entry.map_err(|error| format!("read entry: {error}"))?;
                if entry.path().is_dir() {
                    buckets.insert(entry.file_name().to_string_lossy().into_owned());
                }
            }
            Ok(buckets.into_iter().collect())
        })();
        Box::pin(async move { result })
    }

    fn object_exists(&self, bucket: &str, key: &str) -> BoxFutureBool {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move { Ok(path.is_file()) })
    }

    fn get_object_metadata(
        &self,
        bucket: &str,
        key: &str,
    ) -> BoxFutureOptionDriveMeta {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            match fs::metadata(&path) {
                Ok(metadata) => Ok(Some(DriveObjectMetadata {
                    size: metadata.len(),
                    content_type: None,
                    last_modified: None,
                    etag: None,
                })),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(format!("metadata {}: {error}", path.display())),
            }
        })
    }

    fn create_bucket_if_not_exists(&self, bucket: &str) -> BoxFutureUnit {
        let path = match self.bucket_path(bucket) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            fs::create_dir_all(&path)
                .map_err(|error| format!("create {}: {error}", path.display()))
        })
    }

    fn delete_objects(&self, bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let drive = self.clone();
        let bucket = bucket.to_owned();
        Box::pin(async move {
            for key in keys {
                let path = drive.object_path(&bucket, &key)?;
                match fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(format!("delete {}: {error}", path.display())),
                }
            }
            Ok(())
        })
    }

    fn head_bucket(&self, bucket: &str) -> BoxFutureBool {
        let path = match self.bucket_path(bucket) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move { Ok(path.is_dir()) })
    }

    fn list_objects_v2(
        &self,
        bucket: &str,
        prefix: &str,
        _delimiter: Option<&str>,
    ) -> BoxFutureDriveList {
        let result = (|| -> Result<DriveListResult, String> {
            let mut objects = Vec::new();
            for key in self.list_keys(bucket, Some(prefix))? {
                let path = self.object_path(bucket, &key)?;
                let size = fs::metadata(&path)
                    .map_err(|error| format!("metadata {}: {error}", path.display()))?
                    .len();
                objects.push(DriveListEntry { key, size });
            }
            Ok(DriveListResult {
                objects,
                common_prefixes: Vec::new(),
            })
        })();
        Box::pin(async move { result })
    }

    fn upload_file(
        &self,
        bucket: &str,
        key: &str,
        file_path: &str,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        let to = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let from = PathBuf::from(file_path);
        Box::pin(async move {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::copy(&from, &to)
                .map(|_| ())
                .map_err(|error| format!("upload {} to {}: {error}", from.display(), to.display()))
        })
    }

    fn download_file(&self, bucket: &str, key: &str, file_path: &str) -> BoxFutureUnit {
        let from = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let to = PathBuf::from(file_path);
        Box::pin(async move {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::copy(&from, &to)
                .map(|_| ())
                .map_err(|error| format!("download {} to {}: {error}", from.display(), to.display()))
        })
    }
}
