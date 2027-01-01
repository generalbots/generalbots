use super::*;
use crate::repository::{insert, NewConnectionInsert};
use diesel::connection::SimpleConnection;

#[test]
#[ignore = "requires INTEGRATIONS_TEST_DATABASE_URL and PostgreSQL temporary tables"]
fn link_and_delete_preserve_references_in_both_orders() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("INTEGRATIONS_TEST_DATABASE_URL")?;
    let conn = &mut PgConnection::establish(&url)?;
    conn.batch_execute(
        "CREATE TEMP TABLE vault_items(id uuid PRIMARY KEY, org_id uuid NOT NULL);
         CREATE TEMP TABLE integration_connections(
             id uuid PRIMARY KEY, org_id uuid, branch_id uuid, bot_id uuid,
             owner_user_id uuid, provider_slug text, display_name text, auth_kind text,
             status text, vault_path text, granted_scopes jsonb, visibility text,
             configuration jsonb, expires_at timestamptz
         );",
    )?;
    let scope = ConnectionScope {
        user_id: Uuid::new_v4(),
        org_id: Uuid::new_v4(),
        branch_id: Uuid::new_v4(),
        bot_id: Uuid::new_v4(),
    };
    let id = Uuid::new_v4();
    diesel::sql_query("INSERT INTO vault_items VALUES ($1, $2)")
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .execute(conn)?;
    let config = json!({"vault_ref": vault_ref_for_item(id)});
    let link = NewConnectionInsert {
        connection_id: Uuid::new_v4(),
        provider_slug: "local",
        display_name: "Test",
        auth_kind: "api_key",
        vault_path: "",
        granted_scopes: &json!([]),
        configuration: &config,
        visibility: "private",
        expires_at: None,
    };
    let foreign = ConnectionScope { org_id: Uuid::new_v4(), ..scope.clone() };
    assert!(matches!(insert(conn, &foreign, &link), Err(IntegrationError::NotFound)));
    insert(conn, &scope, &link)?;
    assert_eq!(delete_unreferenced_item(conn, scope.org_id, id)?, ItemDeletion::InUse(1));
    diesel::sql_query("DELETE FROM pg_temp.integration_connections").execute(conn)?;
    assert_eq!(delete_unreferenced_item(conn, scope.org_id, id)?, ItemDeletion::Deleted);
    assert!(matches!(insert(conn, &scope, &link), Err(IntegrationError::NotFound)));
    assert_eq!(count_references(conn, scope.org_id, id)?, 0);
    assert!(matches!(
        update_connection_configuration(conn, scope.org_id, link.connection_id, &config),
        Err(IntegrationError::NotFound)
    ));
    insert(conn, &scope, &NewConnectionInsert { configuration: &json!({}), ..link })?;
    Ok(())
}
