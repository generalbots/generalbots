//! Drive objects that accompany the Video AI sample fixture (#4787).
//!
//! Callers supply the bucket and key prefix resolved for the sample bot; no
//! credentials, cameras or network endpoints are embedded here. Orphaned
//! snapshots and clips live under `{prefix}video/`.

use botlib::traits::DriveRepository;

pub const DRIVE_VIDEO_DIR: &str = "video";
pub const DRIVE_LOBBY_SNAPSHOT: &str = "video/snapshots/lobby-frame.svg";
pub const DRIVE_PARKING_SNAPSHOT: &str = "video/snapshots/parking-lot-frame.svg";
pub const DRIVE_WAREHOUSE_SNAPSHOT: &str = "video/snapshots/warehouse-frame.svg";
pub const DRIVE_LOBBY_CLIP: &str = "video/clips/lobby-excerpt.mp4";
pub const DRIVE_PARKING_CLIP: &str = "video/clips/parking-excerpt.mp4";

pub fn snapshot_svg(title: &str, subtitle: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1280\" height=\"720\" viewBox=\"0 0 1280 720\">\
         <rect width=\"1280\" height=\"720\" fill=\"#1e293b\"/>\
         <rect x=\"48\" y=\"48\" width=\"1184\" height=\"624\" rx=\"24\" fill=\"#334155\"/>\
         <text x=\"96\" y=\"320\" fill=\"#e2e8f0\" font-family=\"sans-serif\" font-size=\"64\">{title}</text>\
         <text x=\"96\" y=\"400\" fill=\"#94a3b8\" font-family=\"sans-serif\" font-size=\"32\">{subtitle}</text>\
         </svg>"
    )
}

pub fn sample_clip_mp4() -> &'static [u8] {
    include_bytes!("../fixtures/sample-clip.mp4")
}

/// Write the deterministic snapshot and clip objects under `{prefix}video/`.
/// Existing objects are left untouched so reruns stay idempotent.
pub async fn seed_drive_objects(
    drive: &dyn DriveRepository,
    bucket: &str,
    prefix: &str,
) -> Result<Vec<String>, String> {
    drive
        .create_bucket_if_not_exists(bucket)
        .await
        .map_err(|error| format!("create bucket {bucket}: {error}"))?;

    let snapshots = [
        (
            DRIVE_LOBBY_SNAPSHOT,
            snapshot_svg("Lobby", "Sample snapshot - person detected"),
        ),
        (
            DRIVE_PARKING_SNAPSHOT,
            snapshot_svg("Parking Lot", "Sample snapshot - vehicle detected"),
        ),
        (
            DRIVE_WAREHOUSE_SNAPSHOT,
            snapshot_svg("Warehouse", "Sample snapshot - motion detected"),
        ),
    ];
    let mut keys = Vec::new();
    for (path, svg) in snapshots {
        let key = format!("{prefix}{path}");
        if !object_exists(drive, bucket, &key).await {
            drive
                .put_object(bucket, &key, svg.into_bytes(), Some("image/svg+xml"))
                .await
                .map_err(|error| format!("seed video snapshot {path}: {error}"))?;
        }
        keys.push(key);
    }
    for path in [DRIVE_LOBBY_CLIP, DRIVE_PARKING_CLIP] {
        let key = format!("{prefix}{path}");
        if !object_exists(drive, bucket, &key).await {
            drive
                .put_object(
                    bucket,
                    &key,
                    sample_clip_mp4().to_vec(),
                    Some("video/mp4"),
                )
                .await
                .map_err(|error| format!("seed video clip {path}: {error}"))?;
        }
        keys.push(key);
    }
    Ok(keys)
}

async fn object_exists(drive: &dyn DriveRepository, bucket: &str, key: &str) -> bool {
    match drive.object_exists(bucket, key).await {
        Ok(exists) => exists,
        Err(error) => {
            log::warn!("video fixture object probe {key}: {error}");
            false
        }
    }
}
