use axum::{
    extract::{Form, Path, Query, State},
    response::{Html, IntoResponse},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

mod access;
mod analytics;
mod get_default_bot_fn;
use access::Access;
mod comment;
mod fixture;
mod handle_add_comment;
mod handle_delete_post;
mod handle_get_feed;
mod handle_trending_topics;

pub use analytics::*;
pub use comment::*;
pub use fixture::seed_sample_social;
pub use get_default_bot_fn::*;
pub use handle_add_comment::*;
pub use handle_delete_post::*;
pub use handle_get_feed::*;
pub use handle_trending_topics::*;
