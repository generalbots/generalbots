use super::super::types::{ActionTemplate, Parameter, ParameterType};
use super::{param, read, write, LIST_PARAMS};

const LINKEDIN_POST_PARAMS: &[Parameter] = &[
    param(
        "text",
        ParameterType::String,
        false,
        "Post commentary (up to 3,000 characters)",
    ),
    param(
        "link",
        ParameterType::String,
        false,
        "Link appended to the commentary",
    ),
    param(
        "image_url",
        ParameterType::String,
        false,
        "Public HTTPS URL of one PNG, JPEG or GIF image",
    ),
    param(
        "video_url",
        ParameterType::String,
        false,
        "Public HTTPS URL of one MP4 video",
    ),
    param(
        "author",
        ParameterType::String,
        false,
        "Member or organization URN, for example urn:li:organization:123",
    ),
    param(
        "member_id",
        ParameterType::String,
        false,
        "Member id or urn:li:person:... author",
    ),
    param(
        "organization_id",
        ParameterType::String,
        false,
        "Organization page id or urn:li:organization:... author",
    ),
    param(
        "alt",
        ParameterType::String,
        false,
        "Image alt text (up to 300 characters)",
    ),
    param(
        "visibility",
        ParameterType::String,
        false,
        "PUBLIC (default) or CONNECTIONS",
    ),
];

/// #4578 — LinkedIn organic member/page discovery and text/image/video posts.
/// Separate from the ads-only `linkedin_ads` connector.
pub(crate) const LINKEDIN_ORGANIC_ACTIONS: &[ActionTemplate] = &[
    read(
        "authors.list",
        "list",
        "List authors",
        "List LinkedIn member and organization authors the connection can publish as.",
        LIST_PARAMS,
    ),
    write(
        "posts.create",
        "create",
        "Create post",
        "Publish a LinkedIn organic text, image or video post as a member or organization.",
        LINKEDIN_POST_PARAMS,
    ),
];
