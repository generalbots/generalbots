use super::{doc, now, request};
use super::super::{apply_plan, build_plans, search::Citation, ApplyOutcome, ImportMode, ScopeContext};
use diesel::{prelude::*, sql_types::{Text, Uuid as SqlUuid}};
use uuid::Uuid;

#[derive(QueryableByName)]
struct Context {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    bot_id: Uuid,
}

#[test]
#[ignore = "requires an isolated XRM_TEST_DATABASE_URL and XRM_TEST_BRANCH"]
fn archive_link_and_activity_are_searchable_once_only_inside_the_branch() {
    let url = std::env::var("XRM_TEST_DATABASE_URL").expect("test URL");
    let branch = std::env::var("XRM_TEST_BRANCH").expect("test branch").parse::<Uuid>().expect("UUID");
    let mut db = PgConnection::establish(&url).expect("test database");
    db.test_transaction::<_, diesel::result::Error, _>(|conn| {
        let context: Context = diesel::sql_query(
            "SELECT b.org_id, bot.id AS bot_id FROM branches b
             JOIN bots bot ON bot.branch_id = b.id WHERE b.id = $1 AND bot.is_active LIMIT 1",
        ).bind::<SqlUuid, _>(branch).get_result(conn)?;
        let scope = ScopeContext { branch_id: branch, tenant_org_id: context.org_id, bot_id: context.bot_id };
        let name = format!("Fixture{}", Uuid::new_v4().simple());
        let inventory = request(ImportMode::Apply, vec![
            doc(&format!("Clients/{name}/Proposals/2021/quote.pdf"), None, None),
            doc(&format!("Clients/{name}/Contracts/2021/agreement.pdf"), None, None),
            doc(&format!("Clients/{name}/Contracts/2021/private.pdf"), Some("personal"), None),
        ]);
        let (report, plans) = build_plans(branch, &inventory);
        assert_eq!(report.sensitive.len(), 1);
        assert_eq!(plans.len(), 2);
        assert!(matches!(apply_plan(conn, scope, &plans[1], "gbarchive", now())?, ApplyOutcome::Applied(_)));
        assert!(matches!(apply_plan(conn, scope, &plans[0], "gbarchive", now())?, ApplyOutcome::Applied(_)));
        assert!(matches!(apply_plan(conn, scope, &plans[0], "gbarchive", now())?, ApplyOutcome::AlreadyImported));
        for (id, query, expected) in [
            (branch, name.clone(), 2),
            (branch, format!("{name} proposal"), 1),
            (branch, format!("{name} contract"), 1),
            (Uuid::new_v4(), name.clone(), 0),
        ] {
            let results = diesel::sql_query(include_str!("search.sql"))
                .bind::<SqlUuid, _>(id)
                .bind::<Text, _>(&query)
                .load::<Citation>(conn)?;
            assert_eq!(results.len(), expected);
        }
        Ok(())
    });
}
