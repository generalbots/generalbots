-- Bind a ledger database to its approved export projections. Invoke through
-- psql with export_schema, export_headers, export_records, ledger_side and
-- publisher_role set for this deployment. Credentials come from libpq.
\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('gb_rollback.export_schema', :'export_schema', true) AS export_schema,
       set_config('gb_rollback.export_headers', :'export_headers', true) AS export_headers,
       set_config('gb_rollback.export_records', :'export_records', true) AS export_records,
       set_config('gb_rollback.ledger_side', :'ledger_side', true) AS ledger_side,
       set_config('gb_rollback.publisher_role', :'publisher_role', true) AS publisher_role
\gset

DO $bind$
DECLARE
    source_schema text := current_setting('gb_rollback.export_schema');
    header_name text := current_setting('gb_rollback.export_headers');
    record_name text := current_setting('gb_rollback.export_records');
    bound_side text := current_setting('gb_rollback.ledger_side');
    publisher text := current_setting('gb_rollback.publisher_role');
    header_id regclass := to_regclass(format('%I.%I', source_schema, header_name));
    record_id regclass := to_regclass(format('%I.%I', source_schema, record_name));
BEGIN
    IF bound_side NOT IN ('source', 'destination') THEN
        RAISE EXCEPTION 'The rollback ledger side must be source or destination';
    END IF;
    IF source_schema IN ('public', 'gb_rollback_ledger', 'information_schema')
       OR source_schema LIKE 'pg\_%' ESCAPE '\' THEN
        RAISE EXCEPTION 'The approved export projections require a dedicated schema';
    END IF;
    IF header_id IS NULL OR record_id IS NULL OR header_id = record_id
       OR (SELECT count(*) FROM pg_catalog.pg_class
           WHERE oid IN (header_id, record_id) AND relkind IN ('v', 'm')) <> 2 THEN
        RAISE EXCEPTION 'Two approved export views are required';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = publisher) THEN
        RAISE EXCEPTION 'The rollback publisher role is missing';
    END IF;

    EXECUTE format(
        'CREATE OR REPLACE VIEW public.gb_migration_rollback_export_headers
         WITH (security_barrier = true) AS
         SELECT job_id::uuid AS job_id, org_id::uuid AS org_id, branch_id::uuid AS branch_id,
                capture_id::uuid AS capture_id, side::text AS side, surface::text AS surface,
                captured_at::timestamptz AS captured_at, expected_rows::bigint AS expected_rows,
                complete::boolean AS complete
         FROM %I.%I WHERE side = %L',
        source_schema, header_name, bound_side
    );
    EXECUTE format(
        'CREATE OR REPLACE VIEW public.gb_migration_rollback_export_records
         WITH (security_barrier = true) AS
         SELECT job_id::uuid AS job_id, org_id::uuid AS org_id, branch_id::uuid AS branch_id,
                capture_id::uuid AS capture_id, side::text AS side, surface::text AS surface,
                record_key::text AS record_key, digest::text AS digest
         FROM %I.%I WHERE side = %L',
        source_schema, record_name, bound_side
    );
    EXECUTE format(
        'CREATE OR REPLACE VIEW public.gb_migration_rollback_export_binding AS SELECT %L::text AS side',
        bound_side
    );

    REVOKE ALL ON public.gb_migration_rollback_export_headers,
                  public.gb_migration_rollback_export_records,
                  public.gb_migration_rollback_export_binding FROM PUBLIC;
    EXECUTE format(
        'GRANT SELECT ON public.gb_migration_rollback_export_headers,
                         public.gb_migration_rollback_export_records,
                         public.gb_migration_rollback_export_binding TO %I',
        publisher
    );
END
$bind$;
COMMIT;
