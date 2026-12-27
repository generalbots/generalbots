//! LinkedIn REST client for organic member/page publishing (#4578).
//!
//! Every LinkedIn API request carries the versioned `LinkedIn-Version` header
//! and `X-Restli-Protocol-Version`; access tokens are never logged or returned.

use std::sync::Arc;

use serde_json::{json, Value};

use super::authors::{parse_organization_acls, parse_userinfo, LinkedInAuthor};
use super::transport::{JSON_RESPONSE_CAP, USER_AGENT};

pub use super::transport::{
    LinkedInRequest, LinkedInResponse, LinkedInTransport, RestLinkedInTransport,
};

pub const DEFAULT_ORIGIN: &str = "https://api.linkedin.com";
pub const LINKEDIN_VERSION: &str = "202601";
pub const RESTLI_PROTOCOL_VERSION: &str = "2.0.0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageUpload {
    pub image_urn: String,
    pub upload_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoUploadInstruction {
    pub upload_url: String,
    pub first_byte: u64,
    pub last_byte: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoUpload {
    pub video_urn: String,
    pub upload_token: Option<String>,
    pub instructions: Vec<VideoUploadInstruction>,
}

#[derive(Clone)]
pub struct LinkedInClient {
    transport: Arc<dyn LinkedInTransport>,
    origin: String,
    version: String,
}

fn read_text(value: &Value, key: &str, missing: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .ok_or_else(|| missing.to_string())
}

fn read_u64(value: &Value, key: &str, missing: &str) -> Result<u64, String> {
    value
        .get(key)
        .and_then(|item| item.as_u64().or_else(|| item.as_str().and_then(|text| text.parse().ok())))
        .ok_or_else(|| missing.to_string())
}

impl LinkedInClient {
    pub fn new(transport: Arc<dyn LinkedInTransport>) -> Self {
        Self {
            transport,
            origin: DEFAULT_ORIGIN.to_string(),
            version: LINKEDIN_VERSION.to_string(),
        }
    }

    pub fn with_origin(mut self, origin: &str) -> Self {
        self.origin = origin.trim_end_matches('/').to_string();
        self
    }

    pub fn with_version(mut self, version: &str) -> Self {
        let trimmed = version.trim();
        if !trimmed.is_empty() {
            self.version = trimmed.to_string();
        }
        self
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    fn api_headers(&self, token: &str, content_type: Option<&str>) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("authorization", format!("Bearer {token}")),
            ("LinkedIn-Version", self.version.clone()),
            ("X-Restli-Protocol-Version", RESTLI_PROTOCOL_VERSION.to_string()),
            ("accept", "application/json".to_string()),
            ("user-agent", USER_AGENT.to_string()),
        ];
        if let Some(value) = content_type {
            headers.push(("content-type", value.to_string()));
        }
        headers
    }

    pub async fn userinfo(&self, token: &str) -> Result<LinkedInAuthor, String> {
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::GET,
                url: format!("{}/v2/userinfo", self.origin),
                headers: self.api_headers(token, None),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("LinkedIn userinfo")?;
        parse_userinfo(&response.json("LinkedIn userinfo")?)
    }

    pub async fn list_organizations(
        &self,
        token: &str,
    ) -> Result<Vec<LinkedInAuthor>, String> {
        let url = format!(
            "{}/v2/organizationAcls?q=roleAssignee&role=ADMINISTRATOR&state=APPROVED&projection=(elements*(organization~(id,localizedName,vanityName),role,state))",
            self.origin
        );
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::GET,
                url,
                headers: self.api_headers(token, None),
                body: None,
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        if response.status == 403 {
            // A member-only token cannot list organization ACLs; discovery
            // still returns the connected member author.
            return Ok(Vec::new());
        }
        response.require_success("LinkedIn organization ACLs")?;
        Ok(parse_organization_acls(&response.json("LinkedIn organization ACLs")?))
    }

    pub async fn list_authors(&self, token: &str) -> Result<Vec<LinkedInAuthor>, String> {
        let member = self.userinfo(token).await?;
        let mut authors = vec![member];
        authors.extend(self.list_organizations(token).await?);
        Ok(authors)
    }

    pub async fn initialize_image_upload(
        &self,
        token: &str,
        owner_urn: &str,
    ) -> Result<ImageUpload, String> {
        let payload = json!({
            "initializeUploadRequest": { "owner": owner_urn }
        });
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::POST,
                url: format!("{}/rest/images?action=initializeUpload", self.origin),
                headers: self.api_headers(token, Some("application/json")),
                body: Some(payload.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("LinkedIn image initializeUpload")?;
        let body = response.json("LinkedIn image initializeUpload")?;
        let value = body
            .get("value")
            .ok_or_else(|| "invalid_response: linkedin image upload missing value".to_string())?;
        Ok(ImageUpload {
            image_urn: read_text(
                value,
                "image",
                "invalid_response: linkedin image upload missing image urn",
            )?,
            upload_url: read_text(
                value,
                "uploadUrl",
                "invalid_response: linkedin image upload missing uploadUrl",
            )?,
        })
    }

    pub async fn upload_part(
        &self,
        upload_url: &str,
        bytes: &[u8],
        content_type: &str,
    ) -> Result<Option<String>, String> {
        if !upload_url.starts_with("https://") && !upload_url.starts_with("http://") {
            return Err("invalid_request: linkedin uploadUrl must be absolute http(s)".to_string());
        }
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::PUT,
                url: upload_url.to_string(),
                headers: vec![
                    ("content-type", content_type.to_string()),
                    ("accept", "application/json".to_string()),
                    ("user-agent", USER_AGENT.to_string()),
                ],
                body: Some(bytes.to_vec()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("LinkedIn media upload")?;
        Ok(response
            .header("etag")
            .or_else(|| response.header("x-linkedin-upload-part-id"))
            .map(|value| value.trim().trim_matches('"').to_string())
            .filter(|value| !value.is_empty()))
    }

    pub async fn initialize_video_upload(
        &self,
        token: &str,
        owner_urn: &str,
        file_size_bytes: u64,
    ) -> Result<VideoUpload, String> {
        let payload = json!({
            "initializeUploadRequest": {
                "owner": owner_urn,
                "fileSizeBytes": file_size_bytes,
                "uploadCaptions": false,
                "uploadThumbnail": false
            }
        });
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::POST,
                url: format!("{}/rest/videos?action=initializeUpload", self.origin),
                headers: self.api_headers(token, Some("application/json")),
                body: Some(payload.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("LinkedIn video initializeUpload")?;
        let body = response.json("LinkedIn video initializeUpload")?;
        let value = body
            .get("value")
            .ok_or_else(|| "invalid_response: linkedin video upload missing value".to_string())?;
        let video_urn = read_text(
            value,
            "video",
            "invalid_response: linkedin video upload missing video urn",
        )?;
        let upload_token = value
            .get("uploadToken")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string);
        let raw_instructions = value
            .get("uploadInstructions")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                "invalid_response: linkedin video upload missing uploadInstructions".to_string()
            })?;
        let mut instructions = Vec::with_capacity(raw_instructions.len());
        for item in raw_instructions {
            instructions.push(VideoUploadInstruction {
                upload_url: read_text(
                    item,
                    "uploadUrl",
                    "invalid_response: linkedin upload instruction missing uploadUrl",
                )?,
                first_byte: read_u64(
                    item,
                    "firstByte",
                    "invalid_response: linkedin upload instruction missing firstByte",
                )?,
                last_byte: read_u64(
                    item,
                    "lastByte",
                    "invalid_response: linkedin upload instruction missing lastByte",
                )?,
            });
        }
        if instructions.is_empty() {
            return Err(
                "invalid_response: linkedin video upload returned no upload instructions".to_string(),
            );
        }
        Ok(VideoUpload {
            video_urn,
            upload_token,
            instructions,
        })
    }

    pub async fn finalize_video_upload(
        &self,
        token: &str,
        video_urn: &str,
        upload_token: &str,
        uploaded_part_ids: &[String],
    ) -> Result<(), String> {
        let payload = json!({
            "finalizeUploadRequest": {
                "video": video_urn,
                "uploadToken": upload_token,
                "uploadedPartIds": uploaded_part_ids
            }
        });
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::POST,
                url: format!("{}/rest/videos?action=finalizeUpload", self.origin),
                headers: self.api_headers(token, Some("application/json")),
                body: Some(payload.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("LinkedIn video finalizeUpload")?;
        Ok(())
    }

    pub async fn create_post(&self, token: &str, post_body: &Value) -> Result<String, String> {
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::POST,
                url: format!("{}/rest/posts", self.origin),
                headers: self.api_headers(token, Some("application/json")),
                body: Some(post_body.to_string().into_bytes()),
                response_cap: JSON_RESPONSE_CAP,
            })
            .await?;
        response.require_success("LinkedIn create post")?;
        if let Some(id) = response
            .header("x-restli-id")
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Ok(id.to_string());
        }
        if !response.body.is_empty() {
            if let Ok(body) = serde_json::from_slice::<Value>(&response.body) {
                for key in ["id", "urn", "location"] {
                    if let Some(id) = body
                        .get(key)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                    {
                        return Ok(id.to_string());
                    }
                }
            }
        }
        Err("invalid_response: linkedin create post returned no id".to_string())
    }

    pub async fn fetch_asset(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err("invalid_request: asset URL must be absolute http(s)".to_string());
        }
        let cap = usize::try_from(max_bytes.saturating_add(1)).unwrap_or(usize::MAX);
        let response = self
            .transport
            .send(LinkedInRequest {
                method: reqwest::Method::GET,
                url: url.to_string(),
                headers: vec![
                    ("accept", "*/*".to_string()),
                    ("user-agent", USER_AGENT.to_string()),
                ],
                body: None,
                response_cap: cap,
            })
            .await?;
        if (200..300).contains(&response.status) && response.body.len() as u64 > max_bytes {
            return Err(format!("asset_too_large: {max_bytes}"));
        }
        response.require_success("LinkedIn asset download")?;
        Ok(response.body)
    }
}
