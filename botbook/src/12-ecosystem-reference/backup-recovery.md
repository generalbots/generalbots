# Backup and Recovery 🟡 BETA

A backup is a hypothesis until it has been restored. This page lists what to
copy, the verified command per store, and the rule that keeps a restore honest.
The Ops edition's **Backup and restore** chapter owns the operational runbook;
this is the reference kept at the legacy address.

## What to copy

| Component | Data location | Priority | Method |
|---|---|---|---|
| PostgreSQL | `botserver-stack/data/tables/` (prod container `tables`) | **Critical** | `pg_dump` |
| Vault/OpenBao | `botserver-stack/data/vault/` | **Critical** | raft snapshot |
| OtterIO | `botserver-stack/data/drive/` | **Critical** | `oc mirror` |
| Configuration | `botserver-stack/conf/` | High | file copy; certificates separately, encrypted |
| Bot packages | S3 buckets (`{org}.gborg`) | High | `oc mirror` (covered by the drive mirror) |
| Models | `botserver-stack/data/llm/` | Medium | file copy; re-downloadable and checksum-pinned |
| Logs | `botserver-stack/logs/` | Low | optional |

There is no platform-wide encryption at rest for backups: no TDE, no KMS
registration and no LUKS mapping in the shipped image. Encrypt at the storage
layer (`gpg --symmetric` before upload) when compliance requires it.

## Database

```bash
# Custom format: faster restore, supports selective restore.
pg_dump -h localhost -U postgres -F c -f /tmp/backup.dump botserver

# Restore into a scratch database first — never straight into the live one.
createdb -U postgres botserver_restore
pg_restore -U postgres -d botserver_restore /tmp/backup.dump

# Verify the copy, then stop and swap names.
sudo incus exec bot -- systemctl stop botserver
psql -h localhost -U postgres -c "ALTER DATABASE botserver RENAME TO botserver_broken;"
psql -h localhost -U postgres -c "ALTER DATABASE botserver_restore RENAME TO botserver;"
sudo incus exec bot -- systemctl start botserver
```

Point-in-time recovery is optional and host-configured: `wal_level = replica`,
`archive_mode = on` and an `archive_command` that copies WAL out of the
cluster. The shipped `postgresql.conf` does not enable it, so a stack without
that change has dump-level recovery only.

## Vault / OpenBao

```bash
# A raft snapshot needs a token that can read sys/storage/raft/snapshot;
# the root token in conf/vault/init.json works.
VAULT_ADDR=http://localhost:8200 VAULT_TOKEN=<token> \
  botserver-stack/bin/vault/bao operator raft snapshot save \
  vault-backup-$(date +%Y%m%d).snap
```

Keep `conf/vault/init.json` (unseal keys and root token) in a secure, separate
location. On Windows it is DPAPI-sealed to the user who runs the stack: a file
copy restored under another account cannot be unsealed. There is no
`botserver backup` or `botserver unseal` subcommand; use `bao` with the stored
token and unseal shares.

## Object storage

```bash
oc alias set local http://127.0.0.1:9100 "$DRIVE_ACCESSKEY" "$DRIVE_SECRET" --api s3v4
oc mirror local/ /backup/otterio/
oc mirror local/mybot.gbai /backup/bots/mybot.gbai/
# Restore: oc mirror /backup/otterio/ local/ — stop affected bots first.
```

Never restore a whole drive over a live one while bots are writing.

## Verify, do not assume

Checksums prove the bytes; only a restore proves the backup. Run the repository
drill monthly, before a release and after any migration that touches a
tenant-scoped table:

```bash
scripts/restore_drill.sh --self-test
scripts/restore_drill.sh --dsn "$DATABASE_URL" --report /tmp/gb-restore-drill.md
```

Suggested retention is dailies 30 days, weeklies 12 weeks, monthlies 12 months,
plus an annual archive when compliance requires one.

## See also

- [Troubleshooting](./troubleshooting.md) — service and migration failures
- [Component reference](./component-reference.md) — where each service keeps its data
