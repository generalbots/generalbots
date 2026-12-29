use super::*;
use crate::providers::mastodon::publish::publish_mastodon_request;

#[test]
fn mastodon_client_pins_origin_and_fetch_asset_rejects_unsafe_urls() {
    let no_calls = FakeTransport::new(vec![]);
    let client = client(no_calls.clone());
    for unsafe_url in [
        "http://mastodon.example/a.png",
        "https://127.0.0.1/a.png",
        "https://localhost/a.png",
        "https://10.0.0.8/a.png",
        "file:///etc/passwd",
    ] {
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("tokio runtime")
            .block_on(client.fetch_asset(unsafe_url, 1024));
        assert!(result.is_err(), "unsafe asset URL accepted: {unsafe_url}");
    }
    assert!(no_calls.requests().is_empty());

    let asset_transport = FakeTransport::new(vec![Ok(MastodonResponse {
        status: 200,
        body: b"png-bytes".to_vec(),
    })]);
    let client = super::client(asset_transport.clone());
    let bytes = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime")
        .block_on(client.fetch_asset("https://assets.invalid/photo.png", 1024))
        .expect("safe asset fetched");
    assert_eq!(bytes, b"png-bytes");
    let requests = asset_transport.requests();
    assert_eq!(requests.len(), 1);
    let headers: BTreeMap<&str, &str> = requests[0]
        .headers
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    assert!(headers.get("authorization").is_none());
}

#[test]
fn mastodon_cross_host_status_url_falls_back_to_instance_permalink() {
    let transport = FakeTransport::new(vec![json_response(
        200,
        json!({
            "id": "777",
            "url": "https://evil.example/@alice/777",
            "account": { "acct": "alice" }
        }),
    )]);
    let client = client(transport);
    let outcome = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime")
        .block_on(publish_mastodon_request(
            &client,
            &credentials(),
            &request(MediaKind::Text, "cross-host"),
        ))
        .expect("status published");
    assert_eq!(
        outcome.permalink.as_deref(),
        Some("https://mastodon.example/@alice/777")
    );
}
