# Secrets Management 🟡 BETA

General Bots uses a layered approach to configuration and secrets management. The goal is to keep `.env` **minimal** - containing only Vault connection info - while all sensitive data is stored securely in Vault.

## Table of Contents

- [Configuration Layers](#configuration-layers)
- [What Goes Where?](#what-goes-where)
  - [.env (Vault Connection ONLY)](#env-vault-connection-only)
  - [Zitadel (Identity & Access)](#zitadel-identity--access)
  - [Vault (Service Secrets)](#vault-service-secrets)
  - [config.csv (Bot Configuration)](#configcsv-bot-configuration)
- [How Secrets Flow](#how-secrets-flow)
  - [At Startup](#at-startup)
  - [At Runtime](#at-runtime)
- [Setting Up Vault](#setting-up-vault)
  - [Initial Setup](#initial-setup)
  - [Storing Secrets](#storing-secrets)
  - [Automatic Management](#automatic-management)
  - [Emergency Access](#emergency-access)
- [Vault Auto-Unseal Options](#vault-auto-unseal-options)
  - [Comparison Table](#comparison-table)
  - [Option 1: Secrets File (Default)](#option-1-secrets-file-default)
  - [Option 2: TPM (Trusted Platform Module)](#option-2-tpm-trusted-platform-module)
  - [Option 3: HSM (Hardware Security Module)](#option-3-hsm-hardware-security-module)
  - [Option 4: Transit Auto-Unseal (Second Vault)](#option-4-transit-auto-unseal-second-vault)
  - [Recommendation by Use Case](#recommendation-by-use-case)
  - [Quick Cost Summary](#quick-cost-summary)
- [Migrating from Environment Variables](#migrating-from-environment-variables)
  - [Before (Old Way)](#before-old-way)
  - [After (With Vault)](#after-with-vault)
  - [Migration Script](#migration-script)
- [Using Vault References in config.csv](#using-vault-references-in-configcsv)
  - [Syntax](#syntax)
- [Security Best Practices](#security-best-practices)
  - [1. Protect init.json](#1-protect-initjson)
  - [2. Use Token Policies](#2-use-token-policies)
  - [3. Enable Audit Logging](#3-enable-audit-logging)
  - [4. Rotate Secrets Regularly](#4-rotate-secrets-regularly)
  - [5. Backup Vault Data](#5-backup-vault-data)
- [Vault App](#vault-app)
  - [Step-up confirmation](#step-up-confirmation)
  - [Sharing and audit](#sharing-and-audit)
  - [Sample fixture](#sample-fixture)
  - [When Admins Need Access](#when-admins-need-access)
- [Relationship Summary](#relationship-summary)
- [Vault Paths Reference](#vault-paths-reference)
- [Next Steps](#next-steps)

## Configuration Layers

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                         Configuration Hierarchy                              │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                             │
│  ┌─────────────┐     ┌─────────────┐     ┌─────────────┐     ┌───────────┐ │
│  │    .env     │     │   Zitadel   │     │   Vault     │     │config.csv │ │
│  │(Vault ONLY) │     │  (Identity) │     │  (Secrets)  │     │(Bot Config)│ │
│  └──────┬──────┘     └──────┬──────┘     └──────┬──────┘     └─────┬─────┘ │
│         │                   │                   │                   │       │
│         ▼                   ▼                   ▼                   ▼       │
│  • VAULT_ADDR        • User accounts     • Directory URL       • Bot params │
│  • VAULT_TOKEN       • Organizations     • Database creds      • LLM config │
│                      • Projects          • API keys            • Features   │
│                      • Applications      • Drive credentials   • Behavior   │
│                      • MFA settings      • Encryption keys                 │
│                      • SSO/OAuth         • ALL service secrets             │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘
```

## What Goes Where?

### .env (Vault Connection ONLY)

The `.env` file should contain **ONLY** Vault connection info:

```bash
# .env - ONLY Vault connection
# Everything else comes from Vault!

VAULT_ADDR=https://localhost:8200
VAULT_TOKEN=hvs.your-root-token
```

That's it. **Two variables only.**

**Why so minimal?**
- `.env` files can be accidentally committed to git
- Environment variables may appear in logs
- Reduces attack surface if server is compromised
- Single point of secret management (Vault)
- Easy rotation - change in Vault, not in files

### Zitadel (Identity & Access)

Zitadel manages **user-facing** identity:

| What | Example |
|------|---------|
| User accounts | john@example.com |
| Organizations | Acme Corp |
| Projects | Production Bot |
| Applications | Web UI, Mobile App |
| MFA settings | TOTP, SMS, WebAuthn |
| SSO providers | Google, Microsoft |
| User metadata | Department, Role |

**Not stored in Zitadel:**
- Service passwords
- API keys
- Encryption keys

### Vault (Service Secrets)

Vault manages **machine-to-machine** secrets:

| Path | Contents |
|------|----------|
| `gbo/drive` | OtterIO access key and secret |
| `gbo/tables` | PostgreSQL username and password |
| `gbo/cache` | Redis password |
| `gbo/llm` | OpenAI, Anthropic, Groq API keys |
| `gbo/encryption` | Master encryption key, data keys |
| `gbo/email` | SMTP delivery: `smtp_host`, `smtp_port`, `smtp_user`, `smtp_password`, `smtp_from` |
| `gbo/meet` | LiveKit API key and secret |
| `gbo/alm` | Forgejo admin password, runner token |
| `gbo/cloud/auth-providers/{google,microsoft}` | `client_secret` for Cloud login identity providers (metadata lives in `cloud_auth_providers`) |

### config.csv (Bot Configuration)

The bot's `config.csv` contains **non-sensitive** configuration:

```csv
# Bot behavior - NOT secrets
llm-provider,anthropic
llm-model,claude-sonnet-4.5
llm-temperature,0.7
llm-max-tokens,4096

# Feature flags
feature-voice-enabled,true
feature-file-upload,true

# Vault references for sensitive values
llm-api-key,vault:gbo/llm/openai_key
```

Note: Most service credentials (database, drive, cache) are fetched automatically from Vault at startup. You only need `vault:` references in config.csv for bot-specific secrets like LLM API keys.

## How Secrets Flow

### At Startup

```
1. botserver starts
2. Reads .env for VAULT_ADDR and VAULT_TOKEN (only 2 variables)
3. Connects to Vault
4. Fetches ALL service credentials:
   - gbo/directory → Zitadel URL, client_id, client_secret
   - gbo/tables → Database host, port, username, password
   - gbo/drive → OtterIO endpoint, accesskey, secret
   - gbo/cache → Redis host, port, password
   - gbo/llm → API keys for all providers
   - gbo/encryption → Master encryption keys
5. Connects to all services using Vault credentials
6. Reads config.csv for bot configuration
7. For keys referencing Vault (vault:path/key):
   - Fetches from Vault automatically
8. System ready
```

### At Runtime

```
1. User sends message
2. Bot processes, needs LLM
3. Reads config.csv: llm-api-key = vault:gbo/llm/openai_key
4. Fetches from Vault (cached for performance)
5. Calls OpenAI API
6. Returns response
```

## Setting Up Vault

### Initial Setup

The bundled secrets server is OpenBao 2.7.3 (MPL-2.0), the open-source fork of
Vault. It speaks the same HTTP API. The component id is still `vault`, and the
`VAULT_*` variables and `secret/gbo/*` paths did not change. Only the program
is different: `bin/vault/bao` (`bao.exe` on Windows).

When you run `./botserver install secrets`, it:

1. Downloads and installs OpenBao
2. Initializes it with 5 unseal key shares; any 3 of them unseal it
3. Creates initial secret paths
4. Writes the unseal keys and the root token to `conf/vault/init.json` and the
   unseal keys to `vault-unseal-keys`

The server keeps its data in `data/vault` with OpenBao's integrated `raft`
storage, as a single node. OpenBao has no `file` storage backend.

On Windows, `init.json` and `vault-unseal-keys` are sealed with DPAPI for the
Windows user who runs the stack. A copy of these files can only be read by that
user, so `cat` shows unreadable bytes there.

A stack created by the former HashiCorp Vault binary keeps that binary until
its secrets are moved. On first start, every KV secret and policy is copied
into a new OpenBao store. The old storage is set aside, not deleted. If the
move fails, the old storage comes back and the old binary keeps serving.

```bash
# Check Vault status
./botserver status secrets

# View init credentials (protect this file!)
cat botserver-stack/conf/vault/init.json
```

### Storing Secrets

Use the Vault CLI or API:

```bash
# Directory (Zitadel) - includes URL, no longer in .env
vault kv put gbo/directory \
  url=https://localhost:9000 \
  project_id=your-project-id \
  client_id=your-client-id \
  client_secret=your-client-secret

# Database - includes host/port, no longer in .env
vault kv put gbo/tables \
  host=localhost \
  port=5432 \
  database=botserver \
  username=gbuser \
  password=secure-password

# Drive (OtterIO)
vault kv put gbo/drive \
  endpoint=https://localhost:9000 \
  accesskey=otterio-admin \
  secret=otterio-admin123

# Cache (Redis)
vault kv put gbo/cache \
  host=localhost \
  port=6379 \
  password=redis-secret

# LLM API keys
vault kv put gbo/llm \
  openai_key=sk-xxxxx \
  anthropic_key=sk-ant-xxxxx \
  groq_key=gsk_xxxxx \
  deepseek_key=sk-xxxxx

# Encryption keys
vault kv put gbo/encryption \
  master_key=your-32-byte-key

# Vector database (Qdrant)
vault kv put gbo/vectordb \
  url=https://localhost:6334 \
  api_key=optional-api-key

# Observability (InfluxDB)
vault kv put gbo/observability \
  url=http://localhost:8086 \
  org=generalbots \
  bucket=metrics \
  token=your-influx-token

# VDI default connection (seeded into desktop_connections at startup)
vault kv put gbo/vdi \
  default-host=desktop.internal.example \
  default-port=5900 \
  default-name=General Bots Desktop
```

### Automatic Management

**Runtime service secrets are managed automatically** - service startup and
runtime lookups fetch credentials from Vault without manual steps. The Vault
app described below is the management surface for organization credential
metadata and secrets, not a replacement for this automatic loading:

| Action | How It Works |
|--------|--------------|
| Service startup | Fetches credentials from Vault |
| Key rotation | Update in Vault, services reload |
| New bot deployment | Inherits organization secrets |
| LLM provider change | Update config.csv, key fetched automatically |

### Emergency Access

For emergency situations (lost credentials, key rotation), admins can:

1. **Access Vault UI**: `https://localhost:8200/ui`
2. **Use the CLI**: `bao kv get secret/gbo/llm` (the bundled OpenBao binary)
3. **Check init.json**: Contains the unseal keys and root token

```bash
# Emergency: unseal after restart. Three of the five keys are needed.
for i in 0 1 2; do
  UNSEAL_KEY=$(jq -r ".unseal_keys_b64[$i]" botserver-stack/conf/vault/init.json)
  botserver-stack/bin/vault/bao operator unseal "$UNSEAL_KEY"
done
```

This works where `init.json` is plain text (Linux, macOS). On Windows the file
is sealed with DPAPI, so this loop cannot read it. There the stack unseals the
server itself at start, from the sealed files.

## Vault Auto-Unseal Options

When Vault restarts (server reboot, container restart), it starts in a **sealed** state and cannot serve secrets until unsealed. This section covers 4 local options for auto-unseal **without depending on big tech cloud providers**.

### Comparison Table

| Option | Security | Cost | Complexity | Best For |
|--------|----------|------|------------|----------|
| **Secrets File** | ⭐⭐⭐ Medium | Free | Low | Development, Small Production |
| **TPM** | ⭐⭐⭐⭐ High | Free (if hardware has TPM) | Medium | Servers with TPM 2.0 |
| **HSM** | ⭐⭐⭐⭐⭐ Highest | $500-$2000+ | High | Enterprise, Compliance |
| **Transit (2nd Vault)** | ⭐⭐⭐⭐ High | Free | Medium | Multi-server setups |

---

### Option 1: Secrets File (Default)

Store unseal keys in a separate file with restricted permissions. This is the **default** for botserver.

**How it works:**
- Unseal keys stored in `/opt/gbo/secrets/vault-unseal-keys`
- File has `chmod 600` (root only)
- botserver reads this file at startup to auto-unseal
- Keys are never logged or exposed

**Setup:**

```bash
# Create secrets directory
mkdir -p /opt/gbo/secrets
chmod 700 /opt/gbo/secrets

# After vault init, save unseal keys (replace with your actual keys)
cat > /opt/gbo/secrets/vault-unseal-keys << 'EOF'
VAULT_UNSEAL_KEY_1=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
VAULT_UNSEAL_KEY_2=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
VAULT_UNSEAL_KEY_3=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
EOF

chmod 600 /opt/gbo/secrets/vault-unseal-keys
chown root:root /opt/gbo/secrets/vault-unseal-keys
```

**In your .env:**

```env
VAULT_ADDR=https://vault.internal:8200
VAULT_TOKEN=<root-token>
VAULT_UNSEAL_KEYS_FILE=/opt/gbo/secrets/vault-unseal-keys
```

**Security considerations:**
- ✅ Separate from `.env` (which might be in git, logs)
- ✅ Only root can read
- ⚠️ Anyone with root access can unseal
- ⚠️ Backup this file securely (encrypted)

---

### Option 2: TPM (Trusted Platform Module)

Use server's TPM hardware chip to store unseal keys. Keys **never leave the hardware**.

**Requirements:**
- TPM 2.0 chip (most modern servers have this)
- Linux with `tpm2-tools` installed

**Check if your server has TPM:**

```bash
# Check for TPM device
ls -la /dev/tpm*

# Install TPM tools
apt install tpm2-tools

# Check TPM status
tpm2_getcap properties-fixed
```

**Setup Vault with TPM seal:**

```hcl
# /opt/gbo/conf/vault/config.hcl
seal "pkcs11" {
  lib            = "/usr/lib/x86_64-linux-gnu/libtpm2_pkcs11.so"
  slot           = "0"
  pin            = "userpin"
  key_label      = "vault-unseal"
  hmac_key_label = "vault-hmac"
}

storage "raft" {
  path    = "/opt/gbo/data/vault"
  node_id = "gbo-local"
}

listener "tcp" {
  address     = "0.0.0.0:8200"
  tls_disable = 1
}
```

**Cost:** Free (hardware already in server)

**Security considerations:**
- ✅ Keys never leave TPM hardware
- ✅ Cannot be extracted even with root access
- ✅ Tied to physical server
- ⚠️ If server dies, keys are lost (need backup strategy)

---

### Option 3: HSM (Hardware Security Module)

Dedicated hardware device for cryptographic operations. **Highest security** for enterprise/compliance.

**Popular HSM Options:**

| Device | Price | Form Factor | Best For |
|--------|-------|-------------|----------|
| **YubiHSM 2** | ~$650 | USB stick | Small business, startups |
| **Nitrokey HSM 2** | ~$109 | USB stick | Budget-conscious |
| **Thales Luna** | $5,000-$20,000 | PCIe/Network | Enterprise |
| **AWS CloudHSM** | ~$1.50/hr | Cloud | Hybrid setups |
| **SoftHSM** | Free | Software | Testing only |

**Setup with YubiHSM 2:**

```bash
# Install YubiHSM connector
apt install yubihsm-connector yubihsm-shell

# Start connector
systemctl enable yubihsm-connector
systemctl start yubihsm-connector
```

```hcl
# /opt/gbo/conf/vault/config.hcl
seal "pkcs11" {
  lib         = "/usr/lib/x86_64-linux-gnu/libyubihsm_pkcs11.so"
  slot        = "0"
  pin         = "0001password"
  key_label   = "vault-unseal-key"
  mechanism   = "0x1085"  # CKM_SHA256_HMAC
}
```

**Setup with Nitrokey HSM 2 (Budget Option):**

```bash
# Install OpenSC
apt install opensc

# Initialize Nitrokey
sc-hsm-tool --initialize --so-pin 3537363231383830 --pin 648219

# Create key for Vault
pkcs11-tool --module /usr/lib/opensc-pkcs11.so --login --pin 648219 \
  --keypairgen --key-type EC:secp256k1 --label vault-key
```

```hcl
# /opt/gbo/conf/vault/config.hcl
seal "pkcs11" {
  lib       = "/usr/lib/opensc-pkcs11.so"
  slot      = "0"
  pin       = "648219"
  key_label = "vault-key"
}
```

**Security considerations:**
- ✅ FIPS 140-2 certified (compliance)
- ✅ Tamper-resistant hardware
- ✅ Keys cannot be extracted
- ✅ Audit logging built-in
- ⚠️ Higher cost
- ⚠️ Physical device management

---

### Option 4: Transit Auto-Unseal (Second Vault)

Use a second "unsealer" Vault instance to unseal the main one. Both can be local.

**Architecture:**

```
┌─────────────────┐      unseals      ┌─────────────────┐
│  Unsealer Vault │ ───────────────► │   Main Vault    │
│  (minimal data) │                   │ (all secrets)   │
│  manual unseal  │                   │  auto-unseal    │
└─────────────────┘                   └─────────────────┘
```

**Setup Unsealer Vault:**

```bash
# Create separate container for unsealer
botserver install vault --container --tenant unsealer

# Initialize unsealer (manual unseal - use Shamir)
incus exec unsealer-vault -- /opt/gbo/bin/vault operator init \
  -key-shares=5 -key-threshold=3

# Enable transit secrets engine
incus exec unsealer-vault -- /opt/gbo/bin/vault secrets enable transit

# Create auto-unseal key
incus exec unsealer-vault -- /opt/gbo/bin/vault write -f transit/keys/autounseal
```

**Configure Main Vault to use Transit:**

```hcl
# /opt/gbo/conf/vault/config.hcl (main vault)
seal "transit" {
  address         = "http://unsealer-vault-ip:8200"
  token           = "unsealer-vault-token"
  disable_renewal = "false"

  key_name   = "autounseal"
  mount_path = "transit/"
}
```

**Security considerations:**
- ✅ No cloud dependency
- ✅ Separation of concerns
- ✅ Unsealer can be on separate network
- ⚠️ Still need to unseal the unsealer manually (or use TPM/HSM for it)
- ⚠️ More infrastructure to manage

---

### Recommendation by Use Case

| Scenario | Recommended Option |
|----------|-------------------|
| **Development/Testing** | Secrets File |
| **Single Server Production** | TPM (if available) or Secrets File |
| **Compliance Required (PCI, HIPAA)** | HSM (YubiHSM 2 or Nitrokey) |
| **Multi-Server Cluster** | Transit Auto-Unseal |
| **Enterprise (budget available)** | Thales Luna HSM |
| **Budget-Conscious Production** | Nitrokey HSM 2 (~$109) |

### Quick Cost Summary

| Solution | One-Time Cost | Monthly Cost |
|----------|---------------|--------------|
| Secrets File | $0 | $0 |
| TPM | $0 (built-in) | $0 |
| Nitrokey HSM 2 | ~$109 | $0 |
| YubiHSM 2 | ~$650 | $0 |
| Thales Luna (Network) | $15,000+ | Support contract |
| AWS CloudHSM | $0 | ~$1,100/month |
| Azure Dedicated HSM | $0 | ~$4,500/month |

**Note:** All 4 options work completely **locally without internet** and **without depending on AWS, Azure, or Google Cloud**. You maintain full control of your keys.

## Migrating from Environment Variables

If you're currently using environment variables:

### Before (Old Way)

```bash
# .env - TOO MANY SECRETS!
DATABASE_URL=postgres://user:password@localhost/db
DIRECTORY_URL=https://localhost:9000
DIRECTORY_CLIENT_ID=your-client-id
DIRECTORY_CLIENT_SECRET=your-client-secret
REDIS_PASSWORD=redis-secret
OPENAI_API_KEY=sk-xxxxx
ANTHROPIC_API_KEY=sk-ant-xxxxx
DRIVE_ACCESSKEY=otterio
DRIVE_SECRET=otterio123
ENCRYPTION_KEY=super-secret-key
```

### After (With Vault)

```bash
# .env - ONLY VAULT CONNECTION
VAULT_ADDR=https://localhost:8200
VAULT_TOKEN=hvs.xxxxx
```

```bash
# EVERYTHING in Vault
vault kv put gbo/directory \
  url=https://localhost:9000 \
  project_id=12345 \
  client_id=xxx \
  client_secret=xxx

vault kv put gbo/tables \
  host=localhost \
  port=5432 \
  database=botserver \
  username=user \
  password=password

vault kv put gbo/cache \
  host=localhost \
  port=6379 \
  password=redis-secret

vault kv put gbo/llm \
  openai_key=sk-xxxxx \
  anthropic_key=sk-ant-xxxxx

vault kv put gbo/drive \
  endpoint=https://localhost:9000 \
  accesskey=otterio \
  secret=otterio123

vault kv put gbo/encryption \
  master_key=super-secret-key
```

### Migration Script

```bash
#!/bin/bash
# migrate-to-vault.sh

# Read existing .env
source .env

# Parse DATABASE_URL if present
if [ -n "$DATABASE_URL" ]; then
  # postgres://user:pass@host:port/db
  DB_USER=$(echo $DATABASE_URL | sed -n 's|postgres://\([^:]*\):.*|\1|p')
  DB_PASS=$(echo $DATABASE_URL | sed -n 's|postgres://[^:]*:\([^@]*\)@.*|\1|p')
  DB_HOST=$(echo $DATABASE_URL | sed -n 's|.*@\([^:]*\):.*|\1|p')
  DB_PORT=$(echo $DATABASE_URL | sed -n 's|.*:\([0-9]*\)/.*|\1|p')
  DB_NAME=$(echo $DATABASE_URL | sed -n 's|.*/\(.*\)|\1|p')
fi

# Store everything in Vault
vault kv put gbo/directory \
  url="${DIRECTORY_URL:-https://localhost:9000}" \
  project_id="${DIRECTORY_PROJECT_ID:-}" \
  client_id="${ZITADEL_CLIENT_ID:-}" \
  client_secret="${ZITADEL_CLIENT_SECRET:-}"

vault kv put gbo/tables \
  host="${DB_HOST:-localhost}" \
  port="${DB_PORT:-5432}" \
  database="${DB_NAME:-botserver}" \
  username="${DB_USER:-gbuser}" \
  password="${DB_PASS:-}"

vault kv put gbo/cache \
  host="${REDIS_HOST:-localhost}" \
  port="${REDIS_PORT:-6379}" \
  password="${REDIS_PASSWORD:-}"

vault kv put gbo/llm \
  openai_key="${OPENAI_API_KEY:-}" \
  anthropic_key="${ANTHROPIC_API_KEY:-}" \
  groq_key="${GROQ_API_KEY:-}" \
  deepseek_key="${DEEPSEEK_API_KEY:-}"

vault kv put gbo/drive \
  endpoint="${DRIVE_ENDPOINT:-https://localhost:9000}" \
  accesskey="${DRIVE_ACCESSKEY:-}" \
  secret="${DRIVE_SECRET:-}"

vault kv put gbo/encryption \
  master_key="${ENCRYPTION_KEY:-}"

# Clean up .env - ONLY Vault connection
cat > .env << EOF
# General Bots - Vault Connection Only
# All other secrets are stored in Vault

VAULT_ADDR=https://localhost:8200
VAULT_TOKEN=$VAULT_TOKEN
EOF

echo "Migration complete!"
echo ".env now contains only Vault connection."
echo "All secrets moved to Vault."
```

## Using Vault References in config.csv

Reference Vault secrets in your bot's config.csv:

```csv
# Direct value (non-sensitive)
llm-provider,anthropic
llm-model,claude-sonnet-4.5
llm-temperature,0.7

# Vault reference (sensitive)
llm-api-key,vault:gbo/llm/openai_key

# Multiple keys from same path
drive-accesskey,vault:gbo/drive/accesskey
drive-secret,vault:gbo/drive/secret

# Per-bot secrets (for multi-tenant)
custom-api-key,vault:gbo/bots/mybot/api_key
```

### Syntax

```
vault:<path>/<key>
```

- `path`: Vault KV path (e.g., `gbo/llm`)
- `key`: Specific key within the secret (e.g., `openai_key`)

## Security Best Practices

### 1. Protect init.json

```bash
# Set restrictive permissions
chmod 600 botserver-stack/conf/vault/init.json

# Consider encrypting or moving off-server
gpg -c init.json
scp init.json.gpg secure-backup-server:
rm init.json
```

### 2. Use Token Policies

Create limited tokens for applications:

```hcl
# gbo-readonly.hcl
path "gbo/*" {
  capabilities = ["read", "list"]
}
```

```bash
vault policy write gbo-readonly gbo-readonly.hcl
vault token create -policy=gbo-readonly -ttl=24h
```

### 3. Enable Audit Logging

```bash
vault audit enable file file_path=/opt/gbo/logs/vault-audit.log
```

### 4. Rotate Secrets Regularly

```bash
# Rotate LLM keys
vault kv put gbo/llm \
  openai_key=sk-new-key \
  anthropic_key=sk-ant-new-key

# botserver will pick up new keys automatically (cache TTL)
```

### 5. Backup Vault Data

```bash
# Snapshot Vault data
vault operator raft snapshot save backup.snap

# Or backup the data directory
tar -czf vault-backup.tar.gz botserver-stack/data/vault/
```

## Vault App

General Bots Suite ships a **Vault** app for organization credential records.
It does not replace automatic runtime secret loading: service credentials and
`config.csv` `vault:` references still load automatically as described above.
The app manages items whose metadata is stored in PostgreSQL and whose secret
fields live only at Vault KV path `gbo/credentials/<item_id>`. List and detail
responses return metadata only; secret values are never stored in metadata,
connection records or audit rows. Service configuration continues to use the
`gbo/*` paths in [Vault Paths Reference](#vault-paths-reference).

The app lists, searches and filters credential metadata by category, status,
environment and text, and supports creating items (metadata-only or with a
secret), editing metadata, revealing, rotating, sharing, deleting, importing
metadata and viewing audit history. Its header shows live Vault health:

| Vault state | Behavior in the app |
|-------------|---------------------|
| Reachable | Metadata and secret actions are available |
| Sealed or unreachable | Metadata remains readable, but reveal and rotate are disabled/fail; no environment fallback |

Mutations carry the session CSRF token. Metadata operations work without Vault
available; secret actions fail closed with 503 `vault_unavailable`. Revealed
values are masked until **Reveal**, then hide automatically after 30 seconds or
with **Hide values now**.

| Endpoint | Method(s) | Purpose |
|----------|-----------|---------|
| `/api/vault/health` | GET | Vault probe state (`ok`, `sealed`, `unreachable`), read availability and message |
| `/api/vault/items` | GET, POST | List/filter metadata or create an item |
| `/api/vault/items/:id` | GET, PUT, DELETE | Read metadata, update metadata, delete item (refused with 409 `vault_item_in_use` while integration connections reference it) |
| `/api/vault/items/:id/reveal` | POST | Reveal secret fields (step-up and `can_reveal` required) |
| `/api/vault/items/:id/rotate` | POST | Write new secret fields and increment `credential_version` (step-up and owner/admin required) |
| `/api/vault/items/:id/share` | POST | Share with an active user as `viewer` or `revealer` (owner/admin only) |
| `/api/vault/items/:id/shares` | GET | List current shares (owner/admin only) |
| `/api/vault/items/:id/share/:user_id` | DELETE | Revoke a share (owner/admin only) |
| `/api/vault/items/:id/events` | GET | Item audit history (requires `can_view`, otherwise 404) |
| `/api/vault/events` | GET | Organization audit feed scoped to the caller |
| `/api/vault/step-up` | POST | Issue a short-lived step-up grant from the local password |
| `/api/vault/import` | POST | Admin-only metadata import (never accepts secret values) |
| `/api/vault/fixture` | POST | Admin-only idempotent sample fixture |

Integration connections reference Vault items through
`configuration.vault_ref` (`vault_item:<uuid>`) and
`configuration.vault_item_id`; the connection row stores no plaintext secret.
Item responses include `reference_count`, the number of integration
connections referencing the item. Deleting a referenced item returns 409
`vault_item_in_use` and writes a `delete_denied` audit event; the Vault UI
shows the reference count in the list and drawer and warns before deletion.
Integration-side events (`integration_linked`, `integration_detached`,
`integration_accessed`, `import`, `rollback`) are
appended to `vault_item_events`, while connection create/delete remains in
`integration_connection_events`. Removing an integration connection detaches
the reference and keeps the Vault item and secret intact for reuse and
rotation.

### Step-up confirmation

Reveal and rotate require a short-lived five-minute step-up grant. `POST
/api/vault/step-up` verifies the caller's local password and returns an opaque
token whose SHA-256 hash is stored server-side; the browser sends the token in
the `X-Vault-Step-Up` header. A grant can be reused within its lifetime and
every reveal or rotate is audited separately. A missing or expired grant
returns 401 `step_up_required`, a wrong password returns 401 `step_up_failed`,
and a non-administrator without a usable local Argon2 password hash (including
directory/OAuth accounts with no hash or the `OAUTH_USER_NO_PASSWORD` sentinel)
receives 400 `step_up_unavailable`; administrators without a stored local hash
may still step up. The UI asks for the password in a confirmation dialog for
reveal and inline in the rotate form, and re-prompts after a wrong password.

### Sharing and audit

Owners and administrators can manage a credential; shared `viewer` accounts
can see its metadata only (URL, notes, tags and arbitrary metadata fields are
withheld), while shared `revealer` accounts can also reveal it after step-up.
Only owners and administrators can list, save or revoke shares; shares target
an active user other than the owner or caller and use only the `viewer` or
`revealer` role. The share dialog lists current people with access and each
**Revoke** control asks for confirmation.

Item audit history is readable only when the caller can view the item;
otherwise the endpoint returns 404. The organization audit feed shows
non-administrators their own actions plus events for items they own or receive
through a share, while administrators receive the org-wide feed (`org_wide:
true`). Responses never return client IP addresses. Audit rows record allowed
and denied attempts (`create`, `update`, `delete`, `list_denied`, `reveal`,
`reveal_denied`, `rotate`, `rotate_denied`, `share`, `revoke_share`, `import`,
`fixture`) with operational metadata such as version, name, role or counts,
never raw secret fields. Item metadata is also scrubbed recursively before
storage, dropping secret-like keys such as `password`, `api_key`, `secret`,
`client_secret`, `access_key` and `token`.

### Sample fixture

`POST /api/vault/fixture` is administrator-only and idempotent: it seeds five
synthetic sample credentials (metadata only in PostgreSQL), sample shares for
users in the same organization when another user exists, and fixture audit
rows, using deterministic IDs so reruns do not duplicate data. If Vault is healthy and the
reveal target has no stored secret yet, it writes a generated synthetic value
only to that item's Vault KV path and marks `secret_present`; no secret value
enters the database. The app runs the fixture only when opened with
`?fixture=1` as an administrator and otherwise reports that the action is not
allowed.

### When Admins Need Access

The Vault app covers organization credential records; the Vault UI, CLI and
init file remain available for service secret paths and recovery.

| Situation | Solution |
|-----------|----------|
| Add new LLM provider | `vault kv put gbo/llm new_key=xxx` |
| Rotate compromised service key | Update in Vault, services auto-reload; use Vault app **Rotate** for `gbo/credentials` items |
| Check what's stored | `vault kv get gbo/llm`, Vault UI, or Vault app metadata list |
| Debug connection issues | Check Vault logs and service logs |
| Disaster recovery | Use init.json to unseal and recover |

## Relationship Summary

```
┌─────────────────────────────────────────────────────────────────┐
│                           .env                                  │
│              VAULT_ADDR + VAULT_TOKEN (only!)                   │
└─────────────────────────────┬───────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                          Vault                                  │
│    "Give me all service credentials and connection info"        │
│                                                                 │
│  gbo/directory → Zitadel URL, credentials                       │
│  gbo/tables    → Database connection + credentials              │
│  gbo/drive     → OtterIO endpoint + credentials                   │
│  gbo/cache     → Redis connection + password                    │
│  gbo/llm       → All LLM API keys                               │
└─────────────────────────────┬───────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                       botserver                                 │
│         Connects to all services using Vault secrets            │
└─────────────────────────────┬───────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                        User Request                             │
└─────────────────────────────┬───────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                        Zitadel                                  │
│              "Who is this user? Are they allowed?"              │
│              (Credentials from Vault at startup)                │
└─────────────────────────────┬───────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                       config.csv                                │
│              "What LLM should I use? What model?"               │
│              (Non-sensitive bot configuration)                   │
└─────────────────────────────┬───────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                      LLM Provider                               │
│              (API key from Vault at startup)                    │
└─────────────────────────────────────────────────────────────────┘
```

## Vault Paths Reference

| Path | Contents |
|------|----------|
| `gbo/directory` | url, project_id, client_id, client_secret |
| `gbo/tables` | host, port, database, username, password |
| `gbo/drive` | endpoint, accesskey, secret |
| `gbo/cache` | host, port, password |
| `gbo/llm` | openai_key, anthropic_key, groq_key, deepseek_key, mistral_key |
| `gbo/encryption` | master_key, data_key |
| `gbo/email` | smtp_host, smtp_port, smtp_user, smtp_password, smtp_from, smtp_tls (optional) |
| `gbo/{bot_id}/email` | same fields; overrides `gbo/email` for one bot (used by chat `SEND MAIL`) |
| `gbo/meet` | url, api_key, api_secret |
| `gbo/alm` | url, admin_password, runner_token |
| `gbo/vectordb` | url, api_key |
| `gbo/observability` | url, org, bucket, token |
| `gbo/credentials/<item_id>` | Vault app credential secret (owned by Vault; integrations reference the `vault_items` row, not the path) |
| `gbo/cloud/auth-providers/{google,microsoft}` | `client_secret` — write-only Cloud login provider secret (never stored in the database) |

Chat `SEND MAIL` resolves `smtp_host`, `smtp_port`, `smtp_user`,
`smtp_password`, `smtp_from` and the optional `smtp_tls` from
`gbo/{bot_id}/email`, then `gbo/email`. `smtp_password` is a credential: the
environment cannot supply it (#3242) — the non-secret address fields
(`MAIL_HOST`/`MAIL_PORT`/`MAIL_USER`/`MAIL_FROM`, each with `SMTP_*`/`EMAIL_*`
aliases) are still read from the environment when no Vault entry names them.
Without `smtp_tls`, port 465 uses implicit TLS, every other port
STARTTLS, and a loopback host talks plaintext; `smtp_tls` accepts `starttls`,
`implicit` or `none`. When a field is missing the keyword answers in the
conversation with the field names instead of sending or pretending to save a
draft.

The same mailbox powers the chat action `mail.send` (`to`, `subject`, `body`,
optional `using` for a connected Gmail/Outlook account). It is the command the
assistant must use for an e-mail request: the model never presses Send in the
Mail app, so a chat request cannot report a completed send that never happened.
When the relay is incomplete the command answers with the missing field names and
the assistant passes them on.

## Next Steps

- [config.csv Format](./config-csv.md) - Bot configuration reference
- [LLM Configuration](./llm-config.md) - LLM-specific settings
- [Infrastructure Design](../02-architecture-packages/infrastructure.md) - Full architecture

## Related

- [Installation](../01-getting-started/installation.md) — bringing up Vault with the stack
- [Configuration and deployment](./) — the operator surface
- [Integrations](../07-user-interface/apps/integrations.md) — publishing connections whose credentials live in Vault
- [Service layer](../02-architecture-packages/services.md) — how services read their secrets
