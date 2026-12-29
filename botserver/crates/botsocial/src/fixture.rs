//! #4775. Called after the common sample seed. No caller-supplied tenant or fallback bot.
use diesel::prelude::*;
use diesel::sql_types::{Bool, Uuid as SqlUuid};
use uuid::Uuid;

// Same identities as botsampledata::sample, without a dependency on the seed orchestrator.
const TENANT: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0001);
const ORG: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);
const BRANCH: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
const BOT: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);

const PRIMARY_USER: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

#[derive(QueryableByName)]
struct ScopeCheck {
    #[diesel(sql_type = Bool)]
    ready: bool,
}

// A one-seat sample organization has only the primary account. Verify its
// existing membership without depending on optional collaborators.
const SCOPE: &str = r#"
SELECT EXISTS (
SELECT 1
FROM organizations o
JOIN branches b ON b.org_id = o.org_id AND b.tenant_id = o.tenant_id
JOIN bots t ON t.branch_id = b.id AND t.org_id = o.org_id AND t.tenant_id = o.tenant_id
JOIN user_organizations m ON m.org_id = o.org_id
JOIN users u ON u.id = m.user_id
WHERE o.tenant_id = $1 AND o.org_id = $2 AND b.id = $3 AND t.id = $4
  AND b.is_active AND t.is_active
  AND u.id = $5
) AS ready
"#;

/// Returns None for missing sample identities, Some(0) on repeat boots, or
/// the number of inserted rows. A transaction makes the community pair the
/// seed marker, so restarting preserves subsequent edits and unlikes.
pub fn seed_sample_social(conn: &mut PgConnection) -> QueryResult<Option<usize>> {
    conn.transaction(|conn| {
        let check = diesel::sql_query(SCOPE)
            .bind::<SqlUuid, _>(TENANT)
            .bind::<SqlUuid, _>(ORG)
            .bind::<SqlUuid, _>(BRANCH)
            .bind::<SqlUuid, _>(BOT)
            .bind::<SqlUuid, _>(PRIMARY_USER)
            .get_result::<ScopeCheck>(conn)?;
        if !check.ready {
            return Ok(None);
        }

        let mut rows = scoped_insert(conn, COMMUNITIES)?;
        match rows {
            0 => return Ok(Some(0)),
            2 => {}
            // Never attach children to a preexisting or out-of-scope parent.
            _ => return Err(diesel::result::Error::RollbackTransaction),
        }
        rows += diesel::sql_query(MEMBERS)
            .bind::<SqlUuid, _>(PRIMARY_USER)
            .execute(conn)?;
        rows += scoped_insert(conn, POSTS)?;
        rows += diesel::sql_query(COMMENTS)
            .bind::<SqlUuid, _>(PRIMARY_USER)
            .execute(conn)?;
        rows += diesel::sql_query(REACTIONS)
            .bind::<SqlUuid, _>(PRIMARY_USER)
            .execute(conn)?;
        rows += scoped_insert(conn, ANNOUNCEMENT)?;
        rows += diesel::sql_query(OUTBOX)
            .bind::<SqlUuid, _>(BOT)
            .bind::<SqlUuid, _>(PRIMARY_USER)
            .execute(conn)?;
        Ok(Some(rows))
    })
}

fn scoped_insert(conn: &mut PgConnection, sql: &'static str) -> QueryResult<usize> {
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(ORG)
        .bind::<SqlUuid, _>(BRANCH)
        .bind::<SqlUuid, _>(BOT)
        .bind::<SqlUuid, _>(PRIMARY_USER)
        .execute(conn)
}

const COMMUNITIES: &str = r#"
INSERT INTO social_communities
 (id, org_id, branch_id, bot_id, name, slug, description, visibility, join_policy,
  owner_id, member_count, post_count, is_official, is_featured, settings, created_at, updated_at)
VALUES
 ('74775000-0000-4000-8000-000000000001', $1, $2, $3,
  'Launch team', 'sample-launch-team', 'Release notes and rehearsal plans.', 'organization', 'open',
  $4, 1, 2, true, true, '{}', NOW() - INTERVAL '7 days', NOW()),
 ('74775000-0000-4000-8000-000000000002', $1, $2, $3,
  'Design exchange', 'sample-design-exchange', 'Share a prototype or ask for a review.', 'public', 'open',
  $4, 1, 2, false, true, '{}', NOW() - INTERVAL '7 days', NOW())
ON CONFLICT (id) DO NOTHING
"#;

// Both communities have one real owner and one corresponding membership.
const MEMBERS: &str = r#"
INSERT INTO social_community_members
 (id, community_id, user_id, role, notifications_enabled, joined_at)
VALUES
 ('74775000-0000-4000-8000-000000000011', '74775000-0000-4000-8000-000000000001',
  $1, 'owner', true, NOW() - INTERVAL '7 days'),
 ('74775000-0000-4000-8000-000000000014', '74775000-0000-4000-8000-000000000002',
  $1, 'owner', true, NOW() - INTERVAL '7 days')
