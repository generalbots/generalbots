//! Size the download before collecting it and the render before expanding it.

use super::admission::{admission, reject, Rejection};
use crate::storage::DriveOps;
use crate::types::Slide;
use botcore::{AdmissionError, AdmissionPermit, WorkClass};
use std::io::Cursor;

const CLASS: WorkClass = WorkClass::OfficeExport;

pub(super) struct ExportBudget<'a> {
    permit: AdmissionPermit,
    owner: &'a str,
    deck_bytes: u64,
}

impl<'a> ExportBudget<'a> {
    pub(super) async fn load_deck<D: DriveOps>(
        drive: &D,
        owner: &'a str,
        key: &str,
    ) -> Result<(Self, Result<Vec<u8>, String>), Rejection> {
        let limit = read_limit(drive, "gbo", key, 0).await;
        // The shared export slot is fail-fast. No large request waits while
        // holding a deck or a partially downloaded package.
        let permit = admission().try_admit_for(CLASS, limit, Some(owner)).map_err(reject)?;
        let mut budget = Self { permit, owner, deck_bytes: 0 };
        let result = budget.read(drive, "gbo", key, limit).await?;
        if let Ok(bytes) = &result {
            budget.deck_bytes = bytes.len() as u64;
            budget.reserve(0)?;
        }
        Ok((budget, result))
    }

    pub(super) async fn load_package<D: DriveOps>(
        &mut self,
        drive: &D,
        bucket: &str,
        key: &str,
    ) -> Result<Option<Vec<u8>>, Rejection> {
        let limit = read_limit(drive, bucket, key, self.deck_bytes).await;
        self.reserve(limit)?;
        let bytes = match self.read(drive, bucket, key, limit).await? {
            Ok(bytes) => bytes,
            Err(_) => {
                self.reserve(0)?;
                return Ok(None);
            }
        };
        // Read sizes from the ZIP directory before classification, patching,
        // or stamping can inflate a part. Unreadable ZIPs still go through the
        // existing classification or fidelity fallback.
        let packed = bytes.len() as u64;
        self.reserve(packed.max(expanded_size(&bytes).unwrap_or(packed)))?;
        Ok(Some(bytes))
    }

    pub(super) fn reserve_png(&mut self, slide: &Slide, width: u32) -> Result<(), Rejection> {
        let (width, height) = crate::ui::png::png_dimensions(slide, width);
        let scanlines = (u64::from(width) * 3 + 1) * u64::from(height);
        // Canvas, raw scanlines, zlib bytes, output, CRC scratch and growth
        // overhead. Convert peak raster bytes to the gate's input units.
        let multiplier = u64::from(admission().policy().for_class(CLASS).peak_multiplier);
        self.reserve((scanlines * 6 + 1024).div_ceil(multiplier))
    }

    pub(super) fn reserve(&mut self, additional: u64) -> Result<(), Rejection> {
        self.permit.resize(self.deck_bytes.saturating_add(additional), Some(self.owner))
            .map_err(reject)
    }

    pub(super) fn into_permit(self) -> AdmissionPermit {
        self.permit
    }

    async fn read<D: DriveOps>(
        &self,
        drive: &D,
        bucket: &str,
        key: &str,
        limit: u64,
    ) -> Result<Result<Vec<u8>, String>, Rejection> {
        match drive.get_object_bounded(bucket, key, limit).await {
            Ok(Some(bytes)) => Ok(Ok(bytes)),
            Err(error) => Ok(Err(error)),
            Ok(None) => {
                let attempted = self.deck_bytes.saturating_add(limit).saturating_add(1);
                let policy = admission().policy();
                let class = policy.for_class(CLASS);
                let peak = class.estimated_peak_bytes(attempted);
                Err(reject(if attempted > class.max_input_bytes {
                    AdmissionError::PayloadTooLarge {
                        class: CLASS, bytes: attempted, limit_bytes: class.max_input_bytes,
                    }
                } else if peak > policy.budget_bytes {
                    AdmissionError::BudgetExceeded {
                        class: CLASS, estimated_peak_bytes: peak, budget_bytes: policy.budget_bytes,
                    }
                } else {
                    // The object grew between HEAD and GET. Retry from HEAD.
                    AdmissionError::Busy { class: CLASS, queued: admission().queued_for(CLASS) }
                }))
            }
        }
    }
}

async fn read_limit<D: DriveOps>(drive: &D, bucket: &str, key: &str, held: u64) -> u64 {
    let policy = admission().policy();
    let class = policy.for_class(CLASS);
    let max_payload = class.max_input_bytes.min(
        policy.budget_bytes / u64::from(class.peak_multiplier),
    );
    drive.get_object_size(bucket, key).await.unwrap_or_else(|| max_payload.saturating_sub(held))
}

fn expanded_size(bytes: &[u8]) -> Option<u64> {
    let metadata = zip::ZipArchive::new(Cursor::new(bytes)).ok()?.metadata();
    let mut size = 0u64;
    for index in 0..metadata.len() {
        let entry = metadata.entry(index).ok()?;
        size = size.saturating_add(entry.size());
    }
    Some(size)
}
