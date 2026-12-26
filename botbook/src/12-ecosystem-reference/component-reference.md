# Component Reference 🟡 BETA

Every service in the stack is a registered component with one id, one pinned
download and one installer that writes its configuration. The authority is
`botserver/3rdparty.toml` (versions, URLs and digests) plus the per-family
registrations under
`botserver/crates/botcorepkg/src/installer_regs/` (ports, paths and start
commands). This page is a reader's index over those sources; when a version or
port disagrees with the code, the code wins.

## Server component set

`botserver install <id>` accepts the ids below. A fresh server installs
`SERVER_COMPONENTS` from `botserver/crates/botcorepkg/src/install_plan.rs`;
desktop editions install only `tables`, `cache`, `drive`, `directory`, `llm` and
`vector_db`.

| Component id | Software and pin | Default port(s) | Role |
|---|---|---|---|
| `vault` | OpenBao 2.7.3 (`bao`) | 8200 | Secrets, internal CA, `secret/gbo/*` |
| `tables` | PostgreSQL 18.6.1 | 5432 | Every product table, Diesel migrations |
| `cache` | Valkey 9.1.3 | 6379 | Sessions, suggestions, queues (Windows uses the embedded RESP cache) |
| `vector_db` | Qdrant 1.20.0 (musl) | 6333 HTTP, 6334 gRPC | Knowledge-base vectors |
| `drive` | OtterIO `RELEASE.2026-11-25T20-30-00Z` | 9100 API, 9101 console | S3-compatible bot and file storage |
| `directory` | Zitadel 4.20.1 | 8300 | Identity, OIDC, MFA |
| `llm` | llama.cpp b7345 (Linux/macOS), b12483 (Windows) | 8081 chat, 8082 embeddings | Local model server |
| `dns` | CoreDNS 1.15.0 | 53 | Generated zone for the platform domain |
| `email` | Stalwart 0.15.5 | 25 SMTP, 465 submission, 993 IMAPS, 8025 HTTP/JMAP | Mail server |
| `proxy` | Caddy 2.11.9 | 80, 443 | TLS termination and reverse proxy |
| `meet` | LiveKit 1.13.11 | 7880 HTTP/TLS, 7881 RTC/TCP, 7882 RTC/UDP | Media server |
| `alm` | Forgejo 17.0.1 | 4747 | Git hosting |
| `alm-ci` | Forgejo Actions runner 13.2.1 | — | CI runner in a second container |
| `timeseries_db` | InfluxDB 2.10.1 | 8086 HTTP, 8083 RPC | Operational metrics |
| `observability` | Vector 0.61.0 | 8686 API, 8687 Prometheus | Log aggregation |
| `botmodels` | BotModels pythonbox (`{tag}` release) | 8085 | Vision, STT and TTS Python service |
| `remote_desktop` | Xvfb, XRDP and XFCE | 3389 | RDP desktop session |
| `host` | host preparation | — | `incus admin init`, storage and profile devices |

Two keys that older documentation named are gone on purpose and are rejected by
the installer: `devtools` was a no-op placeholder, and `remote_terminal` was
renamed to `remote_desktop` with no compatibility alias.

The `mc` component is the `oc` CLI (OtterIO's command-line client), not a
service: the installer extracts the binary into `bin/drive/` and publishes no
port. ClamAV is an optional antivirus payload assembled for desktop-local
installs; it is also not a service.

## Where the files live

The installer derives every path from the stack root:

| Path | Contents |
|---|---|
| `bin/<component>/` | Downloaded binaries and their unpacked `bin/` tree |
| `data/<component>/` | Service data (PostgreSQL cluster, Qdrant storage, …) |
| `logs/<component>/` | Per-component logs |
| `conf/` | Generated configuration, grouped by service (`conf/vault/config.hcl`, `conf/email/config.toml`, …) |
| `conf/topology.json` | The generated service topology every other generator reads |

Configuration is rendered, not hand-maintained: the installer writes the Vault
`config.hcl`, the Corefile and zone, the Caddyfile, the mail config and the
LiveKit config before the corresponding process starts.

## Platform pins

`3rdparty.toml` carries a separate URL and digest per platform. The installer
selects **Windows first, then arm64, then x86_64** (`select_url` in
`installer/component_entry.rs`), and falls back to the x86_64 asset when no
platform variant exists.

| Platform | llama.cpp pin | Notes |
|---|---|---|
| Linux x86_64 | b7345 | CPU and Vulkan archives; CPU is the fallback when no Vulkan is detected |
| Linux s390x | b7345 | Binary only |
| Linux arm64 | b12189 | b7345 publishes no ubuntu-arm64 asset; the release has no checksum file, so verification is skipped |
| macOS arm64 / x64 | b7345 | Metal and CPU archives |
| Windows x64 | b12483 | CPU, CUDA 12.4, CUDA 13.5 and Vulkan builds; b7345 cannot open newer model architectures |

Windows CUDA installs also fetch `cudart_win_cuda12` or `cudart_win_cuda13`, so
the engine does not depend on a host CUDA toolkit.

## Default local models

The local stack downloads two GGUF files, both pinned with SHA-256 in
`3rdparty.toml`:

| Model | File | Used for |
|---|---|---|
| DeepSeek R1 Distill Qwen 1.5B (Q3_K_M) | `DeepSeek-R1-Distill-Qwen-1.5B-Q3_K_M.gguf` | Chat on 8081 |
| BGE Small EN v1.5 | `bge-small-en-v1.5-f32.gguf` | Embeddings on 8082 (`--embeddings --pooling mean`) |

The chat server starts with `--ubatch-size 512`; the embedding server uses a
512-token context and `--n-gpu-layers 0` on the CPU path. Neither listener uses
TLS: callers reach them over loopback HTTP.

## Pins, digests and the offline cache

`3rdparty.toml` is the provenance record, not a suggestion:

- Every download is cached under `botserver-installers/`
  (`cache_settings.cache_dir`). A cached file is reused on the next install.
- `scripts/check_component_checksums.py` verifies the manifest, and
  `scripts/check_third_party_licenses.py` requires each component to name its
  licence and source.
- An empty `sha256` is a declared gap, not a pass: the Linux arm64 llama.cpp
  build and the BotModels pythonbox have no published digest and the installer
  skips verification for them.
- Offline installs pre-place the exact filenames below `botserver-installers/`;
  the installer then never contacts the network.

To move a pin, edit the component entry (URL, filename and digest for each
platform variant), run the checksum gate, and install the component on a test
host. There is no separate `botserver update <component>` command.

## See also

- [Updating components](./updating-components.md) — the pin-change procedure
- [System in one page](../10-configuration-deployment/configuration-sources.md) — ports, service map and state ownership
- [Security auditing](./security-auditing.md) — vulnerability and supply-chain checks
- [Troubleshooting](./troubleshooting.md) — a service that will not start
