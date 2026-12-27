use super::*;

impl RedditChannel {
    /// Lists subreddits the authenticated account is subscribed to (requires
    /// the `mysubreddits` scope). Results are ordered deterministically by
    /// display name so selection UIs do not reshuffle between refreshes.
    pub async fn get_my_subreddits(&self, limit: u32) -> Result<Vec<Subreddit>, RedditError> {
        let token = self.get_access_token().await?;
        let bounded = limit.clamp(1, 100);
        let response = self
            .http_client
            .get(format!(
                "{}/subreddits/mine/subscriber?limit={}&raw_json=1",
                self.base_url, bounded
            ))
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| RedditError::NetworkError(e.to_string()))?;

        if !response.status().is_success() {
            let error_text = crate::response_error_text(response).await;
            return Err(RedditError::ApiError(error_text));
        }

        let listing: ListingResponse = response
            .json()
            .await
            .map_err(|e| RedditError::ParseError(e.to_string()))?;
        let mut items: Vec<Subreddit> = listing
            .data
            .children
            .into_iter()
            .filter_map(|child| child.data)
            .filter_map(|data| {
                let display_name = data.display_name?;
                let name = data.name.unwrap_or_else(|| display_name.to_lowercase());
                Some(Subreddit {
                    name,
                    display_name,
                    title: data.title.unwrap_or_default(),
                    description: data.public_description.clone(),
                    subscribers: data.subscribers.unwrap_or(0),
                    public_description: data.public_description,
                    subreddit_type: data.subreddit_type.unwrap_or_default(),
                })
            })
            .collect();
        items.sort_by(|left, right| {
            left.display_name
                .to_ascii_lowercase()
                .cmp(&right.display_name.to_ascii_lowercase())
                .then_with(|| left.display_name.cmp(&right.display_name))
        });
        Ok(items)
    }

    /// Reads the `/r/{subreddit}/about` flags used by capability checks:
    /// submission type, image/video allowance and ban/mute status.
    pub async fn get_subreddit_capabilities(
        &self,
        name: &str,
    ) -> Result<SubredditCapabilities, RedditError> {
        let normalized = normalize_subreddit_name(name)
            .map_err(|_| RedditError::ConfigError("Invalid subreddit name".to_string()))?;
        let token = self.get_access_token().await?;
        let response = self
            .http_client
            .get(format!(
                "{}/r/{}/about?raw_json=1",
                self.base_url,
                urlencoding::encode(&normalized)
            ))
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| RedditError::NetworkError(e.to_string()))?;

        if !response.status().is_success() {
            let error_text = crate::response_error_text(response).await;
            return Err(RedditError::ApiError(error_text));
        }

        let about: AboutResponse = response
            .json()
            .await
            .map_err(|e| RedditError::ParseError(e.to_string()))?;
        let data = about.data;
        Ok(SubredditCapabilities {
            name: crate::required_string(data.name, "subreddit name"),
            display_name: crate::required_string(data.display_name, "subreddit display name"),
            title: crate::required_string(data.title, "subreddit title"),
            subreddit_type: crate::string_or_empty(data.subreddit_type),
            submission_type: data.submission_type,
            allow_images: data.allow_images,
            allow_videos: data.allow_videos,
            over18: data.over18.unwrap_or(false),
            user_is_banned: data.user_is_banned,
            user_is_muted: data.user_is_muted,
            user_is_moderator: data.user_is_moderator,
            subscribers: data.subscribers.unwrap_or(0),
            public_description: data.public_description,
        })
    }
}
