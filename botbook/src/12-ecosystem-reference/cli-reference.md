# CLI Reference 🟡 BETA

botserver provides a command-line interface for managing components, secrets, and services.

> ⚠️ **IMPORTANT**: All container create commands (`botserver install ... --container`) must be run from the **host system**, not from inside a container. The botserver binary manages Incus containers from the host level.

## Table of Contents

- [General Usage](#general-usage)
- [Commands Overview](#commands-overview)
- [Global Options](#global-options)
- [Component Management](#component-management)
  - [Install a Component](#install-a-component)
  - [Remove a Component](#remove-a-component)
  - [List Components](#list-components)
  - [Check Status](#check-status)
- [Service Control](#service-control)
  - [Start Services](#start-services)
  - [Stop Services](#stop-services)
  - [Restart Services](#restart-services)
- [Vault Commands](#vault-commands)
  - [Prerequisites](#prerequisites)
  - [Migrate Secrets from .env](#migrate-secrets-from-env)
  - [Store Secrets](#store-secrets)
  - [Retrieve Secrets](#retrieve-secrets)
  - [List Secret Paths](#list-secret-paths)
  - [Health Check](#health-check)
- [Version Information](#version-information)
- [Secret Rotation](#secret-rotation)
  - [Rotate Single Component](#rotate-single-component)
  - [Rotate All Secrets](#rotate-all-secrets)
  - [Post-Rotation Checklist](#post-rotation-checklist)
- [Security Considerations](#security-considerations)
  - [Current Limitations](#current-limitations)
  - [Available Components for Rotation](#available-components-for-rotation)
  - [Best Practices](#best-practices)
  - [Verification](#verification)
- [Complete Setup Example](#complete-setup-example)
- [Secret Paths Reference](#secret-paths-reference)
  - [gbo/tables](#gbotables)
  - [gbo/drive](#gbodrive)
  - [gbo/email](#gboemail)
  - [gbo/llm](#gbollm)
  - [gbo/stripe](#gbostripe)
  - [gbo/cache](#gbocache)
  - [gbo/directory](#gbodirectory)
  - [gbo/encryption](#gboencryption)
- [Troubleshooting](#troubleshooting)
  - [Vault Connection Issues](#vault-connection-issues)
  - [Component Installation Fails](#component-installation-fails)
  - [Missing Dependencies](#missing-dependencies)
- [Security Best Practices](#security-best-practices)
  - [Token Management](#token-management)
  - [File Permissions](#file-permissions)
  - [Vault Hardening](#vault-hardening)
  - [Network Security](#network-security)
  - [Credential Rotation Schedule](#credential-rotation-schedule)
  - [Incident Response](#incident-response)
- [Advisory API and `gb audit` 🟢 STABLE (#2723)](#advisory-api-and-gb-audit--stable-2723)
  - [HTTP API (English)](#http-api-english)
  - [API de avisos (português)](#api-de-avisos-português)
  - [CLI (English)](#cli-english)
  - [CLI (português)](#cli-português)
  - [Configuration](#configuration)
  - [Source of truth](#source-of-truth)

## General Usage

```bash
botserver <command> [options]
```

## Commands Overview

| Command | Description |
|---------|-------------|
| `install` | Install a component |
| `remove` | Remove a component |
| `list` | List all available components |
| `status` | Check component status |
| `start` | Start all installed components |
| `stop` | Stop all components |
| `restart` | Restart all components |
| `vault` | Manage secrets in the secrets server (OpenBao) |
| `rotate-secret` | Rotate credentials for a component |
| `rotate-secrets` | Rotate ALL credentials |
| `version` | Show version information |

## Global Options

| Option | Description |
|--------|-------------|
| `--container` | Use Incus container mode instead of local installation |
| `--tenant <name>` | Specify tenant name (default: "default") |
| `--help`, `-h` | Show help information |
| `--version`, `-v` | Show version |

---

## Component Management

### Install a Component

```bash
botserver install <component> [--container] [--tenant <name>]
```

> ⚠️ **Run from host**: Container install commands must be executed on the host machine, not inside any container.

**Examples:**

```bash
# Install vault locally
botserver install vault

# Install vault in an Incus container with tenant name (run on HOST)
botserver install vault --container --tenant generalbots

# Install vector database (run on HOST)
botserver install vector_db --container --tenant generalbots
```

**Example: Create Vault and VectorDB containers**

This example shows how to create both Vault (secrets management) and VectorDB (Qdrant for embeddings) containers from scratch:

```bash
# Run these commands on the HOST system, not inside a container

# Step 1: Install Vault container
botserver install vault --container --tenant mycompany

# Step 2: Install VectorDB (Qdrant) container
botserver install vector_db --container --tenant mycompany

# Step 3: Verify containers are running
incus list | grep mycompany

# Expected output:
# | mycompany-vault     | RUNNING | 10.x.x.x (eth0) | ... |
# | mycompany-vectordb  | RUNNING | 10.x.x.x (eth0) | ... |

# Step 4: Get container IPs for configuration
incus list mycompany-vault -c n4 --format csv
incus list mycompany-vectordb -c n4 --format csv

# Step 5: Test Vault health
curl http://<vault-ip>:8200/v1/sys/health

# Step 6: Test VectorDB health
curl http://<vectordb-ip>:6333/health
```

**Available Components:**

| Component | Description |
|-----------|-------------|
| `vault` | OpenBao - Secrets management (Vault API) |
| `tables` | PostgreSQL - Primary database |
| `cache` | Valkey - Redis-compatible cache |
| `drive` | OtterIO - S3-compatible object storage |
| `llm` | llama.cpp - Local LLM server |
| `email` | Stalwart - Mail server |
| `proxy` | Caddy - HTTPS reverse proxy |
| `dns` | CoreDNS - DNS server |
| `directory` | Zitadel - Identity management |
| `alm` | Forgejo - Git repository |
| `alm_ci` | Forgejo Runner - CI/CD |
| `meeting` | LiveKit - Video conferencing |
| `vector_db` | Qdrant - Vector database |
| `timeseries_db` | InfluxDB - Time series database |
| `observability` | Vector - Log aggregation |

### Remove a Component

```bash
botserver remove <component> [--container] [--tenant <name>]
```

### List Components

```bash
botserver list [--container] [--tenant <name>]
```

Shows all available components and their installation status.

### Check Status

```bash
botserver status <component> [--container] [--tenant <name>]
```

---

## Service Control

### Start Services

```bash
botserver start [--container] [--tenant <name>]
```

Starts all installed components.

### Stop Services

```bash
botserver stop
```

Stops all running components.

### Restart Services

```bash
botserver restart [--container] [--tenant <name>]
```

---

## Vault Commands

The `vault` subcommand manages secrets stored in the secrets server. The
bundled server is OpenBao (`bin/vault/bao`); the subcommand keeps the name `vault`.

### Prerequisites

> ⚠️ **SECURITY WARNING**: Never expose `VAULT_TOKEN` in shell history or scripts.
> Use a secrets file with restricted permissions (600) or environment injection.

Vault commands require these environment variables:

```bash
# Secure method: use a file with restricted permissions
echo "VAULT_TOKEN=<your-vault-token>" > ~/.vault-token
chmod 600 ~/.vault-token
source ~/.vault-token

export VAULT_ADDR=http://<vault-ip>:8200
```

### Migrate Secrets from .env

Migrates secrets from an existing `.env` file to Vault.

```bash
botserver vault migrate [env_file]
```

**Arguments:**

| Argument | Description | Default |
|----------|-------------|---------|
| `env_file` | Path to .env file | `.env` |

**Example:**

```bash
# Migrate from default .env
botserver vault migrate

# Migrate from specific file
botserver vault migrate /opt/gbo/bin/system/.env
```

**Migrated Secret Paths:**

| .env Variables | Vault Path |
|----------------|------------|
| `TABLES_*` | `gbo/tables` |
| `CUSTOM_*` | `gbo/custom` |
| `DRIVE_*` | `gbo/drive` |
| `EMAIL_*` | `gbo/email` |
| `STRIPE_*` | `gbo/stripe` |
| `AI_*`, `LLM_*` | `gbo/llm` |

After migration, your `.env` file only needs:

```env
RUST_LOG=info
VAULT_ADDR=http://<vault-ip>:8200
VAULT_TOKEN=<vault-token>
SERVER_HOST=0.0.0.0
SERVER_PORT=5858
```

### Store Secrets

Store key-value pairs at a Vault path.

```bash
botserver vault put <path> <key=value> [key=value...]
```

**Examples:**

```bash
# Store database credentials
botserver vault put gbo/tables host=localhost port=5432 username=postgres password=secret

# Store email configuration
botserver vault put gbo/email server=mail.example.com user=admin password=secret

# Store API keys
botserver vault put gbo/llm api_key=sk-xxx endpoint=https://api.openai.com
```

### Retrieve Secrets

Get secrets from a Vault path.

```bash
botserver vault get <path> [key]
```

**Examples:**

```bash
# Get all secrets at a path (values are masked)
botserver vault get gbo/tables

# Get a specific key value
botserver vault get gbo/tables password

# Get drive credentials
botserver vault get gbo/drive
```

**Output:**

```
Secrets at gbo/tables:
  host=localhost
  port=5432
  database=botserver
  username=gbuser
  password=67a6...
```

> **Note:** Sensitive values (password, secret, key, token) are automatically masked in output.

### List Secret Paths

Shows all configured secret paths.

```bash
botserver vault list
```

**Output:**

```
Configured secret paths:
  gbo/tables           - Database credentials
  gbo/drive            - S3/OtterIO credentials
  gbo/cache            - Redis credentials
  gbo/email            - SMTP credentials
  gbo/directory        - Zitadel credentials
  gbo/llm              - AI API keys
  gbo/encryption       - Encryption keys
  gbo/meet             - LiveKit credentials
  gbo/alm              - Forgejo credentials
  gbo/vectordb         - Qdrant credentials
  gbo/observability    - InfluxDB credentials
  gbo/stripe           - Payment credentials
  gbo/custom           - Custom database
```

### Health Check

Check Vault connection status.

```bash
botserver vault health
```

**Output (success):**

```
* Vault is healthy
  Address: https://vault.internal:8200
```

**Output (failure):**

```
x Vault not configured
  Set VAULT_ADDR and VAULT_TOKEN environment variables
```

---

## Version Information

Show botserver version and component status.

```bash
botserver version [--all]
```

**Options:**

| Option | Description |
|--------|-------------|
| `--all` | Show detailed info: build, components, Vault status |

**Examples:**

```bash
# Simple version
botserver version
# Output: botserver 7.2.2

# Detailed version with all components
botserver version --all
```

**Output with --all:**

```
botserver 7.2.2

Build Information:
  rustc: rustc 1.83.0 (90b35a623 2024-11-26)
  target: x86_64
  os: linux

Installed Components:
  * vault (installed)
  * tables (installed)
  * cache (installed)

Available Components: 15

Secrets:
  Vault: connected
```

---

## Secret Rotation

Rotate credentials for security compliance and breach response.

> 🔒 **SECURITY**: Regular credential rotation is a security best practice.
> Recommended rotation schedule:
> - **Production**: Every 90 days
> - **After employee departure**: Immediately
> - **After security incident**: Immediately

### Rotate Single Component

```bash
botserver rotate-secret <component>
```

**Available Components:**

| Component | What Gets Rotated |
|-----------|-------------------|
| `tables` | PostgreSQL password |
| `drive` | OtterIO access key and secret |
| `cache` | Valkey/Redis password |
| `email` | SMTP password |
| `directory` | Zitadel client secret |
| `encryption` | Master encryption key (⚠️ dangerous) |
| `jwt` | JWT signing secret (⚠️ invalidates refresh tokens) |

**Examples:**

```bash
# Rotate database password
botserver rotate-secret tables

# Output:
# ⚠️  WARNING: You must update PostgreSQL with the new password!
#
# Run this SQL command:
#   ALTER USER postgres WITH PASSWORD 'NewP@ssw0rd...';
#
# Old password: 67a6...
# New password: Xk9m...
# Save to Vault? [y/N]: y
# ✓ Credentials saved to Vault

# Rotate S3/OtterIO credentials
botserver rotate-secret drive

# Rotate Redis password
botserver rotate-secret cache
```

> ⚠️ **WARNING**: After rotating, you MUST manually update the service with the new credentials before restarting botserver.

### Rotate All Secrets

Rotate all credentials at once. Use for security incidents or compliance requirements.

```bash
botserver rotate-secrets --all
```

**Output:**

```
🔐 ROTATING ALL SECRETS
========================

⚠️  CRITICAL WARNING!
This will generate new credentials for ALL components.
You MUST update each service manually after rotation.

Type 'ROTATE ALL' to continue: ROTATE ALL

Generating new credentials...

✓ tables: ALTER USER postgres WITH PASSWORD 'Xk9mP@ss...';
✓ drive: oc admin user add myotterio AKIAEXAMPLE... secretkey...
✓ cache: redis-cli CONFIG SET requirepass 'NewRedisP@ss...'
✓ email: new password = SmtpP@ss...
✓ directory: new client_secret = ZitadelSecret...

========================
✓ All secrets rotated and saved to Vault

⚠️  IMPORTANT: Run the commands above to update each service!
⚠️  Then restart botserver: botserver restart
```

### Post-Rotation Checklist

After rotating secrets, follow this checklist:

```bash
# 1. Update PostgreSQL
incus exec generalbots-tables -- psql -U postgres -c "ALTER USER postgres WITH PASSWORD 'new-password';"

# 2. Update OtterIO (create new user, migrate data, delete old)
incus exec generalbots-drive -- oc admin user add local newkey newsecret
incus exec generalbots-drive -- oc admin policy attach local readwrite --user newkey

# 3. Update Valkey/Redis
incus exec generalbots-cache -- redis-cli CONFIG SET requirepass 'new-password'
incus exec generalbots-cache -- redis-cli CONFIG REWRITE

# 4. Update Zitadel (via admin console)
# Navigate to: Settings > OAuth > Applications > Update Secret

# 5. Restart botserver
botserver restart

# 6. Verify all services
botserver version --all
```

> 🔒 **ENCRYPTION KEY WARNING**: Rotating the encryption key (`botserver rotate-secret encryption`) will make ALL existing encrypted data unreadable. Only do this if you have re-encryption procedures in place.

---

## Security Considerations

### Current Limitations

⚠️ **Manual Service Updates Required**
After rotating credentials, you MUST manually update each service:

- **Database (tables):** Run the provided SQL command to update PostgreSQL user password
- **Drive (OtterIO):** Run the provided `oc admin` commands to update S3 credentials
- **Cache (Redis):** Run the provided `redis-cli` command to update password
- **Directory (Zitadel):** Update client secret via admin console

⚠️ **Service Restart Required**
After rotating **JWT secret**, you MUST restart botserver:
```bash
botserver restart
```

All users will need to re-login (refresh tokens invalidated). Access tokens (15-minute expiry) will expire naturally.

⚠️ **No Automatic Rollback**
If verification fails, you must manually restore from backups:
```bash
# Database: Re-run SQL with old password
# JWT: Restore .env.backup.<timestamp>
# Other: Use backup values shown in rotation output
```

### Available Components for Rotation

| Component | Credential Type | Manual Update Required | Service Restart |
|-----------|----------------|------------------------|-----------------|
| `tables` | PostgreSQL password | ✅ Run SQL command | ❌ No |
| `drive` | OtterIO S3 credentials | ✅ Run oc commands | ❌ No |
| `cache` | Redis/Valkey password | ✅ Run redis-cli | ❌ No |
| `email` | SMTP password | ✅ Update mail server | ❌ No |
| `directory` | Zitadel client secret | ✅ Update via console | ❌ No |
| `encryption` | Master encryption key | ⚠️ Re-encrypt all data | ❌ No |
| `jwt` | JWT signing secret | ❌ No | ✅ **Yes** |

### Best Practices

1. **Test in staging first** - Never rotate in production without testing
2. **Schedule during low traffic** - Rotate JWT outside peak hours
3. **Have rollback plan ready** - Save backup paths shown during rotation
4. **Monitor logs** - Check for authentication failures after rotation:
   ```bash
   tail -f /var/log/botserver/app.log | grep -i "authentication\\|jwt\\|token"
   ```
5. **Rotate regularly** - Every 90 days for production, per security compliance
6. **After JWT rotation** - Verify all services are healthy before declaring success

### Verification

The `rotate-secret` command includes automatic verification where possible:

- **Database:** Tests PostgreSQL connection with new credentials
- **JWT:** Checks health endpoint (requires service to be running)
- **Other:** Displays manual verification instructions

If verification fails:
1. Check the error message for specific failure details
2. Restore from backup if needed
3. Re-run rotation after fixing the issue

---

## Complete Setup Example

Here's a complete workflow to set up Vault and migrate secrets.

> ⚠️ **Run all commands on the HOST system**, not inside any container.

```bash
# 1. Install Vault in a container (run on HOST)
botserver install vault --container --tenant generalbots

# 2. Install Vector DB for embeddings (run on HOST)
botserver install vector_db --container --tenant generalbots

# 3. Get Vault container IP
incus list generalbots-vault

# 4. Set environment variables
export VAULT_ADDR=http://<vault-ip>:8200
export VAULT_TOKEN=<root-token-from-init>

# 5. Migrate existing secrets
botserver vault migrate /opt/gbo/bin/system/.env

# 6. Verify migration
botserver vault health
botserver vault get gbo/tables
botserver vault get gbo/drive
botserver vault get gbo/email

# 7. Update .env to use Vault only (SECURE METHOD)
cat > /opt/gbo/bin/system/.env << EOF
RUST_LOG=info
VAULT_ADDR=http://<vault-ip>:8200
SERVER_HOST=0.0.0.0
SERVER_PORT=5858
EOF

# Store token separately with restricted permissions
echo "VAULT_TOKEN=<root-token>" > /opt/gbo/secrets/vault-token
chmod 600 /opt/gbo/secrets/vault-token
chown root:root /opt/gbo/secrets/vault-token

# 8. Restart botserver
botserver restart
```

---

## Secret Paths Reference

### gbo/tables

Database connection credentials.

| Key | Description |
|-----|-------------|
| `host` | Database server hostname |
| `port` | Database port |
| `database` | Database name |
| `username` | Database user |
| `password` | Database password |

### gbo/drive

S3/OtterIO storage credentials.

| Key | Description |
|-----|-------------|
| `server` | Storage server hostname |
| `port` | Storage port |
| `use_ssl` | Enable SSL (`true`/`false`) |
| `accesskey` | Access key ID |
| `secret` | Secret access key |
| `org_prefix` | Organization prefix for buckets |

### gbo/email

SMTP email configuration.

| Key | Description |
|-----|-------------|
| `from` | Sender email address |
| `server` | SMTP server hostname |
| `port` | SMTP port |
| `username` | SMTP username |
| `password` | SMTP password |
| `reject_unauthorized` | Reject invalid certs |

### gbo/llm

AI/LLM configuration.

| Key | Description |
|-----|-------------|
| `api_key` | API key for cloud LLM |
| `model` | Model identifier |
| `endpoint` | API endpoint URL |
| `local` | Use local LLM (`true`/`false`) |
| `url` | Local LLM server URL |
| `model_path` | Path to local model file |
| `embedding_model_path` | Path to embedding model |
| `embedding_url` | Embedding server URL |

### gbo/stripe

Payment processing credentials.

| Key | Description |
|-----|-------------|
| `secret_key` | Stripe secret key |
| `professional_plan_price_id` | Professional plan price ID |
| `personal_plan_price_id` | Personal plan price ID |

### gbo/cache

Redis/Valkey credentials.

| Key | Description |
|-----|-------------|
| `password` | Cache password |

### gbo/directory

Zitadel identity provider.

| Key | Description |
|-----|-------------|
| `url` | Zitadel server URL |
| `project_id` | Project ID |
| `client_id` | OAuth client ID |
| `client_secret` | OAuth client secret |
| `masterkey` | Master encryption key |

### gbo/encryption

Encryption keys.

| Key | Description |
|-----|-------------|
| `master_key` | Master encryption key |

---

## Troubleshooting

### Vault Connection Issues

```bash
# Check if Vault is running
incus exec generalbots-vault -- systemctl status vault

# Check Vault seal status
incus exec generalbots-vault -- vault status

# Unseal Vault if sealed
incus exec generalbots-vault -- vault operator unseal <unseal-key>
```

### Component Installation Fails

```bash
# Check logs
tail -f botserver-stack/logs/<component>.log

# Verify container exists
incus list | grep <tenant>-<component>

# Check container logs
incus exec <tenant>-<component> -- journalctl -xe
```

### Missing Dependencies

If you see errors like `error while loading shared libraries: libpq.so.5`, install the runtime dependencies:

```bash
# Debian/Ubuntu (libssl3t64 on Debian 13/Ubuntu 24.04+, libssl3 on 22.04)
sudo apt-get install -y libpq5 libssl3t64 \
    libzstd1 liblz4-1 libxml2 libgssapi-krb5-2 libsystemd0 zlib1g \
    ca-certificates curl wget

# Fedora/RHEL
sudo dnf install -y libpq openssl-libs \
    libzstd lz4-libs libxml2 krb5-libs systemd-libs zlib \
    ca-certificates curl wget
```

The desktop shell additionally needs `libwebkit2gtk-4.1-0` (Debian/Ubuntu) or
`webkit2gtk4.1` (Fedora/RHEL). Incus is not required — the code sandbox runs
in-process by default.

For development/building from source:

```bash
# Install development dependencies
sudo apt-get install -y libpq-dev libssl-dev
```

---

## Security Best Practices

> 🛡️ **SECURITY HARDENING GUIDE**

> 🔒 **SECURITY NOTES**

### Token Management

- **NEVER** commit tokens or secrets to version control
- **NEVER** pass tokens as command-line arguments (visible in `ps`)
- **NEVER** store tokens in shell history (use `HISTCONTROL=ignorespace`)
- **ALWAYS** use environment variables or secure files with `chmod 600`
- **ROTATE** Vault tokens regularly (recommended: every 30 days)
- **ROTATE** service credentials regularly (recommended: every 90 days)

```bash
# Prevent command from being saved in history (note the leading space)
 export VAULT_TOKEN=s.xxxx
```

### File Permissions

```bash
# Secure your secrets directory
chmod 700 /opt/gbo/secrets
chmod 600 /opt/gbo/secrets/*
chown -R root:root /opt/gbo/secrets
```

### Vault Hardening

```bash
# Enable audit logging
botserver vault put gbo/audit enabled=true

# Use short-lived tokens in production
# Configure token TTL in Vault policies
```

### Network Security

- Run Vault behind a firewall
- Use TLS for Vault connections in production
- Restrict Vault access to specific container IPs

```bash
# Example: Only allow botserver container to reach Vault
iptables -A INPUT -p tcp --dport 8200 -s <trusted-host-ip> -j ACCEPT
iptables -A INPUT -p tcp --dport 8200 -j DROP
```

### Credential Rotation Schedule

| Component | Rotation Frequency | Command |
|-----------|-------------------|---------|
| Vault Token | 30 days | Vault UI or API |
| Database | 90 days | `botserver rotate-secret tables` |
| S3/OtterIO | 90 days | `botserver rotate-secret drive` |
| Redis | 90 days | `botserver rotate-secret cache` |
| Email | 90 days | `botserver rotate-secret email` |
| All at once | After incident | `botserver rotate-secrets --all` |

### Incident Response

If you suspect a credential breach:

```bash
# 1. Immediately rotate ALL secrets
botserver rotate-secrets --all

# 2. Update all services with new credentials (see output)

# 3. Restart all services
botserver restart

# 4. Check for unauthorized access in logs
grep -r "authentication failed" /opt/gbo/logs/

# 5. Review Vault audit logs
vault audit list
```

---

## Advisory API and `gb audit` 🟢 STABLE (#2723)

Operators can answer "is **my** installation affected?" without reading prose.
The advisory API is public, read-only, rate limited and cached. It returns the
same canonical advisory records that feed the CSAF and OSV documents — there is
no second source of truth. No query parameter, IP or caller header is written
to the API logs, and the standard IMP-09 security headers are applied to every
response by the server's outermost layer.

### HTTP API (English)

```bash
# All advisories
curl -s http://localhost:8080/api/advisories

# Filter by product, component, severity and publication date
curl -s 'http://localhost:8080/api/advisories?product=botserver&component=botui&severity=high&from=2026-01-01'

# Which advisories affect BotServer 2.3.0?
curl -s 'http://localhost:8080/api/advisories?product=botserver&version=2.3.0'

# One bulletin
curl -s http://localhost:8080/api/advisories/GBSA-2026-0001
```

Filters: `product`, `component`, `version`, `severity` (`critical`, `high`,
`medium`, `low`, `info`), `from` and `to` (`YYYY-MM-DD`). `version` means "only
advisories that affect this version". The list response is
`{"schema":..., "count":..., "advisories":[...]}`.

### API de avisos (português)

```bash
# Todos os avisos
curl -s http://localhost:8080/api/advisories

# Quais avisos afetam o BotServer 2.3.0?
curl -s 'http://localhost:8080/api/advisories?product=botserver&version=2.3.0'

# Um boletim específico
curl -s http://localhost:8080/api/advisories/GBSA-2026-0001
```

Filtros: `product`, `component`, `version`, `severity`, `from` e `to`.
`version` retorna apenas os avisos que afetam aquela versão. A resposta não
contém dados pessoais.

### CLI (English)

`gb` is the documented name of the botserver CLI. `audit` works online or from
a local bundle (air-gapped estates).

```bash
# Online check against the configured API
gb audit botserver 2.3.0

# Machine-readable output
gb audit botserver 2.3.0 --json

# Offline check using the signed bundle copied from #2720
gb audit botserver 2.3.0 --offline /mnt/advisories/advisories.json

# Point at another mirror
gb audit botserver 2.3.0 --api https://advisories.example.org/api/advisories
```

Exit codes: **0** = not affected, **1** = affected (advisory IDs and the
recommended upgrade are printed), **2** = usage error. Example script:

```bash
#!/bin/sh
gb audit botserver 2.3.0 --json > /tmp/gb-audit.json || {
  echo "FAILED: this version is affected"; exit 1;
}
echo "OK: no advisory affects this version"
```

### CLI (português)

```bash
# Verificação online
gb audit botserver 2.3.0

# Verificação offline com o pacote assinado
gb audit botserver 2.3.0 --offline /mnt/avisos/advisories.json

# Saída legível por máquina
gb audit botserver 2.3.0 --json --lang pt-BR
```

Códigos de saída: **0** = não afetado, **1** = afetado, **2** = erro de uso.

### Configuration

| Variable | Purpose |
|----------|---------|
| `GB_ADVISORY_API` | Base URL used by `gb audit` (default `http://localhost:8080/api/advisories`) |
| `GB_ADVISORY_BUNDLE` | Path to a mirrored canonical bundle used by the API instead of the compiled-in sample |
| `LANG` | `pt-BR` selects Portuguese CLI output; any other value uses English |

### Source of truth

The authored advisories live as Markdown with YAML front matter under
`security/advisories/` (see `TEMPLATE.md` and `CHECKLIST.md`). The publication
pipeline renders them once into the canonical bundle consumed here and into the
CSAF/OSV feed documents — the API and `gb audit` never re-author advisory data.
The compiled-in bundle contains only clearly marked example records so a fresh
installation can validate the schema end to end. In production, point
`GB_ADVISORY_BUNDLE` at the current rendered, signed bundle from issue #2720.

## Related

- [Quick start](../01-getting-started/quick-start.md) — the first commands a reader runs
- [Configuration and deployment](../10-configuration-deployment/configuration-sources.md) — what the commands operate on
- [Cargo tools](../02-architecture-packages/cargo-tools.md) — the workspace tooling these commands wrap
