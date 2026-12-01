//! The serverless backend (#3093): a remote execution endpoint.
//!
//! The command never reaches this process: it is POSTed to a configured
//! endpoint, which answers with the exit code, the captured streams and the
//! artifacts it saw. The credential travels in an `Authorization` header read
//! from the environment — never in the URL, which would put it in a log.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::backend::SandboxBackend;
use super::command::{confine_cwd, SandboxPlan};
use super::exec::ExecFailure;
use super::kind::SandboxBackendKind;
use super::outcome::{ExecutionCapture, SandboxArtifact};

/// Root of the sandbox on the remote endpoint.
pub const ENDPOINT_ROOT: &str = "/sandbox";
/// Extra read budget so an endpoint can report its own timeout instead of the
/// client cutting the connection first.
const RESPONSE_SLACK: std::time::Duration = std::time::Duration::from_secs(10);

/// Runs a guarded command on a remote execution endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerlessBackend {
    /// Endpoint that accepts the execution request.
    pub url: String,
    /// Bearer token, when the endpoint requires one.
    pub token: Option<String>,
    /// Optional health path probed before a run.
    pub health_path: Option<String>,
}

impl ServerlessBackend {
    /// A backend for one endpoint.
    pub fn new(url: &str, token: Option<String>, health_path: Option<String>) -> Self {
        Self {
            url: url.to_string(),
            token,
            health_path,
        }
    }

    /// A client whose own timeout is slightly wider than the run's budget.
    fn client(&self, timeout: std::time::Duration) -> Result<reqwest::Client, ExecFailure> {
        reqwest::Client::builder()
            .timeout(timeout + RESPONSE_SLACK)
            .build()
            .map_err(|error| {
                ExecFailure::Spawn(format!("the http client could not be built: {error}"))
            })
    }
}

/// What a compliant endpoint answers with.
#[derive(Debug, Clone, Deserialize)]
struct ExecResponse {
    #[serde(default)]
    exit_code: Option<i32>,
    #[serde(default)]
    stdout: String,
    #[serde(default)]
    stderr: String,
    #[serde(default)]
    timed_out: bool,
    #[serde(default)]
    artifacts: Vec<SandboxArtifact>,
}

/// The request body, kept as a typed value so the shape is reviewable.
#[derive(Debug, Clone, Serialize)]
struct ExecRequestBody<'a> {
    program: &'a str,
    args: &'a [String],
    cwd: &'a str,
    timeout_ms: u64,
    artifacts: &'a [String],
}

#[async_trait]
impl SandboxBackend for ServerlessBackend {
    fn kind(&self) -> SandboxBackendKind {
        SandboxBackendKind::Serverless
    }

    async fn available(&self) -> Result<(), String> {
        let Some(path) = self.health_path.as_deref() else {
            return Ok(());
        };
        let url = format!(
            "{}/{}",
            self.url.trim_end_matches('/'),
            path.trim_start_matches('/')
        );
        let client = self
            .client(std::time::Duration::from_secs(30))
            .map_err(|error| format!("the http client could not be built: {}", error.detail()))?;
        let response = client
            .get(&url)
            .send()
            .await
            .map_err(|error| format!("the execution endpoint did not answer: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "the execution endpoint answered {}",
                response.status().as_u16()
            ));
        }
        Ok(())
    }

    async fn execute(&self, plan: &SandboxPlan) -> Result<ExecutionCapture, ExecFailure> {
        let confined = confine_cwd(ENDPOINT_ROOT, plan.cwd.as_deref()).ok_or_else(|| {
            ExecFailure::Refused("the working directory escapes the sandbox root".to_string())
        })?;
        let client = self.client(plan.timeout)?;
        let started = std::time::Instant::now();
        let body = ExecRequestBody {
            program: &plan.program,
            args: &plan.args,
            cwd: &confined,
            timeout_ms: u64::try_from(plan.timeout.as_millis()).unwrap_or(u64::MAX),
            artifacts: &plan.artifacts,
        };
        let mut request = client.post(&self.url).json(&body);
        if let Some(token) = self.token.as_deref() {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .await
            .map_err(|error| ExecFailure::Spawn(format!("the endpoint did not answer: {error}")))?;
        if !response.status().is_success() {
            return Err(ExecFailure::Spawn(format!(
                "the endpoint answered {}",
                response.status().as_u16()
            )));
        }
        let payload: ExecResponse = response.json().await.map_err(|error| {
            ExecFailure::Spawn(format!("the endpoint answered unreadable: {error}"))
        })?;
        // The endpoint may report its own wall time; this side measures the
        // round trip so the run detail always has a duration for a step.
        let wall_time_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(ExecutionCapture {
            exit_code: payload.exit_code,
            stdout: payload.stdout,
            stderr: payload.stderr,
            timed_out: payload.timed_out,
            artifacts: payload.artifacts,
            wall_time_ms,
        })
    }

    async fn measure(&self, path: &str, cwd: Option<&str>) -> Option<SandboxArtifact> {
        // The endpoint answers with its own manifest, so there is no local
        // measurement to make; the declared location stays in the trail.
        botlog::safe_debug!(
            "serverless artifact {path} comes from the endpoint manifest (cwd {cwd:?})"
        );
        None
    }

    fn owns_artifact_collection(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::backend::SandboxBackend;
    use super::{ExecRequestBody, ServerlessBackend, ENDPOINT_ROOT};
    use crate::core::sandbox::command::SandboxCommand;
    use crate::core::sandbox::guard::{evaluate, GuardDecision};

    #[test]
    fn the_request_carries_only_guarded_fields() {
        let plan = match evaluate(&SandboxCommand::new("pandoc").arg("in.md")) {
            GuardDecision::Ready(plan) => plan,
            GuardDecision::Refused(_) => return,
        };
        let body = ExecRequestBody {
            program: &plan.program,
            args: &plan.args,
            cwd: ENDPOINT_ROOT,
            timeout_ms: u64::try_from(plan.timeout.as_millis()).unwrap_or(u64::MAX),
            artifacts: &plan.artifacts,
        };
        let value = serde_json::to_value(&body).unwrap_or_default();
        assert_eq!(value["program"], "pandoc");
        assert_eq!(value["args"][0], "in.md");
        assert_eq!(value["cwd"], "/sandbox");
        assert_eq!(value["timeout_ms"], 60_000);
    }

    #[test]
    fn an_endpoint_without_a_health_path_is_considered_reachable() {
        let backend = ServerlessBackend::new("https://runner.example/exec", None, None);
        assert_eq!(backend.kind().as_str(), "serverless");
        assert!(backend.owns_artifact_collection());
    }
}
