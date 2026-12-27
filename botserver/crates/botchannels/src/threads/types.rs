//! Public Threads client/request result types (#4579).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadsUser {
    pub id: String,
    pub username: String,
    #[serde(default, alias = "threads_profile_picture_url")]
    pub profile_picture_url: Option<String>,
}

/// Profile alias kept for the shared client naming.
pub type ThreadsProfile = ThreadsUser;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadsContainerStatus {
    pub id: String,
    pub status: String,
    #[serde(default)]
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadsPost {
    pub post_id: String,
    pub permalink: String,
}

/// Inputs for one Threads media container.
#[derive(Clone, Copy)]
pub struct ThreadsContainerInput<'a> {
    pub access_token: &'a str,
    pub user_id: &'a str,
    pub media_type: &'a str,
    pub text: Option<&'a str>,
    pub image_url: Option<&'a str>,
    pub video_url: Option<&'a str>,
    pub alt_text: Option<&'a str>,
}

/// Inputs for the full create -> poll -> publish flow.
#[derive(Clone, Copy)]
pub struct ThreadsPublishInput<'a> {
    pub access_token: &'a str,
    pub user_id: &'a str,
    pub username: &'a str,
    pub media_type: &'a str,
    pub text: Option<&'a str>,
    pub image_url: Option<&'a str>,
    pub video_url: Option<&'a str>,
    pub alt_text: Option<&'a str>,
}
