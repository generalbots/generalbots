    use super::*;

    /// #2034 — a placeholder summary gives api.find nothing to match, so the
    /// database write endpoints were undiscoverable. Every database route must
    /// describe what it does.
    #[test]
    fn database_endpoints_have_real_summaries() {
        for endpoint in all_routes().filter(|e| e.path.starts_with("/api/database/")) {
            assert!(
                !endpoint.summary.contains("registered in"),
                "{} {} still has a placeholder summary",
                endpoint.method,
                endpoint.path
            );
        }
    }
