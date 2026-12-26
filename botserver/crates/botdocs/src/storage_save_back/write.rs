//! Resolve, authorize and perform the in-place write (#3267).
//!
//! `plan` only reads: it re-authorizes the destination, detects a remote that
//! moved on and builds the bytes. `write` re-checks the version, revokes the
//! key's public links and finally overwrites the opened object.

use super::lower_fidelity::plan_docx_package;
use super::payload::SaveBackOutcome;
use super::store::{
    DOCX_CONTENT_TYPE, HTML_CONTENT_TYPE, SaveBackPolicy, SaveBackRequest, SaveBackStore,
    SaveFidelity, SourceBinding, object_version,
};
use crate::docx_patch::DocxPatchReport;
use crate::storage_save_back_error::SaveBackError;
use crate::types_core::{DriveSource, SaveTargetInfo};

/// What a save should write back, resolved before anything is mutated.
#[derive(Debug, Clone)]
pub struct SaveBackPlan {
    pub binding: SourceBinding,
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    pub overwrite: bool,
    /// Version the plan was built against; the write refuses if it moved on.
    pub previous_version: String,
    pub previous_size: u64,
    /// #3263 — paragraph counts/warnings of a DOCX patch, for the response.
    pub patch: Option<DocxPatchReport>,
    /// #3264 — `in_place`, or `regenerated` when the caller opted into a
    /// rebuild because the package could not be patched.
    pub fidelity: SaveFidelity,
    /// #3264 — typed reason behind a `regenerated` fidelity.
    pub fidelity_reason: Option<String>,
}

/// Save-back bound to one document of one caller.
pub struct SourceSaveBack<'a> {
    pub(super) store: &'a dyn SaveBackStore,
    pub(super) docs_bucket: &'a str,
    pub(super) user_id: &'a str,
    pub(super) doc_id: &'a str,
}

impl<'a> SourceSaveBack<'a> {
    pub fn new(
        store: &'a dyn SaveBackStore,
        docs_bucket: &'a str,
        user_id: &'a str,
        doc_id: &'a str,
    ) -> Self {
        Self {
            store,
            docs_bucket,
            user_id,
            doc_id,
        }
    }

    /// Record the source a document was opened from. Called by the open
    /// handler; it reads the object's current version so a later save can tell
    /// "nobody touched it" from "the file moved on".
    pub async fn bind(&self, source: &DriveSource) -> Result<SourceBinding, String> {
        let bucket = source.bucket.trim();
        let key = source.path.trim().trim_start_matches('/');
        if bucket.is_empty() || key.is_empty() {
            return Err("source bucket and path are required".to_string());
        }
        let metadata = match self.store.metadata(bucket, key).await {
            Ok(Some(metadata)) => metadata,
            Ok(None) => return Err(format!("source {bucket}/{key} does not exist")),
            Err(error) => {
                return Err(format!(
                    "could not read the metadata of {bucket}/{key}: {error}"
                ));
            }
        };
        let binding = SourceBinding {
            bucket: bucket.to_string(),
            key: key.to_string(),
            version: object_version(&metadata),
            size: metadata.size,
        };
        self.persist(&binding).await?;
        Ok(binding)
    }

    /// Stored binding, or `None` for a document that did not come from Drive.
    pub async fn binding(&self) -> Option<SourceBinding> {
        let key = SourceBinding::sidecar_key(self.user_id, self.doc_id);
        let bytes = self.store.read(self.docs_bucket, &key).await.ok()?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        SourceBinding::from_json(&value)
    }

    /// Drop the binding (the document stopped being a Drive file).
    pub async fn forget(&self) {
        let key = SourceBinding::sidecar_key(self.user_id, self.doc_id);
        if let Err(error) = self.store.delete(self.docs_bucket, &key).await {
            log::debug!("docs save-back: could not drop the binding {key}: {error}");
        }
    }

    async fn persist(&self, binding: &SourceBinding) -> Result<(), String> {
        let key = SourceBinding::sidecar_key(self.user_id, self.doc_id);
        self.store
            .write(
                self.docs_bucket,
                &key,
                binding.to_json().to_string().into_bytes(),
                "application/json",
            )
            .await
            .map_err(|error| format!("could not record the Drive source: {error}"))
    }

