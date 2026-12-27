pub(crate) use chrono::{DateTime, Utc};
pub(crate) use reqwest::Client;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;
pub(crate) use tokio::sync::RwLock;

pub mod transport;
pub use transport::{
    RedditRequest, RedditResponse, RedditTransport, RedditUploadFile, ReqwestRedditTransport,
    JSON_RESPONSE_CAP, MEDIA_RESPONSE_CAP,
};

/// Descriptive User-Agent required by Reddit for every OAuth, discovery and
/// submission request. Operators can override it per connection.
pub const DEFAULT_USER_AGENT: &str =
    "generalbots-reddit-publisher/1.0 (+https://general-bots.org)";

/// OAuth scopes needed for identity verification, subreddit discovery, read
/// actions and publishing text/link/image posts.
pub const REDDIT_PUBLISH_SCOPES: &[&str] =
    &["identity", "read", "submit", "mysubreddits"];

/// Validates the descriptive Reddit User-Agent contract and returns it trimmed.
pub fn validate_user_agent(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() < 8 {
        return Err("reddit user_agent must be descriptive (at least 8 characters)".to_string());
    }
    if trimmed.len() > 256 {
        return Err("reddit user_agent must be at most 256 characters".to_string());
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || (ch.is_whitespace() && ch != ' '))
    {
        return Err("reddit user_agent must be printable ASCII without control characters".to_string());
    }
    Ok(trimmed.to_string())
}

/// Normalizes `r/name` or `/r/name` and rejects path injection or spaces.
pub fn normalize_subreddit_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let offset = if lower.starts_with("/r/") {
        3
    } else if lower.starts_with("r/") {
        2
    } else {
        0
    };
    let name = trimmed.get(offset..).unwrap_or("").trim();
    if name.len() < 3 || name.len() > 21 {
        return Err("reddit subreddit must be 3..=21 characters".to_string());
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return Err("reddit subreddit may contain only letters, digits and '_'".to_string());
    }
    Ok(name.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedditConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub user_agent: String,
    pub username: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedditTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedditPost {
    pub id: String,
    pub subreddit: String,
    pub title: String,
    pub selftext: Option<String>,
    pub url: Option<String>,
    pub author: String,
    pub score: i64,
    pub num_comments: u64,
    pub created_utc: f64,
    pub permalink: String,
    pub is_self: bool,
    pub link_flair_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedditComment {
    pub id: String,
    pub body: String,
    pub author: String,
    pub score: i64,
    pub created_utc: f64,
    pub parent_id: String,
    pub link_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subreddit {
    pub name: String,
    pub display_name: String,
    pub title: String,
    pub description: Option<String>,
    pub subscribers: u64,
    pub public_description: Option<String>,
    pub subreddit_type: String,
}

/// Media and access flags returned by `/r/{subreddit}/about`. Missing flags
/// stay `None` so callers allow the post and let Reddit return a rule error.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubredditCapabilities {
    pub name: String,
    pub display_name: String,
    pub title: String,
    pub subreddit_type: String,
    pub submission_type: Option<String>,
    pub allow_images: Option<bool>,
    pub allow_videos: Option<bool>,
    pub over18: bool,
    pub user_is_banned: Option<bool>,
    pub user_is_muted: Option<bool>,
    pub user_is_moderator: Option<bool>,
    pub subscribers: u64,
    pub public_description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitPostRequest {
    pub subreddit: String,
    pub title: String,
    pub kind: PostKind,
    pub content: String,
    pub flair_id: Option<String>,
    pub flair_text: Option<String>,
    pub nsfw: bool,
    pub spoiler: bool,
    pub send_replies: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PostKind {
    #[serde(rename = "self")]
    Text,
    Link,
    Image,
    Video,
    Poll,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitCommentRequest {
    pub parent_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedditUser {
    pub id: String,
    pub name: String,
    pub created_utc: f64,
    pub link_karma: i64,
    pub comment_karma: i64,
    pub is_gold: bool,
    pub is_mod: bool,
    pub has_verified_email: bool,
    pub icon_img: Option<String>,
}

pub struct RedditChannel {
    config: RedditConfig,
    http_client: Client,
    tokens: Arc<RwLock<Option<RedditTokens>>>,
    base_url: String,
    oauth_url: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum PostSort {
    Hot,
    New,
    Top,
    Rising,
    Controversial,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum VoteDirection {
    Up,
    Down,
    None,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    scope: String,
}

#[derive(Debug, Deserialize)]
struct SubmitResponse {
    json: SubmitJsonResponse,
}

#[derive(Debug, Deserialize)]
struct SubmitJsonResponse {
    errors: Option<Vec<Vec<String>>>,
    data: Option<SubmitDataResponse>,
}

#[derive(Debug, Deserialize)]
struct SubmitDataResponse {
    id: String,
}

#[derive(Debug, Deserialize)]
struct CommentResponse {
    json: CommentJsonResponse,
}

#[derive(Debug, Deserialize)]
struct CommentJsonResponse {
    errors: Option<Vec<Vec<String>>>,
    data: Option<CommentDataResponse>,
}

#[derive(Debug, Deserialize)]
struct CommentDataResponse {
    things: Vec<ThingWrapper>,
}

#[derive(Debug, Deserialize)]
struct ThingWrapper {
    data: Option<ThingData>,
}

#[derive(Debug, Deserialize)]
struct ThingData {
    id: Option<String>,
    name: Option<String>,
    display_name: Option<String>,
    body: Option<String>,
    author: Option<String>,
    score: Option<i64>,
    created_utc: Option<f64>,
    parent_id: Option<String>,
    link_id: Option<String>,
    subreddit: Option<String>,
    title: Option<String>,
    selftext: Option<String>,
    url: Option<String>,
    num_comments: Option<u64>,
    permalink: Option<String>,
    is_self: Option<bool>,
    link_flair_text: Option<String>,
    subscribers: Option<u64>,
    public_description: Option<String>,
    subreddit_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ListingResponse {
    data: ListingData,
}

#[derive(Debug, Deserialize)]
struct ListingData {
    children: Vec<ThingWrapper>,
}

#[derive(Debug, Deserialize)]
struct AboutResponse {
    data: AboutData,
}

#[derive(Debug, Deserialize)]
struct AboutData {
    name: Option<String>,
    display_name: Option<String>,
    title: Option<String>,
    description: Option<String>,
    subscribers: Option<u64>,
    public_description: Option<String>,
    subreddit_type: Option<String>,
    submission_type: Option<String>,
    allow_images: Option<bool>,
    allow_videos: Option<bool>,
    over18: Option<bool>,
    user_is_banned: Option<bool>,
    user_is_muted: Option<bool>,
    user_is_moderator: Option<bool>,
}

#[derive(Debug, Clone)]
pub enum RedditError {
    NetworkError(String),
    ApiError(String),
    ParseError(String),
    ConfigError(String),
    NotAuthenticated,
    PostNotFound,
    RateLimited,
}

mod get_authorization_url;
mod submit_comment;
mod is_authenticated;
mod create_reddit_config;
mod subreddits;

pub use create_reddit_config::*;
