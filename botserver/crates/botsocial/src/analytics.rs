use super::*;
use axum::extract::Extension;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialAnalytics {
    pub total_posts: u64,
    pub total_reactions: u64,
    pub total_comments: u64,
    pub engagement_rate: Option<String>,
    pub reach: Option<u64>,
    pub followers: Option<u64>,
    pub engagement_history: Vec<EngagementPoint>,
    pub best_times: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngagementPoint {
    pub label: String,
    pub value: u32,
}

/// Counts recorded reaction and comment events on the last seven calendar days
/// (oldest first). Days without an event keep a real zero.
pub(super) fn build_engagement_history(
    reaction_times: &[DateTime<Utc>],
    comment_times: &[DateTime<Utc>],
    today: chrono::NaiveDate,
) -> Vec<EngagementPoint> {
    let start = today - chrono::Duration::days(6);
    let mut counts: HashMap<chrono::NaiveDate, u32> = HashMap::new();
    for timestamp in reaction_times.iter().chain(comment_times.iter()) {
        let day = timestamp.date_naive();
        if day >= start && day <= today {
            *counts.entry(day).or_insert(0) += 1;
        }
    }
    (0..7)
        .rev()
        .map(|offset| {
            let day = today - chrono::Duration::days(offset);
            EngagementPoint {
                label: day.format("%a").to_string(),
                value: counts.get(&day).copied().unwrap_or(0),
            }
        })
        .collect()
}

#[derive(diesel::QueryableByName)]
struct TimestampRow {
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

const REACTIONS_FOR_POSTS_SQL: &str = "SELECT created_at FROM social_reactions \
     WHERE post_id = ANY($1) \
     OR comment_id IN (SELECT id FROM social_comments WHERE post_id = ANY($1) AND deleted_at IS NULL)";

pub async fn handle_social_analytics(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<SocialAnalytics>, SocialError> {
    let pool = state.pool.clone();
    let stats = tokio::task::spawn_blocking(move || -> Result<SocialAnalytics, SocialError> {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let access = Access::resolve(&mut conn, &user)?;

        // Every aggregate starts from the same visible post set as the feed.
        let visible_posts: Vec<(Uuid, i32)> = access
            .posts(&mut conn)?
            .select((social_posts::id, social_posts::view_count))
            .load(&mut conn)
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let post_ids: Vec<Uuid> = visible_posts.iter().map(|(id, _)| *id).collect();
        let total_posts = post_ids.len() as u64;
        let reach: u64 = visible_posts
            .iter()
            .map(|(_, views)| (*views).max(0) as u64)
            .sum();

        let comment_times: Vec<DateTime<Utc>> = if post_ids.is_empty() {
            Vec::new()
        } else {
            social_comments::table
                .filter(social_comments::post_id.eq_any(&post_ids))
                .filter(social_comments::deleted_at.is_null())
                .select(social_comments::created_at)
                .load(&mut conn)
                .map_err(|e| SocialError::Database(e.to_string()))?
        };
        let total_comments = comment_times.len() as u64;

        let reaction_rows: Vec<TimestampRow> = if post_ids.is_empty() {
            Vec::new()
        } else {
            diesel::sql_query(REACTIONS_FOR_POSTS_SQL)
                .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&post_ids[..])
                .load::<TimestampRow>(&mut conn)
                .map_err(|e| SocialError::Database(e.to_string()))?
        };
        let reaction_times: Vec<DateTime<Utc>> = reaction_rows
            .into_iter()
            .map(|row| row.created_at)
            .collect();
        let total_reactions = reaction_times.len() as u64;

        let engagement_rate = if total_posts == 0 {
            None
        } else {
            let engagement =
                ((total_reactions as f64 + total_comments as f64) / total_posts as f64 * 100.0)
                    .min(100.0);
            Some(format!("{engagement:.1}%"))
        };

        let engagement_history = if post_ids.is_empty() {
            Vec::new()
        } else {
            build_engagement_history(&reaction_times, &comment_times, Utc::now().date_naive())
        };

        Ok(SocialAnalytics {
            total_posts,
            total_reactions,
            total_comments,
            engagement_rate,
            reach: Some(reach),
            followers: None,
            engagement_history,
            best_times: None,
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(stats))
}

#[cfg(test)]
#[path = "analytics_tests.rs"]
mod tests;
