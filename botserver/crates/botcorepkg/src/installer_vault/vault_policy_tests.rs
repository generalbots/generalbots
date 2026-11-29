use super::*;

fn hours(duration: &str) -> u64 {
    duration.strip_suffix('h').and_then(|h| h.parse().ok()).unwrap_or(0)
}

#[test]
fn the_server_token_period_spans_years() {
    assert!(hours(SIDECAR_TOKEN_PERIOD) >= 5 * 8760, "{SIDECAR_TOKEN_PERIOD}");
    assert_eq!(hours(SERVER_DEFAULT_LEASE_TTL), 768);
}

#[test]
fn the_server_token_stays_scoped_orphan_and_periodic() {
    let args = scoped_token_args();
    assert_eq!(&args[..3], ["token", "create", "-orphan"]);
    let policies: Vec<&String> = args.iter().filter(|a| a.starts_with("-policy=")).collect();
    assert_eq!(policies, [&format!("-policy={SIDECAR_POLICY}")]);
    assert!(args.contains(&format!("-period={SIDECAR_TOKEN_PERIOD}")));
    assert!(!args.iter().any(|a| a.contains("root") || a.starts_with("-ttl") || a.starts_with("-explicit-max-ttl")));
}
