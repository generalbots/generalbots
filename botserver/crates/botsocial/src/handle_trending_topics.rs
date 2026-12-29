use super::*;

/// How many hashtags the trending endpoint returns.
const TRENDING_TOPIC_LIMIT: usize = 10;
/// How many characters of a post the activity feed shows before eliding.
const ACTIVITY_SUMMARY_LIMIT: usize = 80;

/// Ranks the hashtags of the loaded posts: most used first, alphabetically for
/// ties so the endpoint is deterministic (a `HashMap` iteration order is not),
/// capped at `limit`. Blank tags are ignored.
pub(super) fn rank_hashtags<'a>(
    tags: impl IntoIterator<Item = &'a str>,
    limit: usize,
) -> Vec<TrendingTopic> {
    let mut counts: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for tag in tags {
        // Tags arrive from user content: a padded ` rust ` and `rust` are the
        // same topic, and a blank tag is not a topic at all.
        let tag = tag.trim();
        if !tag.is_empty() {
            *counts.entry(tag.to_string()).or_insert(0) += 1;
        }
    }

    let mut ranked: Vec<TrendingTopic> = counts
        .into_iter()
        .map(|(tag, count)| TrendingTopic { tag, count })
        .collect();
    ranked.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
    ranked.truncate(limit);
    ranked
}

/// First `limit` characters of a post, with a trailing ellipsis when it was
/// cut. Counting characters (not bytes) keeps multibyte text intact.
pub(super) fn summarise_content(content: &str, limit: usize) -> String {
    if content.chars().count() > limit {
        format!("{}…", content.chars().take(limit).collect::<String>())
    } else {
        content.to_string()
    }
}

pub async fn handle_trending_topics(
    State(state): State<Arc<SocialState>>,
    axum::Extension(user): axum::Extension<botsecurity_auth::auth_api::types::AuthenticatedUser>,
) -> Result<Json<Vec<TrendingTopic>>, SocialError> {
    let pool = state.pool.clone();

    let topics = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let access = Access::resolve(&mut conn, &user)?;

        let db_posts: Vec<DbPost> = access
            .posts(&mut conn)?
            .order(social_posts::created_at.desc())
            .limit(300)
            .load(&mut conn)
            .map_err(|e| SocialError::Database(e.to_string()))?;

        let ranked = rank_hashtags(
            db_posts
                .iter()
                .flat_map(|p| p.hashtags.iter().flatten().map(String::as_str)),
            TRENDING_TOPIC_LIMIT,
        );
        Ok::<_, SocialError>(ranked)
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(topics))
}
pub async fn handle_recent_activity(
    State(state): State<Arc<SocialState>>,
    axum::Extension(user): axum::Extension<botsecurity_auth::auth_api::types::AuthenticatedUser>,
) -> Result<Json<Vec<ActivityItem>>, SocialError> {
    let pool = state.pool.clone();

    let items = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let access = Access::resolve(&mut conn, &user)?;

        let db_posts: Vec<DbPost> = access
            .posts(&mut conn)?
            .order(social_posts::created_at.desc())
            .limit(15)
            .load(&mut conn)
            .map_err(|e| SocialError::Database(e.to_string()))?;

        let activity: Vec<ActivityItem> = db_posts
            .into_iter()
            .map(|p| {
                let summary = summarise_content(&p.content, ACTIVITY_SUMMARY_LIMIT);
                ActivityItem {
                    id: p.id,
                    author_id: p.author_id,
                    kind: if p.is_announcement {
                        "announcement".to_string()
                    } else {
                        "post".to_string()
                    },
                    summary,
                    created_at: p.created_at,
                }
            })
            .collect();

        Ok::<_, SocialError>(activity)
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(items))
}
pub async fn handle_people_suggestions(
    State(state): State<Arc<SocialState>>,
    axum::Extension(user): axum::Extension<botsecurity_auth::auth_api::types::AuthenticatedUser>,
) -> Result<Json<Vec<PersonSuggestion>>, SocialError> {
    let pool = state.pool.clone();

    let people = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let access = Access::resolve(&mut conn, &user)?;

        let authors: Vec<Uuid> = access
            .posts(&mut conn)?
            .select(social_posts::author_id)
            .distinct()
            .limit(10)
            .load(&mut conn)
            .map_err(|e| SocialError::Database(e.to_string()))?;

        let suggestions: Vec<PersonSuggestion> = authors
            .into_iter()
            .map(|id| PersonSuggestion {
                user_id: id,
                name: "Member".to_string(),
                avatar_url: None,
            })
            .collect();

        Ok::<_, SocialError>(suggestions)
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(people))
}
pub async fn handle_my_communities(
    State(state): State<Arc<SocialState>>,
    axum::Extension(user): axum::Extension<botsecurity_auth::auth_api::types::AuthenticatedUser>,
) -> Result<Json<Vec<MyCommunity>>, SocialError> {
    let pool = state.pool.clone();
    let communities = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let access = Access::resolve(&mut conn, &user)?;
        let db_communities: Vec<DbCommunity> = access
            .communities()
            .filter(social_communities::id.eq_any(&access.memberships))
            .order(social_communities::member_count.desc())
            .load(&mut conn)
            .map_err(|e| SocialError::Database(e.to_string()))?;

        let mapped: Vec<MyCommunity> = db_communities
            .into_iter()
            .map(|c| MyCommunity {
                id: c.id,
                name: c.name,
                slug: c.slug,
                icon: c.icon,
                member_count: c.member_count,
            })
            .collect();

        Ok::<_, SocialError>(mapped)
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(communities))
}
pub fn configure_social_routes() -> Router<Arc<SocialState>> {
    Router::new()
        .route("/api/social/feed", get(handle_get_feed))
        .route("/api/social/announcements", get(handle_list_announcements))
        .route("/api/social/trending", get(handle_trending_topics))
        .route("/api/social/activity", get(handle_recent_activity))
        .route("/api/social/people", get(handle_people_suggestions))
        .route("/api/social/my-communities", get(handle_my_communities))
        .route(
            "/api/ui/social/suggested",
            get(handle_get_suggested_communities_html),
        )
        .route("/api/social/posts", post(handle_create_post))
        .route(
            "/api/social/posts/:id",
            get(handle_get_post)
                .put(handle_update_post)
                .delete(handle_delete_post),
        )
        .route("/api/social/posts/:id/react", post(handle_add_reaction))
        .route(
            "/api/social/posts/:id/react/:type",
            delete(handle_remove_reaction),
        )
        .route(
            "/api/social/posts/:id/comments",
            get(handle_get_comments).post(handle_add_comment),
        )
        .route(
            "/api/social/communities",
            get(handle_list_communities).post(handle_create_community),
        )
        .route("/api/social/communities/:id", get(handle_get_community))
        .route(
            "/api/social/communities/:id/join",
            post(handle_join_community),
        )
        .route(
            "/api/social/communities/:id/leave",
            post(handle_leave_community),
        )
        .route("/api/social/praise", post(handle_send_praise))
        .route("/api/social/analytics", get(handle_social_analytics))
}
pub fn configure_social_ui_routes() -> Router<Arc<SocialState>> {
    Router::new()
        .route("/suite/social", get(handle_social_list_page))
        .route("/suite/social/compose", get(handle_social_compose_page))
        .route("/suite/social/post/:id", get(handle_social_post_page))
}

#[cfg(test)]
#[path = "handle_trending_topics_tests.rs"]
mod handle_trending_topics_tests;
