use super::*;
use axum::extract::Extension;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

pub async fn handle_get_feed(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<FeedQuery>,
) -> Result<Json<FeedResponse>, SocialError> {
    let pool = state.pool.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let access = Access::resolve(&mut conn, &user)?;
        let limit = query.limit.unwrap_or(20).clamp(1, 100);
        let offset = query.offset.unwrap_or(0).max(0);
        let mut db_query = access.posts(&mut conn)?;

        if let Some(community_id) = query.community_id {
            db_query = db_query.filter(social_posts::community_id.eq(community_id));
        }

        if let Some(author_id) = query.author_id {
            db_query = db_query.filter(social_posts::author_id.eq(author_id));
        }

        if let Some(ref search) = query.search {
            let term = format!("%{search}%");
            db_query = db_query.filter(social_posts::content.ilike(term));
        }

        let db_posts: Vec<DbPost> = db_query
            .order((social_posts::created_at.desc(), social_posts::id.desc()))
            .offset(offset)
            .limit(limit + 1)
            .load(&mut conn)
            .map_err(|e| SocialError::Database(e.to_string()))?;

        let has_more = db_posts.len() > limit as usize;
        let posts: Vec<DbPost> = db_posts.into_iter().take(limit as usize).collect();

        let authors = author_names(&mut conn, posts.iter().map(|post| post.author_id).collect());
        let ids: Vec<_> = posts.iter().map(|post| post.id).collect();
        let liked = social_reactions::table
            .filter(social_reactions::post_id.eq_any(ids))
            .filter(social_reactions::comment_id.is_null())
            .filter(social_reactions::user_id.eq(user.user_id))
            .filter(social_reactions::reaction_type.eq("like"))
            .select(social_reactions::post_id)
            .load::<Option<Uuid>>(&mut conn)?;

        let posts_with_author: Vec<PostWithAuthor> = posts
            .into_iter()
            .map(|db_post| {
                let author_id = db_post.author_id;
                let author_name = authors
                    .get(&author_id)
                    .cloned()
                    .unwrap_or_else(|| "User".to_string());
                let post = db_post_to_post(db_post);
                PostWithAuthor {
                    user_reaction: liked.contains(&Some(post.id)).then(|| "like".to_string()),
                    post,
                    author: UserSummary {
                        id: author_id,
                        name: author_name,
                        avatar_url: None,
                        title: None,
                        is_leader: false,
                    },
                    community: None,

                    is_bookmarked: false,
                }
            })
            .collect();

        Ok::<_, SocialError>(FeedResponse {
            posts: posts_with_author,
            has_more,
            next_cursor: None,
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub(super) fn author_names(
    conn: &mut PgConnection,
    author_ids: Vec<Uuid>,
) -> HashMap<Uuid, String> {
    #[derive(diesel::QueryableByName)]
    struct AuthorRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
    }

    if author_ids.is_empty() {
        HashMap::new()
    } else {
        diesel::sql_query("SELECT id, username AS name FROM users WHERE id = ANY($1)")
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&author_ids[..])
            .load::<AuthorRow>(conn)
            .unwrap_or_else(|error| {
                eprintln!("botsocial: failed to resolve authors: {error}");
                Vec::new()
            })
            .into_iter()
            .map(|row| (row.id, row.name))
            .collect()
    }
}

fn valid_visibility(value: &str, community: Option<Uuid>) -> bool {
    matches!(value, "public" | "organization") || (value == "community" && community.is_some())
}

pub async fn handle_create_post(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Form(form): Form<CreatePostForm>,
) -> Result<Html<String>, SocialError> {
    let pool = state.pool.clone();
    let author_id = user.user_id;
    let author_name = user.username.clone();
    let visibility = form
        .visibility
        .unwrap_or_else(|| "organization".to_string());
    let community_id = form
        .community_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|_| SocialError::Invalid)?;

    let content = form.content.trim().to_owned();
    if content.is_empty() || !valid_visibility(&visibility, community_id) {
        return Err(SocialError::Invalid);
    }

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        conn.transaction(|conn| {
            let access = Access::resolve(conn, &user)?;
            let (bot_id, org_id, branch_id) = (access.bot, access.org, access.branch);
            if let Some(id) = community_id {
                access.lock_community(conn, id)?;
                social_community_members::table
                    .filter(social_community_members::community_id.eq(id))
                    .filter(social_community_members::user_id.eq(author_id))
                    .select(social_community_members::id)
                    .first::<Uuid>(conn)
                    .optional()?
                    .ok_or(SocialError::Forbidden)?;
            }
            let now = Utc::now();

            let db_post = DbPost {
                id: Uuid::new_v4(),
                org_id,
                bot_id,
                author_id,
                community_id,
                parent_id: None,
                content,
                content_type: "text".to_string(),
                attachments: serde_json::json!([]),
                mentions: serde_json::json!([]),
                hashtags: vec![],
                visibility,
                is_announcement: false,
                is_pinned: false,
                poll_id: None,
                reaction_counts: serde_json::json!({}),
                comment_count: 0,
                share_count: 0,
                view_count: 0,
                created_at: now,
                updated_at: now,
                edited_at: None,
                deleted_at: None,
                branch_id: Some(branch_id),
            };

            diesel::insert_into(social_posts::table)
                .values(&db_post)
                .execute(conn)?;
            if let Some(cid) = community_id {
                diesel::update(social_communities::table.find(cid))
                    .set(social_communities::post_count.eq(social_communities::post_count + 1))
                    .execute(conn)?;
            }
            Ok::<_, SocialError>(db_post_to_post(db_post))
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    let post_with_author = PostWithAuthor {
        post: result,
        author: UserSummary {
            id: author_id,
            name: author_name,
            avatar_url: None,
            title: None,
            is_leader: false,
        },
        community: None,
        user_reaction: None,
        is_bookmarked: false,
    };

    Ok(Html(render_post_card_html(&post_with_author)))
}
pub async fn handle_get_post(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(post_id): Path<Uuid>,
) -> Result<Json<Post>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;

        let access = Access::resolve(&mut conn, &user)?;
        let db_post: DbPost = access
            .posts(&mut conn)?
            .filter(social_posts::id.eq(post_id))
            .filter(social_posts::deleted_at.is_null())
            .first(&mut conn)
            .map_err(|_| SocialError::NotFound("Post not found".to_string()))?;

        Ok::<_, SocialError>(db_post_to_post(db_post))
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub async fn handle_update_post(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(post_id): Path<Uuid>,
    Json(req): Json<UpdatePostRequest>,
) -> Result<Json<Post>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let now = Utc::now();

        let access = Access::resolve(&mut conn, &user)?;
        let mut db_post: DbPost = access
            .posts(&mut conn)?
            .filter(social_posts::author_id.eq(access.user))
            .filter(social_posts::id.eq(post_id))
            .filter(social_posts::deleted_at.is_null())
            .first(&mut conn)
            .map_err(|_| SocialError::NotFound("Post not found".to_string()))?;

        if let Some(content) = req.content {
            if content.trim().is_empty() {
                return Err(SocialError::Invalid);
            }
            db_post.content = content;
            db_post.edited_at = Some(now);
        }
        if let Some(visibility) = req.visibility {
            if !valid_visibility(&visibility, db_post.community_id) {
                return Err(SocialError::Invalid);
            }
            db_post.visibility = visibility;
        }
        if let Some(is_pinned) = req.is_pinned {
            db_post.is_pinned = is_pinned;
        }
        db_post.updated_at = now;

        diesel::update(social_posts::table.filter(social_posts::id.eq(post_id)))
            .set((
                social_posts::content.eq(&db_post.content),
                social_posts::visibility.eq(&db_post.visibility),
                social_posts::is_pinned.eq(db_post.is_pinned),
                social_posts::edited_at.eq(db_post.edited_at),
                social_posts::updated_at.eq(db_post.updated_at),
            ))
            .execute(&mut conn)
            .map_err(|e| SocialError::Database(e.to_string()))?;

        Ok::<_, SocialError>(db_post_to_post(db_post))
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}

/// Branch that owns `bot`; the branch-scoped canvas/social rows are NOT NULL
/// against `branches`, so inserts resolve it here (#1517).
pub fn branch_for_bot(conn: &mut diesel::PgConnection, bot_id: Uuid) -> Uuid {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: Uuid,
    }
    diesel::sql_query("SELECT branch_id FROM bots WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .get_result::<Row>(conn)
        .map(|r| r.branch_id)
        .unwrap_or_else(|_| Uuid::nil())
}
