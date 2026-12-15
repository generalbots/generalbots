#!/usr/bin/env python3
"""Publish a matched pair of scoped rollback observations from PostgreSQL exports."""

import argparse
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from uuid import UUID


MAX_ROWS = 100_000
SURFACES = frozenset(("mail", "identity", "calendar", "contacts", "files",
                      "bots", "knowledge", "settings"))
DIGEST = re.compile(r"[0-9a-f]{64}")
SERVICE = re.compile(r"[a-zA-Z0-9_.-]{1,80}")
EXPORT_SQL = """
BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '20s';
SET LOCAL lock_timeout = '2s';
WITH headers AS (
    SELECT capture_id, surface, captured_at, expected_rows, complete
    FROM public.gb_migration_rollback_export_headers
    WHERE job_id = :'job_id'::uuid AND org_id = :'org_id'::uuid
      AND branch_id = :'branch_id'::uuid AND side = :'side'
      AND capture_id IN (:'baseline_id'::uuid, :'observation_id'::uuid)
    LIMIT 17
), records AS (
    SELECT capture_id, surface, record_key, digest
    FROM public.gb_migration_rollback_export_records
    WHERE job_id = :'job_id'::uuid AND org_id = :'org_id'::uuid
      AND branch_id = :'branch_id'::uuid AND side = :'side'
      AND capture_id IN (:'baseline_id'::uuid, :'observation_id'::uuid)
    LIMIT 200001
)
SELECT json_build_object(
    'side', (SELECT side FROM public.gb_migration_rollback_export_binding),
    'headers', COALESCE((SELECT json_agg(headers) FROM headers), '[]'::json),
    'records', COALESCE((SELECT json_agg(records) FROM records), '[]'::json)
);
COMMIT;
"""

PUBLISH_SQL = r"""
BEGIN;
SET LOCAL statement_timeout = '25s';
SET LOCAL lock_timeout = '2s';
CREATE TEMP TABLE submitted_rollback_observation (payload jsonb) ON COMMIT DROP;
INSERT INTO submitted_rollback_observation VALUES (PAYLOAD);

WITH published AS (
    INSERT INTO gb_rollback_ledger.observations (
        observation_id, job_id, org_id, branch_id, cutover_at, cutover_revision, observed_at
    )
    SELECT (payload->>'observation_id')::uuid, (payload->>'job_id')::uuid,
           (payload->>'org_id')::uuid, (payload->>'branch_id')::uuid,
           (payload->>'cutover_at')::timestamptz, payload->>'cutover_revision',
           (payload->>'observed_at')::timestamptz
    FROM submitted_rollback_observation
    ON CONFLICT (observation_id) DO NOTHING
    RETURNING observation_id
)
SELECT EXISTS (SELECT 1 FROM published) AS inserted
\gset
\if :inserted
    INSERT INTO gb_rollback_ledger.surfaces (observation_id, surface, expected_rows, complete)
    SELECT (p.payload->>'observation_id')::uuid, s.surface, s.expected_rows, true
    FROM submitted_rollback_observation p
    CROSS JOIN LATERAL jsonb_to_recordset(p.payload->'surfaces') AS s(surface text, expected_rows bigint);

    INSERT INTO gb_rollback_ledger.versions (
        observation_id, surface, record_key, baseline_digest, current_digest
    )
    SELECT (p.payload->>'observation_id')::uuid, v.surface, v.record_key, v.baseline_digest, v.current_digest
    FROM submitted_rollback_observation p
    CROSS JOIN LATERAL jsonb_to_recordset(p.payload->'versions') AS v(
        surface text, record_key text, baseline_digest text, current_digest text
    );
\endif

-- A retry can complete a one-sided publication. An observation ID may never
-- be reused with changed scope, counts or record versions.
WITH submitted AS (SELECT payload AS p FROM submitted_rollback_observation)
SELECT (
    EXISTS (
        SELECT 1 FROM gb_rollback_ledger.observations o
        WHERE o.observation_id=(p->>'observation_id')::uuid AND o.job_id=(p->>'job_id')::uuid
          AND o.org_id=(p->>'org_id')::uuid AND o.branch_id=(p->>'branch_id')::uuid
          AND o.cutover_at=(p->>'cutover_at')::timestamptz AND o.cutover_revision=p->>'cutover_revision'
          AND o.observed_at=(p->>'observed_at')::timestamptz
    )
    AND p->'surfaces' = COALESCE((
        SELECT jsonb_agg(jsonb_build_object('surface', s.surface, 'expected_rows', s.expected_rows)
                         ORDER BY s.surface COLLATE "C")
        FROM gb_rollback_ledger.surfaces s
        WHERE s.observation_id=(p->>'observation_id')::uuid AND s.complete
    ), '[]'::jsonb)
    AND (SELECT count(*) FROM gb_rollback_ledger.surfaces s
         WHERE s.observation_id=(p->>'observation_id')::uuid) = jsonb_array_length(p->'surfaces')
    AND p->'versions' = COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'surface', v.surface, 'record_key', v.record_key,
            'baseline_digest', v.baseline_digest, 'current_digest', v.current_digest)
            ORDER BY v.surface COLLATE "C", v.record_key COLLATE "C")
        FROM gb_rollback_ledger.versions v WHERE v.observation_id=(p->>'observation_id')::uuid
    ), '[]'::jsonb)
) AS matches FROM submitted
\gset
\if :matches
    COMMIT;
\else
    ROLLBACK;
    SELECT 1 / 0;
\endif
"""