"#;

const POSTS: &str = r#"
INSERT INTO social_posts
 (id, org_id, branch_id, bot_id, community_id, author_id, content, content_type, attachments,
  mentions, hashtags, visibility, is_announcement, is_pinned, reaction_counts, comment_count,
  share_count, view_count, created_at, updated_at)
VALUES
 ('74775000-0000-4000-8000-000000000021', $1, $2, $3, '74775000-0000-4000-8000-000000000001',
  $4, 'Friday launch rehearsal starts at 10:00 UTC. Bring your checklist. #launch',
  'text', '[]', '[]', '{launch}', 'organization', true, true, '{"like":1}', 2, 0, 12,
  NOW() - INTERVAL '4 hours', NOW() - INTERVAL '4 hours'),
 ('74775000-0000-4000-8000-000000000022', $1, $2, $3, '74775000-0000-4000-8000-000000000001',
  $4, 'The signup walkthrough is ready for rehearsal. Who can review it? #launch',
  'text', '[]', '[]', '{launch}', 'community', false, false, '{"like":1}', 1, 0, 5,
  NOW() - INTERVAL '3 hours', NOW() - INTERVAL '3 hours'),
 ('74775000-0000-4000-8000-000000000023', $1, $2, $3, '74775000-0000-4000-8000-000000000002',
  $4, 'Join our next critique to test the new navigation with a keyboard. #design',
  'text', '[]', '[]', '{design}', 'public', false, false, '{}', 0, 0, 8,
  NOW() - INTERVAL '2 hours', NOW() - INTERVAL '2 hours'),
 ('74775000-0000-4000-8000-000000000024', $1, $2, $3, '74775000-0000-4000-8000-000000000002',
  $4, 'Reviewers, please record the first control that loses focus. #design',
  'text', '[]', '[]', '{design}', 'community', false, false, '{}', 0, 0, 2,
  NOW() - INTERVAL '1 hour', NOW() - INTERVAL '1 hour')
"#;

const COMMENTS: &str = r#"
INSERT INTO social_comments
 (id, post_id, author_id, content, mentions, reaction_counts, reply_count, created_at, updated_at)
VALUES
 ('74775000-0000-4000-8000-000000000031', '74775000-0000-4000-8000-000000000021',
  $1, 'The agenda now includes ten minutes for questions.', '[]', '{}', 0,
  NOW() - INTERVAL '190 minutes', NOW() - INTERVAL '190 minutes'),
 ('74775000-0000-4000-8000-000000000032', '74775000-0000-4000-8000-000000000021',
  $1, 'I will bring the signup checklist.', '[]', '{}', 0,
  NOW() - INTERVAL '185 minutes', NOW() - INTERVAL '185 minutes'),
 ('74775000-0000-4000-8000-000000000033', '74775000-0000-4000-8000-000000000022',
  $1, 'Update: the mobile steps now include the confirmation screen.', '[]', '{}', 0,
  NOW() - INTERVAL '45 minutes', NOW() - INTERVAL '45 minutes')
"#;

const REACTIONS: &str = r#"
INSERT INTO social_reactions (id, post_id, user_id, reaction_type, created_at)
VALUES
 ('74775000-0000-4000-8000-000000000041', '74775000-0000-4000-8000-000000000021',
  $1, 'like', NOW() - INTERVAL '200 minutes'),
 ('74775000-0000-4000-8000-000000000043', '74775000-0000-4000-8000-000000000022',
  $1, 'like', NOW() - INTERVAL '50 minutes')
"#;

// The suite reads the flagged post. The announcement record uses its same ID.
const ANNOUNCEMENT: &str = r#"
INSERT INTO social_announcements
 (id, org_id, branch_id, bot_id, author_id, title, content, priority, target_audience,
  is_pinned, requires_acknowledgment, acknowledged_by, starts_at)
SELECT id, org_id, branch_id, bot_id, author_id, 'Friday launch rehearsal', content,
       'normal', '{}', is_pinned, false, '[]', created_at
FROM social_posts
WHERE id = '74775000-0000-4000-8000-000000000021'
  AND org_id = $1 AND branch_id = $2 AND bot_id = $3 AND author_id = $4 AND is_announcement
"#;

// 6.8.16 stores only bot/user scope. The checked bot belongs to the sample branch.
// Never use 'pending': the provider worker claims that state for real delivery.
const OUTBOX: &str = r#"
INSERT INTO social_external_posts (id, bot_id, user_id, platform, content, status, scheduled_at)
VALUES
 ('74775000-0000-4000-8000-000000000051', $1, $2,
  'sample', 'Registration opens next week for the design critique.', 'scheduled', NOW() + INTERVAL '7 days'),
 ('74775000-0000-4000-8000-000000000052', $1, $2,
  'sample', 'Add the confirmed speaker list before sharing the launch recap.', 'draft', NULL)
"#;

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
