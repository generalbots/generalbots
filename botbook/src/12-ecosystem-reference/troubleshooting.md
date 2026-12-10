# Troubleshooting 🟡 BETA

Work top to bottom: the first cause that matches is almost always the cause.
This page is the reference kept at the legacy address; the Ops edition's
troubleshooting chapters own the full runbooks.

## 1. What does the service manager say?

```bash
sudo incus exec bot -- systemctl status botserver
sudo incus exec bot -- journalctl -u botserver -n 100 --no-pager
sudo incus exec bot -- tail -200 /opt/gbo/logs/stdout.log
```

In development, `tail -f botserver.log` and read the last line before the
crash. "Services exit after start" usually pairs with a `dispatch failure` or a
Vault certificate error (`tls: failed to verify certificate: x509`).

## 2. Is a port already bound?

```bash
sudo incus exec bot -- ss -tlnp | grep -E '5858|8080'
```

Production answers on **5858** inside the container
(`http://localhost:5858/health`); 8080 is the development default. Stop the
conflicting service or change the port in configuration.

## 3. Vault sealed or unreachable

Symptom: the log repeats `Database pool creation failed … connection refused`
forever. The server retries; the old binary keeps working only while its
credentials are cached in memory.

```bash
# Unseal with the shares in the vault container's init.json (3 of 5).
sudo incus exec vault -- cat /opt/gbo/data/vault/init.json
sudo incus exec vault -- env VAULT_ADDR=https://localhost:8200 VAULT_SKIP_VERIFY=true \
  /opt/gbo/bin/vault/bao operator unseal <key>     # repeat until 3/3
```

Do the unseal in one session to keep the nonce. There is no `botserver unseal`
subcommand; `botserver status vault` only reports whether the component is
installed.

## 4. Missing shared libraries

`error while loading shared libraries: libpq.so.5` (often followed by
`libsystemd.so.0`) means the host lacks a runtime dependency:

```bash
./PROD-DEPENDENCIES.sh --check
sudo ./PROD-DEPENDENCIES.sh --install
```

## 5. Disk full

```bash
df -h /
sudo incus exec tables -- df -h /var/lib/postgresql
sudo incus exec drive -- df -h /opt/gbo/data
sudo find /opt/gbo/logs -name "*.log.*" -mtime +7 -delete
```

Writes stopping and slow reads are the symptom; the `api_p95` objective burns
next.

## 6. A failed migration

A failed migration leaves the server retrying at boot. Read the exact failing
statement, dump the schema, then decide — never re-run blindly:

```bash
sudo incus exec bot -- grep -A 20 -i migration /opt/gbo/logs/stdout.log | tail -40
sudo incus exec tables -- pg_dump -U postgres -F c -f /tmp/pre-migration.dump botserver
```

A partially applied migration is a restore, not a retry. A binary rollback does
not roll the schema back. The restore procedure and the scratch-database rule
are in [Backup and recovery](./backup-recovery.md); the migration contract is
in [Schema overview](./schema.md).

## 7. Still down?

```bash
sudo incus list && sudo incus info bot
sudo incus log bot --show-log
```

If the service does not answer `/health` within 15 minutes of a rollback or
restart, escalate to the incident commander. Owner: `platform-oncall`.

## See also

- [Backup and recovery](./backup-recovery.md)
- [Component reference](./component-reference.md) — ports and expected health probes
- [Security auditing](./security-auditing.md)
