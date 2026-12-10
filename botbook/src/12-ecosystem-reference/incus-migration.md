# Migrating BotServer to Incus Instances 🟡 BETA

How to attach a botserver install to services that already run as **Incus**
instances. Incus is the only supported container runtime here; `lxc`/`lxd` are
not. All container commands run on the host.

![Incus migration flow](../assets/incus-migration-flow.svg)

## Before touching anything

Vault data loss is permanent. Back up the cluster and its unseal material:

```bash
export VAULT_ADDR=https://localhost:8200
export VAULT_SKIP_VERIFY=true
botserver-stack/bin/vault/bao operator raft snapshot save /tmp/vault-snapshot.snap
```

Keep `conf/vault/init.json` (unseal keys and root token) off the host. If both
are lost, every secret is unrecoverable and the stack must be initialised from
scratch.

## Prerequisites

```bash
sudo apt install incus
sudo incus admin init --auto
sudo usermod -aG incus-admin "$USER"    # then log out and back in
incus list
```

Membership of `incus-admin` is what lets a non-root user talk to the Incus
socket. The account that runs botserver needs the group in its **running**
process, so restart the service after adding it.

## Step 1 — inspect the instances

```bash
incus list
incus info default-vault
incus info default-tables
incus info default-drive
incus info default-cache
incus info default-directory
```

Instances are named `{tenant}-{component}` (the default tenant is `default`).
Adjust the names to the ones your host actually runs.

## Step 2 — install Vault, in container mode

Installing one component generates the connection material without recreating
the other instances:

```bash
./botserver install vault --container
```

The installer creates or attaches the `{tenant}-vault` instance, copies the
binary, writes `conf/vault/config.hcl`, creates the internal CA certificates,
initialises Vault and starts it. The `--container` flag selects container mode
(`botcorepkg::cli`); there is no `bootstrap` subcommand.

## Step 3 — generate and check `.env`

```bash
./botserver setup-env vault
cat .env
```

Only `VAULT_*` variables belong in `.env` (`VAULT_ADDR`, `VAULT_TOKEN`,
`VAULT_CACERT`). Every other credential is read from Vault at boot.

## Step 4 — verify the Vault connection

```bash
./botserver status vault --container
export VAULT_ADDR=https://localhost:8200
export VAULT_TOKEN=$(grep VAULT_TOKEN .env | cut -d= -f2)
export VAULT_CACERT=./botserver-stack/conf/system/certificates/ca/ca.crt
vault status
```

## Step 5 — start and verify every service

```bash
./botserver start --container
./botserver status vault --container
./botserver status tables --container
./botserver status drive --container
./botserver status cache --container
./botserver status directory --container
```

`status` reports whether a component is installed; it is not a health probe.
The per-component probe is the `check_cmd` the installer runs (for example
`https://127.0.0.1:9100/otterio/health/live` for Drive).

## Troubleshooting

| Symptom | Check |
|---|---|
| Vault unreachable | `incus info default-vault`; `incus exec default-vault -- tail -100 /opt/gbo/logs/vault/vault.log`; `curl -k https://localhost:8200/v1/sys/health` |
| `.env` not generated | `./botserver setup-env vault` after Vault answers; the command reads the running container |
| Secrets not found | `vault status` must show unsealed; `vault kv list gbo/`; restore a raft snapshot with `bao operator raft snapshot restore` |
| Instance unreachable | `incus network list`, `incus network show <network>`, `incus exec default-vault -- ping <host>` |
| Vault sealed after reboot | unseal with the stored shares; botserver retries until Vault answers |
| Port not reachable from the host | the registration publishes only ports in `published_ports`; DNS, databases and Vault stay internal by default |

Instance addresses:

```bash
incus list --format json | jq -r '.[] | "\(.name): \(.state.network.eth0.addresses[0].address)"'
```

## See also

- [Container Deployment (Incus)](../02-architecture-packages/containers.md)
- [Installation](../01-getting-started/installation.md)
- [Backup and recovery](./backup-recovery.md)
- [Component reference](./component-reference.md)
