//! Drive adapter for the slides app.
//!
//! `botslides` is generic over its own `DriveOps` trait; the server's shared
//! `DriveRepository` is adapted here the same way `sheet::drive_adapter` does
//! it. Without this the slides router could not be mounted (it needs
//! `SlidesState<D>` with a concrete drive implementation).

use std::sync::Arc;

use botlib::traits::DriveRepository;

use crate::slides::storage::DriveOps;

#[derive(Clone)]
pub struct DriveOpsAdapter(pub Arc<dyn DriveRepository>);

impl DriveOps for DriveOpsAdapter {
    fn get_object_bounded(
        &self,
        bucket: &str,
        key: &str,
        max_bytes: usize,
    ) -> impl std::future::Future<Output = Result<Vec<u8>, String>> + Send {
        let repository = self.0.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        async move {
            repository
                .get_object_bounded(&bucket, &key, max_bytes)
                .await
        }
    }

    fn get_object_versioned(
        &self,
        bucket: &str,
        key: &str,
    ) -> impl std::future::Future<Output = Result<crate::slides::storage::StoredObject, String>> + Send
    {
        let repository = self.0.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        async move {
            let stored = repository.get_object_versioned(&bucket, &key).await?;
            let digest = crate::slides::storage::content_digest(&stored.bytes);
            Ok(crate::slides::storage::StoredObject {
                bytes: stored.bytes,
                version: crate::slides::types::SourceVersion {
                    etag: Some(stored.etag),
                    version: stored.version_id,
                    digest: Some(digest),
                },
            })
        }
    }

    fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
        expected: Option<&crate::slides::types::SourceVersion>,
    ) -> impl std::future::Future<
        Output = Result<
            crate::slides::types::SourceVersion,
            crate::slides::storage::ConditionalWriteError,
        >,
    > + Send {
        let repository = self.0.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        let content_type = content_type.to_string();
        let expected = expected.cloned();
        async move {
            use crate::slides::storage::ConditionalWriteError as SlidesError;
            use botlib::traits::DriveConditionalError as RepositoryError;
            // A digest/version-only binding cannot be converted into an S3
            // If-Match value. Never silently downgrade it to create-only.
            let etag = match &expected {
                Some(version) => Some(
                    version
                        .etag
                        .as_deref()
                        .ok_or(SlidesError::MissingPrecondition)?,
                ),
                None => None,
            };
            let digest = crate::slides::storage::content_digest(&body);
            let stored = repository
                .put_object_if_match(&bucket, &key, body, Some(&content_type), etag)
                .await
                .map_err(|error| match error {
                    RepositoryError::Conflict => SlidesError::Conflict {
                        current: crate::slides::types::SourceVersion::default(),
                    },
                    RepositoryError::Unsupported => SlidesError::Unsupported,
                    RepositoryError::MissingPrecondition => SlidesError::MissingPrecondition,
                    RepositoryError::Failed(message) => SlidesError::Failed(message),
                })?;
            Ok(crate::slides::types::SourceVersion {
                etag: Some(stored.etag),
                version: stored.version_id,
                digest: Some(digest),
            })
        }
    }

    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
    ) -> impl std::future::Future<Output = Result<(), String>> + Send {
        let repository = self.0.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        let content_type = content_type.to_string();
        async move {
            match repository
                .put_object(&bucket, &key, body.clone(), Some(&content_type))
                .await
            {
                Ok(()) => Ok(()),
                Err(error) if error.contains("NoSuchBucket") => {
                    // Fresh environments ship without the `gbo` bucket that
                    // holds presentation persistence keys — create it, retry.
                    repository.create_bucket_if_not_exists(&bucket).await?;
                    repository
                        .put_object(&bucket, &key, body, Some(&content_type))
                        .await
                }
                Err(error) => Err(error),
            }
        }
    }

    fn get_object(
        &self,
        bucket: &str,
        key: &str,
    ) -> impl std::future::Future<Output = Result<Vec<u8>, String>> + Send {
        let repository = self.0.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        async move { repository.get_object(&bucket, &key).await }
    }

    fn list_objects(
        &self,
        bucket: &str,
        prefix: &str,
    ) -> impl std::future::Future<Output = Result<Vec<String>, String>> + Send {
        let repository = self.0.clone();
        let bucket = bucket.to_string();
        let prefix = prefix.to_string();
        async move { repository.list_objects(&bucket, Some(&prefix)).await }
    }

    fn delete_object(
        &self,
        bucket: &str,
        key: &str,
    ) -> impl std::future::Future<Output = Result<(), String>> + Send {
        let repository = self.0.clone();
        let bucket = bucket.to_string();
        let key = key.to_string();
        async move { repository.delete_object(&bucket, &key).await }
    }
}
