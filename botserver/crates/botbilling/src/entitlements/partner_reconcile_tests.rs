use super::*;
use crate::partner_quota::*;
use diesel::{
    connection::SimpleConnection,
    prelude::*,
    sql_types::{Jsonb, Text, Uuid as Id},
};

#[test]
#[ignore = "requires a disposable ENTITLEMENT_TEST_DATABASE_URL"]
fn reconcile_honors_each_pinned_revision_and_retries_without_duplicates() {
    let url = std::env::var("ENTITLEMENT_TEST_DATABASE_URL").expect("disposable test database");
    let mut db = PgConnection::establish(&url).expect("connect to PostgreSQL");
    db.batch_execute("
        CREATE TEMP TABLE provider_commercial_links(provider_org_id uuid, provider_branch_id uuid,
          customer_org_id uuid,customer_branch_id uuid,metadata jsonb,entity_id uuid,link_kind text,created_at timestamp);
        CREATE TEMP TABLE organizations(org_id uuid PRIMARY KEY);
        CREATE TEMP TABLE branches(id uuid PRIMARY KEY,org_id uuid,is_active boolean,created_at timestamp);
        CREATE TEMP TABLE billing_recurring(id uuid,org_id uuid,branch_id uuid,plan_key text,
          description text,amount numeric,status text,updated_at timestamp,created_at timestamp);
        CREATE TEMP TABLE bots(id uuid,org_id uuid,is_active boolean);
        CREATE TEMP TABLE user_organizations(org_id uuid PRIMARY KEY);
        CREATE TEMP TABLE organization_invitations(org_id uuid,status text,expires_at timestamp);
        CREATE TEMP TABLE cloud_workspaces(branch_id uuid);
        CREATE TEMP TABLE generated_apps(bot_id uuid,is_active boolean);
        CREATE TEMP TABLE vibe_projects(id uuid,org_id uuid,project_type text);
        CREATE TEMP TABLE drive_files(branch_id uuid,file_type text,file_path text);
        CREATE TEMP TABLE kb_documents(bot_id uuid);
        CREATE TEMP TABLE entitlement_plan_review(org_id uuid,branch_id uuid,subscription_id uuid,
          reason text,description text,amount numeric,created_at timestamp,UNIQUE(subscription_id,reason));
        CREATE TEMP TABLE organization_entitlement_overages(id uuid,org_id uuid,branch_id uuid,
          plan_key text,resource text,used bigint,plan_limit bigint,status text,
          detected_at timestamp,updated_at timestamp,UNIQUE(org_id,resource));
    ").expect("temporary tables");
    let fx = PartnerQuotaFixture::deterministic();
    let mut second = PartnerQuotaFixture::deterministic();
    second.customer_org_id = uuid::Uuid::from_u128(0x4655_0300);
    second.customer_branch_id = uuid::Uuid::from_u128(0x4655_0301);
    for (scope, snapshot) in [
        (
            fx.contract_a_scope(),
            fixture_contract_a_snapshot(&fx).unwrap(),
        ),
        (
            second.contract_b_scope(),
            fixture_contract_b_snapshot(&second).unwrap(),
        ),
    ] {
        let org = scope.customer_org_id;
        let branch = scope.customer_branch_id.unwrap();
        diesel::sql_query(
            "WITH org AS (INSERT INTO organizations VALUES ($1)),
            branch AS (INSERT INTO branches VALUES ($2,$1,true,now())),
            bots AS (INSERT INTO bots SELECT gen_random_uuid(),$1,true FROM generate_series(1,6))
            INSERT INTO billing_recurring VALUES ($3,$1,$2,$4,NULL,0,'active',now(),now())",
        )
        .bind::<Id, _>(org)
        .bind::<Id, _>(branch)
        .bind::<Id, _>(scope.contract_id)
        .bind::<Text, _>(encode_partner_plan_key(
            snapshot.offer_id,
            snapshot.offer_revision,
        ))
        .execute(&mut db)
        .unwrap();
        diesel::sql_query(
            "INSERT INTO provider_commercial_links VALUES
            ($1,$2,$3,$4,$5,$6,'contract_quota_snapshot',now())",
        )
        .bind::<Id, _>(scope.provider_org_id)
        .bind::<Id, _>(scope.provider_branch_id)
        .bind::<Id, _>(org)
        .bind::<Id, _>(branch)
        .bind::<Jsonb, _>(serde_json::to_value(&snapshot).unwrap())
        .bind::<Id, _>(scope.contract_id)
        .execute(&mut db)
        .unwrap();
    }
    diesel::sql_query(
        "INSERT INTO vibe_projects VALUES \
         (gen_random_uuid(), $1, 'apps'), (gen_random_uuid(), $1, 'custom'), \
         (gen_random_uuid(), $1, 'Apps'), (gen_random_uuid(), $1, 'CUSTOM'), \
         (gen_random_uuid(), $1, 'apps'), (gen_random_uuid(), $1, 'custom')",
    )
    .bind::<Id, _>(fx.customer_org_id)
    .execute(&mut db)
    .unwrap();
    for _ in 0..2 {
        let report = reconcile_entitlements(&mut db).expect("reconcile");
        assert!(report.plan_reviews.is_empty());
        assert_eq!(report.overages.len(), 2);
        assert_eq!(
            report.overages.iter().find(|row| row.resource == EntitlementResource::Bots)
                .map(|row| (row.org_id, row.used, row.plan_limit)),
            Some((fx.contract_a_scope().customer_org_id, 6, Some(5)))
        );
        assert_eq!(
            report.overages.iter().find(|row| row.resource == EntitlementResource::Apps)
                .map(|row| (row.org_id, row.used, row.plan_limit)),
            Some((fx.contract_a_scope().customer_org_id, 6, Some(5)))
        );
    }
    diesel::sql_query("DELETE FROM provider_commercial_links WHERE entity_id = $1")
        .bind::<Id, _>(second.contract_b_id)
        .execute(&mut db)
        .unwrap();
    let report = reconcile_entitlements(&mut db).expect("review missing pin");
    assert_eq!(report.plan_reviews.len(), 1);
    assert_eq!(report.plan_reviews[0].reason, "unverified_partner_quota");
    assert_eq!(report.plan_reviews[0].org_id, second.customer_org_id);
    assert_eq!(report.overages.len(), 2);
    db.batch_execute("DO $$ BEGIN
        IF (SELECT count(*) FROM organization_entitlement_overages) <> 2 OR
           (SELECT count(DISTINCT resource) FROM organization_entitlement_overages) <> 2 THEN
            RAISE EXCEPTION 'expected one persisted overage per resource';
        END IF;
    END $$;").expect("no duplicate overage");
}
