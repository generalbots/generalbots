"""Provision an isolated local workspace after both real Directory logins."""
import os
from pathlib import Path
import subprocess
import sys
import uuid
from tempfile import TemporaryDirectory
from urllib.parse import quote

from uat_browser_step import fixture


def ensure_workspace_drive(stack, slug):
    """Create only the verified local UAT organization's Drive bucket."""
    ca = stack / "conf/system/certificates/ca/ca.crt"
    token = (stack / "conf/vault/credentials/vault-token").read_text().strip()

    def credential(field):
        value = subprocess.check_output(
            [stack / "bin/vault/bao", "kv", "get", "-field=" + field, "secret/gbo/drive"],
            env={"VAULT_ADDR": "https://localhost:8200", "VAULT_CACERT": str(ca), "VAULT_TOKEN": token},
            text=True, timeout=15).strip()
        return quote(value, safe="")

    # Use an ephemeral alias so credentials never enter argv or the user's config.
    endpoint = f"http://{credential('accesskey')}:{credential('secret')}@127.0.0.1:9100"
    with TemporaryDirectory() as config:
        subprocess.run([stack / "bin/drive/oc", "--config-dir", config,
                        "mb", "--ignore-existing", f"uat/{slug}.gborg"],
                       env={"HOME": config, "OC_HOST_uat": endpoint, "MC_HOST_uat": endpoint},
                       capture_output=True, check=True, timeout=20)


