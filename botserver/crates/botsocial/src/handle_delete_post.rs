use super::*;
use axum::Extension;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use social_communities as c;
use social_community_members as m;
use social_reactions as r;

#[derive(Serialize)]
pub struct CommunityView {
    #[serde(flatten)]
    community: Community,
    is_member: bool,
    is_owner: bool,
}

fn recount_members(conn: &mut PgConnection, id: Uuid) -> Result<(), SocialError> {
    let total = m::table
        .filter(m::community_id.eq(id))
        .count()
        .get_result::<i64>(conn)?;
    diesel::update(c::table.find(id))
        .set(c::member_count.eq(i32::try_from(total).map_err(|_| SocialError::Invalid)?))
        .execute(conn)?;
    Ok(())
}

fn recount_reactions(conn: &mut PgConnection, id: Uuid) -> Result<(), SocialError> {
    let counts = r::table
        .filter(r::post_id.eq(id))
        .filter(r::comment_id.is_null())
        .group_by(r::reaction_type)
        .select((r::reaction_type, diesel::dsl::count_star()))
        .load::<(String, i64)>(conn)?
        .into_iter()
        .collect::<HashMap<_, _>>();
    diesel::update(social_posts::table.find(id))
        .set(social_posts::reaction_counts.eq(serde_json::json!(counts)))
        .execute(conn)?;
    Ok(())
}

