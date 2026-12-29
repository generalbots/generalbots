//! Offline migration contract for the Social sample fixture.
use super::*;

const SOCIAL: &str = include_str!("../../../migrations/6.0.17-01-social/up.sql");
const BRANCHES: &str = include_str!("../../../migrations/6.5.15.1-consolidated/up.sql");
const EXTERNAL: &str = include_str!("../../../migrations/6.8.16-external-social-posts/up.sql");

#[test]
fn insert_columns_follow_social_and_branch_migrations() -> Result<(), &'static str> {
    let branch_tables = BRANCHES
        .split("tables_with_tenant_id")
        .next()
        .ok_or("branch list")?;
    assert!(BRANCHES.contains("ALTER TABLE public.%I ADD COLUMN branch_id UUID"));
    for statement in [
        COMMUNITIES,
        MEMBERS,
        POSTS,
        COMMENTS,
        REACTIONS,
        ANNOUNCEMENT,
        OUTBOX,
    ] {
        let (target, rest) = statement.trim().split_once('(').ok_or("insert")?;
        let table = target.trim().strip_prefix("INSERT INTO ").ok_or("table")?;
        let (fields, _) = rest.split_once(')').ok_or("columns")?;
        let external = table == "social_external_posts";
        let (ddl, prefix) = if external {
            (EXTERNAL, "CREATE TABLE IF NOT EXISTS ")
        } else {
            (SOCIAL, "CREATE TABLE ")
        };
        let (_, body) = ddl
            .split_once(&format!("{prefix}{table} ("))
            .ok_or("migration")?;
        let (columns, _) = body.split_once("\n);").ok_or("end of table")?;
        for field in fields.split(',').map(str::trim) {
            if field == "branch_id" {
                assert!(branch_tables.contains(&format!("'{table}'")));
            } else {
                assert!(
                    columns
                        .lines()
                        .any(|line| line.split_whitespace().next() == Some(field)),
                    "unknown column {table}.{field}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn publication_examples_are_inert_and_not_in_the_feed() {
    assert!(OUTBOX.contains("'scheduled', NOW() + INTERVAL"));
    assert!(OUTBOX.contains("'draft', NULL"));
    assert!(!OUTBOX.contains("'pending'"));
    assert!(!POSTS.contains("scheduled_at"));
    assert!(ANNOUNCEMENT.contains("FROM social_posts"));
    assert!(ANNOUNCEMENT.contains("AND is_announcement"));
}

#[test]
fn only_the_existing_primary_seat_is_required() {
    assert_eq!(
        PRIMARY_USER.to_string(),
        "70000000-0000-0000-0000-000000000010"
    );
    assert!(SCOPE.contains("u.id = $5"));
    assert!(SCOPE.contains("m.org_id = o.org_id"));
    assert!(SCOPE.contains("u.id = m.user_id"));
    for sql in [
        COMMUNITIES,
        MEMBERS,
        POSTS,
        COMMENTS,
        REACTIONS,
        ANNOUNCEMENT,
        OUTBOX,
    ] {
        assert!(sql.trim_start().starts_with("INSERT INTO social_"));
        assert!(!sql.contains("70000000-"), "bind the verified account");
    }
    assert_eq!(COMMUNITIES.matches("$4, 1, 2,").count(), 2);
    assert_eq!(MEMBERS.matches("$1, 'owner'").count(), 2);
    assert_eq!(REACTIONS.matches("$1, 'like'").count(), 2);
}
