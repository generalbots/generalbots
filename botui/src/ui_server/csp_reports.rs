//! Anonymous, same-origin CSP telemetry for the report-only rollout (#4630).
//! Monitor the process-local csp_violations_total counters in BotUI logs as
//! inline handlers are removed. Reports are untrusted and sampled by quota.
//! Before enforcing CSP, verify representative workflows independently in
//! browsers. Silence here alone does not demonstrate compatibility.

use axum::{
    body::to_bytes,
    extract::{ConnectInfo, Request},
    http::{header, StatusCode},
};
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use serde_json::Value;
use std::{
    net::{IpAddr, SocketAddr},
    num::NonZeroU32,
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock,
    },
    time::Duration,
};

const MAX_BYTES: usize = 32 * 1024;
const MAX_REPORTS: usize = 64;
static PEERS: LazyLock<DefaultKeyedRateLimiter<Option<IpAddr>>> = LazyLock::new(|| {
    RateLimiter::keyed(Quota::per_minute(
        NonZeroU32::new(120).unwrap_or(NonZeroU32::MIN),
    ))
});
static REQUESTS: AtomicU64 = AtomicU64::new(0);

#[derive(Default, Debug, PartialEq)]
struct Counts {
    script: u64,
    style: u64,
    other: u64,
}

impl Counts {
    fn add(&mut self, directive: Option<&str>) -> Result<(), StatusCode> {
        match directive.and_then(|value| value.split_ascii_whitespace().next()) {
            Some("script-src" | "script-src-elem" | "script-src-attr") => self.script += 1,
            Some("style-src" | "style-src-elem" | "style-src-attr") => self.style += 1,
            Some(_) => self.other += 1,
            None => return Err(StatusCode::BAD_REQUEST),
        }
        Ok(())
    }

    fn record(self) {
        static SCRIPT: AtomicU64 = AtomicU64::new(0);
        static STYLE: AtomicU64 = AtomicU64::new(0);
        static OTHER: AtomicU64 = AtomicU64::new(0);
        // Only fixed labels and numbers may leave this module. Never log
        // request headers, parser diagnostics, URLs, samples or raw directives.
        let script = SCRIPT.fetch_add(self.script, Ordering::Relaxed) + self.script;
        let style = STYLE.fetch_add(self.style, Ordering::Relaxed) + self.style;
        let other = OTHER.fetch_add(self.other, Ordering::Relaxed) + self.other;
        log::info!("csp_violations_total script={script} style={style} other={other}");
    }
}

fn parse(bytes: &[u8], modern: bool) -> Result<Counts, StatusCode> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut counts = Counts::default();
    if modern {
        let reports = value.as_array().ok_or(StatusCode::BAD_REQUEST)?;
        if reports.is_empty() || reports.len() > MAX_REPORTS {
            return Err(StatusCode::BAD_REQUEST);
        }
        for report in reports {
            if report["type"] != "csp-violation" {
                return Err(StatusCode::BAD_REQUEST);
            }
            counts.add(report["body"]["effectiveDirective"].as_str())?;
        }
    } else {
        let report = &value["csp-report"];
        counts.add(
            report["effective-directive"]
                .as_str()
                .or_else(|| report["violated-directive"].as_str()),
        )?;
    }
    Ok(counts)
}

pub(super) async fn receive(request: Request) -> StatusCode {
    // Use the transport peer only. Behind a proxy requests share its budget.
    // An embedded router without ConnectInfo gets one shared bucket.
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|peer| peer.0.ip());
    if REQUESTS.fetch_add(1, Ordering::Relaxed) % 256 == 255 {
        PEERS.retain_recent();
    }
    if PEERS.check_key(&peer).is_err() {
        return StatusCode::TOO_MANY_REQUESTS;
    }
    let mime = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(str::trim)
        .unwrap_or_default();
    let modern = mime.eq_ignore_ascii_case("application/reports+json");
    if !modern && !mime.eq_ignore_ascii_case("application/csp-report") {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE;
    }
    let read = to_bytes(request.into_body(), MAX_BYTES);
    let bytes = match tokio::time::timeout(Duration::from_secs(5), read).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) => return StatusCode::PAYLOAD_TOO_LARGE,
        Err(_) => return StatusCode::REQUEST_TIMEOUT,
    };
    match parse(&bytes, modern) {
        Ok(counts) => {
            counts.record();
            StatusCode::NO_CONTENT
        }
        Err(status) => status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_collapse_untrusted_fields_into_fixed_categories() {
        let reports = br#"[
            {"type":"csp-violation","body":{"effectiveDirective":"script-src-attr","sample":"secret"}},
            {"type":"csp-violation","body":{"effectiveDirective":"style-src-elem"}},
            {"type":"csp-violation","body":{"effectiveDirective":"https://private/?token=secret"}}
        ]"#;
        assert_eq!(
            parse(reports, true),
            Ok(Counts {
                script: 1,
                style: 1,
                other: 1
            })
        );
        assert_eq!(
            parse(
                br#"{"csp-report":{"violated-directive":"script-src 'self'"}}"#,
                false
            ),
            Ok(Counts {
                script: 1,
                ..Counts::default()
            })
        );
        assert_eq!(
            parse(br#"[{"type":"other"}]"#, true),
            Err(StatusCode::BAD_REQUEST)
        );
    }
}
