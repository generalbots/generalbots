use super::*;
use diesel::connection::SimpleConnection;

#[test]
#[ignore = "requires GB_SOCIAL_TEST_DATABASE_URL on a disposable PostgreSQL instance"]
fn recorded_metrics_stay_in_their_workspace_4428() -> Result<(), Box<dyn std::error::Error>> {
    let manager = diesel::r2d2::ConnectionManager::<PgConnection>::new(
        std::env::var("GB_SOCIAL_TEST_DATABASE_URL")?,
    );
    let pool = Arc::new(diesel::r2d2::Pool::builder().max_size(1).build(manager)?);
    pool.get()?.batch_execute(
        "CREATE TEMP TABLE social_posts (
             id uuid PRIMARY KEY, org_id uuid, bot_id uuid, view_count integer, deleted_at timestamptz
         );
         CREATE TEMP TABLE social_comments (
             id uuid PRIMARY KEY, post_id uuid, created_at timestamptz, deleted_at timestamptz
         );
         CREATE TEMP TABLE social_reactions (
             post_id uuid, comment_id uuid, created_at timestamptz
         );",
    )?;
    let state = Arc::new(SocialState {
        pool: pool.clone(),
        get_default_bot: Arc::new(|_| (Uuid::from_u128(99), String::new())),
    });
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let read = |org, bot| {
        let mut user = AuthenticatedUser::service("social-analytics-test");
        user.organization_id = Some(Uuid::from_u128(org));
        user.current_bot_id = Some(Uuid::from_u128(bot));
        runtime.block_on(handle_social_analytics(State(state.clone()), Extension(user)))
            .map(|Json(value)| value)
            .map_err(|error| format!("analytics fixture failed: {error:?}"))
    };
    let empty = read(1, 2)?;
    assert_eq!(empty.total_posts, 0);
    assert_eq!(empty.reach, Some(0));
    assert!(empty.engagement_history.is_empty() && empty.engagement_rate.is_none());
    assert!(empty.followers.is_none() && empty.best_times.is_none());

    let insert_post = |org, bot, views| -> Result<(), diesel::result::Error> {
        use diesel::sql_types::{Integer, Uuid as SqlUuid};
        let post = Uuid::new_v4();
        let mut conn = pool.get().expect("temporary database session");
        diesel::sql_query("INSERT INTO social_posts VALUES ($1,$2,$3,$4,NULL)")
            .bind::<SqlUuid, _>(post)
            .bind::<SqlUuid, _>(Uuid::from_u128(org))
            .bind::<SqlUuid, _>(Uuid::from_u128(bot))
            .bind::<Integer, _>(views)
            .execute(&mut conn)?;
        diesel::sql_query("INSERT INTO social_comments VALUES ($1,$2,now(),NULL)")
            .bind::<SqlUuid, _>(Uuid::new_v4())
            .bind::<SqlUuid, _>(post)
            .execute(&mut conn)?;
        diesel::sql_query("INSERT INTO social_reactions VALUES ($1,NULL,now())")
            .bind::<SqlUuid, _>(post)
            .execute(&mut conn)?;
        Ok(())
    };
    insert_post(1, 2, 17)?;
    let first = read(1, 2)?;
    assert_eq!((first.total_posts, first.total_comments, first.total_reactions), (1, 1, 1));
    assert_eq!(first.reach, Some(17));
    assert_eq!(first.engagement_history.iter().map(|day| day.value).sum::<u32>(), 2);
    assert!(first.engagement_history.iter().any(|day| day.value == 0));
    insert_post(3, 2, 91)?;
    insert_post(1, 4, 83)?;
    assert_eq!(read(3, 2)?.reach, Some(91));
    assert_eq!(read(1, 4)?.reach, Some(83));
    let after = read(1, 2)?;
    assert_eq!(serde_json::to_value(&first)?, serde_json::to_value(&after)?);
    println!("empty={}", serde_json::to_string(&empty)?);
    println!("scoped={}", serde_json::to_string(&after)?);
    Ok(())
}
