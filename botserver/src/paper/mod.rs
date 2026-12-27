pub use botpaper::*;
pub mod user_middleware;

use std::sync::Arc;

/// Seeds the deterministic Paper sample fixture through any Drive repository.
/// Shared seed/bootstrap code calls this for the dedicated sample tenant scope
/// (`botsampledata::sample::SAMPLE_*`) without having to build Paper closures.
pub async fn seed_paper_fixture_drive(
    drive: Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    scope: &botpaper::PaperSeedScope<'_>,
) -> Result<botpaper::PaperSeedSummary, String> {
    let s3_get: botpaper::state::S3GetFn = {
        let drive = drive.clone();
        Arc::new(move |bucket: &str, key: &str| {
            let drive = drive.clone();
            let bucket = bucket.to_string();
            let key = key.to_string();
            Box::pin(async move { drive.get_object(&bucket, &key).await })
                as std::pin::Pin<
                    Box<dyn std::future::Future<Output = Result<Vec<u8>, String>> + Send>,
                >
        })
    };
    let s3_put: botpaper::state::S3PutFn = {
        let drive = drive.clone();
        Arc::new(
            move |bucket: &str, key: &str, data: Vec<u8>, content_type: Option<&str>| {
                let drive = drive.clone();
                let bucket = bucket.to_string();
                let key = key.to_string();
                let content_type = content_type.map(str::to_string);
                Box::pin(async move {
                    drive
                        .put_object(&bucket, &key, data, content_type.as_deref())
                        .await
                })
                    as std::pin::Pin<
                        Box<dyn std::future::Future<Output = Result<(), String>> + Send>,
                    >
            },
        )
    };
    botpaper::seed::seed_paper_fixture(bucket, scope, &s3_get, &s3_put).await
}
