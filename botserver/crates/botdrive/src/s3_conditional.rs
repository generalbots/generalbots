//! Storage-enforced compare-and-swap. Preconditions are signed and sent on
//! the actual PUT; neither a local mutex nor a preflight GET protects a write.
use crate::s3_repository::S3Repository;
use botlib::traits::{DriveConditionalError as Error, DriveStoredObject};
use http::{HeaderMap, HeaderValue};
use s3::{error::S3Error, request::ResponseData};

/// Image insertion's maximum allocation, independent of content-length/HEAD.
const MAX_BOUNDED_READ: usize = 8 * 1024 * 1024;

pub(super) async fn get_bounded(
    repo: &S3Repository,
    bucket: &str,
    key: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if max_bytes == 0 || max_bytes > MAX_BOUNDED_READ {
        return Err("bounded_read_invalid_limit".into());
    }
    let target = repo
        .bucket_for(bucket)
        .map_err(|_| "bounded_read_configuration")?;
    let mut headers = target.extra_headers().clone();
    // Request at most max+1 bytes from conforming S3 providers. The extra byte
    // distinguishes an exact-limit object from an oversized object. Even a
    // provider ignoring Range cannot exceed our response-buffer allocation.
    headers.insert(
        "range",
        HeaderValue::from_str(&format!("bytes=0-{max_bytes}"))
            .map_err(|_| "bounded_read_invalid_limit")?,
    );
    let target = target
        .with_extra_headers(headers)
        .map_err(|_| "bounded_read_configuration")?;
    let mut response = target
        .get_object_stream(key)
        .await
        .map_err(|_| "bounded_read_transport")?;
    if !matches!(response.status_code, 200 | 206) {
        return Err(format!("bounded_read_http_{}", response.status_code));
    }
    let mut body = Vec::new();
    while let Some(chunk) = std::future::poll_fn(|cx| response.bytes.as_mut().poll_next(cx)).await {
        let chunk = chunk.map_err(|_| "bounded_read_transport")?;
        if chunk.len() > max_bytes - body.len() {
            return Err("object_too_large".into());
        }
        // reserve_exact avoids Vec's geometric growth beyond the caller's cap.
        body.try_reserve_exact(chunk.len())
            .map_err(|_| "bounded_read_allocation")?;
        body.extend_from_slice(&chunk);
    }
    repo.egress.record_read(body.len() as u64);
    Ok(body)
}

fn strong_etag(value: &str) -> bool {
    value.len() >= 2
        && value.starts_with('"')
        && value.ends_with('"')
        && !value[1..value.len() - 1]
            .bytes()
            .any(|b| b == b'"' || b < 0x21 || b == 0x7f)
}

fn validators(response: &ResponseData) -> Result<(String, Option<String>), Error> {
    let headers = response.headers();
    let header = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let etag = header("etag")
        .filter(|v| strong_etag(v))
        .ok_or(Error::Unsupported)?;
    Ok((etag, header("x-amz-version-id")))
}

fn classify(error: S3Error) -> Error {
    match error {
        S3Error::HttpFailWithBody(409 | 412, _) => Error::Conflict,
        S3Error::HttpFailWithBody(405 | 501, _) => Error::Unsupported,
        // Avoid echoing signed URLs, backend bodies or credentials to callers.
        S3Error::HttpFailWithBody(status, _) => {
            Error::Failed(format!("conditional_storage_http_{status}"))
        }
        _ => Error::Failed("conditional_storage_transport".into()),
    }
}

pub(super) async fn get(
    repo: &S3Repository,
    bucket: &str,
    key: &str,
) -> Result<DriveStoredObject, String> {
    let bucket = repo
        .bucket_for(bucket)
        .map_err(|_| "versioned_storage_configuration")?;
    let response = bucket.get_object(key).await.map_err(|error| match error {
        S3Error::HttpFailWithBody(status, _) => format!("versioned_storage_http_{status}"),
        _ => "versioned_storage_transport".into(),
    })?;
    if response.status_code() != 200 {
        return Err(format!("versioned_storage_http_{}", response.status_code()));
    }
    let (etag, version_id) =
        validators(&response).map_err(|_| "versioned_storage_validator_unavailable")?;
    repo.egress.record_read(response.as_slice().len() as u64);
    Ok(DriveStoredObject {
        bytes: response.to_vec(),
        etag,
        version_id,
    })
}

pub(super) async fn put(
    repo: &S3Repository,
    bucket: &str,
    key: &str,
    data: Vec<u8>,
    content_type: &str,
    expected: Option<&str>,
) -> Result<DriveStoredObject, Error> {
    let mut headers = HeaderMap::new();
    match expected {
        Some(etag) => {
            if !strong_etag(etag) {
                return Err(Error::MissingPrecondition);
            }
            headers.insert(
                "if-match",
                HeaderValue::from_str(etag).map_err(|_| Error::MissingPrecondition)?,
            );
        }
        None => {
            headers.insert("if-none-match", HeaderValue::from_static("*"));
        }
    }
    let bucket = repo
        .bucket_for(bucket)
        .map_err(|_| Error::Failed("conditional_storage_configuration".into()))?;
    let response = bucket
        .put_object_with_content_type_and_headers(key, &data, content_type, Some(headers))
        .await
        .map_err(classify)?;
    match response.status_code() {
        200..=299 => {}
        409 | 412 => return Err(Error::Conflict),
        405 | 501 => return Err(Error::Unsupported),
        status => return Err(Error::Failed(format!("conditional_storage_http_{status}"))),
    }
    let (etag, version_id) = validators(&response)?;
    repo.egress.record_write(data.len() as u64);
    Ok(DriveStoredObject {
        bytes: Vec::new(),
        etag,
        version_id,
    })
}

#[cfg(test)]
#[path = "s3_conditional_tests.rs"]
mod tests;
