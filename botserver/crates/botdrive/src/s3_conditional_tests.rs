use super::*;
use botlib::traits::DriveRepository;
use std::io::{Read, Write};

/// A protocol fixture, not a replacement storage algorithm: the real rust-s3
/// client must send each precondition over HTTP and preserve storage's verdict.
#[tokio::test]
async fn production_repository_sends_atomic_preconditions_and_preserves_conflicts() {
    let listener = std::net::TcpListener::bind("localhost:0").unwrap();
    let endpoint = format!("http://localhost:{}", listener.local_addr().unwrap().port());
    let server = std::thread::spawn(move || {
        let steps = [
            ("PUT", None, 200, "", ""),
            ("PUT", None, 200, "", ""),
            ("GET", None, 200, "\"opened\"", "opened bytes"),
            (
                "PUT",
                Some(("if-match", "\"opened\"")),
                200,
                "\"saved\"",
                "",
            ),
            ("PUT", Some(("if-match", "\"opened\"")), 412, "", ""),
            ("PUT", Some(("if-none-match", "*")), 412, "", ""),
            ("PUT", Some(("if-none-match", "*")), 200, "\"created\"", ""),
        ];
        for (method, condition, status, etag, body) in steps {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            let header_end = loop {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0);
                request.extend_from_slice(&buffer[..read]);
                if let Some(at) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                    break at + 4;
                }
                assert!(request.len() < 65536);
            };
            let headers = String::from_utf8(request[..header_end].to_vec()).unwrap();
            assert!(headers.starts_with(&format!("{method} /gbo/")));
            let header = |name: &str| {
                headers.lines().find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    key.eq_ignore_ascii_case(name)
                        .then(|| value.trim().to_string())
                })
            };
            if method == "PUT" && condition.is_none() {
                let expected = if headers.starts_with("PUT /gbo/brief.md ") {
                    "text/markdown"
                } else {
                    "application/octet-stream"
                };
                assert_eq!(header("content-type").as_deref(), Some(expected));
                assert!(header("if-match").is_none());
                assert!(header("if-none-match").is_none());
            }
            if let Some((name, value)) = condition {
                assert_eq!(header(name).as_deref(), Some(value));
                let other = if name == "if-match" {
                    "if-none-match"
                } else {
                    "if-match"
                };
                assert!(header(other).is_none());
                assert!(
                    header("authorization").unwrap().contains(name),
                    "precondition must be signed"
                );
            }
            let length: usize = header("content-length")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            while request.len() < header_end + length {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0);
                request.extend_from_slice(&buffer[..read]);
            }
            if method == "PUT" {
                assert_eq!(&request[header_end..header_end + length], b"new bytes");
            }
            let validators = if etag.is_empty() {
                String::new()
            } else {
                format!("ETag: {etag}\r\nx-amz-version-id: fixture-version\r\n")
            };
            write!(stream,"HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\n{validators}Connection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let repo = S3Repository::new(
        &endpoint,
        &uuid::Uuid::new_v4().to_string(),
        &uuid::Uuid::new_v4().to_string(),
        "gbo",
    )
    .unwrap();
    for (key, mime) in [("brief.md", Some("text/markdown")), ("raw", None)] {
        DriveRepository::put_object(&repo, "gbo", key, b"new bytes".to_vec(), mime)
            .await
            .unwrap();
    }
    let opened = DriveRepository::get_object_versioned(&repo, "gbo", "deck")
        .await
        .unwrap();
    assert_eq!(opened.bytes, b"opened bytes");
    assert_eq!(opened.etag, "\"opened\"");
    assert_eq!(opened.version_id.as_deref(), Some("fixture-version"));
    let saved = DriveRepository::put_object_if_match(
        &repo,
        "gbo",
        "deck",
        b"new bytes".to_vec(),
        Some("application/json"),
        Some(&opened.etag),
    )
    .await
    .unwrap();
    assert_eq!(saved.etag, "\"saved\"");
    assert_eq!(
        DriveRepository::put_object_if_match(
            &repo,
            "gbo",
            "deck",
            b"new bytes".to_vec(),
            None,
            Some(&opened.etag)
        )
        .await,
        Err(Error::Conflict)
    );
    assert_eq!(
        DriveRepository::put_object_if_match(
            &repo,
            "gbo",
            "deck",
            b"new bytes".to_vec(),
            None,
            None
        )
        .await,
        Err(Error::Conflict)
    );
    assert_eq!(
        DriveRepository::put_object_if_match(
            &repo,
            "gbo",
            "new",
            b"new bytes".to_vec(),
            None,
            None
        )
        .await
        .unwrap()
        .etag,
        "\"created\""
    );
    server.join().unwrap();
}