pub async fn handle_delete_post(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(post_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, SocialError> {
    let pool = state.pool.clone();

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        conn.transaction(|conn| {
            let access = Access::resolve(conn, &user)?;
            access.check_post(conn, post_id)?;
            let now = Utc::now();
            let changed = diesel::update(
                social_posts::table
                    .find(post_id)
                    .filter(social_posts::author_id.eq(access.user))
                    .filter(social_posts::deleted_at.is_null()),
            )
            .set(social_posts::deleted_at.eq(Some(now)))
            .execute(conn)?;

            if changed == 0 {
                return Err(SocialError::Forbidden);
            }
            Ok::<_, SocialError>(())
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(serde_json::json!({ "success": true })))
}
pub async fn handle_list_communities(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Vec<CommunityView>>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        let access = Access::resolve(&mut conn, &user)?;
        let db_communities: Vec<DbCommunity> = access
            .communities()
            .order(social_communities::member_count.desc())
            .load(&mut conn)?;

        Ok::<_, SocialError>(
            db_communities
                .into_iter()
                .map(|row| CommunityView {
                    is_member: access.memberships.contains(&row.id),
                    is_owner: row.owner_id == access.user,
                    community: db_community_to_community(row),
                })
                .collect(),
        )
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub async fn handle_create_community(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateCommunityRequest>,
) -> Result<Json<Community>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        conn.transaction(|conn| {
            let access = Access::resolve(conn, &user)?;
            let (bot_id, org_id, branch_id, user_id) =
                (access.bot, access.org, access.branch, access.user);
            if req.name.trim().is_empty() {
                return Err(SocialError::Invalid);
            }
            let now = Utc::now();

            let slug = req
                .slug
                .unwrap_or_else(|| req.name.to_lowercase().replace(' ', "-"));

            let db_community = DbCommunity {
                id: Uuid::new_v4(),
                org_id,
                bot_id,
                name: req.name,
                slug,
                description: req.description,
                cover_image: None,
                icon: None,
                visibility: req.visibility.unwrap_or_else(|| "private".to_string()),
                join_policy: req.join_policy.unwrap_or_else(|| "open".to_string()),
                owner_id: user_id,
                member_count: 1,
                post_count: 0,
                is_official: false,
                is_featured: false,
                settings: serde_json::json!({}),
                created_at: now,
                updated_at: now,
                archived_at: None,
                branch_id: Some(branch_id),
            };

            diesel::insert_into(social_communities::table)
                .values(&db_community)
                .execute(conn)?;

            let member = DbCommunityMember {
                id: Uuid::new_v4(),
                community_id: db_community.id,
                user_id,
                role: "owner".to_string(),
                notifications_enabled: true,
                joined_at: now,
                last_seen_at: Some(now),
            };

            diesel::insert_into(social_community_members::table)
                .values(&member)
                .execute(conn)?;

            Ok::<_, SocialError>(db_community_to_community(db_community))
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub async fn handle_get_community(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(community_id): Path<Uuid>,
) -> Result<Json<Community>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;

        let access = Access::resolve(&mut conn, &user)?;
        let db_community: DbCommunity = access
            .communities()
            .filter(social_communities::id.eq(community_id))
            .filter(social_communities::archived_at.is_null())
            .first(&mut conn)
            .map_err(|_| SocialError::NotFound("Community not found".to_string()))?;

        Ok::<_, SocialError>(db_community_to_community(db_community))
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub async fn handle_join_community(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(community_id): Path<Uuid>,
) -> Result<Json<CommunityMember>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        conn.transaction(|conn| {
            let access = Access::resolve(conn, &user)?;
            let now = Utc::now();

            let community = access.lock_community(conn, community_id)?;
            let user_id = access.user;
            if let Some(existing) = m::table
                .filter(m::community_id.eq(community_id))
                .filter(m::user_id.eq(user_id))
                .first::<DbCommunityMember>(conn)
                .optional()?
            {
                return Ok(db_member_to_member(existing));
            }
            if community.join_policy != "open" {
                return Err(SocialError::Forbidden);
            }
            let member = DbCommunityMember {
                id: Uuid::new_v4(),
                community_id,
                user_id,
                role: "member".to_string(),
                notifications_enabled: true,
                joined_at: now,
                last_seen_at: Some(now),
            };

            diesel::insert_into(social_community_members::table)
                .values(&member)
                .execute(conn)?;

            recount_members(conn, community_id)?;
            Ok::<_, SocialError>(db_member_to_member(member))
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub async fn handle_leave_community(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(community_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, SocialError> {
    let pool = state.pool.clone();

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        conn.transaction(|conn| {
            let access = Access::resolve(conn, &user)?;

            let community = access.lock_community(conn, community_id)?;
            let user_id = access.user;
            if community.owner_id == user_id {
                return Err(SocialError::Forbidden);
            }
            diesel::delete(
                social_community_members::table
                    .filter(social_community_members::community_id.eq(community_id))
                    .filter(social_community_members::user_id.eq(user_id)),
            )
            .execute(conn)?;

            recount_members(conn, community_id)?;
            Ok::<_, SocialError>(())
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(serde_json::json!({ "success": true })))
}
pub async fn handle_add_reaction(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(post_id): Path<Uuid>,
    Json(req): Json<CreateReactionRequest>,
) -> Result<Json<Reaction>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        conn.transaction(|conn| {
            let access = Access::resolve(conn, &user)?;
            let now = Utc::now();

            access.lock_post(conn, post_id)?;
            let user_id = access.user;
            if req.reaction_type.trim().is_empty() || req.reaction_type.chars().count() > 50 {
                return Err(SocialError::Invalid);
            }
            let existing = r::table
                .filter(r::post_id.eq(post_id))
                .filter(r::comment_id.is_null())
                .filter(r::user_id.eq(user_id))
                .filter(r::reaction_type.eq(&req.reaction_type))
                .first::<DbReaction>(conn)
                .optional()?;
            let reaction = if let Some(row) = existing {
                row
            } else {
                diesel::insert_into(r::table)
                    .values(DbReaction {
                        id: Uuid::new_v4(),
                        post_id: Some(post_id),
                        comment_id: None,
                        user_id,
                        reaction_type: req.reaction_type,
                        created_at: now,
                    })
                    .get_result::<DbReaction>(conn)?
            };
            recount_reactions(conn, post_id)?;
            Ok::<_, SocialError>(Reaction {
                id: reaction.id,
                post_id,
                user_id,
                reaction_type: reaction.reaction_type,
                created_at: reaction.created_at,
            })
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
pub async fn handle_remove_reaction(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((post_id, reaction_type)): Path<(Uuid, String)>,
) -> Result<Json<serde_json::Value>, SocialError> {
    let pool = state.pool.clone();

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;
        conn.transaction(|conn| {
            let access = Access::resolve(conn, &user)?;

            access.lock_post(conn, post_id)?;
            let user_id = access.user;
            diesel::delete(
                social_reactions::table
                    .filter(r::comment_id.is_null())
                    .filter(social_reactions::post_id.eq(post_id))
                    .filter(social_reactions::user_id.eq(user_id))
                    .filter(social_reactions::reaction_type.eq(reaction_type)),
            )
            .execute(conn)?;

            recount_reactions(conn, post_id)?;
            Ok::<_, SocialError>(())
        })
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(serde_json::json!({ "success": true })))
}
pub async fn handle_get_comments(
    State(state): State<Arc<SocialState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(post_id): Path<Uuid>,
    Query(query): Query<FeedQuery>,
) -> Result<Json<Vec<Comment>>, SocialError> {
    let pool = state.pool.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| SocialError::Database(e.to_string()))?;

        Access::resolve(&mut conn, &user)?.check_post(&mut conn, post_id)?;
        let limit = query.limit.unwrap_or(20).clamp(1, 100);
        let offset = query.offset.unwrap_or(0).max(0);

        let db_comments: Vec<DbComment> = social_comments::table
            .filter(social_comments::post_id.eq(post_id))
            .filter(social_comments::deleted_at.is_null())
            .order((social_comments::created_at.asc(), social_comments::id.asc()))
            .offset(offset)
            .limit(limit)
            .load(&mut conn)?;

        let authors = super::handle_get_feed::author_names(
            &mut conn,
            db_comments.iter().map(|row| row.author_id).collect(),
        );
        Ok::<_, SocialError>(
            db_comments
                .into_iter()
                .map(|row| {
                    let mut comment = db_comment_to_comment(row);
                    comment.author_name = authors.get(&comment.author_id).cloned();
                    comment
                })
                .collect(),
        )
    })
    .await
    .map_err(|e| SocialError::Internal(e.to_string()))??;

    Ok(Json(result))
}
