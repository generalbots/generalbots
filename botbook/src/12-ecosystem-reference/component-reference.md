# Component Reference 🟡 BETA

This reference provides detailed information about each component in the botserver stack, including current versions, alternatives, and configuration options.

---

## Core Components

### Vault (Secrets Management)

| Property | Value |
|----------|-------|
| **Service** | OpenBao (component id `vault`) |
| **Current Version** | 2.7.3 |
| **License** | MPL-2.0 |
| **Default Port** | 8200 |
| **Binary Path** | `botserver-stack/bin/vault/bao` (`bao.exe` on Windows) |
| **Config Path** | `botserver-stack/conf/vault/` |
| **Data Path** | `botserver-stack/data/vault/` (single-node `raft` storage) |
| **Log File** | `botserver-stack/logs/vault.log` |

**Download URL:**
```
https://github.com/openbao/openbao/releases/download/v2.7.3/openbao_2.7.3_linux_amd64.tar.gz
```

OpenBao is the open-source fork of HashiCorp Vault and speaks the same API.
The `VAULT_*` variables and `secret/gbo/*` paths are unchanged. On Windows the
unseal keys and init data are sealed with DPAPI for the Windows user. A stack
created by the former Vault binary is moved to OpenBao on first start.

**Purpose:**
- Stores all service credentials (database, drive, cache)
- Manages encryption keys
- Provides secrets rotation
- Issues short-lived tokens

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [HashiCorp Vault](https://developer.hashicorp.com/vault) | BUSL-1.1 | Former bundled server; usable as an external server through `VAULT_ADDR` |
| [Infisical](https://infisical.com/) | MIT | Modern secrets management |
| [SOPS](https://github.com/getsops/sops) | MPL-2.0 | File-based encryption |
| [Doppler](https://doppler.com/) | Proprietary | Cloud-based alternative |

---

### PostgreSQL (Tables/Database)

| Property | Value |
|----------|-------|
| **Service** | PostgreSQL |
| **Current Version** | 18.6.1 |
| **Default Port** | 5432 |
| **Binary Path** | `botserver-stack/bin/tables/` |
| **Config Path** | `botserver-stack/conf/tables/` |
| **Data Path** | `botserver-stack/data/tables/` |
| **Log File** | `botserver-stack/logs/postgres.log` |

**Download URL:**
```
https://github.com/theseus-rs/postgresql-binaries/releases/download/18.6.1/postgresql-18.6.1-x86_64-unknown-linux-gnu.tar.gz
```

**Purpose:**
- Primary relational database
- Stores bot configurations, users, conversations
- Supports full-text search
- Handles transactions and ACID compliance

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [CockroachDB](https://www.cockroachlabs.com/) | BSL/CCL | Distributed SQL, PostgreSQL-compatible |
| [YugabyteDB](https://www.yugabyte.com/) | Apache-2.0 | Distributed PostgreSQL |
| [Neon](https://neon.tech/) | Apache-2.0 | Serverless PostgreSQL |
| [Supabase](https://supabase.com/) | Apache-2.0 | PostgreSQL with extras |

---

### Zitadel (Directory/Identity)

| Property | Value |
|----------|-------|
| **Service** | Zitadel |
| **Current Version** | 4.20.1 |
| **Default Port** | 8080 |
| **Binary Path** | `botserver-stack/bin/directory/zitadel` |
| **Config Path** | `botserver-stack/conf/directory/` |
| **Data Path** | Uses PostgreSQL |
| **Log File** | `botserver-stack/logs/zitadel.log` |

**Download URL:**
```
https://github.com/zitadel/zitadel/releases/download/v4.20.1/zitadel-linux-amd64.tar.gz
```

**Purpose:**
- User authentication and authorization
- OAuth2/OIDC provider
- Single Sign-On (SSO)
- Multi-factor authentication
- Service credential provisioning

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [Keycloak](https://www.keycloak.org/) | Apache-2.0 | Java-based, feature-rich |
| [Authentik](https://goauthentik.io/) | Custom OSS | Python-based, modern UI |
| [Authelia](https://www.authelia.com/) | Apache-2.0 | Lightweight, Nginx integration |
| [Ory](https://www.ory.sh/) | Apache-2.0 | Modular identity infrastructure |
| [Casdoor](https://casdoor.org/) | Apache-2.0 | Go-based, UI-focused |

---

### OtterIO (Drive/Object Storage)

| Property | Value |
|----------|-------|
| **Service** | OtterIO |
| **Current Version** | Latest |
| **Default Ports** | 9000 (API), 9001 (Console) |
| **Binary Path** | `botserver-stack/bin/drive/otterio` |
| **Config Path** | `botserver-stack/conf/drive/` |
| **Data Path** | `botserver-stack/data/drive/` |
| **Log File** | `botserver-stack/logs/otterio.log` |

**Download URL:**
```
https://github.com/soulteary/otterio/releases/download/RELEASE.2026-11-25T20-30-00Z/otterio-linux-amd64
```

**Purpose:**
- S3-compatible object storage
- Stores bot packages (.gbai, .gbkb, etc.)
- File uploads and downloads
- Static asset hosting

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [SeaweedFS](https://github.com/seaweedfs/seaweedfs) | Apache-2.0 | Distributed, fast |
| [Garage](https://garagehq.deuxfleurs.fr/) | AGPL-3.0 | Lightweight, geo-distributed |
| [Ceph](https://ceph.io/) | LGPL-2.1 | Enterprise-grade, complex |
| [LakeFS](https://lakefs.io/) | Apache-2.0 | Git-like versioning for data |

---

### Valkey (Cache)

| Property | Value |
|----------|-------|
| **Service** | Valkey |
| **Current Version** | 9.1.3 |
| **Default Port** | 6379 |
| **Binary Path** | `botserver-stack/bin/cache/valkey-server` |
| **Config Path** | `botserver-stack/conf/cache/` |
| **Data Path** | `botserver-stack/data/cache/` |
| **Log File** | `botserver-stack/logs/valkey.log` |

**Download URL:**
```
https://download.valkey.io/releases/valkey-9.1.3-jammy-x86_64.tar.gz
```

**Note:** installed from a prebuilt release tarball; no compilation is required.

**Purpose:**
- In-memory caching
- Session storage
- Rate limiting
- Pub/Sub messaging
- Queue management

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [KeyDB](https://docs.keydb.dev/) | BSD-3 | Multi-threaded Redis fork |
| [Dragonfly](https://www.dragonflydb.io/) | BSL | High-performance, Redis-compatible |
| [Garnet](https://github.com/microsoft/garnet) | MIT | Microsoft's cache store |
| [Skytable](https://skytable.io/) | AGPL-3.0 | Modern NoSQL |

---

### llama.cpp (LLM Server)

| Property | Value |
|----------|-------|
| **Service** | llama.cpp |
| **Current Version** | b7345 |
| **Default Ports** | 8081 (LLM), 8082 (Embedding) |
| **Binary Path** | `botserver-stack/bin/llm/llama-server` |
| **Config Path** | `botserver-stack/conf/llm/` |
| **Data Path** | `botserver-stack/data/llm/` (models) |
| **Log File** | `botserver-stack/logs/llm.log` |

**Download URLs by Platform:**

| Platform | URL |
|----------|-----|
| Linux x64 | `https://github.com/ggml-org/llama.cpp/releases/download/b7345/llama-b7345-bin-ubuntu-x64.zip` |
| Linux x64 Vulkan | `https://github.com/ggml-org/llama.cpp/releases/download/b7345/llama-b7345-bin-ubuntu-vulkan-x64.zip` |
| Linux arm64 | `https://github.com/ggml-org/llama.cpp/releases/download/b12189/llama-b12189-bin-ubuntu-arm64.tar.gz` |
| macOS ARM64 | `https://github.com/ggml-org/llama.cpp/releases/download/b7345/llama-b7345-bin-macos-arm64.zip` |
| macOS x64 | `https://github.com/ggml-org/llama.cpp/releases/download/b7345/llama-b7345-bin-macos-x64.zip` |
| Windows x64 | `https://github.com/ggml-org/llama.cpp/releases/download/b7345/llama-b7345-bin-win-cpu-x64.zip` |
| Windows CUDA 12 | `https://github.com/ggml-org/llama.cpp/releases/download/b7345/llama-b7345-bin-win-cuda-12.4-x64.zip` |
| Windows CUDA 13 | `https://github.com/ggml-org/llama.cpp/releases/download/b7345/llama-b7345-bin-win-cuda-13.1-x64.zip` |

**SHA256 Checksums:**
```
llama-b7345-bin-ubuntu-x64.zip:        91b066ecc53c20693a2d39703c12bc7a69c804b0768fee064d47df702f616e52
llama-b7345-bin-ubuntu-vulkan-x64.zip: 03f0b3acbead2ddc23267073a8f8e0207937c849d3704c46c61cf167c1001442
llama-b7345-bin-macos-arm64.zip:       72ae9b4a4605aa1223d7aabaa5326c66c268b12d13a449fcc06f61099cd02a52
llama-b7345-bin-macos-x64.zip:         bec6b805cf7533f66b38f29305429f521dcb2be6b25dbce73a18df448ec55cc5
llama-b7345-bin-win-cpu-x64.zip:       ea449082c8e808a289d9a1e8331f90a0379ead4dd288a1b9a2d2c0a7151836cd
llama-b7345-bin-win-cuda-12.4-x64.zip: 7a82aba2662fa7d4477a7a40894de002854bae1ab8b0039888577c9a2ca24cae
llama-b7345-bin-win-cuda-13.1-x64.zip: 06ea715cefb07e9862394e6d1ffa066f4c33add536b1f1aa058723f86ae05572
```

Linux arm64 uses b12189 because b7345 publishes no ubuntu-arm64 asset. The
b12189 release does not publish a SHA256SUMS/checksum file, so the arm64
download is not hash-verified; x86_64 keeps the b7345 pin above.

**Purpose:**
- Local LLM inference
- Text embeddings for semantic search
- OpenAI-compatible API
- Supports GGUF model format

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [Ollama](https://ollama.ai/) | MIT | User-friendly, model management |
| [vLLM](https://github.com/vllm-project/vllm) | Apache-2.0 | High throughput, production-grade |
| [Text Generation Inference](https://github.com/huggingface/text-generation-inference) | Apache-2.0 | HuggingFace's solution |
| [LocalAI](https://localai.io/) | MIT | Drop-in OpenAI replacement |
| [LM Studio](https://lmstudio.ai/) | Proprietary | Desktop GUI application |

---

## Supporting Components

### Stalwart (Email Server)

| Property | Value |
|----------|-------|
| **Service** | Stalwart Mail Server |
| **Current Version** | 0.15.5 |
| **Default Ports** | 25 (SMTP), 143 (IMAP), 465 (SMTP submission, implicit TLS), 993 (IMAPS), 8025 (HTTP/JMAP/admin, implicit TLS) |
| **Binary Path** | `botserver-stack/bin/email/stalwart-mail` |
| **Config Path** | `botserver-stack/conf/email/config.toml` (generated by the installer) |
| **Data Path** | `botserver-stack/data/email/` |
| **Log File** | `botserver-stack/logs/stalwart.log` |

**Download URL:**
```
https://github.com/stalwartlabs/mail-server/releases/download/v0.15.5/stalwart-x86_64-unknown-linux-gnu.tar.gz
```

The mail component is pinned to the declarative-configuration line: Stalwart
1.0 replaced `config.toml` with a JSON data-store pointer and moves every
setting into its own database, which the installer cannot provision before the
first boot. The complete `conf/email/config.toml` (listeners, storage,
hostname, optional internal-CA certificate) is rendered from the tenant
defaults by `botcorepkg::stalwart_config` before the service starts.

**Purpose:**
- Full email server (SMTP, IMAP, JMAP)
- Email sending and receiving
- Spam filtering
- DKIM/SPF/DMARC support
- SMTP submission relay policy: authenticated sessions may send to remote domains;
  unauthenticated sessions may deliver only to local domains. The installer writes
  this `[session.rcpt]` rule when provisioning the component
  (`botserver/crates/botcore/src/package_manager/stalwart_oidc.rs`).

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [Maddy](https://maddy.email/) | GPL-3.0 | Composable mail server |
| [Mail-in-a-Box](https://mailinabox.email/) | CC0 | All-in-one solution |
| [Postal](https://postalserver.io/) | MIT | Sending-focused |
| [Haraka](https://haraka.github.io/) | MIT | Node.js SMTP |

---

### Caddy (Proxy)

| Property | Value |
|----------|-------|
| **Service** | Caddy |
| **Current Version** | 2.11.9 |
| **Default Ports** | 443 (HTTPS), 80 (HTTP) |
| **Binary Path** | `botserver-stack/bin/proxy/caddy` |
| **Config Path** | `botserver-stack/conf/proxy/Caddyfile` |
| **Data Path** | `botserver-stack/data/proxy/` |
| **Log File** | `botserver-stack/logs/caddy.log` |

**Download URL:**
```
https://github.com/caddyserver/caddy/releases/download/v2.11.9/caddy_2.11.9_linux_amd64.tar.gz
```

**Purpose:**
- Automatic HTTPS with Let's Encrypt
- Reverse proxy for all services
- Load balancing
- HTTP/2 and HTTP/3 support

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [Nginx](https://nginx.org/) | BSD-2 | Industry standard |
| [Traefik](https://traefik.io/) | MIT | Cloud-native, auto-discovery |
| [HAProxy](https://www.haproxy.org/) | GPL-2.0 | High performance |
| [Envoy](https://www.envoyproxy.io/) | Apache-2.0 | Service mesh ready |

---

### CoreDNS (DNS)

| Property | Value |
|----------|-------|
| **Service** | CoreDNS |
| **Current Version** | 1.15.0 |
| **Default Port** | 53 |
| **Binary Path** | `botserver-stack/bin/dns/coredns` |
| **Config Path** | `botserver-stack/conf/dns/Corefile` |
| **Log File** | `botserver-stack/logs/coredns.log` |

**Download URL:**
```
https://github.com/coredns/coredns/releases/download/v1.15.0/coredns_1.15.0_linux_amd64.tgz
```

**Purpose:**
- Local DNS resolution
- Service discovery (*.botserver.local)
- DNS-based load balancing

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [PowerDNS](https://www.powerdns.com/) | GPL-2.0 | Feature-rich, authoritative |
| [Unbound](https://nlnetlabs.nl/projects/unbound/) | BSD | Validating resolver |
| [dnsmasq](https://thekelleys.org.uk/dnsmasq/doc.html) | GPL-2.0 | Lightweight |

---

### Forgejo (ALM/Git)

| Property | Value |
|----------|-------|
| **Service** | Forgejo |
| **Current Version** | 17.0.1 |
| **Default Port** | 3000 |
| **Binary Path** | `botserver-stack/bin/alm/forgejo` |
| **Config Path** | `botserver-stack/conf/alm/` |
| **Data Path** | `botserver-stack/data/alm/` |
| **Log File** | `botserver-stack/logs/forgejo.log` |

**Download URL:**
```
https://codeberg.org/forgejo/forgejo/releases/download/v17.0.1/forgejo-17.0.1-linux-amd64
```

**Purpose:**
- Git repository hosting
- Issue tracking
- CI/CD pipelines
- Code review

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [Gitea](https://gitea.io/) | MIT | Original project |
| [GitLab](https://gitlab.com/) | MIT (CE) | Full DevOps platform |
| [Gogs](https://gogs.io/) | MIT | Lightweight |
| [OneDev](https://onedev.io/) | MIT | Built-in CI/CD |

---

### LiveKit (Meeting/Video)

| Property | Value |
|----------|-------|
| **Service** | LiveKit |
| **Current Version** | 1.13.11 |
| **Default Ports** | 7880 (HTTP/TLS), 7881 (RTC over TCP), 7882 (RTC over UDP) |
| **Binary Path** | `botserver-stack/bin/meet/livekit-server` |
| **Config Path** | `botserver-stack/conf/meet/config.yaml` (generated by the installer) |
| **Certificate** | `botserver-stack/conf/system/certificates/meet/server.{crt,key}` (internal CA, or self-signed) |
| **Log File** | `botserver-stack/logs/meet/` |

**Download URL:**
```
https://github.com/livekit/livekit/releases/download/v1.13.11/livekit_1.13.11_linux_amd64.tar.gz
```

**Purpose:**
- Real-time video/audio communication
- WebRTC infrastructure
- Screen sharing
- Recording

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [Jitsi](https://jitsi.org/) | Apache-2.0 | Full-featured, established |
| [BigBlueButton](https://bigbluebutton.org/) | LGPL-3.0 | Education-focused |
| [Janus](https://janus.conf.meetecho.com/) | GPL-3.0 | WebRTC gateway |
| [mediasoup](https://mediasoup.org/) | ISC | Node.js SFU |

---

## Optional Components

### Qdrant (Vector Database)

| Property | Value |
|----------|-------|
| **Service** | Qdrant |
| **Current Version** | 1.20.0 |
| **Default Ports** | 6333 (HTTP), 6334 (gRPC) |
| **Binary Path** | `botserver-stack/bin/vector_db/qdrant` |

**Download URL:**
```
https://github.com/qdrant/qdrant/releases/download/v1.20.0/qdrant-x86_64-unknown-linux-gnu.tar.gz
```

**Purpose:**
- Vector similarity search
- Knowledge base embeddings
- Semantic search

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [Milvus](https://milvus.io/) | Apache-2.0 | Distributed, scalable |
| [Weaviate](https://weaviate.io/) | BSD-3 | GraphQL API |
| [Chroma](https://www.trychroma.com/) | Apache-2.0 | Simple, embedded |
| [pgvector](https://github.com/pgvector/pgvector) | PostgreSQL | PostgreSQL extension |

---

### InfluxDB (Time Series)

| Property | Value |
|----------|-------|
| **Service** | InfluxDB |
| **Current Version** | 2.7.10 |
| **Default Port** | 8086 |
| **Binary Path** | `botserver-stack/bin/timeseries_db/influxd` |

**Download URL:**
```
https://download.influxdata.com/influxdb/releases/influxdb2-2.7.10-linux-amd64.tar.gz
```

**Purpose:**
- Metrics storage
- Time-series analytics
- Monitoring dashboards

**Alternatives:**
| Alternative | License | Notes |
|-------------|---------|-------|
| [TimescaleDB](https://www.timescale.com/) | Apache-2.0 | PostgreSQL extension |
| [VictoriaMetrics](https://victoriametrics.com/) | Apache-2.0 | Prometheus-compatible |
| [QuestDB](https://questdb.io/) | Apache-2.0 | High-performance SQL |
| [Prometheus](https://prometheus.io/) | Apache-2.0 | Monitoring-focused |

---

## Default LLM Models

### DeepSeek R1 Distill Qwen 1.5B

| Property | Value |
|----------|-------|
| **Filename** | `DeepSeek-R1-Distill-Qwen-1.5B-Q3_K_M.gguf` |
| **Size** | ~1.1 GB |
| **RAM Required** | 4 GB |
| **Use Case** | Default conversational model |

**Download URL:**
```
https://huggingface.co/bartowski/DeepSeek-R1-Distill-Qwen-1.5B-GGUF/resolve/main/DeepSeek-R1-Distill-Qwen-1.5B-Q3_K_M.gguf
```

### BGE Small EN v1.5

| Property | Value |
|----------|-------|
| **Filename** | `bge-small-en-v1.5-f32.gguf` |
| **Size** | ~130 MB |
| **RAM Required** | 512 MB |
| **Use Case** | Text embeddings for semantic search |

**Download URL:**
```
https://huggingface.co/CompendiumLabs/bge-small-en-v1.5-gguf/resolve/main/bge-small-en-v1.5-f32.gguf
```

---

## Configuration Files Reference

| File | Purpose |
|------|---------|
| `3rdparty.toml` | Component download URLs and checksums |
| `config/llm_releases.json` | Platform-specific LLM builds |
| `botserver-stack/conf/*/` | Per-component configuration |
| `.env` | Environment variables (generated) |

---

## See Also

- [Updating Components](./updating-components.md) - How to update
- [Security Auditing](./security-auditing.md) - Vulnerability scanning
- [Troubleshooting](./troubleshooting.md) - Common issues