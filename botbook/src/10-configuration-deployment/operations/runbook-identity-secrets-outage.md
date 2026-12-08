# Runbook: Vault sealed or identity (directory) down

Two failures produce the same ticket — "the whole site is down, 502
everywhere" — and they have different causes and different fixes. This runbook
separates them first, then walks the recovery. The product now reports which one
it is, so the first command usually answers the question.

## What the platform reports

| Route | Auth | Answers |
|-------|------|---------|
| `GET /api/ready` (alias `GET /ready`) | session/bearer | dependency-aware readiness; `status`, `failing[]`, `reasons[]`, one entry per dependency with `status`, `latency_ms` and — when it is known — `reason` |
| `GET /api/health` | none (public surface) | liveness plus the database probe and the same verdict |
| `GET /health` | none | liveness; answers `503` with `reason: "vault: sealed"` when the secrets store cannot serve |
| `GET /v1/sys/health` (Vault) | none | the source of the state: `initialized`, `sealed`, `standby`, `performance_standby` |

The verdict is computed by `verdict()` in
`botserver/src/main_module/readiness.rs`; the Vault state vocabulary is produced
by `botserver/crates/botcoresecrets/src/vault_status.rs`.

The deep route is served as `/api/ready` because a public host proxies only
`/api/*` (and `/ws`) to botserver — an unprefixed `/ready` was answered by the
static UI server with `404` while `/api/health` worked. The unprefixed `/ready`
stays mounted for loopback callers (the desktop sidecar probe and the commands
below). Neither readiness path is anonymous: the payload carries build metadata
and admission telemetry, so a monitoring probe without a token uses
`/api/health`.

| `vault` state | Meaning | Readiness |
|---------------|---------|-----------|
| `ok` | reachable, unsealed, initialized | `ok` |
| `standby` / `performance_standby` | unsealed, serving through a standby | `ok` |
| `sealed` | reachable, no key applied since the last start | `unavailable` (503) |
| `not_initialized` | empty store; nothing to unseal | `unavailable` (503) |
| `unreachable` | the probe ran and got no answer (process down, wrong address, connection refused, TLS refusal) | `degraded` (200) |
| `probe_unavailable` | the probe could not run: the client could not be built (missing `VAULT_CACERT`), or its budget expired before an answer arrived | `degraded` (200) |
| `not_configured` | `VAULT_ADDR` is not set for this build | not a finding |

`probe_unavailable` exists because "we could not ask" is not "the store is
down" (#3297). The probe runs the HTTP call on its own thread with its own
runtime and reports `probe_unavailable` when its budget expires, so a busy
process can no longer report a Vault that answers `curl` in tens of
milliseconds as `unreachable`. Both non-answer states degrade rather than
refuse traffic on purpose: a process that already holds a cached credential can
still answer for a while. Sealed and uninitialized cannot serve anything, so
they fail readiness.

## Trigger

- `/health` returns `503` with `"reason": "vault: sealed"`.
- The boot log of `botserver` ends with
  `Database pool creation failed: vault: sealed (…)` — the cancellation text is
  produced by `init_database` in `botserver/src/main_module/init.rs`, which
  probes Vault when the database URL cannot be read.
- Users cannot sign in and the `directory` component is not running.

## Impact

With Vault sealed, no secret can be read: `secret/gbo/tables` (the database URL
and password), `secret/gbo/drive`, `secret/gbo/llm`, `secret/gbo/encryption`.
A running process keeps the values it already cached (`VAULT_CACHE_TTL`,
default 300 s), which is why the site can look fine for minutes after a reboot
and then fail. A restart cannot bootstrap at all: the pool is built from the
Vault value before any request is served.

