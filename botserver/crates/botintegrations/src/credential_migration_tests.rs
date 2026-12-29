use super::*;

#[test]
#[ignore = "requires INTEGRATIONS_TEST_DATABASE_URL and PostgreSQL temporary tables"]
fn changed_or_deleted_source_cancels_the_import_batch() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("INTEGRATIONS_TEST_DATABASE_URL")?;
    let conn = &mut PgConnection::establish(&url)?;
    diesel::sql_query(
        "CREATE TEMP TABLE integration_connections AS
         SELECT id, org_id, branch_id, bot_id, owner_user_id, provider_slug,
                display_name, vault_path, configuration, updated_at
         FROM public.integration_connections WITH NO DATA",
    ).execute(conn)?;
    let org = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO pg_temp.integration_connections
         SELECT gen_random_uuid(), $1, gen_random_uuid(), gen_random_uuid(), gen_random_uuid(),
                'test', 'example', 'test/' || i, '{}'::jsonb, NOW() FROM generate_series(1,2) i",
    ).bind::<SqlUuid, _>(org).execute(conn)?;
    let planned = load_legacy_connections(conn, org)?;
    assert_eq!(planned.len(), 2);
    let edited = json!({"setting": "new"});
    credential_store::update_connection_configuration(conn, org, planned[1].id, &edited)?;
    let result = conn.transaction::<_, IntegrationError, _>(|conn| {
        lock_import_source(conn, &planned[0])?;
        credential_store::update_connection_configuration(
            conn, org, planned[0].id, &json!({"setting": "would roll back"}),
        )?;
        lock_import_source(conn, &planned[1])
    });
    assert!(matches!(result, Err(IntegrationError::Conflict)));
    let current = load_legacy_connections(conn, org)?;
    assert_eq!(current[0], planned[0]);
    assert_eq!(current[1].configuration, edited);
    diesel::sql_query("DELETE FROM pg_temp.integration_connections").execute(conn)?;
    assert!(matches!(lock_import_source(conn, &planned[0]), Err(IntegrationError::Conflict)));
    Ok(())
}