class PublicationError(Exception):
    """A sanitized operator error without connection strings or export rows."""


def utc(value):
    parsed = datetime.fromisoformat(value)
    if parsed.tzinfo is None:
        raise ValueError("timezone required")
    return parsed.astimezone(timezone.utc)


def valid_digest(value):
    return isinstance(value, str) and DIGEST.fullmatch(value) is not None


def scoped_job(path):
    job = json.loads(path.read_text(encoding="utf-8"))
    for field in ("job_id", "org_id", "branch_id", "baseline_id", "observation_id"):
        value = UUID(job[field])
        if not value.int:
            raise ValueError("nil UUID")
        job[field] = str(value)
    if job["baseline_id"] == job["observation_id"]:
        raise ValueError("the baseline and current capture must differ")
    revision = job["cutover_revision"]
    if not isinstance(revision, str) or not 1 <= len(revision) <= 128 or not revision.isascii():
        raise ValueError("invalid cutover revision")
    surfaces = job["surfaces"]
    if not isinstance(surfaces, list) or not surfaces or len(surfaces) != len(set(surfaces)):
        raise ValueError("invalid surface list")
    if not set(surfaces) <= SURFACES:
        raise ValueError("unknown surface")
    job["cutover_at"] = utc(job["cutover_at"]).isoformat()
    return job


def psql(service, sql, variables=()):
    environment = dict(os.environ, PGSERVICE=service, PGCONNECT_TIMEOUT="5", PGCLIENTENCODING="UTF8")
    command = ["psql", "--no-psqlrc", "--no-password", "--quiet", "--tuples-only",
               "--no-align", "--set=ON_ERROR_STOP=1"]
    for name, value in variables:
        command.extend(("--set", f"{name}={value}"))
    response = subprocess.run(command, input=sql, text=True, env=environment,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                              timeout=75, check=False)
    if response.returncode:
        raise PublicationError("PostgreSQL export or publication rejected")
    return response.stdout


