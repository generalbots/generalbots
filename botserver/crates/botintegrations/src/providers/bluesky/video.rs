//! AT Protocol video upload and job-status polling (#4581).
//!
//! Implements the documented flow: mint a service auth token on the PDS,
//! upload the MP4 to `video.bsky.app`, poll `app.bsky.video.getJobStatus`
//! until the processed blob is ready, and surface explicit pending/failed
//! errors instead of pretending the video is instantly published.

use std::time::Duration;

use serde_json::Value;

use super::client::{required_text, AtpRequest, BlueskyClient, JSON_RESPONSE_CAP, USER_AGENT};

#[derive(Debug, Clone)]
pub struct VideoJob {
    pub job_id: String,
    pub state: String,
    pub blob: Option<Value>,
    pub error: Option<String>,
    pub message: Option<String>,
}


fn parse_video_job(value: &Value) -> Result<VideoJob, String> {
    let outer = value.get("jobStatus").unwrap_or(value);
    let candidate = if outer.get("jobId").is_some() {
        outer
    } else {
        outer.get("jobStatus").unwrap_or(outer)
    };
    let job_id = required_text(candidate, "jobId", "invalid_response: missing video jobId")?;
    let state = candidate
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("JOB_STATE_CREATED")
        .to_string();
    let blob = candidate
        .get("blob")
        .filter(|item| item.is_object() && !item.is_null())
        .cloned();
    let error = candidate
        .get("error")
        .and_then(Value::as_str)
        .map(str::to_string);
    let message = candidate
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(VideoJob {
        job_id,
        state,
        blob,
        error,
        message,
    })
}

impl BlueskyClient {
    async fn get_service_auth(
        &self,
        access_jwt: &str,
        pds_host: &str,
        lxm: &str,
    ) -> Result<String, String> {
        let exp = chrono::Utc::now().timestamp().saturating_add(1_800);
        let url = format!(
            "{}/xrpc/com.atproto.server.getServiceAuth?aud={}&lxm={}&exp={}",
            self.pds_origin,
            urlencoding::encode(&format!("did:web:{pds_host}")),
            urlencoding::encode(lxm),
            exp,
        );
        let (body, _status) = self
            .get_authenticated(access_jwt, url, "Bluesky video service auth")
            .await?;
        required_text(&body, "token", "invalid_response: missing service auth token")
    }

    pub async fn upload_video(
        &self,
        access_jwt: &str,
        pds_host: &str,
        did: &str,
        bytes: &[u8],
        filename: &str,
    ) -> Result<VideoJob, String> {
        let service_token = self
            .get_service_auth(access_jwt, pds_host, "com.atproto.repo.uploadBlob")
            .await?;
        let url = format!(
            "{}/xrpc/app.bsky.video.uploadVideo?did={}&name={}",
            self.video_origin,
            urlencoding::encode(did),
            urlencoding::encode(filename),
        );
        let headers = vec![
            ("authorization", format!("Bearer {service_token}")),
            ("content-type", "video/mp4".to_string()),
            ("accept", "application/json".to_string()),
            ("user-agent", USER_AGENT.to_string()),
        ];
        let response = self
            .transport
            .send(AtpRequest {
                method: reqwest::Method::POST,
                url,
                headers,
                body: Some(bytes.to_vec()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("Bluesky video upload")?;
        parse_video_job(&response.json("Bluesky video upload")?)
    }

    pub async fn get_job_status(
        &self,
        access_jwt: &str,
        pds_host: &str,
        job_id: &str,
    ) -> Result<VideoJob, String> {
        let service_token = self
            .get_service_auth(access_jwt, pds_host, "app.bsky.video.getJobStatus")
            .await?;
        let url = format!(
            "{}/xrpc/app.bsky.video.getJobStatus?jobId={}",
            self.video_origin,
            urlencoding::encode(job_id),
        );
        let (body, _status) = self
            .get_authenticated(&service_token, url, "Bluesky video job status")
            .await?;
        parse_video_job(&body)
    }

    fn video_failure_reason(job: &VideoJob) -> String {
        let raw = job
            .error
            .as_deref()
            .or(job.message.as_deref())
            .unwrap_or("encoding failed");
        let sanitized: String = raw
            .chars()
            .filter(|ch| !ch.is_control())
            .take(160)
            .collect();
        if sanitized.trim().is_empty() {
            "encoding failed".to_string()
        } else {
            sanitized
        }
    }

    /// Polls `getJobStatus` until the video blob is ready, the job failed or
    /// the bounded poll budget is exhausted (explicit pending error).
    pub async fn wait_for_video(
        &self,
        access_jwt: &str,
        pds_host: &str,
        initial: VideoJob,
    ) -> Result<Value, String> {
        let mut job = initial;
        let mut polls = 0u32;
        loop {
            match job.state.as_str() {
                "JOB_STATE_COMPLETED" => {
                    return job.blob.ok_or_else(|| {
                        "invalid_response: completed bluesky video job has no blob".to_string()
                    })
                }
                "JOB_STATE_FAILED" => {
                    return Err(format!(
                        "video_processing_failed: {}",
                        Self::video_failure_reason(&job)
                    ))
                }
                _ => {}
            }
            if polls >= self.poll_max_attempts {
                return Err(format!(
                    "video_processing_pending: job {} did not finish after {} status polls; retry later",
                    job.job_id, polls
                ));
            }
            if self.poll_interval_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.poll_interval_ms)).await;
            }
            job = self.get_job_status(access_jwt, pds_host, &job.job_id).await?;
            polls = polls.saturating_add(1);
        }
    }
}