The directory (Zitadel) is a different axis. See
[Identity (directory) down](#identity-directory-down) below: existing tokens
keep verifying without it.

## Diagnosis

```bash
# 1. What does the process say? The reason is the whole point of the field.
curl -s http://localhost:8080/health
curl -s http://localhost:8080/ready -H "Authorization: Bearer $TOKEN"

# 2. The same question straight at the store. The body is readable even when
#    the status code is 503, which is exactly the sealed case.
curl -sk "$VAULT_ADDR/v1/sys/health"

# 3. The script wraps (2) and prints the same vocabulary as /ready.
scripts/vault-unseal.sh --status

# 4. Is the process holding a cached credential, or is nothing answering?
./botserver vault health

# 5. Service state, one component at a time.
./botserver status vault
./botserver status directory
```

Read the answer as one of two stories:

| Observation | Story |
|-------------|-------|
| `sealed: true`, `initialized: true`, `VAULT_ADDR` answers | the store needs unseal keys after a restart |
| `initialized: false` | the store was never initialized; this is an install, not a recovery |
| no answer, `vault-unseal.sh --status` prints `unreachable` | the process is down or the address/TLS is wrong |
| Vault `ok`, `/ready` `unavailable` with `postgres: probe failed` | the secrets store is fine; go to the PostgreSQL runbook |

## Mitigation — Vault sealed

The supported path is an operator-supplied key file that lives **outside** the
repository. Nothing about the keys is stored in git: the guard
`scripts/check-identity-secrets.py` refuses a path inside the checkout, and
`scripts/vault-unseal.sh` runs that guard before it opens the file.

Where the keys are:

| Location | Who owns it |
|----------|-------------|
| `/etc/generalbots/credentials` | appliance install: `root:gbsvc`, `0750`, files `0640` |
| a private `0700` directory under the OS temp dir | development install without the service account |
| `/etc/generalbots/credentials/vault-unseal-keys` | the file form, one key per line |

A legacy plaintext `vault-unseal-keys` at the stack root is migrated **once**
by the installer (`botserver/crates/botcore/src/package_manager/installer/unseal_vault.rs`)
and then deleted. The installer creates **5 shares with a threshold of 3**
(`-key-shares=5 -key-threshold=3` in
`botserver/crates/botcore/src/package_manager/installer/initialize_vault_local.rs`),
so three keys are enough.

```bash
# 1. Confirm the file is where it should be — never copy it into the checkout.
export VAULT_ADDR=...                 # same value botserver uses
export VAULT_UNSEAL_KEY_FILE=/etc/generalbots/credentials/vault-unseal-keys

# 2. Dry run: how many usable keys would be submitted, nothing is sent.
scripts/vault-unseal.sh --dry-run

# 3. Unseal with the first three shares and re-read the state.
scripts/vault-unseal.sh

# 4. The process builds its pool at boot, so restart it after the unseal.
sudo systemctl restart botserver      # container form:
                                      # sudo incus exec bot -- systemctl restart botserver
```

The script never prints a key: it prints `key 1/3 accepted` and the resulting
state. Accepted line formats inside the file are `Vault_Unseal_Key_1=<base64>`,
`VAULT_UNSEAL_KEY_1=<key>` and a bare key per line.

### Why botserver does not unseal itself

Botserver needs Vault to read `secret/gbo/tables` before it can build its
database pool. Keeping a copy of the unseal keys inside that same process would
recreate the circular dependency (the process must be up to unseal, and Vault
must be unsealed for the process to come up) and would give an application
process the ability to unseal the store. The supported arrangement is external:
the supervisor (a unit or an Incus start hook) or an operator runs
`scripts/vault-unseal.sh`, and the process only reports the state it observes.

### Auto-unseal with transit or KMS: not wired, and why

Upstream OpenBao supports `seal "transit"` and cloud KMS seals, and a transit
seal needs a second, always-unsealed Vault — a second store to operate and to
back up, with its own credential to protect. The installer ships no `seal`
block, so configuring one would be a new deployment, not a recovery step. When
the key file is not acceptable, the correct move is to build that seal
deliberately and record it here; do not add a `seal` stanza by hand to a store
whose keys are still file-based, because that changes how the store unseals on
every future boot.

## Identity (directory) down

The directory is Zitadel. Losing it breaks **new** sign-ins, MFA enrolment,
password changes and SSO — it does not invalidate tokens that were already
issued, and it does not break chat for an existing session.

Two properties make that true, and both are guarded:

1. **The SaaS JWT secret is durable.** It is resolved once per process from
   `conf/system/directory_config.json` (key `saas_jwt_secret`) by
   `botserver/crates/botsecurity-core/src/jwt_secret.rs`, and a generated secret
   is persisted atomically before the process serves anything. The regression
   tests `a_fresh_stack_without_conf_system_keeps_one_secret_across_boots` and
   `an_existing_persisted_secret_is_kept_on_a_fresh_boot` in
   `jwt_secret_tests.rs` prove that a restart reuses the same value; in
   production, failing to persist fails closed instead of minting a secret that
   the next boot would not know.
2. **Verification is local.** `verify_hs256_jwt` in `verified_jwt.rs` checks the
   signature with that secret and reaches no network and no database. The guard
   `scripts/check-identity-secrets.py` fails the build if a directory, Vault or
   SQL call appears in that path.

```bash
# A token minted before the outage still verifies: signature only, no directory.
curl -s http://localhost:8080/api/product -H "Authorization: Bearer $ISSUED_TOKEN"

# New logins need the directory. Is it running and reachable?
./botserver status directory
```

If the directory is down, the honest state is "sign-in is degraded": existing
sessions keep working, new sign-ins fail with the login form's error. Do not
rotate the JWT secret to "fix" a login failure — that invalidates every token
that is currently valid. Restore the directory instead, and check afterwards
that `directory_config.json` still holds the same secret (a restore of that
file from an older backup is the one way to invalidate tokens by accident).

## Verification

```bash
# 1. The secrets store answers and is unsealed.
scripts/vault-unseal.sh --status

# 2. Readiness is back to ok with no reasons.
curl -s http://localhost:8080/ready -H "Authorization: Bearer $TOKEN"

# 3. The database URL can be read again: this is what the failed boot wanted.
psql -h localhost -U postgres -d botserver -c "SELECT 1;"

# 4. A real turn and a real listing use the recovered credentials.
#    (Drive listing with the Drive credentials, one chat message.)
```

Expected: `/health` returns `200` with no `reason`, `/ready` returns `status:
ok` and an empty `reasons` array, and a chat turn completes.

## Rollback

There is nothing to roll back in code: an unseal changes no configuration. Two
operator actions are the exception, and both are recoverable:

- **Re-sealing.** `vault operator seal` returns the store to the sealed state
  immediately. Only do it to test this runbook, and unseal again afterwards.
- **A restored `directory_config.json`.** If the file was replaced with an older
  copy, tokens minted after that copy are no longer valid. Restore the newer
  file, or accept a forced re-login. Tokens are HMAC-signed with one secret, so
  there is no key rollover that keeps both sets valid.

## Prevention and drill

- The keys live with the credentials, next to the store, not in git: the guard
  runs in CI and refuses a key path inside the checkout.
- Readiness reports the cause, so a supervisor that restarts on `503` also
  logs `vault: sealed` in the same event — the loop is visible, not silent.
- Drill: restart the Vault container on a test host and confirm that
  `/health` answers `503` with `vault: sealed`, `scripts/vault-unseal.sh`
  recovers it with three keys, and `/api/ready` returns to `ok` after
  restarting botserver. Record the elapsed time in the game-day table on
  [Operations](./README.md).
- Drill that needs no host and no store (runs on every push):
  - `python3 scripts/readiness_route_drill.py` proves the readiness paths the
    edge serves (`/api/ready` mounted, `/ready` alias kept, neither anonymous,
    `/api/ready` in the endpoint inventory so the route contract bites).
  - `cargo test -p botserver --bin botserver readiness` runs
    `the_drill_maps_every_vault_answer_to_a_status_and_reason`: one canned
    `/v1/sys/health` answer per row (`initialized:false`, `sealed:true`,
    `standby:true`, a healthy `200`, and a `503` whose body was lost) through
    the same `classify` + `verdict` functions the process uses, asserting the
    HTTP status and `reason` the edge would see.

| Scenario | Expected | Observed | Gap found | Issue |
|----------|----------|----------|-----------|-------|
| Vault sealed after restart | `/health` 503 with `vault: sealed`; unseal script recovers with 3 shares | | | |
| Directory stopped for 5 min | issued tokens still verify; new sign-in fails with a clear error | | | |

## See also

- [Secrets Management](../secrets-management.md)
- [Rotate Vault secrets](./runbook-rotate-secrets.md)
- [Production Readiness Gate](../production-readiness.md)
- [Operations: on-call, SLOs and runbooks](./README.md)
