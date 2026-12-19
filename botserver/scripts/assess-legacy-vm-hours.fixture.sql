-- #4469 — deterministic fixture for the legacy VM-hour assessment artifact.
-- Disposable test data only (no historical or customer rows): CI seeds this
-- into a throwaway PostgreSQL service, runs assess-legacy-vm-hours.sql in a
-- read-only transaction and compares the emitted lines with the expected
-- reconciliation output next to this file.
DROP TABLE IF EXISTS metering_usage;
CREATE TABLE metering_usage (
    id UUID PRIMARY KEY,
    org_id UUID NOT NULL,
    project_id UUID,
    env VARCHAR(16) NOT NULL,
    meter VARCHAR(32) NOT NULL,
    amount DOUBLE PRECISION NOT NULL,
    period_start TIMESTAMPTZ NOT NULL,
    period_end TIMESTAMPTZ NOT NULL,
    vm_instance_id UUID
);

INSERT INTO metering_usage
    (id, org_id, project_id, env, meter, amount, period_start, period_end, vm_instance_id)
VALUES
    ('00000000-0000-0000-0000-000000000001',
     '11111111-1111-1111-1111-111111111111',
     '22222222-2222-2222-2222-222222222222',
     'production', 'vm_hours', 1.0,
     '2026-01-01T00:00:00Z', '2026-01-01T01:00:00Z', NULL),
    ('00000000-0000-0000-0000-000000000002',
     '11111111-1111-1111-1111-111111111111',
     '22222222-2222-2222-2222-222222222222',
     'production', 'vm_hours', 2.5,
     '2026-01-01T01:00:00Z', '2026-01-01T03:30:00Z', NULL),
    ('00000000-0000-0000-0000-000000000003',
     '11111111-1111-1111-1111-111111111111',
     '22222222-2222-2222-2222-222222222222',
     'production', 'vm_hours', 0.5,
     '2026-01-01T04:00:00Z', '2026-01-01T04:30:00Z',
     '33333333-3333-3333-3333-333333333333'),
    ('00000000-0000-0000-0000-000000000004',
     '11111111-1111-1111-1111-111111111111',
     '22222222-2222-2222-2222-222222222222',
     'production', 'vm_hours', 1.0,
     '2026-01-01T04:30:00Z', '2026-01-01T05:30:00Z',
     '33333333-3333-3333-3333-333333333333'),
    ('00000000-0000-0000-0000-000000000005',
     '11111111-1111-1111-1111-111111111111',
     '22222222-2222-2222-2222-222222222222',
     'production', 'build_minutes', 9.0,
     '2026-01-01T00:00:00Z', '2026-01-01T00:09:00Z', NULL);