    /// Resolve the destination, re-authorize it, check the version and build
    /// the bytes. Nothing is written: the caller saves the Docs copy first and
    /// then calls [`Self::write`], so a refusal leaves both stores untouched.
    pub async fn plan(
        &self,
        policy: &dyn SaveBackPolicy,
        request: &SaveBackRequest<'_>,
    ) -> Result<Option<SaveBackPlan>, SaveBackError> {
        let binding = match self.binding().await {
            Some(binding) => binding,
            None => match request.requested {
                Some(source) => {
                    let bucket = source.bucket.trim();
                    let key = source.path.trim().trim_start_matches('/');
                    if bucket.is_empty() || key.is_empty() {
                        log::warn!("docs save-back: requested source has no bucket or path");
                        return Ok(None);
                    }
                    // Re-authorize the named destination before any metadata
                    // read or sidecar write: an unbound request must not probe
                    // another tenant's bucket.
                    policy.authorize(bucket, key)?;
                    match self.store.metadata(bucket, key).await {
                        Ok(Some(_)) => match self.bind(source).await {
                            Ok(binding) => binding,
                            Err(error) => {
                                // Metadata is readable but the binding could not
                                // be persisted: keep the Docs copy and do not
                                // claim a write-back.
                                log::warn!("docs save-back: unreadable source for a save: {error}");
                                return Ok(None);
                            }
                        },
                        Ok(None) => {
                            return Err(SaveBackError::Missing {
                                bucket: bucket.to_string(),
                                key: key.to_string(),
                            });
                        }
                        Err(error) => {
                            log::warn!(
                                "docs save-back: metadata read failed for {bucket}/{key}: {error}"
                            );
                            return Err(SaveBackError::Missing {
                                bucket: bucket.to_string(),
                                key: key.to_string(),
                            });
                        }
                    }
                }
                None => return Ok(None),
            },
        };
        policy.authorize(&binding.bucket, &binding.key)?;

        let missing = SaveBackError::Missing {
            bucket: binding.bucket.clone(),
            key: binding.key.clone(),
        };
        let current = match self.store.metadata(&binding.bucket, &binding.key).await {
            Ok(Some(metadata)) => metadata,
            Ok(None) => return Err(missing),
            Err(error) => {
                log::warn!(
                    "docs save-back: metadata read failed for {}/{}: {error}",
                    binding.bucket,
                    binding.key
                );
                return Err(missing);
            }
        };
        let current_version = object_version(&current);
        if !request.overwrite && !binding.version.is_empty() && current_version != binding.version {
            return Err(SaveBackError::Conflict {
                bucket: binding.bucket.clone(),
                key: binding.key.clone(),
                expected: binding.version.clone(),
                current: current_version,
            });
        }

        let extension = match binding.key.rsplit_once('.') {
            Some((_, suffix)) => suffix.to_lowercase(),
            None => String::new(),
        };
        let (bytes, content_type, patch, fidelity, fidelity_reason) = match extension.as_str() {
            "docx" => match self.store.read(&binding.bucket, &binding.key).await {
                Ok(original) => {
                    // #3269 — a `.docx` key is a claim, not proof: ODT/RTF/legacy
                    // bytes must never reach the patcher (which would fail) and
                    // the object must never be replaced by a guessed package.
                    if let Err(refusal) = crate::doc_format_gate::accept_docx(
                        &original,
                        &binding.bucket,
                        &binding.key,
                    ) {
                        log::warn!(
                            "docs save-back: {} refused by the format gate ({}, detected {})",
                            binding.key,
                            refusal.code(),
                            refusal.detected.label()
                        );
                        return Err(SaveBackError::UnsupportedFormat { refusal });
                    }
                    // #2042/#3263/#3264 — patch the text into the package the
                    // user opened; a patch that cannot be applied is a typed
                    // refusal unless the caller explicitly allowed a rebuild.
                    let planned = plan_docx_package(
                        &binding.bucket,
                        &binding.key,
                        &original,
                        request,
                    )?;
                    (
                        planned.bytes,
                        DOCX_CONTENT_TYPE,
                        Some(planned.report),
                        planned.fidelity,
                        planned.reason,
                    )
                }
                Err(error) => {
                    log::warn!(
                        "docs save-back: read of {}/{} failed: {error}",
                        binding.bucket,
                        binding.key
                    );
                    return Err(missing);
                }
            },
            "html" | "htm" => (
                request.content.as_bytes().to_vec(),
                HTML_CONTENT_TYPE,
                None,
                SaveFidelity::InPlace,
                None,
            ),
            _ => {
                // #3269 — a legacy document key (.doc/.odt/.rtf/.pdf) gets the
                // same typed answer as the open path: what the file is, 415,
                // and the object untouched. Every other extension keeps the
                // generic "not representable" refusal.
                if crate::doc_format_gate::is_document_extension(&binding.key) {
                    let bytes = match self.store.read(&binding.bucket, &binding.key).await {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            log::warn!(
                                "docs save-back: read of {}/{} failed while naming the format: {error}",
                                binding.bucket,
                                binding.key
                            );
                            Vec::new()
                        }
                    };
                    return Err(SaveBackError::UnsupportedFormat {
                        refusal: crate::doc_format_gate::FormatRefusal::refuse(
                            &bytes,
                            &binding.bucket,
                            &binding.key,
                        ),
                    });
                }
                return Err(SaveBackError::NotRepresentable {
                    bucket: binding.bucket.clone(),
                    key: binding.key.clone(),
                    extension,
                });
            }
        };

