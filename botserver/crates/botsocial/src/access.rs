use super::*;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::pg::Pg;
use diesel::sql_types::{Nullable, Uuid as SqlUuid};

#[derive(QueryableByName)]
struct WorkspaceBot {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
}

// Opaque sessions may omit the current bot. Only a missing selection permits
// choosing another bot, and both bot and branch must belong to the principal's org.
const WORKSPACE_BOT_SQL: &str = "
    SELECT b.id, b.branch_id
    FROM bots b
    JOIN branches br ON br.id = b.branch_id AND br.org_id = b.org_id
    WHERE b.org_id = $1 AND b.is_active AND br.is_active
      AND ($2::uuid IS NULL OR b.id = $2)
    ORDER BY b.is_default_for_branch DESC NULLS LAST, b.created_at ASC, b.id ASC
    LIMIT 1";

impl From<diesel::result::Error> for SocialError {
    fn from(error: diesel::result::Error) -> Self {
        match error {
            diesel::result::Error::NotFound => Self::NotFound("social resource".into()),
            _ => Self::Database(error.to_string()),
        }
    }
}

pub(super) struct Access {
    pub org: Uuid,
    pub bot: Uuid,
    pub branch: Uuid,
    pub user: Uuid,
    pub memberships: Vec<Uuid>,
}

impl Access {
    pub fn resolve(conn: &mut PgConnection, user: &AuthenticatedUser) -> Result<Self, SocialError> {
        let org = user
            .organization_id
            .filter(|id| !id.is_nil() && !user.user_id.is_nil())
            .ok_or_else(|| SocialError::Unauthorized("Sign in required".into()))?;
        let WorkspaceBot {
            id: bot,
            branch_id: branch,
        } = diesel::sql_query(WORKSPACE_BOT_SQL)
            .bind::<SqlUuid, _>(org)
            .bind::<Nullable<SqlUuid>, _>(user.current_bot_id)
            .get_result::<WorkspaceBot>(conn)
            .optional()?
            .filter(|row| !row.id.is_nil() && !row.branch_id.is_nil())
            .ok_or(SocialError::Forbidden)?;
        let memberships = social_community_members::table
            .filter(social_community_members::user_id.eq(user.user_id))
            .select(social_community_members::community_id)
            .load(conn)?;
        Ok(Self {
            org,
            bot,
            branch,
            user: user.user_id,
            memberships,
        })
    }

    pub fn communities(&self) -> social_communities::BoxedQuery<'_, Pg> {
        use social_communities as c;
        c::table
            .filter(c::org_id.eq(self.org))
            .filter(c::bot_id.eq(self.bot))
            .filter(c::branch_id.eq(self.branch))
            .filter(c::archived_at.is_null())
            .filter(
                c::visibility
                    .eq_any(["public", "organization"])
                    .or(c::owner_id.eq(self.user))
                    .or(c::id.eq_any(&self.memberships)),
            )
            .into_boxed()
    }

    pub fn posts(
        &self,
        conn: &mut PgConnection,
    ) -> Result<social_posts::BoxedQuery<'_, Pg>, SocialError> {
        use social_posts as p;
        let visible = self
            .communities()
            .select(social_communities::id)
            .load::<Uuid>(conn)?;
        Ok(p::table
            .filter(p::org_id.eq(self.org))
            .filter(p::bot_id.eq(self.bot))
            .filter(p::branch_id.eq(self.branch))
            .filter(p::deleted_at.is_null())
            .filter(
                p::community_id
                    .is_null()
                    .or(p::community_id.eq_any(visible)),
            )
            .filter(
                p::visibility
                    .eq_any(["public", "organization"])
                    .or(p::visibility
                        .eq("community")
                        .and(p::community_id.eq_any(&self.memberships))),
            )
            .into_boxed())
    }

    pub fn check_post(&self, conn: &mut PgConnection, id: Uuid) -> Result<(), SocialError> {
        self.posts(conn)?
            .filter(social_posts::id.eq(id))
            .select(social_posts::id)
            .first::<Uuid>(conn)?;
        Ok(())
    }

    pub fn lock_community(
        &self,
        conn: &mut PgConnection,
        id: Uuid,
    ) -> Result<DbCommunity, SocialError> {
        use social_communities as c;
        c::table
            .find(id)
            .filter(c::org_id.eq(self.org))
            .filter(c::bot_id.eq(self.bot))
            .filter(c::branch_id.eq(self.branch))
            .select(c::id)
            .for_update()
            .first::<Uuid>(conn)?;
        Ok(self.communities().filter(c::id.eq(id)).first(conn)?)
    }

    pub fn lock_post(&self, conn: &mut PgConnection, id: Uuid) -> Result<(), SocialError> {
        social_posts::table
            .find(id)
            .filter(social_posts::org_id.eq(self.org))
            .filter(social_posts::bot_id.eq(self.bot))
            .filter(social_posts::branch_id.eq(self.branch))
            .select(social_posts::id)
            .for_update()
            .first::<Uuid>(conn)?;
        self.check_post(conn, id)
    }
}

// Shared by the handler tests. The global default (99) belongs to org 3.
// Org 1 has an older non-default bot, a preferred bot and invalid selections.
#[cfg(test)]
pub(super) const TEST_WORKSPACE: &str = "
    CREATE TEMP TABLE branches (id uuid PRIMARY KEY, org_id uuid, is_active boolean);
    CREATE TEMP TABLE bots (id uuid PRIMARY KEY, org_id uuid, branch_id uuid,
        is_active boolean, is_default_for_branch boolean, created_at timestamptz);
    CREATE TEMP TABLE social_community_members (community_id uuid, user_id uuid);
    INSERT INTO branches VALUES
        ('00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-000000000001', true), ('00000000-0000-0000-0000-00000000000b', '00000000-0000-0000-0000-000000000001', false), ('00000000-0000-0000-0000-00000000001e', '00000000-0000-0000-0000-000000000003', true);
    INSERT INTO bots VALUES
        ('00000000-0000-0000-0000-000000000063', '00000000-0000-0000-0000-000000000003', '00000000-0000-0000-0000-00000000001e', true, true, '2020-01-01'),
        ('00000000-0000-0000-0000-000000000004', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-00000000000a', true, false, '2021-01-01'),
        ('00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-00000000000a', true, true, '2022-01-01'),
        ('00000000-0000-0000-0000-000000000005', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-00000000000a', false, true, '2020-01-01'),
        ('00000000-0000-0000-0000-000000000006', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-00000000000b', true, true, '2020-01-01'),
        ('00000000-0000-0000-0000-000000000007', '00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-00000000001e', true, true, '2020-01-01');";