def prepare_versions(job, exported):
    baseline = job["baseline_id"]
    current = job["observation_id"]
    scope = {(capture, surface) for capture in (baseline, current) for surface in job["surfaces"]}
    counts = {}
    timestamps = {}
    for header in exported["headers"]:
        capture = header["capture_id"]
        key = (capture, header["surface"])
        count = header["expected_rows"]
        at = utc(header["captured_at"])
        if (key not in scope or key in counts or header["complete"] is not True
                or type(count) is not int or not 0 <= count <= MAX_ROWS
                or timestamps.setdefault(capture, at) != at):
            raise PublicationError("invalid or incomplete export headers")
        counts[key] = count
    if counts.keys() != scope or any(
        sum(counts[capture, surface] for surface in job["surfaces"]) > MAX_ROWS
        for capture in (baseline, current)
    ):
        raise PublicationError("export scope is incomplete or exceeds the record budget")

    cutover_at = utc(job["cutover_at"])
    now = datetime.now(timezone.utc)
    if not timestamps[baseline] <= cutover_at <= timestamps[current] <= now:
        raise PublicationError("capture timestamps do not bracket cutover")
    if now - timestamps[current] >= timedelta(minutes=5):
        raise PublicationError("current capture has expired")

    snapshots = {key: {} for key in scope}
    for record in exported["records"]:
        key = (record["capture_id"], record["surface"])
        record_key, digest = record["record_key"], record["digest"]
        if (key not in scope or not valid_digest(record_key) or not valid_digest(digest)
                or record_key in snapshots[key] or len(snapshots[key]) >= counts[key]):
            raise PublicationError("unexpected, duplicate or invalid export record")
        snapshots[key][record_key] = digest
    if any(len(snapshots[key]) != counts[key] for key in scope):
        raise PublicationError("exports do not match the independently reported record counts")

    surfaces, versions = [], []
    for surface in sorted(job["surfaces"]):
        old = snapshots[baseline, surface]
        new = snapshots[current, surface]
        keys = old.keys() | new.keys()
        if len(versions) + len(keys) > MAX_ROWS:
            raise PublicationError("observation exceeds the record budget")
        surfaces.append({"surface": surface, "expected_rows": len(keys)})
        versions.extend({"surface": surface, "record_key": key,
                         "baseline_digest": old.get(key), "current_digest": new.get(key)}
                        for key in sorted(keys))
    return {
        **{name: job[name] for name in ("job_id", "org_id", "branch_id", "observation_id",
                                        "cutover_at", "cutover_revision")},
        "observed_at": timestamps[current].isoformat(),
        "surfaces": surfaces,
        "versions": versions,
    }, timestamps[baseline]


def read_side(service, side, job):
    names = ("job_id", "org_id", "branch_id", "baseline_id", "observation_id")
    variables = [(name, job[name]) for name in names] + [("side", side)]
    exported = json.loads(psql(service, EXPORT_SQL, variables))
    if exported.get("side") != side:
        raise PublicationError("PostgreSQL service is bound to the wrong ledger side")
    return prepare_versions(job, exported)


def publish_side(service, payload):
    # Only hex enters the SQL literal. Raw provider data never reaches the publisher.
    encoded = json.dumps(payload, ensure_ascii=True, separators=(",", ":")).encode().hex()
    sql = PUBLISH_SQL.replace("PAYLOAD", f"convert_from(decode('{encoded}', 'hex'), 'UTF8')::jsonb", 1)
    psql(service, sql)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scope", type=Path, help="approved cutover and capture scope JSON")
    parser.add_argument("--source-service", required=True, help="source export ledger libpq service")
    parser.add_argument("--destination-service", required=True, help="destination ledger libpq service")
    args = parser.parse_args()
    services = (args.source_service, args.destination_service)
    if services[0] == services[1] or not all(SERVICE.fullmatch(name) for name in services):
        parser.error("two distinct libpq service names are required")
    stage = "scope validation"
    try:
        job = scoped_job(args.scope)
        stage = "source export"
        source, source_baseline = read_side(services[0], "source", job)
        stage = "destination export"
        destination, destination_baseline = read_side(services[1], "destination", job)
        stage = "capture alignment"
        if source_baseline != destination_baseline or source["observed_at"] != destination["observed_at"]:
            raise PublicationError("source and destination captures are not aligned")
        if len({(row["surface"], row["record_key"])
                for side in (source, destination) for row in side["versions"]}) > MAX_ROWS:
            raise PublicationError("the combined observation exceeds the record budget")
        stage = "source publication"
        publish_side(services[0], source)
        stage = "destination publication"
        publish_side(services[1], destination)
    except PublicationError as error:
        print(f"{stage}: {error}", file=sys.stderr)
        return 1
    except (KeyError, OSError, TypeError, ValueError, subprocess.TimeoutExpired):
        print(f"{stage}: invalid input or unavailable PostgreSQL service", file=sys.stderr)
        return 1
    print("Published matching source and destination rollback observations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
