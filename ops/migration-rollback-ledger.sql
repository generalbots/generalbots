-- Install independently in the source export and destination ledger databases.
-- The installer owns the relations. Grant readers SELECT on the public views
-- and publishers USAGE and INSERT on the private schema and tables.
BEGIN;

CREATE SCHEMA gb_rollback_ledger;
REVOKE ALL ON SCHEMA gb_rollback_ledger FROM PUBLIC;

CREATE TABLE gb_rollback_ledger.observations (
    observation_id uuid PRIMARY KEY,
    job_id uuid NOT NULL,
    org_id uuid NOT NULL,
    branch_id uuid NOT NULL,
    cutover_at timestamptz NOT NULL,
    cutover_revision text NOT NULL CHECK (length(cutover_revision) BETWEEN 1 AND 128),
    observed_at timestamptz NOT NULL CHECK (observed_at >= cutover_at)
);

CREATE INDEX rollback_observations_scope_latest
    ON gb_rollback_ledger.observations (
        job_id, org_id, branch_id, cutover_at, cutover_revision,
        observed_at DESC, observation_id DESC
    );

CREATE TABLE gb_rollback_ledger.surfaces (
    observation_id uuid NOT NULL REFERENCES gb_rollback_ledger.observations (observation_id),
    surface text NOT NULL CHECK (surface IN (
        'mail', 'identity', 'calendar', 'contacts', 'files', 'bots', 'knowledge', 'settings'
    )),
    expected_rows bigint NOT NULL CHECK (expected_rows BETWEEN 0 AND 100000),
    complete boolean NOT NULL,
    PRIMARY KEY (observation_id, surface)
);

CREATE TABLE gb_rollback_ledger.versions (
    observation_id uuid NOT NULL,
    surface text NOT NULL,
    record_key text NOT NULL CHECK (record_key ~ '^[0-9a-f]{64}$'),
    baseline_digest text CHECK (baseline_digest ~ '^[0-9a-f]{64}$'),
    current_digest text CHECK (current_digest ~ '^[0-9a-f]{64}$'),
    CHECK (baseline_digest IS NOT NULL OR current_digest IS NOT NULL),
    PRIMARY KEY (observation_id, surface, record_key),
    FOREIGN KEY (observation_id, surface)
        REFERENCES gb_rollback_ledger.surfaces (observation_id, surface)
);

CREATE VIEW public.gb_migration_rollback_snapshots AS
SELECT o.job_id, o.org_id, o.branch_id, o.cutover_at, o.cutover_revision,
       o.observation_id, o.observed_at, s.surface, s.expected_rows, s.complete
FROM gb_rollback_ledger.observations o
JOIN gb_rollback_ledger.surfaces s USING (observation_id);

CREATE VIEW public.gb_migration_rollback_versions AS
SELECT o.job_id, o.org_id, o.branch_id, o.cutover_at, o.cutover_revision,
       o.observation_id, v.surface, v.record_key, v.baseline_digest, v.current_digest
FROM gb_rollback_ledger.observations o
JOIN gb_rollback_ledger.versions v USING (observation_id);

REVOKE ALL ON public.gb_migration_rollback_snapshots,
              public.gb_migration_rollback_versions FROM PUBLIC;
COMMIT;
