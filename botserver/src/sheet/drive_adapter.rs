use std::sync::Arc;

use async_trait::async_trait;
use botlib::traits::{DriveConditionalError, DriveRepository};
use crate::sheet::state::{
    sheet_content_digest, ConditionalSheetWriteError, DriveOps, SheetObjectVersion,
    StoredSheetObject,
};

pub struct DriveOpsAdapter(pub Arc<dyn DriveRepository>);

impl DriveOpsAdapter {
    async fn conditional_fallback(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
        expected: Option<&SheetObjectVersion>,
    ) -> Result<SheetObjectVersion, ConditionalSheetWriteError> {
        let current = match DriveOps::get_object_versioned(self, bucket, key).await {
            Ok(stored) => Some(stored.version),
            Err(error) if crate::sheet::state::drive_error_is_not_found(&error) => None,
            Err(error) => return Err(ConditionalSheetWriteError::Failed(error)),
        };
        match expected {
            None => {
                if let Some(current) = current {
                    return Err(ConditionalSheetWriteError::Conflict { current });
                }
            }
            Some(expected) => {
                if !expected.is_known() {
                    return Err(ConditionalSheetWriteError::MissingPrecondition);
                }
                match current {
                    Some(ref current) if expected.matches(current) => {}
                    Some(current) => {
                        return Err(ConditionalSheetWriteError::Conflict { current });
                    }
                    None => {
                        return Err(ConditionalSheetWriteError::Conflict {
                            current: SheetObjectVersion::default(),
                        });
                    }
                }
            }
        }
        let digest = sheet_content_digest(&body);
        DriveOps::put_object(self, bucket, key, body, content_type)
            .await
            .map_err(ConditionalSheetWriteError::Failed)?;
        Ok(SheetObjectVersion {
            digest: Some(digest),
            ..Default::default()
        })
    }
}

#[async_trait]
impl DriveOps for DriveOpsAdapter {
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
    ) -> Result<(), String> {
        match self
            .0
            .put_object(bucket, key, body.clone(), Some(content_type))
            .await
        {
            Ok(()) => Ok(()),
            Err(error) if error.contains("NoSuchBucket") => {
                // Fresh environments ship without the `gbo` bucket that holds
                // sheet persistence keys — create it and retry once.
                self.0.create_bucket_if_not_exists(bucket).await?;
                self.0
                    .put_object(bucket, key, body, Some(content_type))
                    .await
            }
            Err(error) => Err(error),
        }
    }

    async fn get_object(
        &self,
        bucket: &str,
        key: &str,
    ) -> Result<Vec<u8>, String> {
        self.0.get_object(bucket, key).await
    }

    async fn get_object_metadata(
        &self,
        bucket: &str,
        key: &str,
    ) -> Result<Option<u64>, String> {
        self.0
            .get_object_metadata(bucket, key)
            .await
            .map(|metadata| metadata.map(|metadata| metadata.size))
    }

    async fn get_object_versioned(
        &self,
        bucket: &str,
        key: &str,
    ) -> Result<StoredSheetObject, String> {
        match self.0.get_object_versioned(bucket, key).await {
            Ok(stored) => {
                let digest = sheet_content_digest(&stored.bytes);
                Ok(StoredSheetObject {
                    bytes: stored.bytes,
                    version: SheetObjectVersion {
                        version: stored.version_id,
                        etag: Some(stored.etag),
                        digest: Some(digest),
                    },
                })
            }
            Err(error)
                if error.to_ascii_lowercase().contains("unsupported")
                    || error.contains("validator_unavailable") =>
            {
                let bytes = self.0.get_object(bucket, key).await?;
                let digest = sheet_content_digest(&bytes);
                Ok(StoredSheetObject {
                    bytes,
                    version: SheetObjectVersion {
                        digest: Some(digest),
                        ..Default::default()
                    },
                })
            }
            Err(error) => Err(error),
        }
    }

    async fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
        expected: Option<&SheetObjectVersion>,
    ) -> Result<SheetObjectVersion, ConditionalSheetWriteError> {
        let expected_etag = match expected {
            Some(version) if !version.is_known() => {
                return Err(ConditionalSheetWriteError::MissingPrecondition);
            }
            Some(version) => match &version.etag {
                Some(etag) => Some(etag.clone()),
                None => {
                    return self
                        .conditional_fallback(
                            bucket,
                            key,
                            body,
                            content_type,
                            Some(version),
                        )
                        .await;
                }
            },
            None => None,
        };
        let result = self
            .0
            .put_object_if_match(
                bucket,
                key,
                body.clone(),
                Some(content_type),
                expected_etag.as_deref(),
            )
            .await;
        // Fresh environments can lack the shared `gbo` bucket; the ordinary
        // PUT path creates it on NoSuchBucket, so the conditional path mirrors
        // that retry once instead of failing a conflict-free first save.
        let result = match result {
            Err(DriveConditionalError::Failed(message)) if message.contains("404") => {
                let _ = self.0.create_bucket_if_not_exists(bucket).await;
                self.0
                    .put_object_if_match(
                        bucket,
                        key,
                        body.clone(),
                        Some(content_type),
                        expected_etag.as_deref(),
                    )
                    .await
            }
            other => other,
        };
        match result {
            Ok(stored) => {
                let digest = sheet_content_digest(&body);
                Ok(SheetObjectVersion {
                    version: stored.version_id,
                    etag: Some(stored.etag),
                    digest: Some(digest),
                })
            }
            Err(DriveConditionalError::Conflict) => {
                let current = match DriveOps::get_object_versioned(self, bucket, key).await {
                    Ok(stored) => stored.version,
                    Err(_) => SheetObjectVersion::default(),
                };
                Err(ConditionalSheetWriteError::Conflict { current })
            }
            Err(DriveConditionalError::Unsupported) => {
                self.conditional_fallback(bucket, key, body, content_type, expected)
                    .await
            }
            Err(DriveConditionalError::MissingPrecondition) => {
                Err(ConditionalSheetWriteError::MissingPrecondition)
            }
            Err(DriveConditionalError::Failed(error)) => {
                Err(ConditionalSheetWriteError::Failed(error))
            }
        }
    }

    async fn list_objects(
        &self,
        bucket: &str,
        prefix: &str,
    ) -> Result<Vec<String>, String> {
        self.0.list_objects(bucket, Some(prefix)).await
    }

    async fn delete_object(
        &self,
        bucket: &str,
        key: &str,
    ) -> Result<(), String> {
        self.0.delete_object(bucket, key).await
    }
}