        Ok(Some(SaveBackPlan {
            binding,
            bytes,
            content_type,
            overwrite: request.overwrite,
            previous_version: current_version,
            previous_size: current.size,
            patch,
            fidelity,
            fidelity_reason,
        }))
    }

    /// Revoke the key's public links, write the planned bytes and advance the
    /// binding to the version the store reports afterwards.
    pub async fn write(
        &self,
        policy: &dyn SaveBackPolicy,
        plan: &SaveBackPlan,
    ) -> Result<SaveBackOutcome, SaveBackError> {
        // #4255 — a deliberate lower-fidelity rebuild is a distinct copy; the
        // opened source and its binding are never replaced by it.
        if plan.fidelity == SaveFidelity::Regenerated {
            return super::lower_fidelity::write_regenerated_copy(self, policy, plan).await;
        }
        let (bucket, key) = (plan.binding.bucket.as_str(), plan.binding.key.as_str());
        let missing = SaveBackError::Missing {
            bucket: bucket.to_string(),
            key: key.to_string(),
        };
        // Re-check right before the write: the plan may have taken a while and
        // a newer remote version must never be replaced by stale editor bytes.
        let current = match self.store.metadata(bucket, key).await {
            Ok(Some(metadata)) => metadata,
            Ok(None) => return Err(missing),
            Err(error) => {
                log::warn!("docs save-back: metadata re-read failed for {bucket}/{key}: {error}");
                return Err(missing);
            }
        };
        let current_version = object_version(&current);
        if !plan.overwrite
            && !plan.previous_version.is_empty()
            && current_version != plan.previous_version
        {
            return Err(SaveBackError::Conflict {
                bucket: bucket.to_string(),
                key: key.to_string(),
                expected: plan.previous_version.clone(),
                current: current_version,
            });
        }

        // A no-op: identical bytes are not a new revision. Never revoke or
        // replace the opened object when the editor changed nothing.
        let current_bytes = match self.store.read(bucket, key).await {
            Ok(bytes) => bytes,
            Err(error) => {
                log::warn!("docs save-back: read before write failed for {bucket}/{key}: {error}");
                return Err(SaveBackError::WriteFailed {
                    bucket: bucket.to_string(),
                    key: key.to_string(),
                });
            }
        };
        if current_bytes == plan.bytes {
            return Ok(SaveBackOutcome {
                target: SaveTargetInfo {
                    bucket: bucket.to_string(),
                    path: key.to_string(),
                    in_place: true,
                },
                overwrote: false,
                previous_size: current.size,
                new_size: current.size,
                previous_version: current_version.clone(),
                new_version: current_version,
                fidelity: plan.fidelity,
                fidelity_reason: plan.fidelity_reason.clone(),
                docx_patch: plan.patch.clone(),
                message: format!("No changes to save to {key}"),
            });
        }

        policy.revoke(bucket, key).map_err(|error| {
            log::warn!("docs save-back: revoke failed for {bucket}/{key}: {error}");
            SaveBackError::RevokeFailed {
                bucket: bucket.to_string(),
                key: key.to_string(),
            }
        })?;
        self.store
            .write(bucket, key, plan.bytes.clone(), plan.content_type)
            .await
            .map_err(|error| {
                log::warn!("docs save-back: write failed for {bucket}/{key}: {error}");
                SaveBackError::WriteFailed {
                    bucket: bucket.to_string(),
                    key: key.to_string(),
                }
            })?;

        let stored = self.store.metadata(bucket, key).await.ok().flatten();
        let new_version = stored
            .as_ref()
            .map(object_version)
            .unwrap_or_else(|| format!("size:{}", plan.bytes.len()));
        let new_size = stored
            .as_ref()
            .map(|metadata| metadata.size)
            .unwrap_or(plan.bytes.len() as u64);

        let advanced = SourceBinding {
            bucket: bucket.to_string(),
            key: key.to_string(),
            version: new_version.clone(),
            size: new_size,
        };
        if let Err(error) = self.persist(&advanced).await {
            log::warn!("docs save-back: could not advance the binding for {key}: {error}");
        }

        let message = format!("Saved to {key}");
        Ok(SaveBackOutcome {
            target: SaveTargetInfo {
                bucket: advanced.bucket,
                path: advanced.key,
                in_place: true,
            },
            overwrote: true,
            previous_size: current.size,
            new_size,
            previous_version: current_version,
            new_version,
            fidelity: plan.fidelity,
            fidelity_reason: plan.fidelity_reason.clone(),
            docx_patch: plan.patch.clone(),
            message,
        })
    }
}
