use super::*;
use diesel::connection::SimpleConnection;

const METRICS_TABLES: &str = "
    CREATE TEMP TABLE social_communities (
        id uuid PRIMARY KEY, org_id uuid, bot_id uuid, branch_id uuid, visibility text,
        owner_id uuid, archived_at timestamptz
    );
    CREATE TEMP TABLE social_posts (
        id uuid PRIMARY KEY, org_id uuid, bot_id uuid, branch_id uuid,
        community_id uuid, visibility text, view_count integer, deleted_at timestamptz
    );
    CREATE TEMP TABLE social_comments (
        id uuid PRIMARY KEY, post_id uuid, created_at timestamptz, deleted_at timestamptz
    );
    CREATE TEMP TABLE social_reactions (post_id uuid, comment_id uuid, created_at timestamptz);";

const METRICS_DATA: &str = "
    INSERT INTO social_communities VALUES
        ('00000000-0000-0000-0000-000000000014', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', 'private', '00000000-0000-0000-0000-000000000009', NULL),
        ('00000000-0000-0000-0000-000000000015', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', 'public', '00000000-0000-0000-0000-000000000009', NULL),
        ('00000000-0000-0000-0000-000000000016', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', 'public', '00000000-0000-0000-0000-000000000009', NOW());
    INSERT INTO social_posts VALUES
        ('00000000-0000-0000-0000-00000000001f', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', NULL,  'organization', 17, NULL),
        ('00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-000000000014', 'public', 20, NULL),
        ('00000000-0000-0000-0000-000000000021', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-000000000015', 'community', 30, NULL),
        ('00000000-0000-0000-0000-000000000022', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-000000000016', 'public', 40, NULL),
        ('00000000-0000-0000-0000-000000000023', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', NULL, 'public', 50, NOW()),
        ('00000000-0000-0000-0000-000000000024', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000b', NULL, 'public', 60, NULL),
        ('00000000-0000-0000-0000-000000000025', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000004', '00000000-0000-0000-0000-00000000000a', NULL, 'public', 83, NULL),
        ('00000000-0000-0000-0000-000000000026', '00000000-0000-0000-0000-000000000003', '00000000-0000-0000-0000-000000000063', '00000000-0000-0000-0000-00000000001e', NULL, 'public', 91, NULL),
        ('00000000-0000-0000-0000-000000000027', '00000000-0000-0000-0000-000000000003', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-00000000000a', NULL, 'public', 100, NULL);
    INSERT INTO social_comments SELECT id, id, NOW(), NULL FROM social_posts;
    INSERT INTO social_comments VALUES ('00000000-0000-0000-0000-000000000028', '00000000-0000-0000-0000-00000000001f', NOW(), NOW());
    INSERT INTO social_reactions SELECT id, NULL, NOW() FROM social_posts;
    INSERT INTO social_reactions SELECT NULL, id, NOW() FROM social_comments;";

#[test]
#[ignore = "requires GB_SOCIAL_TEST_DATABASE_URL on a disposable PostgreSQL instance"]
fn recorded_metrics_stay_in_their_workspace_4428() -> Result<(), Box<dyn std::error::Error>> {
    let manager = diesel::r2d2::ConnectionManager::<PgConnection>::new(std::env::var(
        "GB_SOCIAL_TEST_DATABASE_URL",
    )?);
    let pool = Arc::new(diesel::r2d2::Pool::builder().max_size(1).build(manager)?);
    pool.get()?.batch_execute(crate::access::TEST_WORKSPACE)?;
    pool.get()?.batch_execute(METRICS_TABLES)?;
    let state = Arc::new(SocialState {
        pool: pool.clone(),
        get_default_bot: Arc::new(|_| (Uuid::from_u128(99), String::new())),
    });
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let read = |org, bot: Option<u128>| {
        let mut user = AuthenticatedUser::new(Uuid::from_u128(8), "viewer".into());
        user.organization_id = Some(Uuid::from_u128(org));
        user.current_bot_id = bot.map(Uuid::from_u128);
        runtime
            .block_on(handle_social_analytics(
                State(state.clone()),
                Extension(user),
            ))
            .map(|Json(value)| value)
    };
    let empty = read(1, None)?;
    assert_eq!(empty.total_posts, 0);
    assert_eq!(empty.reach, Some(0));
    assert!(empty.engagement_history.is_empty() && empty.engagement_rate.is_none());
    assert!(empty.followers.is_none() && empty.best_times.is_none());

    pool.get()?.batch_execute(METRICS_DATA)?;
    let first = read(1, None)?;
    assert_eq!(
        (
            first.total_posts,
            first.total_comments,
            first.total_reactions
        ),
        (1, 1, 2)
    );
    assert_eq!(first.reach, Some(17));
    assert_eq!(
        first
            .engagement_history
            .iter()
            .map(|day| day.value)
            .sum::<u32>(),
        3
    );
    assert!(first.engagement_history.iter().any(|day| day.value == 0));
    assert_eq!(
        serde_json::to_value(&first)?,
        serde_json::to_value(read(1, Some(2))?)?
    );
    assert_eq!(read(1, Some(4))?.reach, Some(83));
    assert_eq!(read(3, None)?.reach, Some(91));
    for id in [5, 6, 7, 99, 100] {
        assert!(matches!(read(1, Some(id)), Err(SocialError::Forbidden)));
    }
    assert!(matches!(read(42, None), Err(SocialError::Forbidden)));
    assert!(matches!(read(0, None), Err(SocialError::Unauthorized(_))));

    pool.get()?.batch_execute(
        "INSERT INTO social_community_members VALUES ('00000000-0000-0000-0000-000000000014','00000000-0000-0000-0000-000000000008'), ('00000000-0000-0000-0000-000000000015','00000000-0000-0000-0000-000000000008'), ('00000000-0000-0000-0000-000000000016','00000000-0000-0000-0000-000000000008');",
    )?;
    let joined = read(1, None)?;
    assert_eq!(joined.reach, Some(67));
    assert_eq!(
        (
            joined.total_posts,
            joined.total_comments,
            joined.total_reactions
        ),
        (3, 3, 6)
    );
    pool.get()?
        .batch_execute("DELETE FROM social_community_members")?;
    assert_eq!(read(1, None)?.reach, first.reach);
    Ok(())
}