#[tokio::test]
async fn missing_or_weak_preconditions_refuse_before_connecting() {
    let repo = S3Repository::new(
        "http://localhost:1",
        &uuid::Uuid::new_v4().to_string(),
        &uuid::Uuid::new_v4().to_string(),
        "gbo",
    )
    .unwrap();
    for invalid in ["", "*", "unquoted", "W/\"weak\"", "\"bad\r\nheader\""] {
        assert_eq!(
            put(
                &repo,
                "gbo",
                "deck",
                vec![],
                "application/json",
                Some(invalid)
            )
            .await,
            Err(Error::MissingPrecondition)
        );
    }
}

#[test]
fn storage_errors_keep_conflict_unsupported_and_transport_distinct() {
    assert_eq!(
        classify(S3Error::HttpFailWithBody(412, String::new())),
        Error::Conflict
    );
    assert_eq!(
        classify(S3Error::HttpFailWithBody(409, String::new())),
        Error::Conflict
    );
    assert_eq!(
        classify(S3Error::HttpFailWithBody(501, String::new())),
        Error::Unsupported
    );
    assert_eq!(
        classify(S3Error::HttpFailWithBody(
            403,
            "private backend body".into()
        )),
        Error::Failed("conditional_storage_http_403".into())
    );
}

#[test]
fn validators_require_the_strong_etag_from_the_actual_response() {
    use std::collections::HashMap;
    let missing = ResponseData::new(Vec::<u8>::new().into(), 200, HashMap::new());
    assert_eq!(validators(&missing), Err(Error::Unsupported));
    let weak = ResponseData::new(
        Vec::<u8>::new().into(),
        200,
        HashMap::from([("etag".into(), "W/\"weak\"".into())]),
    );
    assert_eq!(validators(&weak), Err(Error::Unsupported));
    let strong = ResponseData::new(
        Vec::<u8>::new().into(),
        200,
        HashMap::from([("ETag".into(), "\"exact\"".into())]),
    );
    assert_eq!(validators(&strong), Ok(("\"exact\"".into(), None)));
}

#[tokio::test]
async fn bounded_repository_reads_streamed_bodies_and_rejects_the_sentinel_byte() {
    let listener = std::net::TcpListener::bind("localhost:0").unwrap();
    let endpoint = format!("http://localhost:{}", listener.local_addr().unwrap().port());
    let server = std::thread::spawn(move || {
        // No Content-Length: the bound must hold for streaming responses and
        // even a provider that ignores Range and replies with a full 200 body.
        for (status, chunks) in [
            (206, vec!["12", "34"]),
            (206, vec!["12", "345"]),
            (200, vec!["123456789"]),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut request = Vec::new();
            let mut buf = [0_u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap();
                assert!(n > 0);
                request.extend_from_slice(&buf[..n]);
                if request.windows(4).any(|v| v == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(request.starts_with("get /gbo/"));
            assert!(request.lines().any(|line| line == "range: bytes=0-4"));
            write!(stream,"HTTP/1.1 {status} Fixture\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").unwrap();
            for chunk in chunks {
                write!(stream, "{:x}\r\n{chunk}\r\n", chunk.len()).unwrap();
            }
            // Oversized consumers may already have dropped their response.
            let _ = write!(stream, "0\r\n\r\n");
        }
    });
    let repo = S3Repository::new(
        &endpoint,
        &uuid::Uuid::new_v4().to_string(),
        &uuid::Uuid::new_v4().to_string(),
        "gbo",
    )
    .unwrap();
    assert_eq!(
        DriveRepository::get_object_bounded(&repo, "gbo", "exact", 4)
            .await
            .unwrap(),
        b"1234"
    );
    assert_eq!(
        DriveRepository::get_object_bounded(&repo, "gbo", "oversize", 4)
            .await
            .unwrap_err(),
        "object_too_large"
    );
    assert_eq!(
        DriveRepository::get_object_bounded(&repo, "gbo", "ignores-range", 4)
            .await
            .unwrap_err(),
        "object_too_large"
    );
    assert_eq!(
        DriveRepository::get_object_bounded(&repo, "gbo", "limit", MAX_BOUNDED_READ + 1)
            .await
            .unwrap_err(),
        "bounded_read_invalid_limit"
    );
    server.join().unwrap();
}
