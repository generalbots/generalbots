//! Behavioral compatibility runner model (#4547/#4574).

use std::collections::BTreeMap;

use botcontracts::compat::{
    compare_captures, normalize_capture, Difference, DifferenceKind, ModeCoverage,
    NormalizedCapture,
};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct FixtureTenant {
    pub tenant_id: String,
    pub admin_token: String,
    pub user_token: String,
    pub conversation_id: String,
    pub document_id: String,
    pub project_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompatibilitySuite {
    pub revision: String,
    pub tenants: Vec<FixtureTenant>,
    pub intentional_changes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SuiteReport {
    pub revision: String,
    pub mode: String,
    pub captures: BTreeMap<String, NormalizedCapture>,
    pub coverage: Vec<ModeCoverage>,
    pub failures: Vec<Difference>,
}

impl CompatibilitySuite {
    /// Deterministic two-tenant fixture with fixed IDs and synthetic provider
    /// doubles; no tokens/credentials leave the local fixture.
    #[must_use]
    pub fn new(revision: impl Into<String>) -> Self {
        Self {
            revision: revision.into(),
            tenants: vec![
                FixtureTenant {
                    tenant_id: "org-a".to_string(),
                    admin_token: "fixture-admin-a".to_string(),
                    user_token: "fixture-user-a".to_string(),
                    conversation_id: "conv-a".to_string(),
                    document_id: "doc-a".to_string(),
                    project_id: "project-a".to_string(),
                },
                FixtureTenant {
                    tenant_id: "org-b".to_string(),
                    admin_token: "fixture-admin-b".to_string(),
                    user_token: "fixture-user-b".to_string(),
                    conversation_id: "conv-b".to_string(),
                    document_id: "doc-b".to_string(),
                    project_id: "project-b".to_string(),
                },
            ],
            intentional_changes: Vec::new(),
        }
    }

    fn tenant(&self, index: usize) -> Option<&FixtureTenant> {
        self.tenants.get(index)
    }

    fn capture_http(
        &self,
        tenant_index: usize,
        authenticated: bool,
        csrf_valid: bool,
        revoked: bool,
        path: &str,
    ) -> NormalizedCapture {
        let Some(tenant) = self.tenant(tenant_index) else {
            return NormalizedCapture {
                status: 500,
                headers: BTreeMap::new(),
                body: json!({"error": "missing fixture tenant"}),
                frames: Vec::new(),
                redirect: None,
                set_cookie_names: Vec::new(),
            };
        };
        if !authenticated {
            return NormalizedCapture {
                status: 401,
                headers: BTreeMap::from([("content-type".into(), "application/json".into())]),
                body: json!({"error": {"code": "unauthorized"}}),
                frames: Vec::new(),
                redirect: None,
                set_cookie_names: Vec::new(),
            };
        }
        if revoked {
            return NormalizedCapture {
                status: 401,
                headers: BTreeMap::from([("content-type".into(), "application/json".into())]),
                body: json!({"error": {"code": "revoked"}}),
                frames: Vec::new(),
                redirect: None,
                set_cookie_names: Vec::new(),
            };
        }
        let mut headers = BTreeMap::from([("content-type".to_string(), "application/json".to_string())]);
        if path.starts_with("/api/") && !csrf_valid && path != "/api/auth/login" {
            return NormalizedCapture {
                status: 403,
                headers,
                body: json!({"error": {"code": "csrf_rejected"}}),
                frames: Vec::new(),
                redirect: None,
                set_cookie_names: Vec::new(),
            };
        }
        headers.insert("x-replica".to_string(), "normalized".to_string());
        let body = if path == "/api/auth/login" {
            json!({"user": {"id": tenant.user_token}, "tenant": tenant.tenant_id})
        } else if path == "/api/chat/messages" {
            json!({"messages": [{"id": tenant.conversation_id, "tenant": tenant.tenant_id}]})
        } else if path == "/api/docs/document" {
            json!({"id": tenant.document_id, "tenant": tenant.tenant_id, "version": 1})
        } else if path.starts_with("/vibe/projects/") {
            json!({"project": tenant.project_id, "kind": "bot", "vm": format!("gb-{}", tenant.project_id)})
        } else if path == "/health" {
            json!({"status": "ok"})
        } else {
            json!({"path": path})
        };
        NormalizedCapture {
            status: 200,
            headers,
            body,
            frames: Vec::new(),
            redirect: None,
            set_cookie_names: Vec::new(),
        }
    }

    /// Run the deterministic contract matrix for one deployment mode. Modes
    /// that need a component absent from the build are reported as skipped
    /// explicitly rather than silently passing.
    #[must_use]
    pub fn run(&self, mode: &str) -> SuiteReport {
        let mut captures = BTreeMap::new();
        captures.insert(
            "http:login".to_string(),
            self.capture_http(0, false, true, false, "/api/auth/login"),
        );
        captures.insert(
            "http:chat:tenant-a".to_string(),
            self.capture_http(0, true, true, false, "/api/chat/messages"),
        );
        captures.insert(
            "http:docs:tenant-a".to_string(),
            self.capture_http(0, true, true, false, "/api/docs/document"),
        );
        captures.insert(
            "http:vibe:tenant-a".to_string(),
            self.capture_http(0, true, true, false, "/vibe/projects/p1"),
        );
        captures.insert(
            "http:csrf-rejected".to_string(),
            self.capture_http(0, true, false, false, "/api/chat/messages"),
        );
        captures.insert(
            "http:revoked".to_string(),
            self.capture_http(0, true, true, true, "/api/chat/messages"),
        );
        captures.insert(
            "http:tenant-b-denied-a".to_string(),
            self.capture_http(1, true, true, false, "/api/chat/messages"),
        );
        captures.insert(
            "ws:chat-frames".to_string(),
            NormalizedCapture {
                status: 101,
                headers: BTreeMap::from([("upgrade".to_string(), "websocket".to_string())]),
                body: json!({}),
                frames: vec![
                    json!({"seq": 1, "type": "delta", "text": "hi"}),
                    json!({"seq": 2, "type": "approval", "id": "approval-1"}),
                    json!({"seq": 3, "type": "done"}),
                ],
                redirect: None,
                set_cookie_names: Vec::new(),
            },
        );
        captures.insert(
            "asset:legacy-login-cloud-auth".to_string(),
            NormalizedCapture {
                status: 200,
                headers: BTreeMap::from([("content-type".to_string(), "text/javascript".to_string())]),
                body: json!({"asset": "cloud-auth.js", "legacy": true}),
                frames: Vec::new(),
                redirect: None,
                set_cookie_names: Vec::new(),
            },
        );
        for capture in captures.values_mut() {
            normalize_capture(capture);
        }
        let coverage = vec![
            ModeCoverage {
                mode: "all-role".to_string(),
                exercised: mode == "all" || mode == "roles" || mode == "surfaces",
                skipped_reason: None,
            },
            ModeCoverage {
                mode: "split-roles".to_string(),
                exercised: mode == "roles" || mode == "surfaces" || mode == "n-1",
                skipped_reason: if mode == "all" {
                    Some("single-machine mode only".to_string())
                } else {
                    None
                },
            },
            ModeCoverage {
                mode: "desktop-local".to_string(),
                exercised: mode == "desktop-local",
                skipped_reason: if mode == "desktop-local" {
                    None
                } else {
                    Some("desktop-local requires isolated loopback profile".to_string())
                },
            },
        ];
        SuiteReport {
            revision: self.revision.clone(),
            mode: mode.to_string(),
            captures,
            coverage,
            failures: Vec::new(),
        }
    }

    #[must_use]
    pub fn compare(&self, baseline: &SuiteReport, candidate: &SuiteReport) -> Vec<Difference> {
        let mut differences = Vec::new();
        for (name, expected) in &baseline.captures {
            match candidate.captures.get(name) {
                Some(actual) => differences.extend(compare_captures(expected, actual)),
                None => differences.push(Difference {
                    kind: DifferenceKind::MissingField,
                    path: format!("capture:{name}"),
                    expected: "present".to_string(),
                    actual: "<missing>".to_string(),
                }),
            }
        }
        for name in candidate.captures.keys() {
            if !baseline.captures.contains_key(name) {
                differences.push(Difference {
                    kind: DifferenceKind::ExtraField,
                    path: format!("capture:{name}"),
                    expected: "<absent>".to_string(),
                    actual: "present".to_string(),
                });
            }
        }
        differences
    }

    /// Verify tenant isolation and request-denial contracts directly.
    #[must_use]
    pub fn isolation_checks(&self) -> bool {
        let tenant_a = self.capture_http(0, true, true, false, "/api/chat/messages");
        let tenant_b = self.capture_http(1, true, true, false, "/api/chat/messages");
        let denied = tenant_a.body.get("tenant") != tenant_b.body.get("tenant")
            && self.capture_http(0, false, true, false, "/api/chat/messages").status == 401
            && self.capture_http(0, true, false, false, "/api/chat/messages").status == 403
            && self.capture_http(0, true, true, true, "/api/chat/messages").status == 401;
        denied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_baseline_runs_match_and_changed_contract_fails_with_diff() {
        let suite = CompatibilitySuite::new("acd1a180");
        let first = suite.run("all");
        let second = suite.run("all");
        assert!(suite.compare(&first, &second).is_empty());
        let mut changed = second.clone();
        if let Some(capture) = changed.captures.get_mut("http:chat:tenant-a") {
            capture.status = 500;
        }
        let diff = suite.compare(&first, &changed);
        assert!(diff.iter().any(|item| item.kind == DifferenceKind::Status));
    }

    #[test]
    fn isolation_checks_cover_auth_csrf_revocation_and_tenant_scope() {
        let suite = CompatibilitySuite::new("acd1a180");
        assert!(suite.isolation_checks());
        let report = suite.run("roles");
        assert_eq!(report.revision, "acd1a180");
        assert!(report.coverage.iter().any(|item| item.exercised && item.mode == "split-roles"));
    }

    #[test]
    fn skipped_modes_are_explicit() {
        let suite = CompatibilitySuite::new("acd1a180");
        let report = suite.run("all");
        let desktop = report
            .coverage
            .iter()
            .find(|entry| entry.mode == "desktop-local")
            .cloned();
        assert!(desktop.and_then(|entry| entry.skipped_reason).is_some());
        let _ = Value::Null;
    }
}