def provision(run):
    if os.environ.get("BOTSERVER_ENV", "development") not in {"development", "local", "test"}:
        raise SystemExit("Local UAT only")
    stack = Path(os.environ["BOTSERVER_STACK_PATH"]).resolve(strict=True)
    members = []
    for name in ("alice", "bob"):
        account = fixture(name)
        subject = (run / name / "identity").read_text()
        if not subject.isdecimal() or subject != account["userId"]:
            raise SystemExit("Expected a verified local Directory subject")
        members.append((uuid.uuid5(uuid.NAMESPACE_DNS, "zitadel:" + subject), account["email"]))
    if len(set(members)) != 2:
        raise SystemExit("Expected distinct UAT accounts")
    # Stable, fixture-specific keys. Never join a pre-existing customer workspace.
    key = uuid.uuid5(uuid.NAMESPACE_DNS, "uat:" + ",".join(str(m[0]) for m in members))
    slug = "uat-" + key.hex[:16]
    org = uuid.uuid5(key, "organization")
    branch = uuid.uuid5(key, "branch")
    bot = uuid.uuid5(key, "bot")
    sql = f"""
    BEGIN;
    INSERT INTO tenants (id, name, slug) VALUES ('{key}', 'Local UAT', '{slug}')
      ON CONFLICT (id) DO NOTHING;
    INSERT INTO organizations (org_id, tenant_id, name, slug)
      VALUES ('{org}', '{key}', 'Local UAT', '{slug}') ON CONFLICT (org_id) DO NOTHING;
    INSERT INTO branches (id, tenant_id, org_id, name, slug)
      VALUES ('{branch}', '{key}', '{org}', 'Local UAT', '{slug}') ON CONFLICT (id) DO NOTHING;
    -- WorkspaceScope verifies the branch against an organization-owned bot.
    -- Never use the global default bot or invoke a model for this fixture.
    INSERT INTO bots (id, name, slug, org_id, branch_id, tenant_id, is_default_for_branch,
                      is_active, is_public, llm_provider, context_provider)
      SELECT '{bot}', '{slug}', '{slug}', '{org}', '{branch}', '{key}', true,
             true, false, 'disabled', 'disabled'
      WHERE NOT EXISTS (SELECT FROM bots WHERE branch_id='{branch}' AND org_id='{org}')
      ON CONFLICT (id) DO NOTHING;
    CREATE TEMP TABLE fixtures (id uuid PRIMARY KEY, email text UNIQUE) ON COMMIT DROP;
    INSERT INTO fixtures VALUES ('{members[0][0]}','{members[0][1]}'), ('{members[1][0]}','{members[1][1]}');
    -- Directory login identities are authoritative for credentials, while the
    -- local API still needs matching user rows for tenant-scoped foreign keys.
    INSERT INTO users (id, username, email, password_hash, is_active)
      SELECT id, split_part(email, '@', 1), email, 'directory-session-only', true
      FROM fixtures
      ON CONFLICT (id) DO UPDATE SET email = EXCLUDED.email, is_active = true;
    -- A reused generated fixture may already have a membership from an
    -- earlier local stack. Remove only those stale memberships, then pin both
    -- clients to this run's isolated organization so /api/auth/me and the
    -- browser session cannot resolve a previous tenant.
    -- The initial login predates these changes. Signal the launcher to renew
    -- both sessions only when a fixture's workspace membership changes.
    DELETE FROM user_organizations
      WHERE user_id IN (SELECT id FROM fixtures) AND org_id <> '{org}'
      RETURNING 'renew';
    INSERT INTO user_organizations (user_id,org_id,role,is_default)
      SELECT id,'{org}','member',true FROM fixtures
      ON CONFLICT (user_id,org_id) DO UPDATE
        SET role = EXCLUDED.role, is_default = EXCLUDED.is_default
        WHERE user_organizations.role IS DISTINCT FROM EXCLUDED.role
          OR user_organizations.is_default IS DISTINCT FROM EXCLUDED.is_default
      RETURNING 'renew';
    DO $$ BEGIN
      IF (SELECT count(*) FROM fixtures f JOIN users u USING(id,email) WHERE u.is_active) <> 2
         OR EXISTS (SELECT FROM user_organizations m JOIN fixtures f ON m.user_id=f.id WHERE m.org_id <> '{org}')
         OR NOT EXISTS (SELECT FROM bots WHERE branch_id='{branch}' AND org_id='{org}' AND tenant_id='{key}')
         OR NOT EXISTS (SELECT FROM branches b JOIN organizations o USING(org_id,tenant_id)
            JOIN tenants t ON t.id=b.tenant_id WHERE b.id='{branch}' AND b.org_id='{org}'
            AND t.id='{key}' AND t.is_active AND b.is_active AND b.slug='{slug}' AND o.slug='{slug}' AND t.slug='{slug}')
      THEN RAISE EXCEPTION 'Local fixture identity or organization mismatch'; END IF;
    END $$;
    -- Two running desktops poll throughout UAT. Keep a finite test-only budget.
    INSERT INTO billing_quota_settings (branch_id,quota_key,quota_limit)
      VALUES ('{branch}','api_calls_per_day',1000000)
      ON CONFLICT (branch_id, quota_key) DO UPDATE
        SET quota_limit = EXCLUDED.quota_limit, updated_at = NOW()
        WHERE billing_quota_settings.quota_limit BETWEEN 0 AND EXCLUDED.quota_limit - 1;
    COMMIT;
    """
    # Pin both clients to loopback and exclude inherited connection overrides.
    ca = stack / "conf/system/certificates/ca/ca.crt"
    token = (stack / "conf/vault/credentials/vault-token").read_text().strip()
    password = subprocess.check_output(
        [stack / "bin/vault/bao", "kv", "get", "-field=password", "secret/gbo/tables"],
        env={"VAULT_ADDR": "https://localhost:8200", "VAULT_CACERT": str(ca), "VAULT_TOKEN": token},
        text=True, timeout=15).strip()
    # The rootless local PostgreSQL listener is plain TCP; TLS is terminated by
    # the service boundary, not by this loopback fixture connection.
    created = subprocess.run([stack / "bin/tables/bin/psql", "-XqAtw", "-v", "ON_ERROR_STOP=1",
                    "-h", "localhost", "-p", "5432", "-U", "gbuser", "-d", "botserver"],
                   env={"PGPASSWORD": password, "PGSSLMODE": "disable",
                        "LD_LIBRARY_PATH": str(stack / "bin/tables/lib")},
                   input=sql, text=True, check=True, timeout=20, stdout=subprocess.PIPE)
    ensure_workspace_drive(stack, slug)
    if "renew" in created.stdout.splitlines():
        (run / "renew").touch()
    (run / "organization").write_text(str(org))
    print("PASS: Alice and Bob assigned to the same active local UAT workspace")


if __name__ == "__main__":
    provision(Path(sys.argv[1]))
