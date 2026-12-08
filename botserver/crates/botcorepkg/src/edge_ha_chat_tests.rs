//! The chat vhost (#3162): one host, two upstreams.
//!
//! The committed template `testdata/edge/chat-vhost.caddy` is the renderer's
//! output, and the HA Caddyfile renders the same split with the full HA policy.
//! Split from `edge_ha_tests.rs` (AGENTS.md file-size rule) and sharing its
//! fixtures and helpers.

use crate::proxy_config::ProxyUpstreams;

use super::tests::{caddyfile, defaults, site_block, two_way, FIXTURE_CHAT_VHOST};
use super::{render_chat_vhost, validate_caddyfile_ha, CaddyHa};

#[test]
fn the_chat_vhost_is_the_rendered_template() {
    assert_eq!(
        render_chat_vhost(
            &defaults(),
            ProxyUpstreams::default(),
            &two_way(),
            &CaddyHa::default(),
        )
        .as_deref(),
        Some(FIXTURE_CHAT_VHOST),
        "the committed template must be the renderer's own bytes"
    );
}

#[test]
fn the_ha_chat_site_is_the_same_split_as_the_template() {
    let text = caddyfile(&two_way());
    let block = site_block(&text, "chat.example.org");
    assert!(
        block.contains("\t@gb_chat_botserver path /api/* /ws /ws/* /ready /health\n"),
        "the HA chat site must publish the botserver matcher verbatim:\n{block}"
    );
    assert!(
        block.contains("\thandle @gb_chat_botserver {\n"),
        "botserver needs a named handle:\n{block}"
    );
    assert!(
        block.contains("\thandle {\n"),
        "the UI needs a catch-all handle:\n{block}"
    );
    assert!(
        block.contains("reverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {"),
        "the botserver side must list every replica:\n{block}"
    );
    assert!(
        block.contains("reverse_proxy 192.0.2.20:3000 192.0.2.21:3000 {"),
        "the UI side must list every replica:\n{block}"
    );
    assert_eq!(validate_caddyfile_ha(&text), Ok(()));
}

#[test]
fn the_guard_refuses_two_upstreams_off_the_chat_host() {
    let text = caddyfile(&two_way());
    let broken = text.replacen(
        "\treverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {",
        "\treverse_proxy 192.0.2.20:8080 {\n\t}\n\treverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {",
        1,
    );
    assert!(
        validate_caddyfile_ha(&broken).is_err(),
        "only the chat host may serve two upstreams"
    );
}

#[test]
fn the_guard_refuses_a_chat_split_without_the_probe_paths() {
    let text = caddyfile(&two_way());
    let broken = text.replace(
        "@gb_chat_botserver path /api/* /ws /ws/* /ready /health",
        "@gb_chat_botserver path /api/* /ws /ws/* /health",
    );
    assert!(
        validate_caddyfile_ha(&broken).is_err(),
        "dropping /ready from the botserver matcher must fail"
    );
}

#[test]
fn the_chat_vhost_routes_the_api_websocket_and_probes_to_botserver() {
    for path in ["/api/*", "/ws", "/ws/*", "/ready", "/health"] {
        assert!(
            FIXTURE_CHAT_VHOST.contains(path),
            "the chat vhost must route {path} to botserver"
        );
    }
    assert!(
        FIXTURE_CHAT_VHOST.contains("handle {"),
        "the UI needs a catch-all `handle` after the botserver routes"
    );
}

